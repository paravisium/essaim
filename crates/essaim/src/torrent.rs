use std::collections::HashSet;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Context;
use essaim_core::parser_magnet;
use librqbit::api::{Api, ApiTorrentListOpts, TorrentIdOrHash};
use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, Session, SessionOptions,
    SessionPersistenceConfig,
};

use crate::antivirus::{self, RapportScan, StatutScan};
use crate::api::Shared;
use crate::store::dossier_donnees;

/// Tant qu’Essaim tourne, on seed au moins ça (octets/s), sauf pause ou arrêt.
pub const PLANCHER_SEED_OCTETS_S: i64 = 32_000;

pub struct Moteur {
    session: Arc<Session>,
    api: Api,
    dossier: PathBuf,
    dernier_envoye: AtomicU64,
    store: Shared,
    scans_en_cours: Mutex<HashSet<String>>,
}

impl Moteur {
    pub async fn demarrer(store: Shared) -> anyhow::Result<Arc<Self>> {
        let racine = dossier_donnees();
        let dossier = racine.join("telechargements");
        let persist = racine.join("session-bt");
        std::fs::create_dir_all(&dossier)?;
        std::fs::create_dir_all(&persist)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o700);
            let _ = std::fs::set_permissions(&dossier, mode.clone());
            let _ = std::fs::set_permissions(&persist, mode);
        }

        let debit = {
            let s = store.lock().await;
            s.debit_seed_effectif()?
                .clamp(PLANCHER_SEED_OCTETS_S, u32::MAX as i64) as u32
        };

        let opts = SessionOptions {
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(persist),
            }),
            fastresume: true,
            enable_upnp_port_forwarding: true,
            ratelimits: LimitsConfig {
                upload_bps: NonZeroU32::new(debit.max(PLANCHER_SEED_OCTETS_S as u32)),
                download_bps: None,
            },
            ..Default::default()
        };
        let session = Session::new_with_opts(dossier.clone(), opts)
            .await
            .context("session BitTorrent")?;
        let api = Api::new(session.clone(), None);

        let moteur = Arc::new(Self {
            session,
            api,
            dossier,
            dernier_envoye: AtomicU64::new(0),
            store: store.clone(),
            scans_en_cours: Mutex::new(HashSet::new()),
        });

        let reprise = moteur.clone();
        tokio::spawn(async move {
            let connus = {
                let s = reprise.store.lock().await;
                s.torrents_enregistres().unwrap_or_default()
            };
            for t in connus {
                if let Err(e) = reprise.ajouter_magnet(&t.magnet).await {
                    tracing::warn!(publication = %t.publication_id, "reprise torrent: {e:#}");
                }
            }
        });

        let tick = moteur.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                tick.rapporter_envois().await;
                tick.verifier_scans_termines().await;
            }
        });

        tracing::info!(
            "seed actif tant qu’Essaim tourne (plancher {PLANCHER_SEED_OCTETS_S} o/s)"
        );
        Ok(moteur)
    }

    pub fn dossier(&self) -> &Path {
        &self.dossier
    }

    pub fn dht(&self) -> Option<librqbit::dht::Dht> {
        self.session.get_dht().cloned()
    }

    pub async fn ajouter(&self, publication_id: &str, magnet: &str) -> anyhow::Result<()> {
        self.ajouter_magnet(magnet).await?;
        let s = self.store.lock().await;
        s.enregistrer_torrent(publication_id, magnet)?;
        Ok(())
    }

    pub fn appliquer_plafond(&self, octets_s: i64) {
        let bps = octets_s.clamp(PLANCHER_SEED_OCTETS_S, u32::MAX as i64) as u32;
        self.session
            .ratelimits
            .set_upload_bps(NonZeroU32::new(bps));
    }

    pub async fn pause(&self, id: &str) -> anyhow::Result<()> {
        let idx = TorrentIdOrHash::parse(id).context("identifiant torrent")?;
        self.api
            .api_torrent_action_pause(idx)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(())
    }

    pub async fn reprendre(&self, id: &str) -> anyhow::Result<()> {
        let idx = TorrentIdOrHash::parse(id).context("identifiant torrent")?;
        let details = self
            .api
            .api_torrent_details(idx)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let infecte = {
            let s = self.store.lock().await;
            s.lire_scan(&details.info_hash)?
                .map(|r| r.statut == StatutScan::Infecte)
                .unwrap_or(false)
        };
        if infecte {
            anyhow::bail!("reprise refusée : menace détectée par ClamAV");
        }
        self.api
            .api_torrent_action_start(idx)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(())
    }

    pub async fn arreter(&self, id: &str, supprimer_fichiers: bool) -> anyhow::Result<()> {
        let idx = TorrentIdOrHash::parse(id).context("identifiant torrent")?;
        let details = self
            .api
            .api_torrent_details(idx)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        if supprimer_fichiers {
            self.api
                .api_torrent_action_delete(idx)
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
        } else {
            self.api
                .api_torrent_action_forget(idx)
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
        }
        let s = self.store.lock().await;
        s.oublier_torrent_par_hash(&details.info_hash)?;
        if supprimer_fichiers {
            let _ = s.supprimer_scan(&details.info_hash);
        }
        Ok(())
    }

    /// Ouvre le dossier du torrent uniquement si le scan ClamAV obligatoire est `Sain`.
    pub async fn ouvrir_dossier(&self, id: &str) -> anyhow::Result<PathBuf> {
        let idx = TorrentIdOrHash::parse(id).context("identifiant torrent")?;
        let details = self
            .api
            .api_torrent_details(idx)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let scan = {
            let s = self.store.lock().await;
            s.lire_scan(&details.info_hash)?
        };
        match scan {
            Some(r) if r.autorise_ouverture() => {}
            Some(r) if r.statut == StatutScan::Infecte => {
                anyhow::bail!(
                    "ouverture bloquée : menace détectée par ClamAV ({})",
                    r.menaces.join(", ")
                );
            }
            Some(r) if r.statut == StatutScan::Indisponible => {
                anyhow::bail!(
                    "ouverture bloquée : ClamAV est requis (sudo apt install clamav && sudo freshclam)"
                );
            }
            Some(r) => {
                anyhow::bail!("ouverture bloquée : {}", r.message);
            }
            None => {
                anyhow::bail!(
                    "ouverture bloquée : le scan ClamAV obligatoire n’a pas encore validé ces fichiers"
                );
            }
        }
        let dossier = PathBuf::from(&details.output_folder);
        let canon_racine = self
            .dossier
            .canonicalize()
            .unwrap_or_else(|_| self.dossier.clone());
        let canon_dossier = dossier.canonicalize().unwrap_or(dossier);
        if !canon_dossier.starts_with(&canon_racine) {
            anyhow::bail!("dossier hors zone");
        }
        let _ = open::that(&canon_dossier);
        Ok(canon_dossier)
    }

    pub fn ouvrir_dossier_racine(&self) -> anyhow::Result<PathBuf> {
        let _ = open::that(&self.dossier);
        Ok(self.dossier.clone())
    }

    pub async fn scanner_torrent(self: &Arc<Self>, id: &str) -> anyhow::Result<RapportScan> {
        let idx = TorrentIdOrHash::parse(id).context("identifiant torrent")?;
        let details = self
            .api
            .api_torrent_details(idx)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let hash = details.info_hash.to_ascii_lowercase();
        let cible = self.cible_scan(&details.output_folder, details.name.as_deref());
        self.executer_scan_obligatoire(hash, cible, id.to_string())
            .await
    }

    fn cible_scan(&self, output_folder: &str, name: Option<&str>) -> PathBuf {
        let base = PathBuf::from(output_folder);
        if let Some(n) = name.filter(|s| !s.is_empty()) {
            let specifique = base.join(n);
            if specifique.exists() {
                return specifique;
            }
        }
        base
    }

    async fn verifier_scans_termines(self: &Arc<Self>) {
        let liste = self.api.api_torrent_list_ext(ApiTorrentListOpts {
            with_stats: true,
        });
        let scans_existants = {
            let s = self.store.lock().await;
            s.lister_scans().unwrap_or_default()
        };
        for t in liste.torrents {
            let fini = t.stats.as_ref().map(|s| s.finished).unwrap_or(false);
            if !fini {
                continue;
            }
            let hash = t.info_hash.to_ascii_lowercase();
            if scans_existants.contains_key(&hash) {
                continue;
            }
            let deja_en_cours = self
                .scans_en_cours
                .lock()
                .map(|g| g.contains(&hash))
                .unwrap_or(true);
            if deja_en_cours {
                continue;
            }
            let cible = self.cible_scan(&t.output_folder, t.name.as_deref());
            let tid = t
                .id
                .map(|i| i.to_string())
                .unwrap_or_else(|| t.info_hash.clone());
            let moteur = self.clone();
            tokio::spawn(async move {
                let _ = moteur.executer_scan_obligatoire(hash, cible, tid).await;
            });
        }
    }

    async fn executer_scan_obligatoire(
        &self,
        hash: String,
        cible: PathBuf,
        torrent_id: String,
    ) -> anyhow::Result<RapportScan> {
        {
            let mut g = self
                .scans_en_cours
                .lock()
                .map_err(|_| anyhow::anyhow!("verrou scan indisponible"))?;
            if !g.insert(hash.clone()) {
                return Ok(RapportScan::en_cours());
            }
        }
        {
            let s = self.store.lock().await;
            let _ = s.enregistrer_scan(&hash, &RapportScan::en_cours());
        }

        let rapport = tokio::task::spawn_blocking(move || antivirus::scanner_chemin(&cible))
            .await
            .unwrap_or_else(|e| RapportScan {
                statut: StatutScan::Erreur,
                moteur: "clamav".into(),
                menaces: vec![],
                alertes_fichiers: vec![],
                fichiers: vec![],
                message: format!("Erreur interne d’analyse : {e}"),
                scanne_le: crate::store::maintenant(),
            });

        {
            let s = self.store.lock().await;
            let _ = s.enregistrer_scan(&hash, &rapport);
        }

        if rapport.statut == StatutScan::Infecte {
            tracing::error!(
                infohash = %hash,
                menaces = ?rapport.menaces,
                "menace détectée par ClamAV : partage mis en pause"
            );
            let _ = self.pause(&torrent_id).await;
        }

        if let Ok(mut g) = self.scans_en_cours.lock() {
            g.remove(&hash);
        }
        Ok(rapport)
    }

    async fn ajouter_magnet(&self, magnet: &str) -> anyhow::Result<()> {
        let reponse = self
            .session
            .add_torrent(
                AddTorrent::from_url(magnet),
                Some(AddTorrentOptions {
                    paused: false,
                    overwrite: true,
                    ..Default::default()
                }),
            )
            .await?;
        match reponse {
            AddTorrentResponse::AlreadyManaged(_, _) | AddTorrentResponse::Added(_, _) => Ok(()),
            AddTorrentResponse::ListOnly(_) => anyhow::bail!("torrent non démarré"),
        }
    }

    pub fn etat_json(&self) -> serde_json::Value {
        let (connus, scans) = self
            .store
            .try_lock()
            .ok()
            .map(|s| {
                (
                    s.torrents_enregistres().unwrap_or_default(),
                    s.lister_scans().unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        let liste = self.api.api_torrent_list_ext(ApiTorrentListOpts {
            with_stats: true,
        });
        let torrents: Vec<_> = liste
            .torrents
            .into_iter()
            .map(|t| {
                let hash = t.info_hash.to_lowercase();
                let publication_id = connus.iter().find_map(|c| {
                    parser_magnet(&c.magnet)
                        .ok()
                        .and_then(|m| m.infohash_v1)
                        .filter(|h| h.eq_ignore_ascii_case(&hash))
                        .map(|_| c.publication_id.clone())
                });
                let st = t.stats.as_ref();
                let etat = st.map(|s| s.state.to_string()).unwrap_or_default();
                let scan = scans.get(&hash);
                serde_json::json!({
                    "id": t.id.map(|i| i.to_string()).unwrap_or_else(|| t.info_hash.clone()),
                    "infohash": t.info_hash,
                    "publication_id": publication_id,
                    "nom": t.name.unwrap_or_default(),
                    "dossier": t.output_folder,
                    "telecharge": st.map(|s| s.progress_bytes).unwrap_or(0),
                    "total": st.map(|s| s.total_bytes).unwrap_or(0),
                    "envoye": st.map(|s| s.uploaded_bytes).unwrap_or(0),
                    "fini": st.map(|s| s.finished).unwrap_or(false),
                    "pause": etat == "paused",
                    "etat": etat,
                    "erreur": st.and_then(|s| s.error.clone()),
                    "debit_entree_mibs": st.and_then(|s| s.live.as_ref().map(|l| l.download_speed.mbps)).unwrap_or(0.0),
                    "debit_sortie_mibs": st.and_then(|s| s.live.as_ref().map(|l| l.upload_speed.mbps)).unwrap_or(0.0),
                    "scan": scan,
                })
            })
            .collect();
        serde_json::json!({
            "seed": true,
            "dossier": self.dossier,
            "plancher_octets_s": PLANCHER_SEED_OCTETS_S,
            "antivirus": antivirus::etat_antivirus(),
            "torrents": torrents,
        })
    }

    async fn rapporter_envois(&self) {
        let total: u64 = self
            .session
            .with_torrents(|liste| liste.map(|(_, t)| t.stats().uploaded_bytes).sum());
        let avant = self.dernier_envoye.load(Ordering::Relaxed);
        if total > avant {
            if let Ok(s) = self.store.try_lock() {
                let delta = (total - avant).min(i64::MAX as u64) as i64;
                if s.enregistrer_envoi(delta, 1).is_ok() {
                    self.dernier_envoye.store(total, Ordering::Relaxed);
                }
            }
        } else if total < avant {
            self.dernier_envoye.store(total, Ordering::Relaxed);
        }
    }
}

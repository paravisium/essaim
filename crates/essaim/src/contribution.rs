use serde::{Deserialize, Serialize};

use essaim_core::Recu;

use crate::store::{maintenant, Store};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProfilContribution {
    Leger,
    Equilibre,
    Solidaire,
    Personnalise,
    Aucun,
}

impl ProfilContribution {
    pub fn depuis(s: &str) -> Option<Self> {
        match s {
            "leger" => Some(Self::Leger),
            "equilibre" => Some(Self::Equilibre),
            "solidaire" => Some(Self::Solidaire),
            "personnalise" => Some(Self::Personnalise),
            "aucun" => Some(Self::Aucun),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Leger => "leger",
            Self::Equilibre => "equilibre",
            Self::Solidaire => "solidaire",
            Self::Personnalise => "personnalise",
            Self::Aucun => "aucun",
        }
    }

    pub fn debit_defaut(&self) -> i64 {
        match self {
            Self::Leger => 100_000,
            Self::Equilibre => 1_000_000,
            Self::Solidaire => 5_000_000,
            Self::Personnalise => 1_000_000,
            Self::Aucun => crate::torrent::PLANCHER_SEED_OCTETS_S,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReglagesContribution {
    pub profil: String,
    #[serde(default)]
    pub max_octets_s: i64,
    #[serde(default)]
    pub nuit_seulement: bool,
    #[serde(default)]
    pub inactif_seulement: bool,
    #[serde(default = "defaut_vrai")]
    pub jamais_mobile: bool,
    #[serde(default)]
    pub arret_apres_octets: Option<i64>,
    #[serde(default)]
    pub disque_max_octets: Option<i64>,
    #[serde(default = "defaut_nuit_debut")]
    pub nuit_debut: i64,
    #[serde(default = "defaut_nuit_fin")]
    pub nuit_fin: i64,
    #[serde(default)]
    pub gardien: bool,
    #[serde(default = "defaut_gardien_disque")]
    pub gardien_disque: i64,
    #[serde(default = "defaut_gardien_debit")]
    pub gardien_octets_s: i64,
    #[serde(default = "defaut_cats")]
    pub gardien_categories: Vec<String>,
}

fn defaut_vrai() -> bool { true }
fn defaut_nuit_debut() -> i64 { 23 }
fn defaut_nuit_fin() -> i64 { 7 }
fn defaut_gardien_disque() -> i64 { 107_374_182_400 }
fn defaut_gardien_debit() -> i64 { 2_000_000 }
fn defaut_cats() -> Vec<String> {
    Vec::new()
}

#[derive(Clone, Debug, Serialize)]
pub struct BilanContribution {
    pub onboarding: bool,
    pub partage_actif: bool,
    pub priorite: f64,
    pub priorite_libelle: String,
    pub qualite: String,
    pub partage: f64,
    pub presence: f64,
    pub conservation: f64,
    pub octets_envoyes: i64,
    pub presence_heures: f64,
    pub contenus_sauves: i64,
    pub utilisateurs_aides: i64,
    pub disponibilite_pct: f64,
    pub collections: i64,
    pub catalogues_heberges: i64,
    pub badges: Vec<String>,
    pub rares: Vec<crate::store::PublicationVue>,
    pub reglages: ReglagesContribution,
}

impl Store {
    pub fn reglages_contribution(&self) -> anyhow::Result<ReglagesContribution> {
        self.conn.query_row(
            "SELECT profil, max_octets_s, nuit_seulement, inactif_seulement, jamais_mobile,
                    arret_apres_octets, disque_max_octets, nuit_debut, nuit_fin, gardien,
                    gardien_disque, gardien_octets_s, gardien_categories
             FROM contribution_settings WHERE id = 1",
            [],
            |r| {
                let cats: String = r.get(12)?;
                Ok(ReglagesContribution {
                    profil: r.get(0)?,
                    max_octets_s: r.get(1)?,
                    nuit_seulement: r.get::<_, i64>(2)? != 0,
                    inactif_seulement: r.get::<_, i64>(3)? != 0,
                    jamais_mobile: r.get::<_, i64>(4)? != 0,
                    arret_apres_octets: r.get(5)?,
                    disque_max_octets: r.get(6)?,
                    nuit_debut: r.get(7)?,
                    nuit_fin: r.get(8)?,
                    gardien: r.get::<_, i64>(9)? != 0,
                    gardien_disque: r.get(10)?,
                    gardien_octets_s: r.get(11)?,
                    gardien_categories: serde_json::from_str(&cats).unwrap_or_default(),
                })
            },
        )
        .map_err(Into::into)
    }

    pub fn enregistrer_reglages(
        &self,
        r: &ReglagesContribution,
    ) -> anyhow::Result<Vec<(String, String)>> {
        let profil = ProfilContribution::depuis(&r.profil)
            .ok_or_else(|| anyhow::anyhow!("profil de contribution inconnu"))?;
        let debit = if profil == ProfilContribution::Personnalise {
            r.max_octets_s.max(0)
        } else {
            profil.debit_defaut()
        };
        let cats = serde_json::to_string(&r.gardien_categories)?;
        self.conn.execute(
            "UPDATE contribution_settings SET
                profil=?1, max_octets_s=?2, nuit_seulement=?3, inactif_seulement=?4,
                jamais_mobile=?5, arret_apres_octets=?6, disque_max_octets=?7,
                nuit_debut=?8, nuit_fin=?9, gardien=?10, gardien_disque=?11,
                gardien_octets_s=?12, gardien_categories=?13
             WHERE id = 1",
            rusqlite::params![
                profil.as_str(),
                debit,
                r.nuit_seulement as i64,
                r.inactif_seulement as i64,
                r.jamais_mobile as i64,
                r.arret_apres_octets,
                r.disque_max_octets,
                r.nuit_debut.clamp(0, 23),
                r.nuit_fin.clamp(0, 23),
                r.gardien as i64,
                r.gardien_disque.max(0),
                r.gardien_octets_s.max(0),
                cats
            ],
        )?;
        let epingles = self.rafraichir_gardiens()?;
        Ok(epingles)
    }

    pub fn onboarding_requis(&self) -> anyhow::Result<bool> {
        Ok(self.reglages_contribution()?.profil.is_empty())
    }

    pub fn debit_seed_effectif(&self) -> anyhow::Result<i64> {
        let r = self.reglages_contribution()?;
        let brut = ProfilContribution::depuis(&r.profil)
            .map(|p| {
                if p == ProfilContribution::Personnalise {
                    r.max_octets_s
                } else {
                    p.debit_defaut()
                }
            })
            .unwrap_or(crate::torrent::PLANCHER_SEED_OCTETS_S);
        Ok(brut.max(crate::torrent::PLANCHER_SEED_OCTETS_S))
    }

    pub fn partage_actif_maintenant(&self) -> anyhow::Result<bool> {
        // Tant qu’Essaim tourne, le seed continue. Les profils ne font qu’un plafond.
        let _ = self.debit_seed_effectif()?;
        Ok(true)
    }

    pub fn tick_presence(&self, secondes: i64) -> anyhow::Result<()> {
        let jour = jour_local();
        self.conn.execute(
            "INSERT INTO contribution_jours(jour, presence_s) VALUES (?1, ?2)
             ON CONFLICT(jour) DO UPDATE SET presence_s = presence_s + excluded.presence_s",
            rusqlite::params![jour, secondes.max(0)],
        )?;
        Ok(())
    }

    pub fn enregistrer_envoi(&self, octets: i64, pairs_aides: i64) -> anyhow::Result<()> {
        let jour = jour_local();
        self.conn.execute(
            "INSERT INTO contribution_jours(jour, octets_envoyes, pairs_aides) VALUES (?1, ?2, ?3)
             ON CONFLICT(jour) DO UPDATE SET
                octets_envoyes = octets_envoyes + excluded.octets_envoyes,
                pairs_aides = pairs_aides + excluded.pairs_aides",
            rusqlite::params![jour, octets.max(0), pairs_aides.max(0)],
        )?;
        Ok(())
    }

    pub fn integrer_recu(&self, recu: Recu) -> anyhow::Result<String> {
        recu.verifier()?;
        let moi = self.identite()?.publique();
        if recu.payload.beneficiaire != moi.hex() {
            anyhow::bail!("ce reçu ne vous est pas destiné");
        }
        let hash = recu.hash_hex()?;
        self.conn.execute(
            "INSERT OR IGNORE INTO recus(hash, beneficiaire, emetteur, octets, poids_rarete, ts, nonce, signature)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            rusqlite::params![
                hash,
                recu.payload.beneficiaire,
                recu.payload.emetteur,
                recu.payload.octets as i64,
                recu.payload.poids_rarete as i64,
                recu.payload.ts,
                recu.payload.nonce,
                recu.signature
            ],
        )?;
        Ok(hash)
    }

    pub fn epingler_gardien(&self, publication_id: &str, auto: bool) -> anyhow::Result<()> {
        let pub_ = self
            .publication(publication_id)?
            .ok_or_else(|| anyhow::anyhow!("fiche introuvable"))?;
        let rarete = pub_.rarete as i64;
        self.conn.execute(
            "INSERT INTO gardiens(publication_id, rarete, depuis, auto) VALUES (?1,?2,?3,?4)
             ON CONFLICT(publication_id) DO UPDATE SET auto = MIN(gardiens.auto, excluded.auto)",
            rusqlite::params![publication_id, rarete, maintenant(), auto as i64],
        )?;
        Ok(())
    }

    pub fn retirer_gardien(&self, publication_id: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "DELETE FROM gardiens WHERE publication_id = ?1",
            rusqlite::params![publication_id],
        )?;
        Ok(())
    }

    pub fn rafraichir_gardiens(&self) -> anyhow::Result<Vec<(String, String)>> {
        let r = self.reglages_contribution()?;
        if !r.gardien {
            self.conn.execute("DELETE FROM gardiens WHERE auto = 1", [])?;
            return Ok(Vec::new());
        }
        self.conn.execute("DELETE FROM gardiens WHERE auto = 1", [])?;
        let rares = self.publications_rares()?;
        let mut occupe: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(COALESCE(p.size, 500000000)), 0)
             FROM gardiens g JOIN publications p ON p.id = g.publication_id",
            [],
            |row| row.get(0),
        )?;
        let mut ajoutes = Vec::new();
        for p in rares {
            if !r.gardien_categories.is_empty()
                && !p
                    .categories
                    .iter()
                    .any(|c| r.gardien_categories.iter().any(|g| g == c))
            {
                continue;
            }
            let taille = p.size.unwrap_or(500_000_000);
            if occupe + taille > r.gardien_disque {
                continue;
            }
            self.epingler_gardien(&p.id, true)?;
            ajoutes.push((p.id, p.magnet));
            occupe += taille;
        }
        Ok(ajoutes)
    }

    pub fn publications_rares(&self) -> anyhow::Result<Vec<crate::store::PublicationVue>> {
        let mut pubs = self.chercher("", None, None)?;
        pubs.retain(|p| p.rare);
        pubs.sort_by_key(|p| p.sources.unwrap_or(999));
        Ok(pubs)
    }

    pub fn bilan_contribution(&self) -> anyhow::Result<BilanContribution> {
        let reglages = self.reglages_contribution()?;
        let onboarding = reglages.profil.is_empty();
        let octets_envoyes = self.octets_envoyes_total()?;
        let presence_s: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(SUM(presence_s), 0) FROM contribution_jours",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let recu_octets: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(SUM(octets * poids_rarete), 0) FROM recus",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let utilisateurs_aides: i64 = self
            .conn
            .query_row("SELECT COUNT(DISTINCT emetteur) FROM recus", [], |r| r.get(0))
            .unwrap_or(0);
        let contenus_sauves: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM gardiens", [], |r| r.get(0))
            .unwrap_or(0);
        let catalogues_heberges = self.canaux()?.len() as i64;
        let collections: i64 = self.conn.query_row(
            "SELECT COUNT(DISTINCT p.channel) FROM gardiens g JOIN publications p ON p.id = g.publication_id",
            [],
            |r| r.get(0),
        ).unwrap_or(0);

        let presence_heures = presence_s as f64 / 3600.0;
        let partage = ((1.0 + octets_envoyes.max(0) as f64 / 1_000_000.0).log2()) * 10.0
            + (recu_octets as f64 / 2_000_000.0);
        let presence = presence_heures * 2.0 + catalogues_heberges as f64 * 3.0;
        let conservation = contenus_sauves as f64 * 8.0 + collections as f64 * 5.0;
        let total = partage + presence + conservation;

        let priorite = if reglages.profil == "aucun" || onboarding {
            1.0
        } else {
            1.0 + 0.35 * (total / 80.0).clamp(0.0, 1.0)
        };
        let priorite_libelle = if priorite <= 1.01 {
            "normale — le téléchargement reste ouvert".into()
        } else {
            format!(
                "légèrement supérieure (+{:.0} %)",
                (priorite - 1.0) * 100.0
            )
        };
        let qualite = if onboarding {
            "à configurer".into()
        } else if reglages.profil == "aucun" {
            "partage au plancher".into()
        } else if total >= 80.0 {
            "excellente".into()
        } else if total >= 35.0 {
            "solidaire".into()
        } else if total >= 12.0 {
            "utile".into()
        } else {
            "démarrage".into()
        };

        let jours_total: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM contribution_jours", [], |r| r.get(0))
            .unwrap_or(0);
        let disponibilite_pct = if jours_total <= 0 {
            0.0
        } else {
            let potentiel_s = (jours_total as f64) * 86_400.0;
            ((presence_s as f64 / potentiel_s) * 100.0).clamp(0.0, 100.0)
        };

        let mut badges = Vec::new();
        if catalogues_heberges > 0 {
            badges.push("Hôte de catalogues".into());
        }
        if contenus_sauves > 0 {
            badges.push("Gardien du rare".into());
        }
        if presence_heures >= 24.0 {
            badges.push("Présence continue".into());
        }
        if utilisateurs_aides >= 3 {
            badges.push("Entraide".into());
        }
        if reglages.profil == "aucun" {
            badges.push("Accès libre".into());
        }

        Ok(BilanContribution {
            onboarding,
            partage_actif: self.partage_actif_maintenant()?,
            priorite,
            priorite_libelle,
            qualite,
            partage,
            presence,
            conservation,
            octets_envoyes,
            presence_heures,
            contenus_sauves,
            utilisateurs_aides,
            disponibilite_pct,
            collections,
            catalogues_heberges,
            badges,
            rares: self.publications_rares()?,
            reglages,
        })
    }

    fn octets_envoyes_total(&self) -> anyhow::Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(octets_envoyes), 0) FROM contribution_jours",
            [],
            |r| r.get(0),
        )?)
    }
}

fn jour_local() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

#[allow(dead_code)]
fn dans_plage_horaire(debut: i64, fin: i64) -> bool {
    use chrono::Timelike;
    let h = chrono::Local::now().hour() as i64;
    if debut == fin {
        return true;
    }
    if debut < fin {
        h >= debut && h < fin
    } else {
        h >= debut || h < fin
    }
}

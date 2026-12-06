use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use essaim_core::{
    enveloppe_suivante, est_cle_demo_connue, identite_demo, parser_magnet, score_titre,
    verifier_chaine, ClePublique, Enveloppe, Evenement, Identite, Publication, NOMS_DEMO,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::securite::MAX_CATALOGUE_OCTETS;
use crate::seed::CataloguesPilotes;

pub struct Store {
    pub(crate) conn: Connection,
}

#[derive(Clone, Debug, Serialize)]
pub struct CanalVue {
    pub id: String,
    pub name: String,
    pub description: String,
    pub subscribed: bool,
    pub trusted: bool,
    pub blocked: bool,
    pub owned: bool,
    pub pilot: bool,
    pub head_seq: i64,
    pub publications: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PublicationVue {
    pub id: String,
    pub channel: String,
    pub channel_name: String,
    pub seq: i64,
    pub title: String,
    pub title_original: Option<String>,
    pub description: String,
    pub magnet: String,
    pub size: Option<i64>,
    pub files: Option<i64>,
    pub categories: Vec<String>,
    pub language: String,
    pub variant: Option<String>,
    pub audio: Vec<String>,
    pub subtitles: Vec<String>,
    pub quality: Option<String>,
    pub created_at: i64,
    pub withdrawn: bool,
    pub replaced_by: Option<String>,
    pub score: f64,
    pub trusted: bool,
    pub sources: Option<i64>,
    pub rarete: u32,
    pub rare: bool,
    pub gardien: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Moi {
    pub public_key: String,
    pub lien: String,
}

#[derive(Clone, Debug)]
pub struct TorrentLocal {
    pub publication_id: String,
    pub magnet: String,
}

impl Store {
    pub fn ouvrir(chemin: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = chemin.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::securite::durcir_permissions(chemin);
        let conn = Connection::open(chemin)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS meta (
                k TEXT PRIMARY KEY,
                v TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS channels (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL DEFAULT '',
                description TEXT NOT NULL DEFAULT '',
                subscribed INTEGER NOT NULL DEFAULT 1,
                trusted INTEGER NOT NULL DEFAULT 0,
                blocked INTEGER NOT NULL DEFAULT 0,
                owned INTEGER NOT NULL DEFAULT 0,
                pilot INTEGER NOT NULL DEFAULT 0,
                head_seq INTEGER NOT NULL DEFAULT 0,
                head_hash TEXT
            );
            CREATE TABLE IF NOT EXISTS records (
                hash TEXT PRIMARY KEY,
                channel TEXT NOT NULL,
                seq INTEGER NOT NULL,
                prev TEXT,
                ts INTEGER NOT NULL,
                event_type TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                signature TEXT NOT NULL,
                UNIQUE(channel, seq)
            );
            CREATE TABLE IF NOT EXISTS pairs (
                url TEXT PRIMARY KEY,
                vu_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS publications (
                id TEXT PRIMARY KEY,
                channel TEXT NOT NULL,
                seq INTEGER NOT NULL,
                title TEXT NOT NULL,
                title_original TEXT,
                description TEXT NOT NULL DEFAULT '',
                magnet TEXT NOT NULL,
                size INTEGER,
                files INTEGER,
                categories TEXT NOT NULL DEFAULT '[]',
                language TEXT NOT NULL DEFAULT 'fr',
                variant TEXT,
                audio TEXT NOT NULL DEFAULT '[]',
                subtitles TEXT NOT NULL DEFAULT '[]',
                quality TEXT,
                created_at INTEGER NOT NULL,
                withdrawn INTEGER NOT NULL DEFAULT 0,
                replaced_by TEXT
            );
            CREATE TABLE IF NOT EXISTS contribution_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                profil TEXT NOT NULL DEFAULT '',
                max_octets_s INTEGER NOT NULL DEFAULT 0,
                nuit_seulement INTEGER NOT NULL DEFAULT 0,
                inactif_seulement INTEGER NOT NULL DEFAULT 0,
                jamais_mobile INTEGER NOT NULL DEFAULT 1,
                arret_apres_octets INTEGER,
                disque_max_octets INTEGER,
                nuit_debut INTEGER NOT NULL DEFAULT 23,
                nuit_fin INTEGER NOT NULL DEFAULT 7,
                gardien INTEGER NOT NULL DEFAULT 0,
                gardien_disque INTEGER NOT NULL DEFAULT 107374182400,
                gardien_octets_s INTEGER NOT NULL DEFAULT 2000000,
                gardien_categories TEXT NOT NULL DEFAULT '[]'
            );
            INSERT OR IGNORE INTO contribution_settings(id) VALUES (1);
            CREATE TABLE IF NOT EXISTS contribution_jours (
                jour TEXT PRIMARY KEY,
                octets_envoyes INTEGER NOT NULL DEFAULT 0,
                octets_recus INTEGER NOT NULL DEFAULT 0,
                presence_s INTEGER NOT NULL DEFAULT 0,
                pairs_aides INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS recus (
                hash TEXT PRIMARY KEY,
                beneficiaire TEXT NOT NULL,
                emetteur TEXT NOT NULL,
                octets INTEGER NOT NULL,
                poids_rarete INTEGER NOT NULL,
                ts INTEGER NOT NULL,
                nonce TEXT NOT NULL UNIQUE,
                signature TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS disponibilite (
                publication_id TEXT PRIMARY KEY,
                sources INTEGER NOT NULL,
                vu_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS gardiens (
                publication_id TEXT PRIMARY KEY,
                rarete INTEGER NOT NULL,
                depuis INTEGER NOT NULL,
                auto INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS torrents (
                publication_id TEXT PRIMARY KEY,
                magnet TEXT NOT NULL,
                depuis INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS scans (
                infohash TEXT PRIMARY KEY,
                statut TEXT NOT NULL,
                moteur TEXT NOT NULL,
                detail_json TEXT NOT NULL,
                scanne_le INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_publications_channel_withdrawn
                ON publications(channel, withdrawn);
            CREATE INDEX IF NOT EXISTS idx_records_channel_seq
                ON records(channel, seq);
            "#,
        )?;
        // Migration douce pour les bases existantes sans colonne `pilot`.
        let _ = conn.execute(
            "ALTER TABLE channels ADD COLUMN pilot INTEGER NOT NULL DEFAULT 0",
            [],
        );
        crate::securite::durcir_permissions(chemin);
        Ok(Self { conn })
    }

    pub fn identite(&self) -> anyhow::Result<Identite> {
        let existant: Option<String> = self
            .conn
            .query_row("SELECT v FROM meta WHERE k = 'secret'", [], |r| r.get(0))
            .optional()?;
        if let Some(hex) = existant {
            return Ok(Identite::depuis_hex(&hex)?);
        }
        let id = Identite::generer();
        self.conn.execute(
            "INSERT INTO meta(k, v) VALUES ('secret', ?1)",
            params![id.secret_hex()],
        )?;
        Ok(id)
    }

    pub fn moi(&self) -> anyhow::Result<Moi> {
        let id = self.identite()?;
        Ok(Moi {
            public_key: id.publique().hex().to_string(),
            lien: essaim_core::lien_canal(&id.publique()),
        })
    }

    pub fn canal_secret(&self, canal: &str) -> anyhow::Result<Option<Identite>> {
        let hex: Option<String> = self
            .conn
            .query_row(
                "SELECT v FROM meta WHERE k = ?1",
                params![format!("canal-secret:{canal}")],
                |r| r.get(0),
            )
            .optional()?;
        match hex {
            Some(h) => Ok(Some(Identite::depuis_hex(&h)?)),
            None => Ok(None),
        }
    }

    fn enregistrer_secret_canal(&self, id: &Identite) -> anyhow::Result<()> {
        let canal = id.publique().hex().to_string();
        self.conn.execute(
            "INSERT OR REPLACE INTO meta(k, v) VALUES (?1, ?2)",
            params![format!("canal-secret:{canal}"), id.secret_hex()],
        )?;
        Ok(())
    }

    pub fn creer_canal(&mut self, nom: &str, description: &str) -> anyhow::Result<ClePublique> {
        let id = Identite::generer();
        self.enregistrer_secret_canal(&id)?;
        let env = enveloppe_suivante(
            &id,
            None,
            maintenant(),
            Evenement::Meta {
                name: nom.to_string(),
                description: description.to_string(),
                categories: vec![],
            },
        )?;
        self.integrer_enveloppe(&env, true, true)?;
        Ok(id.publique())
    }

    pub fn importer_identite_canal(&mut self, id: Identite) -> anyhow::Result<()> {
        self.enregistrer_secret_canal(&id)?;
        self.conn.execute(
            "UPDATE channels SET owned = 1 WHERE id = ?1",
            params![id.publique().hex()],
        )?;
        Ok(())
    }

    pub fn derniere_enveloppe(&self, canal: &str) -> anyhow::Result<Option<Enveloppe>> {
        let row: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT payload_json, signature FROM records WHERE channel = ?1 ORDER BY seq DESC LIMIT 1",
                params![canal],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match row {
            Some((payload_json, signature)) => {
                let payload = serde_json::from_str(&payload_json)?;
                Ok(Some(Enveloppe { payload, signature }))
            }
            None => Ok(None),
        }
    }

    pub fn publier(&mut self, canal: &str, mut publication: Publication) -> anyhow::Result<String> {
        let identite = self
            .canal_secret(canal)?
            .ok_or_else(|| anyhow::anyhow!("vous ne détenez pas la clé de ce canal"))?;
        let magnet = parser_magnet(&publication.magnet)?;
        if publication.infohash_v1.is_none() {
            publication.infohash_v1 = magnet.infohash_v1;
        }
        if publication.infohash_v2.is_none() {
            publication.infohash_v2 = magnet.infohash_v2;
        }
        let dernier = self.derniere_enveloppe(canal)?;
        let env = enveloppe_suivante(
            &identite,
            dernier.as_ref(),
            maintenant(),
            Evenement::Publication(Box::new(publication)),
        )?;
        let hash = env.hash_hex()?;
        self.integrer_enveloppe(&env, true, true)?;
        Ok(hash)
    }

    pub fn retirer(&mut self, canal: &str, seq: u64, raison: &str) -> anyhow::Result<()> {
        let identite = self
            .canal_secret(canal)?
            .ok_or_else(|| anyhow::anyhow!("vous ne détenez pas la clé de ce canal"))?;
        let dernier = self.derniere_enveloppe(canal)?;
        let env = enveloppe_suivante(
            &identite,
            dernier.as_ref(),
            maintenant(),
            Evenement::Retrait {
                seq,
                reason: raison.to_string(),
            },
        )?;
        self.integrer_enveloppe(&env, true, true)?;
        Ok(())
    }

    pub fn integrer_enveloppe(
        &mut self,
        env: &Enveloppe,
        subscribed: bool,
        owned: bool,
    ) -> anyhow::Result<String> {
        let tx = self.conn.transaction()?;
        let hash = integrer_enveloppe_conn(&tx, env, subscribed, owned)?;
        tx.commit()?;
        Ok(hash)
    }

    pub fn importer_catalogue(&mut self, texte: &str) -> anyhow::Result<String> {
        let (canal, enveloppes) = verifier_catalogue_texte(texte)?;
        self.integrer_catalogue_verifie(&canal, &enveloppes)
    }

    pub fn integrer_catalogue_verifie(
        &mut self,
        canal: &str,
        enveloppes: &[Enveloppe],
    ) -> anyhow::Result<String> {
        let tx = self.conn.transaction()?;
        for env in enveloppes {
            integrer_enveloppe_conn(&tx, env, true, false)?;
        }
        tx.commit()?;
        Ok(canal.to_string())
    }

    pub fn canal_existe(&self, canal: &str) -> anyhow::Result<bool> {
        let found: Option<i64> = self
            .conn
            .query_row("SELECT 1 FROM channels WHERE id = ?1", params![canal], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(found.is_some())
    }

    pub fn nombre_canaux_distants(&self) -> anyhow::Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM channels WHERE owned = 0 AND pilot = 0",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn exporter_catalogue(&self, canal: &str) -> anyhow::Result<String> {
        let mut out = String::new();
        let entete = serde_json::json!({
            "essaim": 1,
            "type": "catalogue",
            "channel": canal,
            "exported_at": maintenant(),
        });
        out.push_str(&serde_json::to_string(&entete)?);
        out.push('\n');
        let mut stmt = self.conn.prepare(
            "SELECT payload_json, signature FROM records WHERE channel = ?1 ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![canal], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (payload_json, signature) = row?;
            let payload: serde_json::Value = serde_json::from_str(&payload_json)?;
            let env = serde_json::json!({ "payload": payload, "signature": signature });
            out.push_str(&serde_json::to_string(&env)?);
            out.push('\n');
        }
        Ok(out)
    }

    pub fn catalogues_a_offrir(&self) -> anyhow::Result<Vec<String>> {
        let mut out = Vec::new();
        let mut total = 0usize;
        let plafond = MAX_CATALOGUE_OCTETS.saturating_sub(128 * 1024);
        for c in self.canaux()? {
            if !c.subscribed || c.blocked || c.pilot {
                continue;
            }
            if out.len() >= 16 {
                break;
            }
            let cat = self.exporter_catalogue(&c.id)?;
            if crate::securite::catalogue_trop_gros(&cat) {
                continue;
            }
            if total.saturating_add(cat.len()) > plafond {
                break;
            }
            total += cat.len();
            out.push(cat);
        }
        Ok(out)
    }

    pub fn canaux(&self) -> anyhow::Result<Vec<CanalVue>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.name, c.description, c.subscribed, c.trusted, c.blocked, c.owned, c.pilot, c.head_seq,
                    (SELECT COUNT(*) FROM publications p WHERE p.channel = c.id AND p.withdrawn = 0)
             FROM channels c ORDER BY c.trusted DESC, c.name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(CanalVue {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                subscribed: r.get::<_, i64>(3)? != 0,
                trusted: r.get::<_, i64>(4)? != 0,
                blocked: r.get::<_, i64>(5)? != 0,
                owned: r.get::<_, i64>(6)? != 0,
                pilot: r.get::<_, i64>(7)? != 0,
                head_seq: r.get(8)?,
                publications: r.get(9)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn definir_confiance(&self, canal: &str, trusted: bool) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE channels SET trusted = ?2, blocked = 0 WHERE id = ?1",
            params![canal, trusted as i64],
        )?;
        Ok(())
    }

    pub fn definir_blocage(&self, canal: &str, blocked: bool) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE channels SET blocked = ?2, trusted = 0 WHERE id = ?1",
            params![canal, blocked as i64],
        )?;
        Ok(())
    }

    pub fn publication(&self, id: &str) -> anyhow::Result<Option<PublicationVue>> {
        let mut found = self.lister_publications(Some(id), None, None)?;
        Ok(found.pop())
    }

    pub fn categories_locales(&self) -> anyhow::Result<Vec<String>> {
        let pubs = self.lister_publications(None, None, None)?;
        let mut vues = std::collections::BTreeMap::<String, String>::new();
        for p in pubs {
            for c in p.categories {
                let t = c.trim();
                if t.is_empty() {
                    continue;
                }
                vues.entry(t.to_lowercase()).or_insert_with(|| t.to_string());
            }
        }
        Ok(vues.into_values().collect())
    }

    pub fn chercher(
        &self,
        requete: &str,
        categorie: Option<&str>,
        audio: Option<&str>,
    ) -> anyhow::Result<Vec<PublicationVue>> {
        let mut pubs = self.lister_publications(None, categorie, audio)?;
        if requete.trim().is_empty() {
            pubs.sort_by(|a, b| {
                b.trusted
                    .cmp(&a.trusted)
                    .then(b.created_at.cmp(&a.created_at))
            });
            return Ok(pubs);
        }
        for p in &mut pubs {
            let mut s = score_titre(requete, &p.title);
            if let Some(orig) = &p.title_original {
                s = s.max(score_titre(requete, orig));
            }
            s = s.max(score_titre(requete, &p.description) * 0.55);
            if p.trusted {
                s += 0.08;
            }
            p.score = s;
        }
        pubs.retain(|p| p.score >= 0.45);
        pubs.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.trusted.cmp(&a.trusted))
                .then(b.created_at.cmp(&a.created_at))
        });
        Ok(pubs)
    }

    fn lister_publications(
        &self,
        id: Option<&str>,
        categorie: Option<&str>,
        audio: Option<&str>,
    ) -> anyhow::Result<Vec<PublicationVue>> {
        let mut sql = String::from(
            "SELECT p.id, p.channel, c.name, p.seq, p.title, p.title_original, p.description, p.magnet,
                    p.size, p.files, p.categories, p.language, p.variant, p.audio, p.subtitles, p.quality,
                    p.created_at, p.withdrawn, p.replaced_by, c.trusted,
                    d.sources, g.publication_id
             FROM publications p
             JOIN channels c ON c.id = p.channel
             LEFT JOIN disponibilite d ON d.publication_id = p.id
             LEFT JOIN gardiens g ON g.publication_id = p.id
             WHERE p.withdrawn = 0 AND c.blocked = 0 AND c.subscribed = 1",
        );
        if id.is_some() {
            sql.push_str(" AND p.id = ?1");
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let mapped = |r: &rusqlite::Row| -> rusqlite::Result<PublicationVue> {
            let categories: String = r.get(10)?;
            let audio_s: String = r.get(13)?;
            let subtitles: String = r.get(14)?;
            let sources: Option<i64> = r.get(20)?;
            let gardien = r.get::<_, Option<String>>(21)?.is_some();
            let src_u = sources.unwrap_or(50).max(0) as u32;
            Ok(PublicationVue {
                id: r.get(0)?,
                channel: r.get(1)?,
                channel_name: r.get(2)?,
                seq: r.get(3)?,
                title: r.get(4)?,
                title_original: r.get(5)?,
                description: r.get(6)?,
                magnet: r.get(7)?,
                size: r.get(8)?,
                files: r.get(9)?,
                categories: serde_json::from_str(&categories).unwrap_or_default(),
                language: r.get(11)?,
                variant: r.get(12)?,
                audio: serde_json::from_str(&audio_s).unwrap_or_default(),
                subtitles: serde_json::from_str(&subtitles).unwrap_or_default(),
                quality: r.get(15)?,
                created_at: r.get(16)?,
                withdrawn: r.get::<_, i64>(17)? != 0,
                replaced_by: r.get(18)?,
                score: 0.0,
                trusted: r.get::<_, i64>(19)? != 0,
                sources,
                rarete: essaim_core::poids_rarete(src_u),
                rare: essaim_core::est_rare(src_u) && sources.is_some(),
                gardien,
            })
        };
        let rows = if let Some(id) = id {
            stmt.query_map(params![id], mapped)?
        } else {
            stmt.query_map([], mapped)?
        };
        let mut out = Vec::new();
        for row in rows {
            let p = row?;
            if let Some(cat) = categorie {
                if !cat.is_empty()
                    && cat != "tous"
                    && !p.categories.iter().any(|c| c.eq_ignore_ascii_case(cat))
                {
                    continue;
                }
            }
            if let Some(a) = audio {
                if !a.is_empty() && a != "tous" && !p.audio.iter().any(|x| x.eq_ignore_ascii_case(a))
                {
                    continue;
                }
            }
            out.push(p);
        }
        Ok(out)
    }

    pub fn enregistrer_pair(&self, url: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO pairs(url, vu_at) VALUES (?1, ?2)
             ON CONFLICT(url) DO UPDATE SET vu_at = excluded.vu_at",
            params![url, maintenant()],
        )?;
        Ok(())
    }

    pub fn pairs(&self) -> anyhow::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT url FROM pairs ORDER BY vu_at DESC")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn enregistrer_torrent(&self, publication_id: &str, magnet: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO torrents(publication_id, magnet, depuis) VALUES (?1, ?2, ?3)
             ON CONFLICT(publication_id) DO UPDATE SET magnet = excluded.magnet",
            params![publication_id, magnet, maintenant()],
        )?;
        Ok(())
    }

    pub fn torrents_enregistres(&self) -> anyhow::Result<Vec<TorrentLocal>> {
        let mut stmt = self
            .conn
            .prepare("SELECT publication_id, magnet FROM torrents")?;
        let rows = stmt.query_map([], |r| {
            Ok(TorrentLocal {
                publication_id: r.get(0)?,
                magnet: r.get(1)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn oublier_torrent_par_hash(&self, infohash: &str) -> anyhow::Result<()> {
        let h = infohash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return Ok(());
        }
        let connus = self.torrents_enregistres()?;
        let mut supprime = false;
        for t in connus {
            if let Ok(m) = parser_magnet(&t.magnet) {
                let correspond = m
                    .infohash_v1
                    .as_deref()
                    .map(|v| v.eq_ignore_ascii_case(&h))
                    .unwrap_or(false)
                    || m.infohash_v2
                        .as_deref()
                        .map(|v| v.eq_ignore_ascii_case(&h))
                        .unwrap_or(false);
                if correspond {
                    self.conn.execute(
                        "DELETE FROM torrents WHERE publication_id = ?1",
                        params![t.publication_id],
                    )?;
                    supprime = true;
                }
            }
        }
        if !supprime {
            self.conn.execute(
                "DELETE FROM torrents WHERE lower(magnet) LIKE '%' || ?1 || '%'",
                params![h],
            )?;
        }
        Ok(())
    }

    pub fn enregistrer_scan(
        &self,
        infohash: &str,
        rapport: &crate::antivirus::RapportScan,
    ) -> anyhow::Result<()> {
        let h = infohash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return Ok(());
        }
        let statut = serde_json::to_string(&rapport.statut)?;
        let detail_json = serde_json::to_string(rapport)?;
        self.conn.execute(
            "INSERT INTO scans(infohash, statut, moteur, detail_json, scanne_le)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(infohash) DO UPDATE SET
                statut = excluded.statut,
                moteur = excluded.moteur,
                detail_json = excluded.detail_json,
                scanne_le = excluded.scanne_le",
            params![h, statut, rapport.moteur, detail_json, rapport.scanne_le],
        )?;
        Ok(())
    }

    pub fn lire_scan(
        &self,
        infohash: &str,
    ) -> anyhow::Result<Option<crate::antivirus::RapportScan>> {
        let h = infohash.trim().to_ascii_lowercase();
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT detail_json FROM scans WHERE infohash = ?1",
                params![h],
                |r| r.get(0),
            )
            .optional()?;
        match json {
            Some(j) => Ok(Some(serde_json::from_str(&j)?)),
            None => Ok(None),
        }
    }

    pub fn lister_scans(
        &self,
    ) -> anyhow::Result<std::collections::HashMap<String, crate::antivirus::RapportScan>> {
        let mut stmt = self
            .conn
            .prepare("SELECT infohash, detail_json FROM scans")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (h, j) = row?;
            if let Ok(r) = serde_json::from_str(&j) {
                map.insert(h, r);
            }
        }
        Ok(map)
    }

    pub fn supprimer_scan(&self, infohash: &str) -> anyhow::Result<()> {
        let h = infohash.trim().to_ascii_lowercase();
        self.conn
            .execute("DELETE FROM scans WHERE infohash = ?1", params![h])?;
        Ok(())
    }

    pub fn assurer_pilotes(&mut self) -> anyhow::Result<()> {
        if std::env::var("ESSAIM_SANS_PILOTES").is_ok() {
            return Ok(());
        }
        let deja: Option<String> = self
            .conn
            .query_row("SELECT v FROM meta WHERE k = 'pilotes'", [], |r| r.get(0))
            .optional()?;
        if deja.as_deref() == Some("2") {
            return Ok(());
        }
        if deja.is_some() {
            for nom in NOMS_DEMO {
                let id = identite_demo(nom);
                self.conn.execute(
                    "UPDATE channels SET trusted = 0 WHERE id = ?1",
                    params![id.publique().hex()],
                )?;
            }
            self.conn
                .execute("UPDATE meta SET v = '2' WHERE k = 'pilotes'", [])?;
            return Ok(());
        }
        let catalogues = CataloguesPilotes::generer()?;
        for (identite, enveloppes) in catalogues {
            for env in enveloppes {
                self.integrer_enveloppe(&env, true, false)?;
            }
            self.conn.execute(
                "UPDATE channels SET trusted = 0, owned = 0, pilot = 1 WHERE id = ?1",
                params![identite.publique().hex()],
            )?;
        }
        self.conn
            .execute("INSERT INTO meta(k, v) VALUES ('pilotes', '2')", [])?;
        self.assurer_disponibilite_demo()?;
        Ok(())
    }

    pub fn assurer_disponibilite_demo(&self) -> anyhow::Result<()> {
        let paires: &[(&str, i64)] = &[
            ("Debian", 800),
            ("LibreOffice", 220),
            ("Blender", 180),
            ("Sintel", 90),
            ("Big Buck Bunny", 110),
            ("Tears of Steel", 35),
            (
                "Le Fabuleux Destin d'Amélie Poulain — bande-annonce libre (démo recherche)",
                12,
            ),
            ("Les Misérables", 2),
            ("OpenStreetMap France — extrait", 2),
        ];
        for (titre, sources) in paires {
            self.conn.execute(
                "INSERT OR IGNORE INTO disponibilite(publication_id, sources, vu_at)
                 SELECT id, ?2, ?3 FROM publications WHERE title = ?1",
                params![titre, sources, maintenant()],
            )?;
        }
        Ok(())
    }
}

pub fn verifier_catalogue_texte(texte: &str) -> anyhow::Result<(String, Vec<Enveloppe>)> {
    if crate::securite::catalogue_trop_gros(texte) {
        anyhow::bail!("catalogue trop volumineux");
    }
    let mut lignes = texte.lines().filter(|l| !l.trim().is_empty());
    let entete = lignes
        .next()
        .ok_or_else(|| anyhow::anyhow!("catalogue vide"))?;
    let meta: serde_json::Value = serde_json::from_str(entete)?;
    if meta.get("essaim").and_then(|v| v.as_u64()) != Some(1) {
        anyhow::bail!("format de catalogue inconnu");
    }
    let canal = meta
        .get("channel")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("en-tête sans canal"))?
        .to_string();

    let mut enveloppes = Vec::new();
    for ligne in lignes {
        let env: Enveloppe = serde_json::from_str(ligne)?;
        enveloppes.push(env);
    }
    verifier_chaine(&enveloppes, &canal)?;
    Ok((canal, enveloppes))
}

fn valider_contenu_evenement(event: &Evenement) -> anyhow::Result<()> {
    match event {
        Evenement::Meta {
            name, description, ..
        } => {
            if crate::securite::champ_trop_long(name)
                || crate::securite::champ_trop_long(description)
            {
                anyhow::bail!("métadonnées trop longues");
            }
        }
        Evenement::Publication(p) => {
            if crate::securite::champ_trop_long(&p.title)
                || crate::securite::champ_trop_long(&p.description)
            {
                anyhow::bail!("fiche trop longue");
            }
            parser_magnet(&p.magnet)?;
        }
        Evenement::Retrait { .. } | Evenement::Remplacement { .. } | Evenement::Confiance { .. } => {
        }
    }
    Ok(())
}

fn integrer_enveloppe_conn(
    conn: &Connection,
    env: &Enveloppe,
    subscribed: bool,
    owned: bool,
) -> anyhow::Result<String> {
    env.verifier()?;
    if est_cle_demo_connue(&env.payload.channel) {
        anyhow::bail!("canal d’exemple à clé publique : import refusé");
    }
    valider_contenu_evenement(&env.payload.event)?;

    let hash = env.hash_hex()?;
    let deja: Option<String> = conn
        .query_row(
            "SELECT hash FROM records WHERE hash = ?1",
            params![hash],
            |r| r.get(0),
        )
        .optional()?;
    if deja.is_some() {
        return Ok(hash);
    }

    let canal = env.payload.channel.clone();
    let dernier: Option<Enveloppe> = conn
        .query_row(
            "SELECT payload_json, signature FROM records WHERE channel = ?1 ORDER BY seq DESC LIMIT 1",
            params![canal],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
        .map(|(payload_json, signature)| {
            let payload = serde_json::from_str(&payload_json)?;
            Ok::<_, anyhow::Error>(Enveloppe { payload, signature })
        })
        .transpose()?;

    match (&dernier, env.payload.seq, &env.payload.prev) {
        (None, 1, None) => {}
        (Some(prev), seq, Some(prev_hash)) if seq == prev.payload.seq + 1 => {
            if prev.hash_hex()? != *prev_hash {
                anyhow::bail!("chaîne brisée pour {} seq {}", canal, seq);
            }
        }
        _ => anyhow::bail!(
            "événement hors séquence pour {} (seq {})",
            canal,
            env.payload.seq
        ),
    }

    let payload_json = serde_json::to_string(&env.payload)?;
    conn.execute(
        "INSERT INTO records(hash, channel, seq, prev, ts, event_type, payload_json, signature)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            hash,
            canal,
            env.payload.seq as i64,
            env.payload.prev,
            env.payload.ts,
            env.payload.event.type_nom(),
            payload_json,
            env.signature
        ],
    )?;

    conn.execute(
        "INSERT INTO channels(id, subscribed, owned, head_seq, head_hash)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET
            head_seq = excluded.head_seq,
            head_hash = excluded.head_hash,
            owned = MAX(channels.owned, excluded.owned)",
        params![
            canal,
            subscribed as i64,
            owned as i64,
            env.payload.seq as i64,
            hash
        ],
    )?;

    match &env.payload.event {
        Evenement::Meta {
            name, description, ..
        } => {
            conn.execute(
                "UPDATE channels SET name = ?2, description = ?3 WHERE id = ?1",
                params![canal, name, description],
            )?;
        }
        Evenement::Publication(p) => {
            let categories = serde_json::to_string(&p.categories)?;
            let audio = serde_json::to_string(&p.audio)?;
            let subtitles = serde_json::to_string(&p.subtitles)?;
            conn.execute(
                "INSERT INTO publications(
                    id, channel, seq, title, title_original, description, magnet, size, files,
                    categories, language, variant, audio, subtitles, quality, created_at
                ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
                params![
                    hash,
                    canal,
                    env.payload.seq as i64,
                    p.title,
                    p.title_original,
                    p.description,
                    p.magnet,
                    p.size.map(|s| s as i64),
                    p.files.map(|s| s as i64),
                    categories,
                    p.language,
                    p.variant,
                    audio,
                    subtitles,
                    p.quality,
                    env.payload.ts
                ],
            )?;
        }
        Evenement::Retrait { seq, .. } => {
            conn.execute(
                "UPDATE publications SET withdrawn = 1 WHERE channel = ?1 AND seq = ?2",
                params![canal, *seq as i64],
            )?;
        }
        Evenement::Remplacement { seq, .. } => {
            conn.execute(
                "UPDATE publications SET withdrawn = 1, replaced_by = ?3 WHERE channel = ?1 AND seq = ?2",
                params![canal, *seq as i64, hash],
            )?;
        }
        Evenement::Confiance { .. } => {}
    }
    Ok(hash)
}

pub fn maintenant() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn etiquettes_libres(valeurs: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    let mut out = Vec::new();
    let mut vus = std::collections::HashSet::new();
    for valeur in valeurs {
        for morceau in valeur.as_ref().split([',', ';', '/']) {
            let t = morceau.trim();
            if t.is_empty() || t.len() > 48 {
                continue;
            }
            if vus.insert(t.to_lowercase()) {
                out.push(t.to_string());
            }
        }
    }
    out
}

pub fn dossier_donnees() -> PathBuf {
    if let Ok(p) = std::env::var("ESSAIM_HOME") {
        return PathBuf::from(p);
    }
    directories::ProjectDirs::from("org", "essaim", "essaim")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".essaim"))
}

pub fn chemin_db() -> PathBuf {
    dossier_donnees().join("essaim.sqlite")
}

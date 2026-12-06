use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_FICHIERS_INSPECTES: usize = 128;

const EXTENSIONS_RISQUEES: &[&str] = &[
    "exe", "msi", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "scr", "pif",
    "com", "lnk", "hta", "cpl", "dll", "sh", "appimage", "run", "jar", "reg",
];

const EXTENSIONS_APPARENTES: &[&str] = &[
    "pdf", "mp4", "mkv", "avi", "mov", "mp3", "flac", "jpg", "jpeg", "png", "gif", "webp", "txt",
    "doc", "docx", "xls", "xlsx", "epub", "zip", "rar", "7z",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StatutScan {
    EnAttente,
    EnCours,
    Sain,
    Infecte,
    Indisponible,
    Erreur,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FichierEmpreinte {
    pub nom: String,
    pub taille: u64,
    pub sha256: String,
    pub risque: Option<String>,
    pub virustotal_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RapportScan {
    pub statut: StatutScan,
    pub moteur: String,
    pub menaces: Vec<String>,
    pub alertes_fichiers: Vec<String>,
    pub fichiers: Vec<FichierEmpreinte>,
    pub message: String,
    pub scanne_le: i64,
}

impl RapportScan {
    pub fn autorise_ouverture(&self) -> bool {
        self.statut == StatutScan::Sain
    }

    pub fn en_cours() -> Self {
        Self {
            statut: StatutScan::EnCours,
            moteur: detecter_moteur().unwrap_or("clamav").into(),
            menaces: vec![],
            alertes_fichiers: vec![],
            fichiers: vec![],
            message: "Analyse ClamAV obligatoire en cours…".into(),
            scanne_le: crate::store::maintenant(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct EtatAntivirus {
    pub disponible: bool,
    pub moteur: Option<String>,
    pub obligatoire: bool,
    pub installation: String,
}

pub fn etat_antivirus() -> EtatAntivirus {
    let moteur = detecter_moteur().map(str::to_string);
    EtatAntivirus {
        disponible: moteur.is_some(),
        moteur,
        obligatoire: true,
        installation: "sudo apt install clamav && sudo freshclam".into(),
    }
}

pub fn detecter_moteur() -> Option<&'static str> {
    if binaire_disponible("clamdscan") {
        return Some("clamdscan");
    }
    if binaire_disponible("clamscan") {
        return Some("clamscan");
    }
    None
}

fn binaire_disponible(nom: &str) -> bool {
    Command::new(nom)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Analyse complète obligatoire d'un dossier/fichier téléchargé :
/// 1) Empreinte SHA-256 + heuristique extensions risquées / doubles extensions
/// 2) Scan antivirus ClamAV obligatoire (`clamdscan` puis `clamscan`)
pub fn scanner_chemin(cible: &Path) -> RapportScan {
    let ts = crate::store::maintenant();
    if !cible.exists() {
        return RapportScan {
            statut: StatutScan::Erreur,
            moteur: detecter_moteur().unwrap_or("clamav").into(),
            menaces: vec![],
            alertes_fichiers: vec![],
            fichiers: vec![],
            message: "Fichiers introuvables sur le disque.".into(),
            scanne_le: ts,
        };
    }

    let mut fichiers = Vec::new();
    let mut alertes_fichiers = Vec::new();
    let mut liste_chemins = Vec::new();
    collecter_fichiers(cible, &mut liste_chemins);

    for chemin in liste_chemins.into_iter().take(MAX_FICHIERS_INSPECTES) {
        let rel = chemin
            .strip_prefix(cible)
            .ok()
            .and_then(|p| p.to_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                chemin
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "fichier".into());

        let taille = std::fs::metadata(&chemin).map(|m| m.len()).unwrap_or(0);
        let risque = analyser_nom_fichier(&rel);
        if let Some(r) = &risque {
            alertes_fichiers.push(format!("{rel} : {r}"));
        }
        if let Ok(sha256) = calculer_sha256(&chemin) {
            let virustotal_url = format!("https://www.virustotal.com/gui/file/{sha256}");
            fichiers.push(FichierEmpreinte {
                nom: rel,
                taille,
                sha256,
                risque,
                virustotal_url,
            });
        }
    }

    let Some(moteur) = detecter_moteur() else {
        return RapportScan {
            statut: StatutScan::Indisponible,
            moteur: "absent".into(),
            menaces: vec![],
            alertes_fichiers,
            fichiers,
            message: "ClamAV est requis pour ouvrir les fichiers téléchargés (installez-le avec : sudo apt install clamav && sudo freshclam).".into(),
            scanne_le: ts,
        };
    };

    let output = if moteur == "clamdscan" {
        let r = Command::new("clamdscan")
            .args(["--no-summary", "--fdpass"])
            .arg(cible)
            .output();
        match r {
            Ok(out) if out.status.code() == Some(0) || out.status.code() == Some(1) => Ok(("clamdscan", out)),
            _ if binaire_disponible("clamscan") => Command::new("clamscan")
                .args(["--no-summary", "-r"])
                .arg(cible)
                .output()
                .map(|o| ("clamscan", o)),
            Ok(out) => Ok(("clamdscan", out)),
            Err(e) => Err(e),
        }
    } else {
        Command::new("clamscan")
            .args(["--no-summary", "-r"])
            .arg(cible)
            .output()
            .map(|o| ("clamscan", o))
    };

    match output {
        Ok((moteur_utilise, out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            match out.status.code() {
                Some(0) => RapportScan {
                    statut: StatutScan::Sain,
                    moteur: moteur_utilise.into(),
                    menaces: vec![],
                    alertes_fichiers,
                    fichiers,
                    message: "Aucune menace détectée par ClamAV.".into(),
                    scanne_le: ts,
                },
                Some(1) => {
                    let menaces = parser_menaces_clamav(&stdout);
                    RapportScan {
                        statut: StatutScan::Infecte,
                        moteur: moteur_utilise.into(),
                        menaces,
                        alertes_fichiers,
                        fichiers,
                        message: "Menace détectée par ClamAV — ouverture bloquée et partage mis en pause.".into(),
                        scanne_le: ts,
                    }
                }
                _ => {
                    let detail = stderr.trim();
                    let msg = if detail.is_empty() {
                        "Échec du scan ClamAV (vérifiez que la base de signatures est à jour avec freshclam).".into()
                    } else {
                        format!("Échec du scan ClamAV : {detail}")
                    };
                    RapportScan {
                        statut: StatutScan::Erreur,
                        moteur: moteur_utilise.into(),
                        menaces: vec![],
                        alertes_fichiers,
                        fichiers,
                        message: msg,
                        scanne_le: ts,
                    }
                }
            }
        }
        Err(e) => RapportScan {
            statut: StatutScan::Erreur,
            moteur: moteur.into(),
            menaces: vec![],
            alertes_fichiers,
            fichiers,
            message: format!("Impossible de lancer {moteur} : {e}"),
            scanne_le: ts,
        },
    }
}

fn collecter_fichiers(chemin: &Path, out: &mut Vec<PathBuf>) {
    if out.len() >= MAX_FICHIERS_INSPECTES {
        return;
    }
    if chemin.is_file() {
        out.push(chemin.to_path_buf());
        return;
    }
    if let Ok(entries) = std::fs::read_dir(chemin) {
        for entry in entries.flatten() {
            if out.len() >= MAX_FICHIERS_INSPECTES {
                break;
            }
            let p = entry.path();
            if p.is_symlink() {
                continue;
            }
            if p.is_dir() {
                collecter_fichiers(&p, out);
            } else if p.is_file() {
                out.push(p);
            }
        }
    }
}

pub fn calculer_sha256(chemin: &Path) -> anyhow::Result<String> {
    let mut f = File::open(chemin)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn analyser_nom_fichier(nom: &str) -> Option<String> {
    let base = Path::new(nom)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(nom)
        .to_ascii_lowercase();
    let parts: Vec<&str> = base.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let derniere = *parts.last()?;
    if !EXTENSIONS_RISQUEES.contains(&derniere) {
        return None;
    }
    if parts.len() >= 3 {
        let avant = parts[parts.len() - 2];
        if EXTENSIONS_APPARENTES.contains(&avant) {
            return Some(format!(
                "double extension suspecte (.{avant}.{derniere})"
            ));
        }
    }
    Some(format!("fichier exécutable ou script (.{derniere})"))
}

pub fn parser_menaces_clamav(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let sans_found = trimmed.strip_suffix("FOUND")?;
            let (_, sig) = sans_found.rsplit_once(':')?;
            let sig = sig.trim();
            if sig.is_empty() {
                None
            } else {
                Some(sig.to_string())
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_vecteur_connu() {
        let dir = std::env::temp_dir().join(format!("essaim-sha256-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("test.bin");
        std::fs::write(&p, b"abc").unwrap();
        let hash = calculer_sha256(&p).unwrap();
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn detecte_doubles_extensions_et_executables() {
        assert!(analyser_nom_fichier("film.mp4.exe")
            .unwrap()
            .contains("double extension"));
        assert!(analyser_nom_fichier("setup.msi")
            .unwrap()
            .contains("exécutable"));
        assert!(analyser_nom_fichier("livre.pdf").is_none());
        assert!(analyser_nom_fichier("film.mkv").is_none());
    }

    #[test]
    fn parse_sortie_clamav() {
        let out = "/tmp/a/eicar.com: Win.Test.EICAR_HDB-1 FOUND\n/tmp/a/ok.txt: OK\n";
        assert_eq!(
            parser_menaces_clamav(out),
            vec!["Win.Test.EICAR_HDB-1".to_string()]
        );
    }

    #[test]
    fn ouverture_autorisee_uniquement_si_sain() {
        let mut r = RapportScan::en_cours();
        assert!(!r.autorise_ouverture());
        r.statut = StatutScan::Indisponible;
        assert!(!r.autorise_ouverture());
        r.statut = StatutScan::Infecte;
        assert!(!r.autorise_ouverture());
        r.statut = StatutScan::Sain;
        assert!(r.autorise_ouverture());
    }
}

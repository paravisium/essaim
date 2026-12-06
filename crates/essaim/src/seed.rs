use essaim_core::{enveloppe_suivante, Enveloppe, Evenement, Identite, Publication};

pub struct CataloguesPilotes;

impl CataloguesPilotes {
    pub fn generer() -> anyhow::Result<Vec<(Identite, Vec<Enveloppe>)>> {
        Ok(vec![
            canal_logiciels()?,
            canal_oeuvres()?,
            canal_archives()?,
        ])
    }
}

fn canal_logiciels() -> anyhow::Result<(Identite, Vec<Enveloppe>)> {
    let id = Identite::generer();
    let mut log = Vec::new();
    pousser(
        &id,
        &mut log,
        Evenement::Meta {
            name: "logiciels-libres".into(),
            description: "Distributions et outils libres, signés par le canal pilote Essaim.".into(),
            categories: vec!["logiciel".into()],
        },
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "Debian",
            Some("Debian GNU/Linux"),
            "Installation officielle Debian — exemple de magnet communautaire (à remplacer par le torrent du jour).",
            "magnet:?xt=urn:btih:3b245504cf5f11bbdbe46bf17b2d0c1b6bf93f41&dn=debian-exemple",
            4_000_000_000,
            vec!["logiciel".into(), "systeme".into()],
            None,
            vec![],
            vec![],
            Some("iso"),
        ))),
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "LibreOffice",
            None,
            "Suite bureautique libre. Fiche d’exemple pour le catalogue francophone.",
            "magnet:?xt=urn:btih:a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2&dn=LibreOffice-exemple",
            350_000_000,
            vec!["logiciel".into(), "bureautique".into()],
            None,
            vec![],
            vec!["fr".into()],
            Some("installateur"),
        ))),
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "Blender",
            None,
            "Logiciel libre de modélisation 3D. Catalogue pilote Essaim.",
            "magnet:?xt=urn:btih:b1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6b1b2&dn=Blender-exemple",
            280_000_000,
            vec!["logiciel".into(), "creation".into()],
            None,
            vec![],
            vec![],
            Some("installateur"),
        ))),
    )?;
    Ok((id, log))
}

fn canal_oeuvres() -> anyhow::Result<(Identite, Vec<Enveloppe>)> {
    let id = Identite::generer();
    let mut log = Vec::new();
    pousser(
        &id,
        &mut log,
        Evenement::Meta {
            name: "oeuvres-libres".into(),
            description: "Films et œuvres sous licence libre (Creative Commons, domaine public)."
                .into(),
            categories: vec!["video".into(), "film".into()],
        },
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "Sintel",
            Some("Sintel"),
            "Court métrage libre du Blender Institute. Magnet officiel historique WebTorrent / CC.",
            "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel",
            1_200_000_000,
            vec!["video".into(), "film".into(), "animation".into()],
            None,
            vec!["VO".into()],
            vec!["fr".into()],
            Some("1080p"),
        ))),
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "Big Buck Bunny",
            None,
            "Film d’animation libre (Creative Commons). Idéal pour valider un client BitTorrent.",
            "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny",
            850_000_000,
            vec!["video".into(), "film".into(), "animation".into()],
            None,
            vec!["VO".into()],
            vec!["fr".into()],
            Some("1080p"),
        ))),
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "Tears of Steel",
            None,
            "Court métrage libre du Blender Institute, science-fiction.",
            "magnet:?xt=urn:btih:209c8226b299b308beaf2b9cd3fbab75dc01c907&dn=Tears+of+Steel",
            700_000_000,
            vec!["video".into(), "film".into()],
            None,
            vec!["VO".into()],
            vec!["fr".into()],
            Some("1080p"),
        ))),
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "Le Fabuleux Destin d'Amélie Poulain — bande-annonce libre (démo recherche)",
            Some("Amélie"),
            "Fiche de démonstration pour la recherche francophone (accents, fautes). Magnet d’exemple, pas le film commercial.",
            "magnet:?xt=urn:btih:c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00&dn=Amelie-demo-recherche",
            80_000_000,
            vec!["video".into(), "documentaire".into()],
            Some("fr-FR"),
            vec![],
            vec!["fr".into()],
            Some("1080p"),
        ))),
    )?;
    Ok((id, log))
}

fn canal_archives() -> anyhow::Result<(Identite, Vec<Enveloppe>)> {
    let id = Identite::generer();
    let mut log = Vec::new();
    pousser(
        &id,
        &mut log,
        Evenement::Meta {
            name: "archives-francophones".into(),
            description: "Livres, documents et archives du domaine public francophone.".into(),
            categories: vec!["ebook".into(), "archive".into()],
        },
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "Les Misérables",
            None,
            "Victor Hugo — domaine public. Fiche d’exemple du canal archives.",
            "magnet:?xt=urn:btih:abcdefabcdefabcdefabcdefabcdefabcdefabcd&dn=Les-Miserables",
            12_000_000,
            vec!["ebook".into(), "archive".into()],
            Some("fr-FR"),
            vec![],
            vec![],
            Some("ebook"),
        ))),
    )?;
    pousser(
        &id,
        &mut log,
        Evenement::Publication(Box::new(publi(
            "OpenStreetMap France — extrait",
            None,
            "Données cartographiques ouvertes. Exemple d’archive communautaire.",
            "magnet:?xt=urn:btih:1234567890abcdef1234567890abcdef12345678&dn=OSM-France-extrait",
            2_400_000_000,
            vec!["archive".into(), "donnees".into()],
            Some("fr-FR"),
            vec![],
            vec![],
            Some("donnees"),
        ))),
    )?;
    Ok((id, log))
}

fn pousser(id: &Identite, log: &mut Vec<Enveloppe>, event: Evenement) -> anyhow::Result<()> {
    let ts = 1_700_000_000 + log.len() as i64;
    let dernier = log.last().cloned();
    let env = enveloppe_suivante(id, dernier.as_ref(), ts, event)?;
    log.push(env);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn publi(
    title: &str,
    title_original: Option<&str>,
    description: &str,
    magnet: &str,
    size: u64,
    categories: Vec<String>,
    variant: Option<&str>,
    audio: Vec<String>,
    subtitles: Vec<String>,
    quality: Option<&str>,
) -> Publication {
    Publication {
        title: title.into(),
        title_original: title_original.map(str::to_string),
        description: description.into(),
        magnet: magnet.into(),
        infohash_v1: None,
        infohash_v2: None,
        size: Some(size),
        files: Some(1),
        categories,
        language: "fr".into(),
        variant: variant.map(str::to_string),
        audio,
        subtitles,
        quality: quality.map(str::to_string),
    }
}

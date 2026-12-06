use essaim::store::Store;
use essaim_core::Publication;
use std::path::PathBuf;

fn tmp_db() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COMPTEUR: AtomicU64 = AtomicU64::new(0);
    let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("essaim-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!(
        "{n}-{:x}.sqlite",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ))
}

#[test]
fn recherche_francophone_et_export_import() {
    let chemin = tmp_db();
    let mut a = Store::ouvrir(&chemin).unwrap();
    a.identite().unwrap();
    a.assurer_pilotes().unwrap();

    let hits = a.chercher("amelie poulin", None, None).unwrap();
    assert!(
        hits.iter().any(|p| p.title.to_lowercase().contains("amélie") || p.title.to_lowercase().contains("amelie")),
        "la recherche sans accents devait trouver Amélie, obtenu : {:?}",
        hits.iter().map(|p| p.title.clone()).collect::<Vec<_>>()
    );

    let canal = a
        .canaux()
        .unwrap()
        .into_iter()
        .find(|c| c.name == "oeuvres-libres")
        .unwrap();
    let export = a.exporter_catalogue(&canal.id).unwrap();
    assert!(export.starts_with('{'));

    let chemin_b = tmp_db();
    let mut b = Store::ouvrir(&chemin_b).unwrap();
    b.identite().unwrap();
    let importe = b.importer_catalogue(&export).unwrap();
    assert_eq!(importe, canal.id);
    let hits_b = b.chercher("sintel", None, None).unwrap();
    assert!(!hits_b.is_empty());
}

#[test]
fn publication_signee_puis_retrait() {
    let chemin = tmp_db();
    let mut store = Store::ouvrir(&chemin).unwrap();
    store.identite().unwrap();
    let canal = store.creer_canal("test-team", "Canal unitaire").unwrap();
    let hash = store
        .publier(
            canal.hex(),
            Publication {
                title: "Document libre".into(),
                title_original: None,
                description: "Exemple".into(),
                magnet: "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=doc".into(),
                infohash_v1: None,
                infohash_v2: None,
                size: Some(10),
                files: Some(1),
                categories: vec!["ebook".into()],
                language: "fr".into(),
                variant: None,
                audio: vec![],
                subtitles: vec![],
                quality: Some("ebook".into()),
            },
        )
        .unwrap();
    let pub_ = store.publication(&hash).unwrap().unwrap();
    store.retirer(canal.hex(), pub_.seq as u64, "fichier défectueux").unwrap();
    assert!(store.publication(&hash).unwrap().is_none());
}

#[test]
fn masquer_un_canal_cache_ses_fiches() {
    let chemin = tmp_db();
    let mut store = Store::ouvrir(&chemin).unwrap();
    store.identite().unwrap();
    store.assurer_pilotes().unwrap();
    let debian = store.chercher("debian", None, None).unwrap();
    assert!(!debian.is_empty());
    let canal = debian[0].channel.clone();
    store.definir_blocage(&canal, true).unwrap();
    let apres = store.chercher("debian", None, None).unwrap();
    assert!(apres.is_empty());
}

#[test]
fn aucun_partage_laisse_telecharger() {
    let mut store = Store::ouvrir(&tmp_db()).unwrap();
    store.identite().unwrap();
    store.assurer_pilotes().unwrap();
    store.assurer_disponibilite_demo().unwrap();
    store
        .enregistrer_reglages(&essaim::contribution::ReglagesContribution {
            profil: "aucun".into(),
            max_octets_s: 0,
            nuit_seulement: false,
            inactif_seulement: false,
            jamais_mobile: true,
            arret_apres_octets: None,
            disque_max_octets: None,
            nuit_debut: 23,
            nuit_fin: 7,
            gardien: false,
            gardien_disque: 0,
            gardien_octets_s: 0,
            gardien_categories: vec![],
        })
        .unwrap();
    assert!(store.partage_actif_maintenant().unwrap());
    assert!(store.debit_seed_effectif().unwrap() >= essaim::torrent::PLANCHER_SEED_OCTETS_S);
    let bilan = store.bilan_contribution().unwrap();
    assert!((bilan.priorite - 1.0).abs() < 0.001);
    assert!(!store.chercher("sintel", None, None).unwrap().is_empty());
}

#[test]
fn archive_rare_rapporte_huit() {
    let mut store = Store::ouvrir(&tmp_db()).unwrap();
    store.identite().unwrap();
    store.assurer_pilotes().unwrap();
    store.assurer_disponibilite_demo().unwrap();
    let rares = store.publications_rares().unwrap();
    assert!(
        rares.iter().any(|p| p.title.contains("Misérables") && p.rarete == 8),
        "Les Misérables devait être rare, obtenu {:?}",
        rares.iter().map(|p| (p.title.clone(), p.rarete, p.sources)).collect::<Vec<_>>()
    );
}

#[test]
fn recu_agrege_sans_nom_de_fichier() {
    use essaim_core::{Identite, Recu};
    let store = Store::ouvrir(&tmp_db()).unwrap();
    let moi = store.identite().unwrap();
    let autre = Identite::generer();
    let recu = Recu::emettre(&autre, &moi.publique(), 5_000_000, 8, 1).unwrap();
    store.integrer_recu(recu).unwrap();
    let bilan = store.bilan_contribution().unwrap();
    assert_eq!(bilan.utilisateurs_aides, 1);
}

#[test]
fn refuse_les_anciennes_cles_demo() {
    use essaim_core::{enveloppe_suivante, identite_demo, Evenement};
    let mut store = Store::ouvrir(&tmp_db()).unwrap();
    store.identite().unwrap();
    let id = identite_demo("logiciels-libres");
    let env = enveloppe_suivante(
        &id,
        None,
        1,
        Evenement::Meta {
            name: "piège".into(),
            description: String::new(),
            categories: vec![],
        },
    )
    .unwrap();
    assert!(store.integrer_enveloppe(&env, true, false).is_err());
}

#[tokio::test]
async fn un_second_noeud_copie_puis_n_a_plus_besoin_de_l_origine() {
    use essaim::api;
    use essaim::peering;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    let mut a = Store::ouvrir(&tmp_db()).unwrap();
    a.identite().unwrap();
    a.assurer_pilotes().unwrap();
    let canal = a.creer_canal("equipe-a", "Canal réel").unwrap();
    a.publier(
        canal.hex(),
        Publication {
            title: "Sintel".into(),
            title_original: None,
            description: "Film libre".into(),
            magnet: "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel".into(),
            infohash_v1: None,
            infohash_v2: None,
            size: Some(1_200_000_000),
            files: Some(1),
            categories: vec!["video".into()],
            language: "fr".into(),
            variant: None,
            audio: vec!["VO".into()],
            subtitles: vec!["fr".into()],
            quality: Some("1080p".into()),
        },
    )
    .unwrap();
    let app = api::router(Arc::new(Mutex::new(a)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let b = Store::ouvrir(&tmp_db()).unwrap();
    b.identite().unwrap();
    let store_b = Arc::new(Mutex::new(b));
    let rapport = peering::tirer_depuis(&store_b, &format!("http://{addr}"))
        .await
        .unwrap();
    // Seul le canal réel est redistribué : les 3 canaux pilotes locaux ne polluent pas le réseau.
    assert_eq!(rapport.catalogues.len(), 1);
    assert_eq!(rapport.catalogues[0], canal.hex());

    let hits = store_b
        .lock()
        .await
        .chercher("sintel", None, None)
        .unwrap();
    assert!(
        hits.iter().any(|p| p.title.to_lowercase().contains("sintel")),
        "le second nœud devait retrouver Sintel sans les catalogues pilotes"
    );
}

#[tokio::test]
async fn un_noeud_pousse_ses_catalogues_vers_un_pair_joignable() {
    use essaim::api;
    use essaim::peering;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    let a = Store::ouvrir(&tmp_db()).unwrap();
    a.identite().unwrap();
    let store_a = Arc::new(Mutex::new(a));
    let app = api::router(store_a.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let mut b = Store::ouvrir(&tmp_db()).unwrap();
    b.identite().unwrap();
    b.assurer_pilotes().unwrap();
    let canal = b.creer_canal("equipe-b", "Canal poussé").unwrap();
    b.publier(
        canal.hex(),
        Publication {
            title: "Sintel".into(),
            title_original: None,
            description: "Film libre".into(),
            magnet: "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel".into(),
            infohash_v1: None,
            infohash_v2: None,
            size: Some(1_200_000_000),
            files: Some(1),
            categories: vec!["video".into()],
            language: "fr".into(),
            variant: None,
            audio: vec!["VO".into()],
            subtitles: vec!["fr".into()],
            quality: Some("1080p".into()),
        },
    )
    .unwrap();
    let store_b = Arc::new(Mutex::new(b));
    let envoyes = peering::pousser_vers(&store_b, &format!("http://{addr}"))
        .await
        .unwrap();
    assert_eq!(envoyes, 1);

    let hits = store_a
        .lock()
        .await
        .chercher("sintel", None, None)
        .unwrap();
    assert!(
        hits.iter().any(|p| p.title.to_lowercase().contains("sintel")),
        "le nœud joignable devait recevoir Sintel d’un pair qui n’ouvre pas de port"
    );
}

#[test]
fn enveloppe_invalide_ne_corrompt_pas_la_base() {
    use essaim_core::{enveloppe_suivante, Evenement, Identite};
    let mut store = Store::ouvrir(&tmp_db()).unwrap();
    store.identite().unwrap();
    let id = Identite::generer();
    let env = enveloppe_suivante(
        &id,
        None,
        1,
        Evenement::Publication(Box::new(Publication {
            title: "Invalide".into(),
            title_original: None,
            description: String::new(),
            magnet: "javascript:alert(1)".into(),
            infohash_v1: None,
            infohash_v2: None,
            size: None,
            files: None,
            categories: vec![],
            language: "fr".into(),
            variant: None,
            audio: vec![],
            subtitles: vec![],
            quality: None,
        })),
    )
    .unwrap();
    assert!(store.integrer_enveloppe(&env, true, false).is_err());
    assert!(!store.canal_existe(id.publique().hex()).unwrap());
    assert!(store.derniere_enveloppe(id.publique().hex()).unwrap().is_none());
}

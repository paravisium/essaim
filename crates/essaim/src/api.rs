use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::middleware;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use essaim_core::{parser_magnet, Publication};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify, RwLock};

use crate::securite::{self, MAX_CATALOGUE_OCTETS};
use crate::store::{chemin_db, Store};
use crate::torrent::Moteur;

pub type Shared = Arc<Mutex<Store>>;
pub type SharedTorrents = Arc<RwLock<Option<Arc<Moteur>>>>;

#[derive(Clone, Debug, Default, Serialize)]
pub struct InfoServeur {
    pub mode_serveur: bool,
    pub i2p_obligatoire: bool,
    pub i2p_proxy: Option<String>,
    pub interface_lan: bool,
}

#[derive(Clone)]
pub struct Etat {
    pub store: Shared,
    pub torrents: SharedTorrents,
    pub arret: Option<Arc<Notify>>,
    pub serveur: InfoServeur,
}

const INDEX_HTML: &str = include_str!("../web/index.html");
const LANDING_HTML: &str = include_str!("../web/landing.html");
const FAQ_HTML: &str = include_str!("../web/faq.html");
const LOGO_PNG: &[u8] = include_bytes!("../web/logo.png");

pub fn router(store: Shared) -> Router {
    router_avec_arret(store, Arc::new(RwLock::new(None)), None, InfoServeur::default())
}

pub fn router_avec(store: Shared, torrents: SharedTorrents) -> Router {
    router_avec_arret(store, torrents, None, InfoServeur::default())
}

pub fn router_avec_arret(
    store: Shared,
    torrents: SharedTorrents,
    arret: Option<Arc<Notify>>,
    serveur: InfoServeur,
) -> Router {
    Router::new()
        .route("/", get(landing))
        .route("/faq", get(faq))
        .route("/logo.png", get(logo))
        .route("/catalogue", get(index))
        .route("/api/etat", get(etat))
        .route("/api/recherche", get(recherche))
        .route("/api/categories", get(categories))
        .route("/api/publication/{id}", get(publication))
        .route("/api/publier", post(publier))
        .route("/api/publier-torrent", post(publier_torrent))
        .route("/api/canaux", get(canaux))
        .route("/api/canaux/{id}/confiance", post(confiance))
        .route("/api/canaux/{id}/blocage", post(blocage))
        .route("/api/canaux/{id}/export", get(export_canal))
        .route("/api/importer", post(importer))
        .route("/api/ouvrir/{id}", post(ouvrir))
        .route("/api/peering", get(peering))
        .route("/api/peering/offrir", post(peering_offrir))
        .route("/api/tirer", post(tirer))
        .route("/api/pairs", get(pairs))
        .route("/api/torrents", get(torrents_etat))
        .route("/api/antivirus", get(antivirus_etat))
        .route("/api/torrents/ouvrir-dossier", post(torrent_ouvrir_racine))
        .route("/api/torrents/{id}/pause", post(torrent_pause))
        .route("/api/torrents/{id}/reprendre", post(torrent_reprendre))
        .route("/api/torrents/{id}/arreter", post(torrent_arreter))
        .route("/api/torrents/{id}/supprimer", post(torrent_supprimer))
        .route("/api/torrents/{id}/scanner", post(torrent_scanner))
        .route("/api/torrents/{id}/ouvrir-dossier", post(torrent_ouvrir_dossier))
        .route("/api/contribution", get(contribution))
        .route("/api/contribution/reglages", post(reglages_contribution))
        .route("/api/contribution/gardien/{id}", post(epingler))
        .route("/api/contribution/gardien/{id}/retirer", post(retirer_gardien))
        .route("/api/recu", post(recu))
        .route("/api/quitter", post(quitter))
        .with_state(Etat {
            store,
            torrents,
            arret,
            serveur,
        })
        .layer(middleware::from_fn(securite::garde_locale))
        .layer(DefaultBodyLimit::max(MAX_CATALOGUE_OCTETS + 64 * 1024))
}

const CSP: &str = "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self'; base-uri 'none'; form-action 'self'; object-src 'none'; frame-ancestors 'none'";

fn page_html(corps: &'static str) -> impl IntoResponse {
    (
        [(header::CONTENT_SECURITY_POLICY, CSP)],
        Html(corps),
    )
}

async fn landing() -> impl IntoResponse {
    page_html(LANDING_HTML)
}

async fn faq() -> impl IntoResponse {
    page_html(FAQ_HTML)
}

async fn logo() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        LOGO_PNG,
    )
}

async fn index() -> impl IntoResponse {
    page_html(INDEX_HTML)
}

async fn etat(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    let moi = store.moi()?;
    let canaux = store.canaux()?;
    let onboarding = store.onboarding_requis()?;
    Ok(Json(serde_json::json!({
        "moi": moi,
        "canaux": canaux.len(),
        "pairs": store.pairs()?,
        "onboarding": onboarding,
        "partage_actif": store.partage_actif_maintenant()?,
        "serveur": etat.serveur,
        "antivirus": crate::antivirus::etat_antivirus(),
    })))
}

#[derive(Deserialize)]
struct RechercheQ {
    q: Option<String>,
    categorie: Option<String>,
    audio: Option<String>,
}

async fn recherche(
    State(etat): State<Etat>,
    Query(q): Query<RechercheQ>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    let pubs = store.chercher(
        q.q.as_deref().unwrap_or(""),
        q.categorie.as_deref(),
        q.audio.as_deref(),
    )?;
    Ok(Json(serde_json::json!({ "resultats": pubs })))
}

async fn publication(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    match store.publication(&id)? {
        Some(p) => Ok(Json(serde_json::json!(p))),
        None => Err(ApiError(
            StatusCode::NOT_FOUND,
            "fiche introuvable".into(),
        )),
    }
}

#[derive(Deserialize)]
struct PublierBody {
    canal: Option<String>,
    title: String,
    description: Option<String>,
    magnet: String,
    categories: Option<Vec<String>>,
    language: Option<String>,
    variant: Option<String>,
    audio: Option<Vec<String>>,
    subtitles: Option<Vec<String>>,
    quality: Option<String>,
    size: Option<u64>,
}

async fn publier(
    State(etat): State<Etat>,
    Json(body): Json<PublierBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut store = etat.store.lock().await;
    let canal = match body.canal {
        Some(c) if !c.is_empty() => c,
        _ => {
            let owned = store.canaux()?.into_iter().find(|c| c.owned);
            match owned {
                Some(c) => c.id,
                None => store
                    .creer_canal("mon-canal", "Publications personnelles")?
                    .hex()
                    .to_string(),
            }
        }
    };
    let pub_ = Publication {
        title: body.title,
        title_original: None,
        description: body.description.unwrap_or_default(),
        magnet: body.magnet,
        infohash_v1: None,
        infohash_v2: None,
        size: body.size,
        files: Some(1),
        categories: crate::store::etiquettes_libres(body.categories.unwrap_or_default()),
        language: body.language.unwrap_or_else(|| "fr".into()),
        variant: body.variant,
        audio: crate::store::etiquettes_libres(body.audio.unwrap_or_default()),
        subtitles: body.subtitles.unwrap_or_default(),
        quality: body.quality,
    };
    let id = store.publier(&canal, pub_)?;
    Ok(Json(serde_json::json!({ "id": id, "canal": canal })))
}

#[derive(Deserialize)]
struct PublierTorrentBody {
    torrent_b64: String,
    title: Option<String>,
    description: Option<String>,
    categories: Option<Vec<String>>,
    quality: Option<String>,
    #[serde(default = "defaut_vrai")]
    lancer_seed: bool,
}

fn defaut_vrai() -> bool {
    true
}

async fn publier_torrent(
    State(etat): State<Etat>,
    Json(body): Json<PublierTorrentBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let raw = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        body.torrent_b64.trim(),
    )
    .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "fichier .torrent invalide".into()))?;
    let meta: librqbit_core::torrent_metainfo::TorrentMetaV1Owned =
        librqbit_core::torrent_metainfo::torrent_from_bytes(&raw)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "métadonnées .torrent illisibles".into()))?;

    let infohash = meta.info_hash.as_string();
    let nom_torrent = meta
        .info
        .name
        .as_ref()
        .map(|n| String::from_utf8_lossy(n.as_ref()).into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| infohash.clone());
    let title = body
        .title
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| nom_torrent.clone());
    let (size, files) = meta
        .info
        .iter_file_lengths()
        .map(|it| {
            let mut total = 0u64;
            let mut count = 0u32;
            for l in it {
                total = total.saturating_add(l);
                count = count.saturating_add(1);
            }
            (Some(total), Some(count))
        })
        .unwrap_or((None, Some(1)));

    let dn_clean: String = nom_torrent
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | '"' | '\'' | '`' | '\n' | '\r' | '\\' | '\0'))
        .collect();
    let magnet = format!(
        "magnet:?xt=urn:btih:{infohash}&dn={}",
        dn_clean.replace(' ', "+")
    );

    let (id, canal) = {
        let mut store = etat.store.lock().await;
        let canal = match store.canaux()?.into_iter().find(|c| c.owned) {
            Some(c) => c.id,
            None => store
                .creer_canal("mon-canal", "Publications personnelles")?
                .hex()
                .to_string(),
        };
        let pub_ = Publication {
            title: title.clone(),
            title_original: None,
            description: body.description.unwrap_or_default(),
            magnet: magnet.clone(),
            infohash_v1: Some(infohash.clone()),
            infohash_v2: None,
            size,
            files,
            categories: crate::store::etiquettes_libres(body.categories.unwrap_or_default()),
            language: "fr".into(),
            variant: None,
            audio: vec![],
            subtitles: vec![],
            quality: body.quality,
        };
        let id = store.publier(&canal, pub_)?;
        (id, canal)
    };

    let mut seed = false;
    if body.lancer_seed {
        if let Some(moteur) = etat.torrents.read().await.clone() {
            if moteur.ajouter(&id, &magnet).await.is_ok() {
                seed = true;
            }
        }
    }

    Ok(Json(serde_json::json!({
        "id": id,
        "canal": canal,
        "title": title,
        "infohash": infohash,
        "magnet": magnet,
        "seed": seed,
    })))
}

async fn categories(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    Ok(Json(serde_json::json!({ "categories": store.categories_locales()? })))
}

async fn canaux(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    Ok(Json(serde_json::json!({ "canaux": store.canaux()? })))
}

#[derive(Deserialize)]
struct FlagBody {
    valeur: bool,
}

async fn confiance(
    State(etat): State<Etat>,
    Path(id): Path<String>,
    Json(body): Json<FlagBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    store.definir_confiance(&id, body.valeur)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn blocage(
    State(etat): State<Etat>,
    Path(id): Path<String>,
    Json(body): Json<FlagBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    store.definir_blocage(&id, body.valeur)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn export_canal(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let store = etat.store.lock().await;
    let body = store.exporter_catalogue(&id)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/x-essaim-jsonl"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"catalogue.essaim.jsonl\"",
            ),
        ],
        body,
    )
        .into_response())
}

#[derive(Deserialize)]
struct ImporterBody {
    texte: String,
}

async fn importer(
    State(etat): State<Etat>,
    Json(body): Json<ImporterBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut store = etat.store.lock().await;
    let canal = store.importer_catalogue(&body.texte)?;
    Ok(Json(serde_json::json!({ "canal": canal })))
}

async fn ouvrir(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let magnet = {
        let store = etat.store.lock().await;
        store
            .publication(&id)?
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "fiche introuvable".into()))?
            .magnet
    };
    parser_magnet(&magnet).map_err(|_| ApiError(StatusCode::BAD_REQUEST, "magnet invalide".into()))?;
    let mut seed = false;
    if let Some(moteur) = etat.torrents.read().await.clone() {
        moteur.ajouter(&id, &magnet).await?;
        seed = true;
    }
    Ok(Json(serde_json::json!({ "magnet": magnet, "seed": seed })))
}

async fn torrents_etat(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let moteur = etat.torrents.read().await.clone();
    Ok(Json(match moteur {
        Some(moteur) => moteur.etat_json(),
        None => serde_json::json!({
            "seed": false,
            "dossier": crate::store::dossier_donnees().join("telechargements"),
            "plancher_octets_s": crate::torrent::PLANCHER_SEED_OCTETS_S,
            "antivirus": crate::antivirus::etat_antivirus(),
            "torrents": [],
        }),
    }))
}

async fn antivirus_etat() -> Json<serde_json::Value> {
    Json(serde_json::json!(crate::antivirus::etat_antivirus()))
}

async fn moteur_actif(etat: &Etat) -> Result<Arc<Moteur>, ApiError> {
    etat.torrents
        .read()
        .await
        .clone()
        .ok_or_else(|| ApiError(StatusCode::SERVICE_UNAVAILABLE, "partage indisponible".into()))
}

async fn torrent_pause(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    moteur_actif(&etat).await?.pause(&id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn torrent_reprendre(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    moteur_actif(&etat).await?.reprendre(&id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn torrent_arreter(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    moteur_actif(&etat).await?.arreter(&id, false).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn torrent_supprimer(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    moteur_actif(&etat).await?.arreter(&id, true).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn torrent_scanner(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let rapport = moteur_actif(&etat).await?.scanner_torrent(&id).await?;
    Ok(Json(serde_json::json!(rapport)))
}

async fn torrent_ouvrir_dossier(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let dossier = moteur_actif(&etat)
        .await?
        .ouvrir_dossier(&id)
        .await
        .map_err(|e| ApiError(StatusCode::FORBIDDEN, e.to_string()))?;
    Ok(Json(serde_json::json!({ "dossier": dossier })))
}

async fn torrent_ouvrir_racine(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let dossier = moteur_actif(&etat).await?.ouvrir_dossier_racine()?;
    Ok(Json(serde_json::json!({ "dossier": dossier })))
}

async fn peering(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    Ok(Json(crate::peering::peering_json(&store)?))
}

async fn peering_offrir(
    State(etat): State<Etat>,
    Json(body): Json<crate::peering::OffreCatalogues>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let recus = crate::peering::recevoir_offre(&etat.store, body).await?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "nombre": recus.len(),
    })))
}

async fn pairs(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    Ok(Json(serde_json::json!({ "pairs": store.pairs()? })))
}

#[derive(Deserialize)]
struct TirerBody {
    url: String,
}

async fn tirer(
    State(etat): State<Etat>,
    Json(body): Json<TirerBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let rapport = crate::peering::tirer_depuis(&etat.store, &body.url).await?;
    Ok(Json(serde_json::json!({
        "url": rapport.url,
        "catalogues": rapport.catalogues,
        "nombre": rapport.catalogues.len(),
    })))
}

async fn contribution(State(etat): State<Etat>) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    Ok(Json(serde_json::to_value(store.bilan_contribution()?).map_err(anyhow::Error::from)?))
}

async fn reglages_contribution(
    State(etat): State<Etat>,
    Json(body): Json<crate::contribution::ReglagesContribution>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (bilan, debit, epingles) = {
        let store = etat.store.lock().await;
        let epingles = store.enregistrer_reglages(&body)?;
        (
            serde_json::to_value(store.bilan_contribution()?).map_err(anyhow::Error::from)?,
            store.debit_seed_effectif()?,
            epingles,
        )
    };
    if let Some(moteur) = etat.torrents.read().await.clone() {
        moteur.appliquer_plafond(debit);
        for (id, magnet) in epingles {
            if parser_magnet(&magnet).is_ok() {
                let _ = moteur.ajouter(&id, &magnet).await;
            }
        }
    }
    Ok(Json(bilan))
}

async fn epingler(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let magnet = {
        let store = etat.store.lock().await;
        store.epingler_gardien(&id, false)?;
        store
            .publication(&id)?
            .map(|p| p.magnet)
    };
    if let (Some(moteur), Some(magnet)) = (etat.torrents.read().await.clone(), magnet) {
        if parser_magnet(&magnet).is_ok() {
            let _ = moteur.ajouter(&id, &magnet).await;
        }
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn retirer_gardien(
    State(etat): State<Etat>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    store.retirer_gardien(&id)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn recu(
    State(etat): State<Etat>,
    Json(body): Json<essaim_core::Recu>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let store = etat.store.lock().await;
    let hash = store.integrer_recu(body)?;
    Ok(Json(serde_json::json!({ "hash": hash })))
}

async fn quitter(State(etat): State<Etat>) -> Json<serde_json::Value> {
    if let Some(arret) = etat.arret.clone() {
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            arret.notify_waiters();
        });
    }
    Json(serde_json::json!({ "ok": true }))
}

pub fn charger_store() -> anyhow::Result<Shared> {
    let mut store = Store::ouvrir(&chemin_db())?;
    let _ = store.identite()?;
    store.assurer_pilotes()?;
    store.assurer_disponibilite_demo()?;
    Ok(Arc::new(Mutex::new(store)))
}

pub struct ApiError(StatusCode, String);

impl ApiError {
    #[allow(dead_code)]
    fn interne(msg: &str) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, msg.into())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        tracing::warn!("requête refusée: {e:#}");
        Self(StatusCode::BAD_REQUEST, "requête impossible".into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = serde_json::json!({ "erreur": self.1 });
        (self.0, Json(body)).into_response()
    }
}

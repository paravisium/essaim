use std::sync::{Arc, OnceLock, RwLock};

use essaim_core::ClePublique;
use reqwest::redirect::Policy;
use reqwest::Url;
use serde::Deserialize;

use crate::api::Shared;
use crate::securite::{self, ResolveurSur, MAX_CANAUX_DISTANTS, MAX_CATALOGUE_OCTETS};
use crate::store::Store;

static PROXY_PEERING: OnceLock<RwLock<Option<String>>> = OnceLock::new();

pub fn definir_proxy(url: Option<&str>) -> anyhow::Result<()> {
    let normalise = match url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let parsed = Url::parse(raw)
                .map_err(|_| anyhow::anyhow!("adresse de proxy invalide (ex. socks5h://127.0.0.1:9050)"))?;
            if !matches!(
                parsed.scheme(),
                "socks5" | "socks5h" | "http" | "https"
            ) {
                anyhow::bail!("schéma de proxy non supporté (attendu socks5h://, socks5://, http:// ou https://)");
            }
            Some(raw.to_string())
        }
        None => None,
    };
    let lock = PROXY_PEERING.get_or_init(|| RwLock::new(None));
    if let Ok(mut g) = lock.write() {
        *g = normalise;
    }
    Ok(())
}

pub fn proxy_actif() -> Option<String> {
    PROXY_PEERING
        .get()
        .and_then(|l| l.read().ok())
        .and_then(|g| g.clone())
}

#[derive(Debug, Clone)]
pub struct RapportTirage {
    pub url: String,
    pub catalogues: Vec<String>,
}

#[derive(Deserialize)]
struct PeeringDistant {
    essaim: Option<u64>,
    canaux: Vec<CanalDistant>,
}

#[derive(Deserialize)]
struct CanalDistant {
    id: String,
}

pub fn normaliser_url(url: &str) -> anyhow::Result<Url> {
    let brut = url.trim().trim_end_matches('/');
    let parsed = Url::parse(brut).map_err(|_| anyhow::anyhow!("adresse de nœud invalide"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        anyhow::bail!("l’adresse d’un nœud doit commencer par http:// ou https://");
    }
    if parsed.username() != "" || parsed.password().is_some() {
        anyhow::bail!("l’adresse d’un nœud ne doit pas contenir d’identifiants");
    }
    if securite::hote_interdit(&parsed) {
        anyhow::bail!("cette adresse n’est pas un nœud Essaim");
    }
    Ok(parsed)
}

fn client_peering(origine: Url) -> anyhow::Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .redirect(Policy::custom(move |attempt| {
            if securite::meme_hote(attempt.url(), &origine)
                && !securite::hote_interdit(attempt.url())
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }));
    if let Some(proxy_url) = proxy_actif() {
        // Avec un proxy SOCKS5h (Tor .onion / I2P .i2p), la résolution DNS passe par le proxy.
        builder = builder.proxy(reqwest::Proxy::all(&proxy_url)?);
    } else {
        builder = builder.dns_resolver(Arc::new(ResolveurSur));
    }
    Ok(builder.build()?)
}

pub async fn tirer_depuis(store: &Shared, url: &str) -> anyhow::Result<RapportTirage> {
    let base = normaliser_url(url)?;
    let client = client_peering(base.clone())?;
    let peering: PeeringDistant = {
        let reponse = client
            .get(base.join("/api/peering")?)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("nœud injoignable ({e})"))?
            .error_for_status()
            .map_err(|_| anyhow::anyhow!("ce nœud n’offre pas de catalogues Essaim"))?;
        limiter_json(reponse).await?
    };
    if peering.essaim != Some(1) {
        anyhow::bail!("réponse de peering inconnue");
    }

    let mut catalogues = Vec::new();
    for canal in peering.canaux.into_iter().take(64) {
        let id = ClePublique::depuis_hex(&canal.id)
            .map_err(|_| anyhow::anyhow!("identifiant de canal invalide"))?;
        let chemin = format!("/api/canaux/{}/export", id.hex());
        let reponse = client
            .get(base.join(&chemin)?)
            .send()
            .await?
            .error_for_status()?;
        let texte = limiter_texte(reponse).await?;
        let pre = crate::store::verifier_catalogue_texte(&texte)?;
        let mut garde = store.lock().await;
        let id = garde.integrer_catalogue_verifie(&pre.0, &pre.1)?;
        catalogues.push(id);
    }
    {
        let garde = store.lock().await;
        garde.enregistrer_pair(base.as_str().trim_end_matches('/'))?;
    }
    Ok(RapportTirage {
        url: base.as_str().trim_end_matches('/').to_string(),
        catalogues,
    })
}

#[derive(Deserialize)]
pub struct OffreCatalogues {
    #[serde(default)]
    pub catalogues: Vec<String>,
}

pub async fn recevoir_offre(store: &Shared, offre: OffreCatalogues) -> anyhow::Result<Vec<String>> {
    if offre.catalogues.len() > 16 {
        anyhow::bail!("trop de catalogues d’un coup");
    }
    let total_octets: usize = offre.catalogues.iter().map(|c| c.len()).sum();
    if total_octets > MAX_CATALOGUE_OCTETS {
        anyhow::bail!("offre trop volumineuse");
    }

    // Vérification cryptographique hors du verrou SQLite pour éviter le blocage de l'UI.
    let mut valides = Vec::new();
    for texte in offre.catalogues {
        if securite::catalogue_trop_gros(&texte) {
            continue;
        }
        match crate::store::verifier_catalogue_texte(&texte) {
            Ok(paire) => valides.push(paire),
            Err(e) => tracing::debug!("offre refusée: {e:#}"),
        }
    }

    let mut recus = Vec::new();
    let mut garde = store.lock().await;
    for (canal, enveloppes) in valides {
        if !garde.canal_existe(&canal)? && garde.nombre_canaux_distants()? >= MAX_CANAUX_DISTANTS {
            tracing::warn!(%canal, "plafond de canaux distants atteint, offre ignorée");
            continue;
        }
        match garde.integrer_catalogue_verifie(&canal, &enveloppes) {
            Ok(id) => recus.push(id),
            Err(e) => tracing::debug!("offre refusée: {e:#}"),
        }
    }
    Ok(recus)
}

pub async fn pousser_vers(store: &Shared, url: &str) -> anyhow::Result<usize> {
    let base = normaliser_url(url)?;
    let catalogues = {
        let garde = store.lock().await;
        garde.catalogues_a_offrir()?
    };
    if catalogues.is_empty() {
        return Ok(0);
    }
    let client = client_peering(base.clone())?;
    let reponse = client
        .post(base.join("/api/peering/offrir")?)
        .json(&serde_json::json!({ "catalogues": catalogues }))
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("nœud injoignable ({e})"))?
        .error_for_status()
        .map_err(|_| anyhow::anyhow!("ce nœud n’accepte pas les catalogues"))?;
    let _ = limiter_texte(reponse).await?;
    {
        let garde = store.lock().await;
        garde.enregistrer_pair(base.as_str().trim_end_matches('/'))?;
    }
    Ok(catalogues.len())
}

async fn limiter_texte(mut reponse: reqwest::Response) -> anyhow::Result<String> {
    if let Some(len) = reponse.content_length() {
        if len as usize > MAX_CATALOGUE_OCTETS {
            anyhow::bail!("réponse trop volumineuse");
        }
    }
    let mut buf = Vec::new();
    while let Some(chunk) = reponse.chunk().await? {
        if buf.len().saturating_add(chunk.len()) > MAX_CATALOGUE_OCTETS {
            anyhow::bail!("réponse trop volumineuse");
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| anyhow::anyhow!("réponse illisible"))
}

async fn limiter_json<T: serde::de::DeserializeOwned>(
    reponse: reqwest::Response,
) -> anyhow::Result<T> {
    let texte = limiter_texte(reponse).await?;
    serde_json::from_str(&texte).map_err(|_| anyhow::anyhow!("réponse de peering inconnue"))
}

pub fn peering_json(store: &Store) -> anyhow::Result<serde_json::Value> {
    let canaux = store.canaux()?;
    Ok(serde_json::json!({
        "essaim": 1,
        "canaux": canaux
            .into_iter()
            .filter(|c| c.subscribed && !c.blocked && !c.pilot)
            .map(|c| serde_json::json!({
                "id": c.id,
                "name": c.name,
                "head_seq": c.head_seq,
                "publications": c.publications,
            }))
            .collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valide_proxy_tor_et_i2p() {
        definir_proxy(Some("socks5h://127.0.0.1:9050")).unwrap();
        assert_eq!(proxy_actif().as_deref(), Some("socks5h://127.0.0.1:9050"));
        definir_proxy(Some("socks5h://127.0.0.1:4447")).unwrap();
        assert_eq!(proxy_actif().as_deref(), Some("socks5h://127.0.0.1:4447"));
        assert!(definir_proxy(Some("ftp://127.0.0.1:21")).is_err());
        definir_proxy(None).unwrap();
        assert!(proxy_actif().is_none());
    }

    #[test]
    fn accepte_urls_onion_et_i2p() {
        assert!(normaliser_url("http://exemple1234567890.onion:4747").is_ok());
        assert!(normaliser_url("http://moncatalogue.b32.i2p").is_ok());
    }
}

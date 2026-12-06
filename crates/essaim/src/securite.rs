use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::connect_info::ConnectInfo;
use axum::extract::Request;
use axum::http::{header, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::Url;

pub const MAX_CATALOGUE_OCTETS: usize = 2 * 1024 * 1024;
pub const MAX_ENVELOPPES: usize = 10_000;
pub const MAX_CHAMP_TEXTE: usize = 16_384;
pub const MAX_CANAUX_DISTANTS: i64 = 128;

const FENETRE_RATE_LIMIT: Duration = Duration::from_secs(60);
const MAX_OFFRES_PAR_MINUTE: usize = 10;
const MAX_IPS_SUIVIES: usize = 1024;

static INTERFACE_LAN: AtomicBool = AtomicBool::new(false);

pub fn autoriser_interface_lan(oui: bool) {
    INTERFACE_LAN.store(oui, Ordering::Relaxed);
}

pub fn interface_lan_active() -> bool {
    INTERFACE_LAN.load(Ordering::Relaxed)
}

pub fn ip_privee_lan(ip: IpAddr) -> bool {
    if ip.is_loopback() {
        return true;
    }
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4.is_loopback() || v4.is_private();
            }
            (v6.segments()[0] & 0xfe00) == 0xfc00 || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Vérifie qu'un proxy I2P (ex. `socks5h://127.0.0.1:4447`) écoute réellement.
pub async fn verifier_i2p_disponible(proxy_url: &str) -> anyhow::Result<()> {
    let url = Url::parse(proxy_url)
        .map_err(|_| anyhow::anyhow!("adresse proxy I2P invalide : {proxy_url}"))?;
    let host = url
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("proxy I2P sans hôte"))?;
    let port = url
        .port()
        .ok_or_else(|| anyhow::anyhow!("proxy I2P sans port (attendu ex. 4447)"))?;
    let cible = format!("{host}:{port}");
    tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::TcpStream::connect(&cible),
    )
    .await
    .map_err(|_| {
        anyhow::anyhow!(
            "I2P obligatoire injoignable sur {cible} (timeout). Installez/lancez i2pd : sudo apt install i2pd && sudo systemctl enable --now i2pd"
        )
    })?
    .map_err(|e| {
        anyhow::anyhow!(
            "I2P obligatoire injoignable sur {cible} ({e}). Installez/lancez i2pd : sudo apt install i2pd && sudo systemctl enable --now i2pd"
        )
    })?;
    Ok(())
}

pub fn catalogue_trop_gros(texte: &str) -> bool {
    texte.len() > MAX_CATALOGUE_OCTETS
        || texte.lines().filter(|l| !l.trim().is_empty()).count() > MAX_ENVELOPPES + 1
}

pub fn champ_trop_long(s: &str) -> bool {
    s.len() > MAX_CHAMP_TEXTE
}

#[cfg_attr(not(unix), allow(unused_variables))]
pub fn durcir_permissions(chemin: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Some(dir) = chemin.parent() {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
        let nom = chemin
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("essaim.sqlite");
        if let Some(dir) = chemin.parent() {
            for suffix in ["", "-wal", "-shm"] {
                let p = dir.join(format!("{nom}{suffix}"));
                if p.exists() {
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
                }
            }
        } else if chemin.exists() {
            let _ = std::fs::set_permissions(chemin, std::fs::Permissions::from_mode(0o600));
        }
    }
}

pub fn adresse_loopback(addr: SocketAddr) -> bool {
    addr.ip().is_loopback()
}

pub fn hote_interdit(url: &Url) -> bool {
    let host = url
        .host_str()
        .unwrap_or("")
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "169.254.169.254"
        || host == "metadata.google.internal"
        || host.ends_with(".metadata.google.internal")
        || host == "metadata.internal"
    {
        return true;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return ip_interdite(ip);
    }
    false
}

/// Bloque les adresses link-local / metadata, non spécifiées, multicast et broadcast
/// (y compris les IPv4 mappées en IPv6 `::ffff:169.254.x.x`).
pub fn ip_interdite(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => ip_v4_interdite(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return ip_v4_interdite(v4);
            }
            ip_v6_interdite(v6)
        }
    }
}

fn ip_v4_interdite(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    v4.is_unspecified()
        || v4.is_link_local()
        || v4.is_multicast()
        || v4.is_broadcast()
        || o[0] == 0
        || (o[0] == 169 && o[1] == 254)
        || o[0] >= 240
}

fn ip_v6_interdite(v6: Ipv6Addr) -> bool {
    v6.is_unspecified()
        || v6.is_multicast()
        || (v6.segments()[0] & 0xffc0 == 0xfe80) // fe80::/10 link-local
}

/// Vrai uniquement pour une IP publique routable sur Internet (pour le gossip DHT).
pub fn ip_publique_routable(ip: IpAddr) -> bool {
    if ip_interdite(ip) || ip.is_loopback() {
        return false;
    }
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            let cgnat = o[0] == 100 && (o[1] & 0b1100_0000) == 64; // 100.64.0.0/10
            let doc = (o[0] == 192 && o[1] == 0 && o[2] == 2)
                || (o[0] == 198 && o[1] == 51 && o[2] == 100)
                || (o[0] == 203 && o[1] == 0 && o[2] == 113);
            !v4.is_private() && !cgnat && !doc
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return ip_publique_routable(IpAddr::V4(v4));
            }
            let ula = (v6.segments()[0] & 0xfe00) == 0xfc00; // fc00::/7
            !ula
        }
    }
}

/// Résolveur DNS asynchrone pour reqwest : vérifie toutes les IP résolues
/// avant connexion (empêche le DNS rebinding TOCTOU et le blocage de Tokio).
#[derive(Debug, Default)]
pub struct ResolveurSur;

impl Resolve for ResolveurSur {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let iter = tokio::net::lookup_host((host.as_str(), 0)).await?;
            let valides: Vec<SocketAddr> = iter.filter(|sa| !ip_interdite(sa.ip())).collect();
            if valides.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "adresse réseau interdite",
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let addrs: Addrs = Box::new(valides.into_iter());
            Ok(addrs)
        })
    }
}

pub fn meme_hote(a: &Url, b: &Url) -> bool {
    a.host_str().map(|h| h.to_ascii_lowercase()) == b.host_str().map(|h| h.to_ascii_lowercase())
        && a.port_or_known_default() == b.port_or_known_default()
}

fn chemin_peering_public(method: &Method, path: &str) -> bool {
    let export = path.starts_with("/api/canaux/") && path.ends_with("/export");
    match *method {
        Method::GET => path == "/api/peering" || export,
        Method::POST => path == "/api/peering/offrir",
        _ => false,
    }
}

fn est_hote_loopback(host: &str) -> bool {
    matches!(
        host.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "::1"
    )
}

fn est_hote_autorise_ui(host: &str) -> bool {
    if est_hote_loopback(host) {
        return true;
    }
    if interface_lan_active() {
        let propre = host.trim_matches(['[', ']']);
        if let Ok(ip) = propre.parse::<IpAddr>() {
            return ip_privee_lan(ip);
        }
    }
    false
}

pub fn origine_locale(headers: &axum::http::HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let Ok(url) = Url::parse(origin) else {
        return false;
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return false;
    }
    url.host_str().map(est_hote_autorise_ui).unwrap_or(false)
}

pub fn hote_local_valide(headers: &axum::http::HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let Ok(url) = Url::parse(&format!("http://{host}")) else {
        return false;
    };
    url.host_str().map(est_hote_autorise_ui).unwrap_or(false)
}

fn autoriser_offre_ip(ip: IpAddr) -> bool {
    if ip.is_loopback() {
        return true;
    }
    static LIMITEUR: OnceLock<Mutex<HashMap<IpAddr, Vec<Instant>>>> = OnceLock::new();
    let map = LIMITEUR.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut garde) = map.lock() else {
        return false;
    };
    let now = Instant::now();
    if garde.len() >= MAX_IPS_SUIVIES && !garde.contains_key(&ip) {
        garde.retain(|_, v| {
            v.retain(|t| now.duration_since(*t) < FENETRE_RATE_LIMIT);
            !v.is_empty()
        });
        if garde.len() >= MAX_IPS_SUIVIES {
            return false;
        }
    }
    let entree = garde.entry(ip).or_default();
    entree.retain(|t| now.duration_since(*t) < FENETRE_RATE_LIMIT);
    if entree.len() >= MAX_OFFRES_PAR_MINUTE {
        return false;
    }
    entree.push(now);
    true
}

pub async fn garde_locale(req: Request, next: Next) -> Response {
    let remote = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    // Fail-closed : si ConnectInfo est absent, considérer comme non autorisé pour l'UI.
    let autorise_ui = remote
        .map(|s| s.ip().is_loopback() || (interface_lan_active() && ip_privee_lan(s.ip())))
        .unwrap_or(false);
    let path = req.uri().path().to_string();
    let method = req.method().clone();
    let peering_public = chemin_peering_public(&method, &path);

    if !autorise_ui && !peering_public {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({ "erreur": "réservé au poste local ou au LAN" })),
        )
            .into_response();
    }
    if autorise_ui && !peering_public && !hote_local_valide(req.headers()) {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({ "erreur": "hôte refusé" })),
        )
            .into_response();
    }
    if !method.is_safe() && autorise_ui && !origine_locale(req.headers()) {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({ "erreur": "origine refusée" })),
        )
            .into_response();
    }
    if method == Method::POST && path == "/api/peering/offrir" {
        if let Some(sa) = remote {
            if !autoriser_offre_ip(sa.ip()) {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    axum::Json(serde_json::json!({ "erreur": "trop de requêtes" })),
                )
                    .into_response();
            }
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderMap;

    #[test]
    fn origine_locale_ipv4_ipv6_et_rejets() {
        let check = |val: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::ORIGIN, val.parse().unwrap());
            origine_locale(&h)
        };
        assert!(check("http://127.0.0.1:4747"));
        assert!(check("http://localhost:4747"));
        assert!(check("http://[::1]:4747"));
        assert!(!check("http://evil.com"));
        assert!(!check("http://127.0.0.1.evil.com"));
        assert!(!check("null"));
    }

    #[test]
    fn hote_local_bloque_dns_rebinding() {
        let check = |val: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, val.parse().unwrap());
            hote_local_valide(&h)
        };
        assert!(check("127.0.0.1:4747"));
        assert!(check("localhost:4747"));
        assert!(check("[::1]:4747"));
        assert!(!check("evil.example:4747"));
    }

    #[test]
    fn ssrf_bloque_metadata_et_ipv4_mapped() {
        assert!(ip_interdite("169.254.169.254".parse().unwrap()));
        assert!(ip_interdite("::ffff:169.254.169.254".parse().unwrap()));
        assert!(ip_interdite("fe80::1".parse().unwrap()));
        assert!(ip_interdite("0.0.0.0".parse().unwrap()));
        assert!(!ip_interdite("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn dht_filtre_les_ip_privees() {
        assert!(!ip_publique_routable("127.0.0.1".parse().unwrap()));
        assert!(!ip_publique_routable("10.0.0.1".parse().unwrap()));
        assert!(!ip_publique_routable("192.168.1.5".parse().unwrap()));
        assert!(!ip_publique_routable("172.16.0.1".parse().unwrap()));
        assert!(!ip_publique_routable("100.64.0.1".parse().unwrap()));
        assert!(!ip_publique_routable("169.254.169.254".parse().unwrap()));
        assert!(!ip_publique_routable("fc00::1".parse().unwrap()));
        assert!(ip_publique_routable("8.8.8.8".parse().unwrap()));
    }
}

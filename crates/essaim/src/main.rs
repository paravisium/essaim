use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use clap::{Parser, Subcommand};
use essaim::api;
use essaim::store::{chemin_db, Store};
use essaim_core::Publication;

#[derive(Parser)]
#[command(
    name = "essaim",
    about = "Essaim — le catalogue pair-à-pair de la francophonie",
    version
)]
struct Cli {
    /// Proxy SOCKS5/HTTP pour le peering des catalogues (Tor : socks5h://127.0.0.1:9050, I2P : socks5h://127.0.0.1:4447 ; ou env ESSAIM_PROXY)
    #[arg(long, global = true)]
    proxy: Option<String>,
    #[command(subcommand)]
    commande: Option<Commande>,
}

#[derive(Subcommand)]
enum Commande {
    /// Démarre l’interface locale (http://127.0.0.1:4747)
    Servir {
        #[arg(long, default_value = "127.0.0.1:4747")]
        adresse: String,
        /// Écouter hors de la machine (le LAN et Internet voient le peering, pas l’UI)
        #[arg(long)]
        exposer_reseau: bool,
    },
    /// Démarre un nœud serveur (Proxmox/VPS/NAS) avec interface web LAN et I2P obligatoire
    Serveur {
        #[arg(long, default_value = "0.0.0.0:4747")]
        adresse: String,
        /// Proxy SOCKS5 I2P obligatoire (ex. socks5h://127.0.0.1:4447)
        #[arg(long, default_value = "socks5h://127.0.0.1:4447")]
        i2p_proxy: String,
        /// Désactiver l’exigence I2P (tests uniquement)
        #[arg(long)]
        sans_i2p: bool,
    },
    /// Recherche dans le catalogue local
    Chercher {
        requete: String,
    },
    /// Publie une fiche signée sur votre canal
    Publier {
        #[arg(long)]
        titre: String,
        #[arg(long)]
        magnet: String,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        categorie: Option<String>,
        #[arg(long)]
        audio: Option<String>,
        #[arg(long)]
        qualite: Option<String>,
    },
    /// Importe un fichier catalogue .essaim.jsonl
    Importer {
        fichier: PathBuf,
    },
    /// Exporte un canal vers stdout
    Exporter {
        canal: String,
    },
    /// Affiche l’identité locale et les canaux
    Identite,
    /// Crée un nouveau canal signé
    Canal {
        nom: String,
        #[arg(long)]
        description: Option<String>,
    },
    /// Copie les catalogues d’un autre nœud Essaim
    Tirer {
        url: String,
    },
    /// Affiche le bilan de contribution local
    Contribution,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "essaim=info".into()),
        )
        .init();

    let cli = Cli::parse();
    let proxy = cli.proxy.or_else(|| std::env::var("ESSAIM_PROXY").ok());
    essaim::peering::definir_proxy(proxy.as_deref())?;
    if let Some(p) = essaim::peering::proxy_actif() {
        tracing::info!(proxy = %p, "peering des catalogues routé via proxy");
    }
    match cli.commande.unwrap_or(Commande::Servir {
        adresse: "127.0.0.1:4747".into(),
        exposer_reseau: false,
    }) {
        Commande::Servir {
            adresse,
            exposer_reseau,
        } => {
            servir(
                &adresse,
                exposer_reseau,
                true,
                api::InfoServeur::default(),
            )
            .await
        }
        Commande::Serveur {
            adresse,
            i2p_proxy,
            sans_i2p,
        } => {
            let i2p_url = std::env::var("ESSAIM_I2P_PROXY").unwrap_or(i2p_proxy);
            if !sans_i2p {
                essaim::securite::verifier_i2p_disponible(&i2p_url).await?;
                essaim::peering::definir_proxy(Some(&i2p_url))?;
            }
            essaim::securite::autoriser_interface_lan(true);
            servir(
                &adresse,
                true,
                false,
                api::InfoServeur {
                    mode_serveur: true,
                    i2p_obligatoire: !sans_i2p,
                    i2p_proxy: if sans_i2p { None } else { Some(i2p_url) },
                    interface_lan: true,
                },
            )
            .await
        }
        Commande::Chercher { requete } => chercher(&requete),
        Commande::Publier {
            titre,
            magnet,
            description,
            categorie,
            audio,
            qualite,
        } => publier(titre, magnet, description, categorie, audio, qualite),
        Commande::Importer { fichier } => importer(&fichier),
        Commande::Exporter { canal } => exporter(&canal),
        Commande::Identite => identite(),
        Commande::Canal { nom, description } => creer_canal(&nom, description.as_deref()),
        Commande::Tirer { url } => tirer(&url).await,
        Commande::Contribution => contribution(),
    }
}

async fn servir(
    adresse: &str,
    exposer_reseau: bool,
    ouvrir_navigateur: bool,
    info_serveur: api::InfoServeur,
) -> anyhow::Result<()> {
    let addr: SocketAddr = adresse.parse().context("adresse d’écoute invalide")?;
    if !addr.ip().is_loopback() && !exposer_reseau {
        anyhow::bail!(
            "écoute hors de la machine refusée sans --exposer-reseau (l’interface reste locale ; le réseau ne verra que le peering)"
        );
    }
    let url_ui = if addr.ip().is_loopback() {
        format!("http://{addr}")
    } else {
        format!("http://127.0.0.1:{}", addr.port())
    };
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            println!("Essaim tourne déjà sur {url_ui}.");
            if ouvrir_navigateur && std::env::var("ESSAIM_NO_BROWSER").is_err() {
                let _ = open::that(&url_ui);
            }
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    let store = api::charger_store()?;
    let presence = store.clone();
    {
        let s = store.lock().await;
        let _ = s.tick_presence(1);
    }
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let s = presence.lock().await;
            let _ = s.tick_presence(60);
        }
    });
    let torrents: api::SharedTorrents =
        std::sync::Arc::new(tokio::sync::RwLock::new(None));
    {
        let store_bt = store.clone();
        let torrents_bt = torrents.clone();
        let port = addr.port();
        let gossip_clearnet = !info_serveur.i2p_obligatoire;
        tokio::spawn(async move {
            match essaim::torrent::Moteur::demarrer(store_bt.clone()).await {
                Ok(moteur) => {
                    if gossip_clearnet {
                        if let Some(dht) = moteur.dht() {
                            essaim::gossip::demarrer(store_bt, dht, port);
                        }
                    }
                    *torrents_bt.write().await = Some(moteur);
                }
                Err(e) => {
                    tracing::error!("moteur BitTorrent: {e:#}");
                }
            }
        });
    }
    let arret = std::sync::Arc::new(tokio::sync::Notify::new());
    let app = api::router_avec_arret(store, torrents, Some(arret.clone()), info_serveur.clone());
    println!("Essaim tourne. Tant qu’il est lancé, le partage continue.");
    if info_serveur.i2p_obligatoire {
        println!(
            "Mode serveur I2P obligatoire actif ({}).",
            info_serveur.i2p_proxy.as_deref().unwrap_or("i2p")
        );
        println!("Interface web accessible depuis le LAN sur http://<IP_DU_SERVEUR>:{}/catalogue", addr.port());
    } else {
        println!("Les autres Essaim se trouvent tout seuls (DHT).");
    }
    println!("Présentation  {url_ui}");
    println!("Catalogue     {url_ui}/catalogue");
    if !addr.ip().is_loopback() {
        println!("L’interface reste sur {url_ui} — le réseau ne copie que les catalogues.");
    }
    if ouvrir_navigateur && std::env::var("ESSAIM_NO_BROWSER").is_err() {
        let url = url_ui.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            let _ = open::that(url);
        });
    }
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        arret.notified().await;
        println!("Arrêt demandé : fermeture propre d’Essaim.");
    })
    .await?;
    Ok(())
}

fn store_ouvert() -> anyhow::Result<Store> {
    let mut store = Store::ouvrir(&chemin_db())?;
    let _ = store.identite()?;
    store.assurer_pilotes()?;
    store.assurer_disponibilite_demo()?;
    Ok(store)
}

fn chercher(requete: &str) -> anyhow::Result<()> {
    let store = store_ouvert()?;
    let res = store.chercher(requete, None, None)?;
    if res.is_empty() {
        println!("Aucun résultat pour « {requete} ».");
        return Ok(());
    }
    for p in res {
        let badges = format_badges(&p.quality, &p.audio, &p.subtitles, p.size);
        println!("{}  —  {}  [{}]", p.title, badges, p.channel_name);
        println!("    {}", p.magnet);
    }
    Ok(())
}

fn format_badges(
    quality: &Option<String>,
    audio: &[String],
    subtitles: &[String],
    size: Option<i64>,
) -> String {
    let mut parts = Vec::new();
    if let Some(q) = quality {
        parts.push(q.clone());
    }
    parts.extend(audio.iter().cloned());
    if subtitles.iter().any(|s| s.starts_with("fr")) {
        parts.push("ST FR".into());
    }
    if let Some(s) = size {
        parts.push(format_taille(s));
    }
    parts.join(" · ")
}

fn format_taille(octets: i64) -> String {
    const GO: f64 = 1_000_000_000.0;
    const MO: f64 = 1_000_000.0;
    let n = octets as f64;
    if n >= GO {
        format!("{:.1} Go", n / GO)
    } else {
        format!("{:.0} Mo", n / MO)
    }
}

fn publier(
    titre: String,
    magnet: String,
    description: Option<String>,
    categorie: Option<String>,
    audio: Option<String>,
    qualite: Option<String>,
) -> anyhow::Result<()> {
    let mut store = store_ouvert()?;
    let canal = match store.canaux()?.into_iter().find(|c| c.owned) {
        Some(c) => c.id,
        None => store
            .creer_canal("mon-canal", "Publications personnelles")?
            .hex()
            .to_string(),
    };
    let pub_ = Publication {
        title: titre,
        title_original: None,
        description: description.unwrap_or_default(),
        magnet,
        infohash_v1: None,
        infohash_v2: None,
        size: None,
        files: Some(1),
        categories: categorie
            .map(|s| essaim::store::etiquettes_libres([s]))
            .unwrap_or_default(),
        language: "fr".into(),
        variant: None,
        audio: audio
            .map(|s| essaim::store::etiquettes_libres([s]))
            .unwrap_or_default(),
        subtitles: vec![],
        quality: qualite,
    };
    let id = store.publier(&canal, pub_)?;
    println!("Publié. Fiche {id}");
    println!("Canal  {canal}");
    Ok(())
}

fn importer(fichier: &PathBuf) -> anyhow::Result<()> {
    let meta = std::fs::metadata(fichier)?;
    if meta.len() as usize > essaim::securite::MAX_CATALOGUE_OCTETS {
        anyhow::bail!("catalogue trop volumineux");
    }
    let texte = std::fs::read_to_string(fichier)?;
    let mut store = store_ouvert()?;
    let canal = store.importer_catalogue(&texte)?;
    println!("Catalogue importé pour le canal {canal}");
    Ok(())
}

fn exporter(canal: &str) -> anyhow::Result<()> {
    let store = store_ouvert()?;
    print!("{}", store.exporter_catalogue(canal)?);
    Ok(())
}

fn identite() -> anyhow::Result<()> {
    let store = store_ouvert()?;
    let moi = store.moi()?;
    println!("Clé publique  {}", moi.public_key);
    println!("Lien          {}", moi.lien);
    println!();
    for c in store.canaux()? {
        let marque = if c.owned {
            "vous"
        } else if c.trusted {
            "confiance"
        } else if c.blocked {
            "bloqué"
        } else {
            "abonné"
        };
        println!(
            "{:<22} {:>4} fiches   ({})  {}",
            c.name, c.publications, marque, c.id
        );
    }
    Ok(())
}

async fn tirer(url: &str) -> anyhow::Result<()> {
    let store = api::charger_store()?;
    let rapport = essaim::peering::tirer_depuis(&store, url).await?;
    println!(
        "{} catalogue(s) copié(s) depuis {}",
        rapport.catalogues.len(),
        rapport.url
    );
    for c in rapport.catalogues {
        println!("  {c}");
    }
    Ok(())
}

fn contribution() -> anyhow::Result<()> {
    let store = store_ouvert()?;
    let b = store.bilan_contribution()?;
    println!("Partage        {:.1}", b.partage);
    println!("Présence       {:.1}", b.presence);
    println!("Conservation   {:.1}", b.conservation);
    println!("Qualité        {}", b.qualite);
    println!("Priorité       {}", b.priorite_libelle);
    println!(
        "{} contenu(s) rare(s) gardé(s), {} utilisateur(s) aidé(s)",
        b.contenus_sauves, b.utilisateurs_aides
    );
    if b.onboarding {
        println!("Choisissez un plafond de débit dans l’interface. Le partage continue tant qu’Essaim tourne.");
    }
    Ok(())
}

fn creer_canal(nom: &str, description: Option<&str>) -> anyhow::Result<()> {
    let mut store = store_ouvert()?;
    let cle = store.creer_canal(nom, description.unwrap_or(""))?;
    println!("Canal créé : {nom}");
    println!("{}", essaim_core::lien_canal(&cle));
    Ok(())
}

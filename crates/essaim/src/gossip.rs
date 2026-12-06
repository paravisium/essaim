use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use librqbit::dht::Id20;
use tokio::sync::Semaphore;

use crate::api::Shared;

/// Infohash de rendez-vous : tous les Essaim s’annoncent ici sur le DHT BitTorrent.
const RENDEZ_VOUS: [u8; 20] = *b"essaim-catalogues-v1";
const MAX_SYNCS_CONCURRENTS: usize = 4;

pub fn demarrer(store: Shared, dht: librqbit::dht::Dht, port_http: u16) {
    tokio::spawn(async move {
        tracing::info!(
            port = port_http,
            "réseau Essaim : recherche d’autres nœuds sur le DHT"
        );
        let sem = Arc::new(Semaphore::new(MAX_SYNCS_CONCURRENTS));
        let mut vus = HashSet::<SocketAddr>::new();

        loop {
            let mut stream = dht.get_peers(Id20::new(RENDEZ_VOUS), Some(port_http));
            loop {
                let pair = match tokio::time::timeout(Duration::from_secs(15), stream.next()).await
                {
                    Ok(Some(addr)) => addr,
                    Ok(None) => {
                        tracing::debug!("flux DHT catalogues terminé, nouvelle annonce prévue");
                        break;
                    }
                    Err(_) => continue,
                };
                if !pair_utilisable(pair) || !vus.insert(pair) {
                    continue;
                }
                if vus.len() > 512 {
                    vus.clear();
                    vus.insert(pair);
                }
                let Ok(permit) = sem.clone().try_acquire_owned() else {
                    continue;
                };
                let store_pair = store.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let url = format!("http://{pair}");
                    match crate::peering::tirer_depuis(&store_pair, &url).await {
                        Ok(r) if !r.catalogues.is_empty() => {
                            tracing::info!(
                                %url,
                                n = r.catalogues.len(),
                                "catalogues reçus d’un autre Essaim"
                            );
                        }
                        Ok(_) => {}
                        Err(e) => tracing::debug!(%url, "pair injoignable en entrée: {e:#}"),
                    }
                    match crate::peering::pousser_vers(&store_pair, &url).await {
                        Ok(n) if n > 0 => {
                            tracing::info!(
                                %url,
                                n,
                                "catalogues envoyés (sans ouvrir de port chez nous)"
                            );
                        }
                        Ok(_) => {}
                        Err(e) => tracing::debug!(%url, "envoi impossible: {e:#}"),
                    }
                });
            }
            vus.clear();
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

fn pair_utilisable(addr: SocketAddr) -> bool {
    if addr.port() == 0 {
        return false;
    }
    crate::securite::ip_publique_routable(addr.ip())
}

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canonical::{canonical_bytes, to_canonical_string};
use crate::error::{Error, Result};
use crate::event::Evenement;
use crate::identity::{ClePublique, Identite};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Payload {
    pub v: u32,
    pub channel: String,
    pub seq: u64,
    pub prev: Option<String>,
    pub ts: i64,
    pub event: Evenement,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Enveloppe {
    pub payload: Payload,
    pub signature: String,
}

impl Enveloppe {
    pub fn signer(identite: &Identite, payload: Payload) -> Result<Self> {
        if payload.channel != identite.publique().hex() {
            return Err(Error::CanalInattendu);
        }
        let value = serde_json::to_value(&payload)?;
        let bytes = canonical_bytes(&value)?;
        let signature = identite.signer(&bytes);
        Ok(Self { payload, signature })
    }

    pub fn verifier(&self) -> Result<ClePublique> {
        if self.payload.v != 1 {
            return Err(Error::Message(format!(
                "version de protocole non supportée : {}",
                self.payload.v
            )));
        }
        let canal = ClePublique::depuis_hex(&self.payload.channel)?;
        if self.payload.channel != canal.hex() {
            return Err(Error::Cle(
                "la clé du canal doit être en hexadécimal minuscule canonique".into(),
            ));
        }
        let value = serde_json::to_value(&self.payload)?;
        let bytes = canonical_bytes(&value)?;
        canal.verifier(&bytes, &self.signature)?;
        Ok(canal)
    }

    pub fn hash_hex(&self) -> Result<String> {
        let value = serde_json::to_value(self)?;
        let bytes = canonical_bytes(&value)?;
        Ok(hex::encode(blake3::hash(&bytes).as_bytes()))
    }

    pub fn as_canonical_json(&self) -> Result<String> {
        let value = serde_json::to_value(self)?;
        to_canonical_string(&value)
    }
}

pub fn hash_enveloppe_value(value: &Value) -> Result<String> {
    let bytes = canonical_bytes(value)?;
    Ok(hex::encode(blake3::hash(&bytes).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Publication;
    use crate::identity::Identite;

    fn pub_demo() -> Publication {
        Publication {
            title: "Sintel".into(),
            title_original: None,
            description: "Film libre Blender".into(),
            magnet: "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10".into(),
            infohash_v1: None,
            infohash_v2: None,
            size: Some(1),
            files: Some(1),
            categories: vec!["video".into()],
            language: "fr".into(),
            variant: None,
            audio: vec!["VO".into()],
            subtitles: vec!["fr".into()],
            quality: Some("1080p".into()),
        }
    }

    #[test]
    fn signature_et_hash_stables() {
        let id = Identite::generer();
        let payload = Payload {
            v: 1,
            channel: id.publique().hex().into(),
            seq: 1,
            prev: None,
            ts: 1_700_000_000,
            event: Evenement::Publication(Box::new(pub_demo())),
        };
        let env = Enveloppe::signer(&id, payload).unwrap();
        env.verifier().unwrap();
        let h1 = env.hash_hex().unwrap();
        let h2 = env.hash_hex().unwrap();
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);
    }

    #[test]
    fn refuse_une_fiche_truquee() {
        let id = Identite::generer();
        let payload = Payload {
            v: 1,
            channel: id.publique().hex().into(),
            seq: 1,
            prev: None,
            ts: 1,
            event: Evenement::Meta {
                name: "ok".into(),
                description: String::new(),
                categories: vec![],
            },
        };
        let mut env = Enveloppe::signer(&id, payload).unwrap();
        env.payload.seq = 99;
        assert!(env.verifier().is_err());
    }
}

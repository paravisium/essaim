use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Clone)]
pub struct Identite {
    signing: SigningKey,
}

impl Identite {
    pub fn generer() -> Self {
        Self {
            signing: SigningKey::generate(&mut OsRng),
        }
    }

    pub fn depuis_octets(secret: [u8; 32]) -> Self {
        Self {
            signing: SigningKey::from_bytes(&secret),
        }
    }

    pub fn depuis_hex(secret_hex: &str) -> Result<Self> {
        let bytes = parse_hex32(secret_hex)?;
        Ok(Self::depuis_octets(bytes))
    }

    pub fn secret_hex(&self) -> String {
        hex::encode(self.signing.to_bytes())
    }

    pub fn publique(&self) -> ClePublique {
        ClePublique::depuis_verifying(self.signing.verifying_key())
    }

    pub fn signer(&self, message: &[u8]) -> String {
        let sig = self.signing.sign(message);
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, sig.to_bytes())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClePublique(String);

impl ClePublique {
    pub fn depuis_hex(hex_str: &str) -> Result<Self> {
        let _ = parse_hex32(hex_str)?;
        Ok(Self(hex_str.to_ascii_lowercase()))
    }

    fn depuis_verifying(key: VerifyingKey) -> Self {
        Self(hex::encode(key.as_bytes()))
    }

    pub fn hex(&self) -> &str {
        &self.0
    }

    pub fn verifying(&self) -> Result<VerifyingKey> {
        let bytes = parse_hex32(&self.0)?;
        VerifyingKey::from_bytes(&bytes).map_err(|e| Error::Cle(e.to_string()))
    }

    pub fn verifier(&self, message: &[u8], signature_b64: &str) -> Result<()> {
        let verifying = self.verifying()?;
        let raw = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, signature_b64)
            .map_err(|e| Error::Cle(e.to_string()))?;
        let sig_bytes: [u8; 64] = raw
            .try_into()
            .map_err(|_| Error::SignatureInvalide)?;
        let signature = Signature::from_bytes(&sig_bytes);
        verifying
            .verify_strict(message, &signature)
            .map_err(|_| Error::SignatureInvalide)
    }
}

impl std::fmt::Display for ClePublique {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn parse_hex32(s: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(s.trim()).map_err(|e| Error::Cle(e.to_string()))?;
    bytes
        .try_into()
        .map_err(|_| Error::Cle("une clé Ed25519 fait 32 octets".into()))
}

/// Clé déterministe pour les catalogues d’exemple (jamais pour un vrai groupe).
pub fn identite_demo(nom: &str) -> Identite {
    let hash = blake3::hash(format!("essaim-demo-v1:{nom}").as_bytes());
    Identite::depuis_octets(*hash.as_bytes())
}

pub const NOMS_DEMO: &[&str] = &[
    "logiciels-libres",
    "oeuvres-libres",
    "archives-francophones",
];

/// Anciennes clés d’exemple, dérivables par tout le monde — à ne plus étendre.
pub fn est_cle_demo_connue(hex: &str) -> bool {
    let h = hex.trim().to_ascii_lowercase();
    NOMS_DEMO
        .iter()
        .any(|n| identite_demo(n).publique().hex() == h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_signature() {
        let id = Identite::generer();
        let msg = b"essaim";
        let sig = id.signer(msg);
        id.publique().verifier(msg, &sig).unwrap();
    }

    #[test]
    fn demo_stable() {
        let a = identite_demo("logiciels-libres");
        let b = identite_demo("logiciels-libres");
        assert_eq!(a.publique(), b.publique());
        assert!(est_cle_demo_connue(a.publique().hex()));
        assert!(!est_cle_demo_connue(Identite::generer().publique().hex()));
    }
}

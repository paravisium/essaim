use serde::{Deserialize, Serialize};

use crate::canonical::canonical_bytes;
use crate::error::{Error, Result};
use crate::identity::{ClePublique, Identite};

/// Reçu de contribution : volume et rareté, jamais le nom du fichier.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecuPayload {
    pub v: u32,
    pub beneficiaire: String,
    pub emetteur: String,
    pub octets: u64,
    pub poids_rarete: u32,
    pub ts: i64,
    pub nonce: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Recu {
    pub payload: RecuPayload,
    pub signature: String,
}

pub fn poids_rarete(sources: u32) -> u32 {
    match sources {
        0 => 10,
        1..=3 => 8,
        4..=9 => 4,
        10..=49 => 2,
        _ => 1,
    }
}

pub fn est_rare(sources: u32) -> bool {
    sources <= 3
}

impl Recu {
    pub fn emettre(
        emetteur: &Identite,
        beneficiaire: &ClePublique,
        octets: u64,
        poids_rarete: u32,
        ts: i64,
    ) -> Result<Self> {
        if octets == 0 {
            return Err(Error::Message("un reçu ne peut pas porter 0 octet".into()));
        }
        if !matches!(poids_rarete, 1 | 2 | 4 | 8 | 10) {
            return Err(Error::Message("poids de rareté invalide".into()));
        }
        let emet = emetteur.publique();
        if emet.hex() == beneficiaire.hex() {
            return Err(Error::Message(
                "un nœud ne peut pas s’attribuer un reçu à lui-même".into(),
            ));
        }
        let nonce = {
            let n = rand::random::<u64>();
            format!("{n:016x}")
        };
        let payload = RecuPayload {
            v: 1,
            beneficiaire: beneficiaire.hex().into(),
            emetteur: emet.hex().into(),
            octets,
            poids_rarete,
            ts,
            nonce,
        };
        let bytes = canonical_bytes(&serde_json::to_value(&payload)?)?;
        let signature = emetteur.signer(&bytes);
        Ok(Self { payload, signature })
    }

    pub fn verifier(&self) -> Result<ClePublique> {
        if self.payload.v != 1 {
            return Err(Error::Message("version de reçu inconnue".into()));
        }
        if self.payload.octets == 0 {
            return Err(Error::Message("reçu vide".into()));
        }
        if self.payload.octets > 100 * 1024 * 1024 * 1024 {
            return Err(Error::Message("reçu trop gros".into()));
        }
        if !matches!(self.payload.poids_rarete, 1 | 2 | 4 | 8 | 10) {
            return Err(Error::Message("poids de rareté invalide".into()));
        }
        let emetteur = ClePublique::depuis_hex(&self.payload.emetteur)?;
        let beneficiaire = ClePublique::depuis_hex(&self.payload.beneficiaire)?;
        if self.payload.emetteur != emetteur.hex()
            || self.payload.beneficiaire != beneficiaire.hex()
        {
            return Err(Error::Cle(
                "les clés publiques doivent être en hexadécimal minuscule canonique".into(),
            ));
        }
        if beneficiaire == emetteur {
            return Err(Error::Message("reçu auto-signé refusé".into()));
        }
        let bytes = canonical_bytes(&serde_json::to_value(&self.payload)?)?;
        emetteur.verifier(&bytes, &self.signature)?;
        Ok(emetteur)
    }

    pub fn hash_hex(&self) -> Result<String> {
        let bytes = canonical_bytes(&serde_json::to_value(self)?)?;
        Ok(hex::encode(blake3::hash(&bytes).as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Identite;

    #[test]
    fn recu_valide_sans_nom_de_fichier() {
        let a = Identite::generer();
        let b = Identite::generer();
        let recu = Recu::emettre(&b, &a.publique(), 1_000_000, 8, 1).unwrap();
        recu.verifier().unwrap();
        let json = serde_json::to_string(&recu).unwrap();
        assert!(!json.contains("magnet"));
        assert!(!json.contains("title"));
        assert!(!json.contains("infohash"));
    }

    #[test]
    fn refuse_l_auto_attribution() {
        let a = Identite::generer();
        assert!(Recu::emettre(&a, &a.publique(), 10, 1, 1).is_err());
    }

    #[test]
    fn verifier_refuse_un_poids_invente() {
        let a = Identite::generer();
        let b = Identite::generer();
        let mut recu = Recu::emettre(&b, &a.publique(), 10, 1, 1).unwrap();
        recu.payload.poids_rarete = 99;
        assert!(recu.verifier().is_err());
    }

    #[test]
    fn verifier_refuse_auto_signature_par_casse() {
        let a = Identite::generer();
        let payload = RecuPayload {
            v: 1,
            beneficiaire: a.publique().hex().to_string(),
            emetteur: a.publique().hex().to_ascii_uppercase(),
            octets: 1000,
            poids_rarete: 8,
            ts: 1,
            nonce: "0000000000000001".into(),
        };
        let bytes = canonical_bytes(&serde_json::to_value(&payload).unwrap()).unwrap();
        let signature = a.signer(&bytes);
        let recu = Recu { payload, signature };
        assert!(recu.verifier().is_err());
    }
}

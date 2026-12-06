use crate::error::{Error, Result};
use crate::identity::Identite;
use crate::record::{Enveloppe, Payload};

/// Vérifie qu’une suite d’enveloppes forme un journal append-only cohérent.
pub fn verifier_chaine(enveloppes: &[Enveloppe], canal_attendu: &str) -> Result<()> {
    let mut prev_hash: Option<String> = None;
    for (i, env) in enveloppes.iter().enumerate() {
        env.verifier()?;
        if env.payload.channel != canal_attendu {
            return Err(Error::CanalInattendu);
        }
        let attendu = (i as u64) + 1;
        if env.payload.seq != attendu {
            return Err(Error::Chaine { seq: env.payload.seq });
        }
        if env.payload.prev != prev_hash {
            return Err(Error::Chaine { seq: env.payload.seq });
        }
        prev_hash = Some(env.hash_hex()?);
    }
    Ok(())
}

pub fn enveloppe_suivante(
    identite: &Identite,
    dernier: Option<&Enveloppe>,
    ts: i64,
    event: crate::event::Evenement,
) -> Result<Enveloppe> {
    let (seq, prev) = match dernier {
        Some(env) => (env.payload.seq + 1, Some(env.hash_hex()?)),
        None => (1, None),
    };
    let payload = Payload {
        v: 1,
        channel: identite.publique().hex().into(),
        seq,
        prev,
        ts,
        event,
    };
    Enveloppe::signer(identite, payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Evenement;
    use crate::identity::Identite;

    #[test]
    fn chaine_valide() {
        let id = Identite::generer();
        let a = enveloppe_suivante(
            &id,
            None,
            1,
            Evenement::Meta {
                name: "test".into(),
                description: String::new(),
                categories: vec![],
            },
        )
        .unwrap();
        let b = enveloppe_suivante(
            &id,
            Some(&a),
            2,
            Evenement::Meta {
                name: "test".into(),
                description: "suite".into(),
                categories: vec![],
            },
        )
        .unwrap();
        verifier_chaine(&[a, b], id.publique().hex()).unwrap();
    }
}

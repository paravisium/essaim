use crate::error::{Error, Result};
use crate::identity::ClePublique;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LienEssaim {
    Canal(ClePublique),
    Fiche(String),
    Recherche(String),
}

pub fn parser_lien(s: &str) -> Result<LienEssaim> {
    let s = s.trim();
    let rest = s
        .strip_prefix("essaim://")
        .ok_or_else(|| Error::Message("un lien Essaim commence par essaim://".into()))?;
    let (kind, value) = rest
        .split_once('/')
        .ok_or_else(|| Error::Message("lien Essaim incomplet".into()))?;
    match kind {
        "canal" => Ok(LienEssaim::Canal(ClePublique::depuis_hex(value)?)),
        "fiche" => Ok(LienEssaim::Fiche(value.to_string())),
        "recherche" => Ok(LienEssaim::Recherche(
            urlencoding_plus(value),
        )),
        autre => Err(Error::Message(format!("type de lien inconnu : {autre}"))),
    }
}

pub fn lien_canal(cle: &ClePublique) -> String {
    format!("essaim://canal/{}", cle.hex())
}

fn urlencoding_plus(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::identite_demo;

    #[test]
    fn parse_canal() {
        let id = identite_demo("x");
        let lien = lien_canal(&id.publique());
        match parser_lien(&lien).unwrap() {
            LienEssaim::Canal(c) => assert_eq!(c, id.publique()),
            _ => panic!("attendu un canal"),
        }
        match parser_lien("essaim://recherche/Am%C3%A9lie").unwrap() {
            LienEssaim::Recherche(q) => assert_eq!(q, "Amélie"),
            _ => panic!("attendu une recherche"),
        }
    }
}

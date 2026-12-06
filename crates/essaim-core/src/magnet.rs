use crate::error::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Magnet {
    pub raw: String,
    pub display_name: Option<String>,
    pub infohash_v1: Option<String>,
    pub infohash_v2: Option<String>,
}

pub fn parser_magnet(raw: &str) -> Result<Magnet> {
    let trimmed = raw.trim();
    if !trimmed.to_ascii_lowercase().starts_with("magnet:?") {
        return Err(Error::Magnet("un magnet commence par magnet:?".into()));
    }
    if trimmed.bytes().any(|b| {
        matches!(
            b,
            b'<' | b'>' | b'"' | b'\'' | b'`' | b'\n' | b'\r' | b'\\' | 0
        )
    }) {
        return Err(Error::Magnet("caractère interdit dans le magnet".into()));
    }
    let query = &trimmed[8..];
    let mut display_name = None;
    let mut infohash_v1 = None;
    let mut infohash_v2 = None;

    for part in query.split('&') {
        let (k, v) = match part.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        let key = k.to_ascii_lowercase();
        let value = urlencoding_minimal(v);
        if key == "dn" {
            display_name = Some(value);
        } else if key == "xt" {
            let lower = value.to_ascii_lowercase();
            if let Some(h) = lower.strip_prefix("urn:btih:") {
                infohash_v1 = Some(normaliser_infohash(h)?);
            } else if let Some(h) = lower.strip_prefix("urn:btmh:") {
                infohash_v2 = Some(normaliser_infohash_v2(h)?);
            }
        }
    }

    if infohash_v1.is_none() && infohash_v2.is_none() {
        return Err(Error::Magnet(
            "il manque xt=urn:btih: ou xt=urn:btmh:".into(),
        ));
    }

    Ok(Magnet {
        raw: trimmed.to_string(),
        display_name,
        infohash_v1,
        infohash_v2,
    })
}

fn normaliser_infohash(h: &str) -> Result<String> {
    let h = h.trim().to_ascii_lowercase();
    if h.len() == 40 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(h);
    }
    // Base32 (32 caractères RFC 4648 : a-z et 2-7) — on conserve tel quel en minuscule.
    if h.len() == 32 && h.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7')) {
        return Ok(h);
    }
    Err(Error::Magnet(format!("infohash inattendu : {h}")))
}

fn normaliser_infohash_v2(h: &str) -> Result<String> {
    let h = h.trim().to_ascii_lowercase();
    // BEP 52 : multihash SHA-256 = préfixe 1220 + 64 caractères hexadécimaux (68 au total).
    if h.len() == 68 && h.starts_with("1220") && h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(h);
    }
    Err(Error::Magnet(format!("infohash v2 inattendu : {h}")))
}

fn urlencoding_minimal(s: &str) -> String {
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
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_btih() {
        let m = parser_magnet(
            "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel",
        )
        .unwrap();
        assert_eq!(
            m.infohash_v1.as_deref(),
            Some("08ada5a7a6183aae1e09d831df6748d566095a10")
        );
        assert_eq!(m.display_name.as_deref(), Some("Sintel"));
        assert!(parser_magnet(
            "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=\"xss"
        )
        .is_err());
        assert!(parser_magnet("javascript:alert(1)").is_err());
        assert!(parser_magnet("magnet:?xt=urn:btmh:").is_err());
        assert!(parser_magnet("magnet:?xt=urn:btih:!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!").is_err());
        let utf8 = parser_magnet(
            "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Am%C3%A9lie+Poulain",
        )
        .unwrap();
        assert_eq!(utf8.display_name.as_deref(), Some("Amélie Poulain"));
        let v2 = parser_magnet(
            "magnet:?xt=urn:btmh:12200123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        )
        .unwrap();
        assert!(v2.infohash_v2.is_some());
    }
}

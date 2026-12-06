//! JSON canonique pour les signatures Essaim.
//!
//! Clés d’objet triées, pas d’espace, nombres entiers uniquement.
//! Suffisant pour des fiches (pas un JCS RFC 8785 complet : pas de flottants).

use serde_json::{Map, Value};

use crate::error::Error;

pub fn to_canonical_string(value: &Value) -> Result<String, Error> {
    let mut out = String::new();
    write_canonical(value, &mut out)?;
    Ok(out)
}

pub fn canonical_bytes(value: &Value) -> Result<Vec<u8>, Error> {
    Ok(to_canonical_string(value)?.into_bytes())
}

fn write_canonical(value: &Value, out: &mut String) -> Result<(), Error> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if n.is_f64() && !n.is_i64() && !n.is_u64() {
                return Err(Error::Canonical(
                    "les nombres flottants sont interdits dans les fiches Essaim".into(),
                ));
            }
            out.push_str(&n.to_string());
        }
        Value::String(s) => {
            out.push_str(&serde_json::to_string(s).map_err(|e| Error::Canonical(e.to_string()))?);
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => write_object(map, out)?,
    }
    Ok(())
}

fn write_object(map: &Map<String, Value>, out: &mut String) -> Result<(), Error> {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    out.push('{');
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&serde_json::to_string(key).map_err(|e| Error::Canonical(e.to_string()))?);
        out.push(':');
        write_canonical(&map[*key], out)?;
    }
    out.push('}');
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn trie_les_cles() {
        let v = json!({"b": 1, "a": 2});
        assert_eq!(to_canonical_string(&v).unwrap(), r#"{"a":2,"b":1}"#);
    }

    #[test]
    fn refuse_les_flottants() {
        let v = json!({"n": 1.5});
        assert!(to_canonical_string(&v).is_err());
    }

    #[test]
    fn unicode_et_cles_echappees() {
        let v = json!({"é": "café", "a\"b": 1});
        let s = to_canonical_string(&v).unwrap();
        assert!(s.contains(r#""a\"b":1"#));
        assert_eq!(s.chars().filter(|c| *c == '{').count(), 1);
        let v2 = json!({"é": "café", "a\"b": 1});
        assert_eq!(to_canonical_string(&v).unwrap(), to_canonical_string(&v2).unwrap());
    }
}

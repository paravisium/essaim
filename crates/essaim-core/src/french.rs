use unicode_normalization::UnicodeNormalization;

const MOTS_VIDES: &[&str] = &[
    "le", "la", "les", "un", "une", "des", "de", "du", "d", "l", "au", "aux", "et", "ou", "a", "à",
    "en", "dans", "sur", "pour", "par", "avec", "sans", "the", "of",
];

pub fn normaliser(texte: &str) -> String {
    let remplace = texte
        .replace(['œ', 'Œ'], "oe")
        .replace(['æ', 'Æ'], "ae")
        .replace(['’', '‘', '`', '´'], "'");
    let decompose: String = remplace.nfd().collect();
    let sans_accents: String = decompose
        .chars()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect();
    sans_accents
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn mots(texte: &str) -> Vec<String> {
    normaliser(texte)
        .split_whitespace()
        .filter(|m| !MOTS_VIDES.contains(m) && m.len() > 1)
        .map(str::to_string)
        .collect()
}

/// Correspondance souple : accents ignorés, préfixes, fautes d’une ou deux lettres.
pub fn score_titre(requete: &str, titre: &str) -> f64 {
    let q = mots(requete);
    let t = mots(titre);
    if q.is_empty() {
        return 0.0;
    }
    let mut total = 0.0;
    for mot in &q {
        let meilleur = t
            .iter()
            .map(|cand| score_mot(mot, cand))
            .fold(0.0_f64, f64::max);
        total += meilleur;
    }
    total / q.len() as f64
}

fn score_mot(q: &str, t: &str) -> f64 {
    if q == t {
        return 1.0;
    }
    if t.starts_with(q) || q.starts_with(t) {
        return 0.86;
    }
    let d = strsim::levenshtein(q, t);
    match d {
        1 => 0.78,
        2 if q.len() >= 5 && t.len() >= 5 => 0.62,
        _ => {
            let j = strsim::jaro_winkler(q, t);
            if j >= 0.92 {
                j * 0.7
            } else {
                0.0
            }
        }
    }
}

pub fn est_pertinent(requete: &str, titre: &str, seuil: f64) -> bool {
    if requete.trim().is_empty() {
        return true;
    }
    score_titre(requete, titre) >= seuil
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amelie_sans_accents_ni_orthographe_exacte() {
        let titre = "Le Fabuleux Destin d'Amélie Poulain";
        assert!(score_titre("le fabuleux destin amelie poulin", titre) > 0.7);
        assert!(est_pertinent("amelie poulin", titre, 0.6));
    }

    #[test]
    fn normalise_oe_et_accents() {
        assert_eq!(normaliser("Œuvre élémentaire"), "oeuvre elementaire");
    }
}

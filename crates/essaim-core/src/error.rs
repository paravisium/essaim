use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("json canonique : {0}")]
    Canonical(String),
    #[error("json : {0}")]
    Json(#[from] serde_json::Error),
    #[error("signature invalide")]
    SignatureInvalide,
    #[error("clé invalide : {0}")]
    Cle(String),
    #[error("chaîne du journal brisée (seq={seq})")]
    Chaine { seq: u64 },
    #[error("canal inattendu")]
    CanalInattendu,
    #[error("magnet invalide : {0}")]
    Magnet(String),
    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, Error>;

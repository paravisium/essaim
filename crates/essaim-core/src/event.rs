use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type")]
pub enum Evenement {
    #[serde(rename = "meta")]
    Meta {
        name: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        categories: Vec<String>,
    },
    #[serde(rename = "publication")]
    Publication(Box<Publication>),
    #[serde(rename = "retrait")]
    Retrait { seq: u64, reason: String },
    #[serde(rename = "remplacement")]
    Remplacement { seq: u64, reason: String },
    #[serde(rename = "confiance")]
    Confiance {
        channel: String,
        seq: u64,
        #[serde(default)]
        note: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Publication {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_original: Option<String>,
    #[serde(default)]
    pub description: String,
    pub magnet: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infohash_v1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infohash_v2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<u32>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default)]
    pub audio: Vec<String>,
    #[serde(default)]
    pub subtitles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
}

fn default_lang() -> String {
    "fr".into()
}

impl Evenement {
    pub fn type_nom(&self) -> &'static str {
        match self {
            Evenement::Meta { .. } => "meta",
            Evenement::Publication(_) => "publication",
            Evenement::Retrait { .. } => "retrait",
            Evenement::Remplacement { .. } => "remplacement",
            Evenement::Confiance { .. } => "confiance",
        }
    }
}

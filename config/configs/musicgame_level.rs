// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicgameLevel {
    #[serde(rename = "audioId")]
    pub audio_id: i32,
    pub level: i32,
    pub score: i32,
    #[serde(rename = "strValue")]
    pub str_value: String,
}
pub struct MusicgameLevelTable {
    records: Vec<MusicgameLevel>,
}

impl MusicgameLevelTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<MusicgameLevel> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[MusicgameLevel] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, MusicgameLevel> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
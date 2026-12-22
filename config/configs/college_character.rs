// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollegeCharacter {
    #[serde(rename = "chaCamp")]
    pub cha_camp: i32,
    #[serde(rename = "chaId")]
    pub cha_id: i32,
    #[serde(rename = "chaName")]
    pub cha_name: String,
    #[serde(rename = "chaPicture")]
    pub cha_picture: String,
}
pub struct CollegeCharacterTable {
    records: Vec<CollegeCharacter>,
}

impl CollegeCharacterTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<CollegeCharacter> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[CollegeCharacter] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, CollegeCharacter> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
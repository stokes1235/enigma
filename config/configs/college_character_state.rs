// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollegeCharacterState {
    #[serde(rename = "chaChange")]
    pub cha_change: Vec<serde_json::Value>,
    #[serde(rename = "chaId")]
    pub cha_id: i32,
    #[serde(rename = "chaTxt")]
    pub cha_txt: Vec<i32>,
    #[serde(rename = "isClick")]
    pub is_click: i32,
    #[serde(rename = "otherId")]
    pub other_id: i32,
    #[serde(rename = "positionId")]
    pub position_id: i32,
    #[serde(rename = "relationshipCha")]
    pub relationship_cha: Option<serde_json::Value>,
    #[serde(rename = "relationshipTxt")]
    pub relationship_txt: Option<serde_json::Value>,
    #[serde(rename = "relationshipType")]
    pub relationship_type: Option<serde_json::Value>,
    pub state: i32,
    #[serde(rename = "stateId")]
    pub state_id: i32,
}
pub struct CollegeCharacterStateTable {
    records: Vec<CollegeCharacterState>,
}

impl CollegeCharacterStateTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<CollegeCharacterState> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[CollegeCharacterState] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, CollegeCharacterState> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
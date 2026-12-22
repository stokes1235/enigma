// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity220Deleike {
    #[serde(rename = "gameId")]
    pub game_id: i32,
    #[serde(rename = "mapBg")]
    pub map_bg: String,
    #[serde(rename = "mapJson")]
    pub map_json: String,
    #[serde(rename = "targetDesc")]
    pub target_desc: String,
}
pub struct Activity220DeleikeTable {
    records: Vec<Activity220Deleike>,
}

impl Activity220DeleikeTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity220Deleike> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity220Deleike] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity220Deleike> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
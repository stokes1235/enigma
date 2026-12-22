// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match3Item {
    pub desc: String,
    pub icon: String,
    #[serde(rename = "itemId")]
    pub item_id: i32,
    #[serde(rename = "itemType")]
    pub item_type: String,
    #[serde(rename = "maxNum")]
    pub max_num: i32,
    pub name: String,
    pub quality: i32,
}
pub struct Match3ItemTable {
    records: Vec<Match3Item>,
}

impl Match3ItemTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Match3Item> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Match3Item] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Match3Item> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match3Element {
    #[serde(rename = "beadColor")]
    pub bead_color: String,
    #[serde(rename = "elementId")]
    pub element_id: i32,
    #[serde(rename = "elementKey")]
    pub element_key: String,
    pub icon: String,
    pub name: String,
}
pub struct Match3ElementTable {
    records: Vec<Match3Element>,
}

impl Match3ElementTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Match3Element> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Match3Element] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Match3Element> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
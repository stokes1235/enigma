// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244Element {
    #[serde(rename = "elementId")]
    pub element_id: i32,
    pub icon: String,
    pub name: String,
    pub param: String,
    #[serde(rename = "type")]
    pub r#type: i32,
}
pub struct Activity244ElementTable {
    records: Vec<Activity244Element>,
}

impl Activity244ElementTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244Element> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244Element] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244Element> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
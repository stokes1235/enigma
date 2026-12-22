// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244GemDroprate {
    #[serde(rename = "bombDropRate")]
    pub bomb_drop_rate: i32,
    #[serde(rename = "boxDropRate")]
    pub box_drop_rate: String,
    #[serde(rename = "gemTemplateId")]
    pub gem_template_id: i32,
    #[serde(rename = "healDropRate")]
    pub heal_drop_rate: i32,
}
pub struct Activity244GemDroprateTable {
    records: Vec<Activity244GemDroprate>,
}

impl Activity244GemDroprateTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244GemDroprate> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244GemDroprate] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244GemDroprate> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
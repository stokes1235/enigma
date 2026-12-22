// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244MonsterBuff {
    #[serde(rename = "buffEffect")]
    pub buff_effect: String,
    #[serde(rename = "buffId")]
    pub buff_id: i32,
    #[serde(rename = "buffType")]
    pub buff_type: i32,
    #[serde(rename = "durationType")]
    pub duration_type: String,
    pub effect: String,
    pub name: String,
}
pub struct Activity244MonsterBuffTable {
    records: Vec<Activity244MonsterBuff>,
}

impl Activity244MonsterBuffTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244MonsterBuff> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244MonsterBuff] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244MonsterBuff> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
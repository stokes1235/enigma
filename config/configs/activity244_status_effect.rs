// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244StatusEffect {
    #[serde(rename = "defaultDuration")]
    pub default_duration: i32,
    pub desc: String,
    #[serde(rename = "durationType")]
    pub duration_type: String,
    #[serde(rename = "removeRule")]
    pub remove_rule: String,
    #[serde(rename = "stackRule")]
    pub stack_rule: String,
    #[serde(rename = "statusId")]
    pub status_id: i32,
    #[serde(rename = "statusKey")]
    pub status_key: String,
    #[serde(rename = "targetType")]
    pub target_type: String,
}
pub struct Activity244StatusEffectTable {
    records: Vec<Activity244StatusEffect>,
}

impl Activity244StatusEffectTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244StatusEffect> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244StatusEffect] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244StatusEffect> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244SkillEffect {
    #[serde(rename = "effectId")]
    pub effect_id: i32,
    #[serde(rename = "type")]
    pub r#type: String,
}
pub struct Activity244SkillEffectTable {
    records: Vec<Activity244SkillEffect>,
}

impl Activity244SkillEffectTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244SkillEffect> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244SkillEffect] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244SkillEffect> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
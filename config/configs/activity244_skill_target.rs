// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244SkillTarget {
    #[serde(rename = "targetId")]
    pub target_id: i32,
    #[serde(rename = "targetType")]
    pub target_type: String,
}
pub struct Activity244SkillTargetTable {
    records: Vec<Activity244SkillTarget>,
}

impl Activity244SkillTargetTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244SkillTarget> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244SkillTarget] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244SkillTarget> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
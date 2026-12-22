// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244SkillTemplate {
    #[serde(rename = "activeSkill")]
    pub active_skill: String,
    pub des: String,
    pub id: i32,
    pub name: String,
    #[serde(rename = "passiveSkill")]
    pub passive_skill: String,
}
use std::collections::HashMap;

pub struct Activity244SkillTemplateTable {
    records: Vec<Activity244SkillTemplate>,
    by_id: HashMap<i32, usize>,
}

impl Activity244SkillTemplateTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244SkillTemplate> = crate::load_rows(path)?;

        let mut by_id = HashMap::with_capacity(records.len());

        for (idx, record) in records.iter().enumerate() {
            by_id.insert(record.id, idx);
        }

        Ok(Self {
            records,
            by_id,
        })
    }

    #[inline]
    pub fn get(&self, id: i32) -> Option<&Activity244SkillTemplate> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Activity244SkillTemplate] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244SkillTemplate> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244Monster {
    pub career: i32,
    pub icon: String,
    pub id: i32,
    pub image: String,
    pub level: i32,
    pub mesh: String,
    pub name: String,
    #[serde(rename = "skillTemplate")]
    pub skill_template: i32,
    pub template: i32,
}
use std::collections::HashMap;

pub struct Activity244MonsterTable {
    records: Vec<Activity244Monster>,
    by_id: HashMap<i32, usize>,
}

impl Activity244MonsterTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244Monster> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&Activity244Monster> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Activity244Monster] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244Monster> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
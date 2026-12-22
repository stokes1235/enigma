// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244Counter {
    #[serde(rename = "attackerCareer")]
    pub attacker_career: i32,
    #[serde(rename = "defenderCareer")]
    pub defender_career: i32,
    pub desc: String,
    pub id: i32,
    pub multiplier: String,
}
use std::collections::HashMap;

pub struct Activity244CounterTable {
    records: Vec<Activity244Counter>,
    by_id: HashMap<i32, usize>,
}

impl Activity244CounterTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244Counter> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&Activity244Counter> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Activity244Counter] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244Counter> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
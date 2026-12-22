// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match3ChainMultiplier {
    #[serde(rename = "chainMax")]
    pub chain_max: i32,
    #[serde(rename = "chainMin")]
    pub chain_min: i32,
    pub desc: String,
    pub id: i32,
    pub multiplier: i32,
}
use std::collections::HashMap;

pub struct Match3ChainMultiplierTable {
    records: Vec<Match3ChainMultiplier>,
    by_id: HashMap<i32, usize>,
}

impl Match3ChainMultiplierTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Match3ChainMultiplier> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&Match3ChainMultiplier> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Match3ChainMultiplier] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Match3ChainMultiplier> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeroStoryModeV4a0Result {
    pub desc1: String,
    pub desc2: String,
    pub id: i32,
    pub score1: String,
    pub title: String,
}
use std::collections::HashMap;

pub struct HeroStoryModeV4a0ResultTable {
    records: Vec<HeroStoryModeV4a0Result>,
    by_id: HashMap<i32, usize>,
}

impl HeroStoryModeV4a0ResultTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<HeroStoryModeV4a0Result> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&HeroStoryModeV4a0Result> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[HeroStoryModeV4a0Result] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, HeroStoryModeV4a0Result> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
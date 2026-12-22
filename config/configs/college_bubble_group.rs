// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollegeBubbleGroup {
    #[serde(rename = "dailyPlayOnce")]
    pub daily_play_once: i32,
    pub id: i32,
    pub pos: String,
    #[serde(rename = "type")]
    pub r#type: i32,
    pub weight: i32,
}
use std::collections::HashMap;

pub struct CollegeBubbleGroupTable {
    records: Vec<CollegeBubbleGroup>,
    by_id: HashMap<i32, usize>,
}

impl CollegeBubbleGroupTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<CollegeBubbleGroup> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&CollegeBubbleGroup> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[CollegeBubbleGroup] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, CollegeBubbleGroup> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
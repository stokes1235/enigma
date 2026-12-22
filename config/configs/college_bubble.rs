// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollegeBubble {
    #[serde(rename = "actorId")]
    pub actor_id: i32,
    #[serde(rename = "buildingId")]
    pub building_id: i32,
    #[serde(rename = "dailyPlayOnce")]
    pub daily_play_once: i32,
    pub id: i32,
    pub text: String,
    pub weight: i32,
}
use std::collections::HashMap;

pub struct CollegeBubbleTable {
    records: Vec<CollegeBubble>,
    by_id: HashMap<i32, usize>,
}

impl CollegeBubbleTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<CollegeBubble> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&CollegeBubble> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[CollegeBubble] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, CollegeBubble> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
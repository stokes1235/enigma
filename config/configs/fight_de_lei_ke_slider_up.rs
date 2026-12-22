// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FightDeLeiKeSliderUp {
    #[serde(rename = "audioId")]
    pub audio_id: i32,
    #[serde(rename = "destroyTime")]
    pub destroy_time: f32,
    pub effect: String,
    #[serde(rename = "effectHang")]
    pub effect_hang: String,
    pub id: i32,
}
use std::collections::HashMap;

pub struct FightDeLeiKeSliderUpTable {
    records: Vec<FightDeLeiKeSliderUp>,
    by_id: HashMap<i32, usize>,
}

impl FightDeLeiKeSliderUpTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<FightDeLeiKeSliderUp> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&FightDeLeiKeSliderUp> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[FightDeLeiKeSliderUp] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, FightDeLeiKeSliderUp> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
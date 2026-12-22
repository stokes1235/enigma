// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity220SpHongnujianMonster {
    pub atk: i32,
    pub group: i32,
    pub id: i32,
    pub life: i32,
    pub monster: i32,
    #[serde(rename = "move")]
    pub r#move: String,
    pub pos: String,
    pub radius: i32,
    pub res: String,
    pub speed: i32,
    #[serde(rename = "type")]
    pub r#type: i32,
    #[serde(rename = "waveTime")]
    pub wave_time: i32,
}
use std::collections::HashMap;

pub struct Activity220SpHongnujianMonsterTable {
    records: Vec<Activity220SpHongnujianMonster>,
    by_id: HashMap<i32, usize>,
}

impl Activity220SpHongnujianMonsterTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity220SpHongnujianMonster> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&Activity220SpHongnujianMonster> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Activity220SpHongnujianMonster] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity220SpHongnujianMonster> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
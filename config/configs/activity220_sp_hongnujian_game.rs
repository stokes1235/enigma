// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity220SpHongnujianGame {
    #[serde(rename = "activityId")]
    pub activity_id: i32,
    pub id: i32,
    #[serde(rename = "isEnergy")]
    pub is_energy: i32,
    #[serde(rename = "isGravity")]
    pub is_gravity: i32,
    pub life: i32,
    #[serde(rename = "lifeShow")]
    pub life_show: i32,
    #[serde(rename = "monsterTeam")]
    pub monster_team: i32,
    pub res: String,
    pub time: i32,
    #[serde(rename = "winDesc")]
    pub win_desc: String,
    #[serde(rename = "winParam")]
    pub win_param: i32,
    #[serde(rename = "winType")]
    pub win_type: i32,
}
use std::collections::HashMap;

pub struct Activity220SpHongnujianGameTable {
    records: Vec<Activity220SpHongnujianGame>,
    by_id: HashMap<i32, usize>,
}

impl Activity220SpHongnujianGameTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity220SpHongnujianGame> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&Activity220SpHongnujianGame> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Activity220SpHongnujianGame] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity220SpHongnujianGame> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
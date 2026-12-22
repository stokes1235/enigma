// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoChessMutation {
    #[serde(rename = "activityId")]
    pub activity_id: i32,
    pub desc: String,
    pub icon: String,
    pub id: i32,
    #[serde(rename = "isOnline")]
    pub is_online: bool,
    #[serde(rename = "masterLibraryId")]
    pub master_library_id: i32,
    pub name: String,
    pub sequence: i32,
    #[serde(rename = "skillId")]
    pub skill_id: i32,
    #[serde(rename = "statusBuffId")]
    pub status_buff_id: i32,
    #[serde(rename = "statusStyle")]
    pub status_style: i32,
}
use std::collections::HashMap;

pub struct AutoChessMutationTable {
    records: Vec<AutoChessMutation>,
    by_id: HashMap<i32, usize>,
}

impl AutoChessMutationTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<AutoChessMutation> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&AutoChessMutation> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[AutoChessMutation] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, AutoChessMutation> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
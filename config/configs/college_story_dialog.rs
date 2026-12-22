// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollegeStoryDialog {
    pub desc: String,
    #[serde(rename = "effectParam")]
    pub effect_param: String,
    #[serde(rename = "effectType")]
    pub effect_type: i32,
    pub id: i32,
    pub name: String,
    pub picture: String,
    pub position: String,
    #[serde(rename = "stepId")]
    pub step_id: i32,
    #[serde(rename = "type")]
    pub r#type: i32,
}
use std::collections::HashMap;

pub struct CollegeStoryDialogTable {
    records: Vec<CollegeStoryDialog>,
    by_id: HashMap<i32, usize>,
}

impl CollegeStoryDialogTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<CollegeStoryDialog> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&CollegeStoryDialog> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[CollegeStoryDialog] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, CollegeStoryDialog> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
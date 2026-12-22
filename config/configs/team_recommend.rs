// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamRecommend {
    pub id: i32,
    pub pos1: String,
    pub pos2: String,
    pub pos3: String,
    pub pos4: String,
    #[serde(rename = "teamName")]
    pub team_name: String,
}
use std::collections::HashMap;

pub struct TeamRecommendTable {
    records: Vec<TeamRecommend>,
    by_id: HashMap<i32, usize>,
}

impl TeamRecommendTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<TeamRecommend> = crate::load_rows(path)?;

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
    pub fn get(&self, id: i32) -> Option<&TeamRecommend> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[TeamRecommend] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, TeamRecommend> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
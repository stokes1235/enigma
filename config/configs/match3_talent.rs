// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match3Talent {
    pub branch: String,
    #[serde(rename = "costItemId")]
    pub cost_item_id: String,
    pub desc: String,
    #[serde(rename = "effectParam")]
    pub effect_param: String,
    #[serde(rename = "effectType")]
    pub effect_type: String,
    #[serde(rename = "nodeId")]
    pub node_id: i32,
    #[serde(rename = "nodeIndex")]
    pub node_index: i32,
    #[serde(rename = "prevNodeId")]
    pub prev_node_id: i32,
    #[serde(rename = "unlockCondition")]
    pub unlock_condition: String,
}
pub struct Match3TalentTable {
    records: Vec<Match3Talent>,
}

impl Match3TalentTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Match3Talent> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Match3Talent] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Match3Talent> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
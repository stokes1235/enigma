// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match3SkillEffect {
    #[serde(rename = "countChain")]
    pub count_chain: i32,
    #[serde(rename = "countFever")]
    pub count_fever: i32,
    pub desc: String,
    #[serde(rename = "effectGroupId")]
    pub effect_group_id: i32,
    #[serde(rename = "effectId")]
    pub effect_id: i32,
    #[serde(rename = "effectType")]
    pub effect_type: String,
    pub param1: String,
    pub param2: String,
    #[serde(rename = "rangeType")]
    pub range_type: String,
    #[serde(rename = "targetType")]
    pub target_type: String,
}
use std::collections::HashMap;

pub struct Match3SkillEffectTable {
    records: Vec<Match3SkillEffect>,
    by_group: HashMap<i32, Vec<usize>>,
}

impl Match3SkillEffectTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Match3SkillEffect> = crate::load_rows(path)?;

        let mut by_group: HashMap<i32, Vec<usize>> = HashMap::new();

        for (idx, record) in records.iter().enumerate() {
            by_group.entry(record.effect_group_id).or_default().push(idx);
        }

        Ok(Self {
            records,
            by_group,
        })
    }

    pub fn by_group(&self, group_id: i32) -> impl Iterator<Item = &'_ Match3SkillEffect> + '_ {
        self.by_group
            .get(&group_id)
            .into_iter()
            .flat_map(|idxs| idxs.iter())
            .map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Match3SkillEffect] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Match3SkillEffect> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
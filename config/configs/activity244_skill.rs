// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244Skill {
    pub condition1: String,
    pub condition2: String,
    pub condition3: String,
    pub condition4: String,
    pub desc: String,
    pub effect1: String,
    pub effect2: String,
    pub effect3: String,
    pub effect4: String,
    #[serde(rename = "effectType")]
    pub effect_type: i32,
    #[serde(rename = "energyCost")]
    pub energy_cost: i32,
    pub name: String,
    #[serde(rename = "skillId")]
    pub skill_id: i32,
    #[serde(rename = "skillType")]
    pub skill_type: i32,
    pub targrt1: String,
    pub targrt2: String,
    pub targrt3: String,
    pub targrt4: String,
}
pub struct Activity244SkillTable {
    records: Vec<Activity244Skill>,
}

impl Activity244SkillTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244Skill> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244Skill] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244Skill> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
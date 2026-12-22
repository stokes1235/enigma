// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244CharacterSkill {
    pub condition1: String,
    pub condition2: String,
    pub condition3: String,
    pub condition4: String,
    pub desc: String,
    pub effect1: String,
    pub effect2: String,
    pub effect3: String,
    pub effect4: String,
    #[serde(rename = "effectPos")]
    pub effect_pos: String,
    #[serde(rename = "effectType")]
    pub effect_type: i32,
    #[serde(rename = "energyCost")]
    pub energy_cost: i32,
    #[serde(rename = "initialEnergy")]
    pub initial_energy: i32,
    pub name: String,
    #[serde(rename = "rangeType")]
    pub range_type: i32,
    pub rangesize: i32,
    #[serde(rename = "skillId")]
    pub skill_id: i32,
    #[serde(rename = "skillTag")]
    pub skill_tag: String,
    #[serde(rename = "skillText")]
    pub skill_text: String,
    #[serde(rename = "skillTextType")]
    pub skill_text_type: i32,
    #[serde(rename = "skillType")]
    pub skill_type: i32,
    pub target1: String,
    pub target2: String,
    pub target3: String,
    pub target4: String,
}
pub struct Activity244CharacterSkillTable {
    records: Vec<Activity244CharacterSkill>,
}

impl Activity244CharacterSkillTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244CharacterSkill> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[Activity244CharacterSkill] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244CharacterSkill> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
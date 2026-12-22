// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FightHnjHelmetSpine {
    pub effect: String,
    #[serde(rename = "hangPoint")]
    pub hang_point: String,
    pub pos: Vec<f32>,
    #[serde(rename = "resPath")]
    pub res_path: String,
    #[serde(rename = "skinId")]
    pub skin_id: i32,
}
pub struct FightHnjHelmetSpineTable {
    records: Vec<FightHnjHelmetSpine>,
}

impl FightHnjHelmetSpineTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<FightHnjHelmetSpine> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[FightHnjHelmetSpine] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, FightHnjHelmetSpine> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
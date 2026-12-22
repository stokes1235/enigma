// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FightEntitySummonedReplaceBySkin {
    #[serde(rename = "keyForEntiySummon")]
    pub key_for_entiy_summon: i32,
    #[serde(rename = "keyForEntiySummonSkinId")]
    pub key_for_entiy_summon_skin_id: i32,
    #[serde(rename = "skinId")]
    pub skin_id: i32,
}
pub struct FightEntitySummonedReplaceBySkinTable {
    records: Vec<FightEntitySummonedReplaceBySkin>,
}

impl FightEntitySummonedReplaceBySkinTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<FightEntitySummonedReplaceBySkin> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[FightEntitySummonedReplaceBySkin] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, FightEntitySummonedReplaceBySkin> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
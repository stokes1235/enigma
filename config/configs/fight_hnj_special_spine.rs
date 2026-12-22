// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FightHnjSpecialSpine {
    #[serde(rename = "bornAnim")]
    pub born_anim: String,
    #[serde(rename = "bornAnimDuration")]
    pub born_anim_duration: i32,
    #[serde(rename = "bornAudio")]
    pub born_audio: i32,
    #[serde(rename = "bornDuration")]
    pub born_duration: i32,
    #[serde(rename = "bornEffect")]
    pub born_effect: String,
    #[serde(rename = "bornPoint")]
    pub born_point: String,
    #[serde(rename = "dieAnim")]
    pub die_anim: String,
    #[serde(rename = "dieAnimDuration")]
    pub die_anim_duration: i32,
    #[serde(rename = "dieAudio")]
    pub die_audio: i32,
    #[serde(rename = "dieDuration")]
    pub die_duration: i32,
    #[serde(rename = "dieEffect")]
    pub die_effect: String,
    #[serde(rename = "diePoint")]
    pub die_point: String,
    pub effect: String,
    #[serde(rename = "hangPoint")]
    pub hang_point: String,
    pub pos: Vec<f32>,
    #[serde(rename = "resPath")]
    pub res_path: String,
    #[serde(rename = "skinId")]
    pub skin_id: i32,
}
pub struct FightHnjSpecialSpineTable {
    records: Vec<FightHnjSpecialSpine>,
}

impl FightHnjSpecialSpineTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<FightHnjSpecialSpine> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[FightHnjSpecialSpine] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, FightHnjSpecialSpine> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoChessLoseStreakReward {
    #[serde(rename = "activityId")]
    pub activity_id: i32,
    #[serde(rename = "bonusCoin")]
    pub bonus_coin: i32,
    #[serde(rename = "levelId")]
    pub level_id: i32,
    #[serde(rename = "loseStreak")]
    pub lose_streak: i32,
}
pub struct AutoChessLoseStreakRewardTable {
    records: Vec<AutoChessLoseStreakReward>,
}

impl AutoChessLoseStreakRewardTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<AutoChessLoseStreakReward> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[AutoChessLoseStreakReward] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, AutoChessLoseStreakReward> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}
//! Persistent College/Otherworld state. Every command and its pushes share one
//! transaction; the client applies delta pushes before the empty command reply.
use crate::{activity::version4 as storage, error::AppError};
use serde::{Deserialize, Serialize};
use sonettobuf::*;
use sqlx::SqlitePool;
use std::collections::{BTreeMap, HashSet};

mod actions;
mod economy;
mod grants;
mod progression;
mod state;
pub use grants::{ItemGrant, grant_item};
#[cfg(test)]
mod tests;

#[derive(Clone, Debug)]
pub enum Operation {
    Build(i32),
    BuildingSlots(i32, Vec<i32>),
    AreaSlots(i32, Vec<i32>),
    EndRound,
    Recruit,
    ConfirmRecruit { choice: i32, index: i32 },
    UpgradeCharacter(i32),
    DismissCharacter(i32),
    LockEntry { uid: i32, index: i32, locked: bool },
    Refine(i32),
    ConfirmRefine(i32),
    ActivateStory(i32),
    ClaimMilestones,
    ReadCharacterState(i32),
    ClientData(String),
    EventOption { event: i32, option: i32 },
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Progress {
    produced: BTreeMap<i32, i32>,
    recruit_cursor: usize,
    entry_cursor: usize,
    activity_remainder: i32,
}

/// Flattening preserves the old Scene-only save format and all player progress.
#[derive(Default, Serialize, Deserialize)]
struct Save {
    #[serde(flatten)]
    scene: CollegeScene,
    #[serde(default, rename = "collegeRuntime")]
    progress: Progress,
}

pub struct Update {
    pub pushes: CollegePushs,
    pub rewards: crate::reward::AppliedRewards,
    pub material_changes: Vec<(u32, u32, i32)>,
}

pub async fn info(db: &SqlitePool, user: i64) -> Result<CollegeSceneInfoReply, AppError> {
    let mut tx = db.begin().await?;
    let mut save: Save = storage::load(&mut tx, user, 0, storage::COLLEGE).await?;
    state::prepare(&mut save)?;
    storage::save(&mut tx, user, 0, storage::COLLEGE, &save).await?;
    tx.commit().await?;
    Ok(CollegeSceneInfoReply {
        scene: Some(save.scene),
    })
}

pub async fn operate(db: &SqlitePool, user: i64, op: Operation) -> Result<Update, AppError> {
    let mut tx = db.begin().await?;
    let mut save: Save = storage::load(&mut tx, user, 0, storage::COLLEGE).await?;
    state::prepare(&mut save)?;
    let before = save.scene.clone();
    let preferences_only = matches!(
        &op,
        Operation::ClientData(_) | Operation::ReadCharacterState(_)
    );
    let reward_ids = actions::apply(&mut save, op)?;
    if !preferences_only {
        progression::refresh(&mut save)?;
    }
    economy::refresh_attributes(&mut save)?;
    let pushes = state::diff(&before, &save.scene);
    let mut set = crate::reward::RewardSet::default();
    for reward in reward_ids {
        set.extend(crate::reward::parse_reward_id(reward));
    }
    let material_changes = set.material_changes();
    let rewards = crate::reward::RewardManager::new(user)
        .apply_in_transaction(&mut tx, db, set)
        .await?;
    storage::save(&mut tx, user, 0, storage::COLLEGE, &save).await?;
    tx.commit().await?;
    Ok(Update {
        pushes,
        rewards,
        material_changes,
    })
}

fn building_level(
    id: i32,
    level: i32,
) -> Result<&'static config::college_building_level::CollegeBuildingLevel, AppError> {
    // Generated get(id) cannot select a level: this table has composite keys.
    config::configs::get()
        .college_building_level
        .iter()
        .find(|r| r.id == id && r.level == level)
        .ok_or(AppError::InvalidRequest)
}

fn growth(
    id: i32,
    level: i32,
) -> Result<&'static config::college_actor_growth::CollegeActorGrowth, AppError> {
    config::configs::get()
        .college_actor_growth
        .iter()
        .find(|r| r.id == id && r.level == level)
        .ok_or(AppError::InvalidRequest)
}

fn constant(id: i32) -> Result<&'static str, AppError> {
    config::configs::get()
        .college_const
        .get(id)
        .map(|r| r.value.as_str())
        .ok_or(AppError::InvalidRequest)
}

/// Convert completed-stage Activity consumption into College turn currency in
/// the same transaction. Reopening the College obtains the updated bag.
pub async fn record_activity_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user: i64,
    activity: i32,
) -> Result<(), AppError> {
    if activity <= 0 {
        return Ok(());
    }
    let exists: bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_activity_state WHERE user_id=? AND activity_id=0 AND kind=? AND entry_id=0)")
        .bind(user).bind(storage::COLLEGE).fetch_one(&mut **tx).await?;
    if !exists {
        return Ok(());
    }
    let mut save: Save = storage::load(tx, user, 0, storage::COLLEGE).await?;
    state::prepare(&mut save)?;
    let rate: i32 = constant(3)?.parse().map_err(|_| AppError::InvalidRequest)?;
    if rate <= 0 {
        return Err(AppError::InvalidRequest);
    }
    let total = save
        .progress
        .activity_remainder
        .checked_add(activity)
        .ok_or(AppError::InvalidRequest)?;
    let power: i32 = constant(13)?
        .parse()
        .map_err(|_| AppError::InvalidRequest)?;
    economy::add(&mut save, power, total / rate)?;
    save.progress.activity_remainder = total % rate;
    storage::save(tx, user, 0, storage::COLLEGE, &save).await
}

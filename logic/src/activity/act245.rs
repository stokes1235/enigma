use super::version4;
use crate::{error::AppError, reward};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sonettobuf::{Act245GetInfoReply, Act245SummonReply, Act245SummonedInfo};
use sqlx::SqlitePool;
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    rewards: BTreeMap<i32, i32>,
    tickets_issued: i32,
    last_day: i64,
}

pub struct Draw {
    pub reply: Act245SummonReply,
    pub rewards: reward::AppliedRewards,
    pub material_changes: Vec<(u32, u32, i32)>,
    pub consumed: reward::ConsumedRewards,
}

pub async fn info(
    db: &SqlitePool,
    user: i64,
    activity: i32,
) -> Result<
    (
        Act245GetInfoReply,
        reward::AppliedRewards,
        Vec<(u32, u32, i32)>,
    ),
    AppError,
> {
    info_at(db, user, activity, common::time::ServerTime::now_ms()).await
}

async fn info_at(
    db: &SqlitePool,
    user: i64,
    activity: i32,
    now: i64,
) -> Result<
    (
        Act245GetInfoReply,
        reward::AppliedRewards,
        Vec<(u32, u32, i32)>,
    ),
    AppError,
> {
    version4::validate(activity, 245, now)?;
    let cfg = config::configs::get()
        .activity245
        .iter()
        .find(|r| r.activity_id == activity)
        .ok_or(AppError::InvalidRequest)?;
    let mut tx = db.begin().await?;
    let mut state: State = version4::load(&mut tx, user, activity, version4::LOTTERY).await?;
    let day =
        (now + common::time::ServerTime::server_utc_offset_ms() - 5 * 3600000).div_euclid(86400000);
    let amount = if state.tickets_issued == 0 {
        cfg.first_ticket
    } else if state.last_day < day {
        cfg.daily_ticket
    } else {
        0
    };
    let amount = amount
        .min((cfg.ticket_limit - state.tickets_issued).max(0))
        .max(0);
    let set = reward::RewardSet {
        currencies: if amount > 0 {
            vec![(cfg.ticket_id, amount)]
        } else {
            Vec::new()
        },
        ..Default::default()
    };
    let changes = set.material_changes();
    let applied = reward::RewardManager::new(user)
        .apply_in_transaction(&mut tx, db, set)
        .await?;
    state.tickets_issued += amount;
    state.last_day = day;
    version4::save(&mut tx, user, activity, version4::LOTTERY, &state).await?;
    tx.commit().await?;
    Ok((
        Act245GetInfoReply {
            activity_id: Some(activity),
            summoned_infos: state
                .rewards
                .into_iter()
                .map(|(id, count)| Act245SummonedInfo {
                    reward_id: Some(id),
                    summoned_count: Some(count),
                })
                .collect(),
        },
        applied,
        changes,
    ))
}

pub async fn summon(
    db: &SqlitePool,
    user: i64,
    activity: i32,
    count: i32,
) -> Result<Draw, AppError> {
    summon_at(
        db,
        user,
        activity,
        count,
        common::time::ServerTime::now_ms(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn version4_lottery_persists_tickets_limits_and_first_big_prize() {
        let db = version4::test_pool().await;
        let now = 1_797_501_600_000;
        let (_, _, changes) = info_at(&db, 1, 14021, now).await.unwrap();
        assert_eq!(changes, vec![(2, 4002, 5)]);
        assert!(info_at(&db, 1, 14021, now).await.unwrap().2.is_empty());
        assert!(summon_at(&db, 1, 14021, 6, now).await.is_err());
        assert!(
            info_at(&db, 1, 14021, now)
                .await
                .unwrap()
                .0
                .summoned_infos
                .is_empty()
        );
        let mut ids = summon_at(&db, 1, 14021, 5, now)
            .await
            .unwrap()
            .reply
            .reward_ids;
        for day in 1..=11 {
            let now = now + day * 86_400_000;
            info_at(&db, 1, 14021, now).await.unwrap();
            ids.extend(
                summon_at(&db, 1, 14021, 1, now)
                    .await
                    .unwrap()
                    .reply
                    .reward_ids,
            );
        }
        assert_eq!(ids.len(), 16);
        let tables = config::configs::get();
        assert_eq!(
            ids.iter()
                .find(|&&id| tables.activity245_turntable.get(id).unwrap().is_big_reward != 0),
            Some(&101)
        );
        for row in tables
            .activity245_turntable
            .iter()
            .filter(|r| r.activity_id == 14021)
        {
            assert_eq!(
                ids.iter().filter(|&&id| id == row.id).count(),
                row.available_time as usize
            );
        }
        let (saved, _, changes) = info_at(&db, 1, 14021, now + 12 * 86_400_000).await.unwrap();
        assert!(changes.is_empty());
        assert_eq!(
            saved
                .summoned_infos
                .iter()
                .map(|r| r.summoned_count.unwrap())
                .sum::<i32>(),
            16
        );
        assert!(
            summon_at(&db, 1, 14021, 1, now + 12 * 86_400_000)
                .await
                .is_err()
        );
        assert!(info_at(&db, 1, 14021, 1_801_130_399_001).await.is_err());
    }
}

async fn summon_at(
    db: &SqlitePool,
    user: i64,
    activity: i32,
    count: i32,
    now: i64,
) -> Result<Draw, AppError> {
    version4::validate(activity, 245, now)?;
    let tables = config::configs::get();
    let cfg = tables
        .activity245
        .iter()
        .find(|r| r.activity_id == activity)
        .ok_or(AppError::InvalidRequest)?;
    if !(1..=cfg.ticket_limit).contains(&count) {
        return Err(AppError::InvalidRequest);
    }
    let mut tx = db.begin().await?;
    let mut state: State = version4::load(&mut tx, user, activity, version4::LOTTERY).await?;
    let mut ids = Vec::new();
    let mut set = reward::RewardSet::default();
    for _ in 0..count {
        let candidates: Vec<_> = tables
            .activity245_turntable
            .iter()
            .filter(|r| {
                r.activity_id == activity
                    && state.rewards.get(&r.id).copied().unwrap_or_default() < r.available_time
            })
            .collect();
        let total: i32 = candidates.iter().map(|r| r.weight.max(0)).sum();
        if total <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut roll = rand::rng().random_range(0..total);
        let mut selected = *candidates.last().ok_or(AppError::InvalidRequest)?;
        for row in &candidates {
            if roll < row.weight {
                selected = row;
                break;
            }
            roll -= row.weight.max(0);
        }
        // The first big prize is the configured designated big prize.
        let already_big = tables.activity245_turntable.iter().any(|r| {
            r.activity_id == activity
                && r.is_big_reward != 0
                && state.rewards.get(&r.id).copied().unwrap_or(0) > 0
        });
        if selected.is_big_reward != 0 && !already_big {
            selected = candidates
                .iter()
                .copied()
                .find(|r| r.is_first_big_reward != 0)
                .ok_or(AppError::InvalidRequest)?;
        }
        *state.rewards.entry(selected.id).or_default() += 1;
        ids.push(selected.id);
        set.extend(reward::parse(&selected.reward));
    }
    let cost = reward::RewardSet {
        currencies: vec![(
            cfg.ticket_id,
            cfg.cost
                .checked_mul(count)
                .ok_or(AppError::InvalidRequest)?,
        )],
        ..Default::default()
    };
    let consumed = reward::RewardManager::new(user)
        .consume(&mut tx, &cost)
        .await?;
    let material_changes = set.material_changes();
    let rewards = reward::RewardManager::new(user)
        .apply_in_transaction(&mut tx, db, set)
        .await?;
    version4::save(&mut tx, user, activity, version4::LOTTERY, &state).await?;
    tx.commit().await?;
    Ok(Draw {
        reply: Act245SummonReply {
            activity_id: Some(activity),
            reward_ids: ids,
        },
        rewards,
        material_changes,
        consumed,
    })
}

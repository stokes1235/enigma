use super::version4;
use crate::{error::AppError, reward};
use rand::{Rng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use sonettobuf::{Act246CardInfo, Act246OpenedBlock, Act246ScratchReply, GetAct246InfoReply};
use sqlx::SqlitePool;
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Card {
    layout: Vec<Act246OpenedBlock>,
    opened: Vec<i32>,
    unlocked: bool,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    cards: BTreeMap<i32, Card>,
}

fn initialize(state: &mut State, activity: i32) -> Result<(), AppError> {
    let tables = config::configs::get();
    let mut cards: Vec<_> = tables
        .activity246
        .iter()
        .filter(|r| r.activity_id == activity)
        .map(|r| r.card_id)
        .collect();
    cards.sort_unstable();
    for (position, id) in cards.into_iter().enumerate() {
        if state.cards.contains_key(&id) {
            continue;
        }
        let cfg = tables
            .activity246_card
            .iter()
            .find(|r| r.card_id == id)
            .ok_or(AppError::InvalidRequest)?;
        let mut rng = rand::rng();
        let mut cells: Vec<i32> = (0..cfg.row * cfg.column).collect();
        let mut blocks = Vec::new();
        let mut single = Vec::new();
        for part in cfg.reward.split('|') {
            let (id, count) = part.split_once('#').ok_or(AppError::InvalidRequest)?;
            let id = id.parse::<i32>().map_err(|_| AppError::InvalidRequest)?;
            let count = count.parse::<i32>().map_err(|_| AppError::InvalidRequest)?;
            let row = tables
                .activity246_reward
                .iter()
                .find(|r| r.reward_id == id)
                .ok_or(AppError::InvalidRequest)?;
            for _ in 0..count {
                if row.area == 1 {
                    single.push(id);
                    continue;
                }
                if row.area != 4 || cfg.row < 2 || cfg.column < 2 {
                    return Err(AppError::InvalidRequest);
                }
                let candidates: Vec<_> = cells
                    .iter()
                    .copied()
                    .filter(|i| {
                        i % cfg.column < cfg.column - 1
                            && i / cfg.column < cfg.row - 1
                            && [*i, *i + 1, *i + cfg.column, *i + cfg.column + 1]
                                .iter()
                                .all(|c| cells.contains(c))
                    })
                    .collect();
                if candidates.is_empty() {
                    return Err(AppError::InvalidRequest);
                }
                let top = candidates[rng.random_range(0..candidates.len())];
                cells.retain(|i| {
                    ![top, top + 1, top + cfg.column, top + cfg.column + 1].contains(i)
                });
                blocks.push(Act246OpenedBlock {
                    reward_id: Some(id),
                    top_left_index: Some(top),
                    bottom_right_index: Some(top + cfg.column + 1),
                });
            }
        }
        if single.len() != cells.len() {
            return Err(AppError::InvalidRequest);
        }
        single.shuffle(&mut rng);
        blocks.extend(
            cells
                .into_iter()
                .zip(single)
                .map(|(index, id)| Act246OpenedBlock {
                    reward_id: Some(id),
                    top_left_index: Some(index),
                    bottom_right_index: Some(index),
                }),
        );
        state.cards.insert(
            id,
            Card {
                layout: blocks,
                opened: Vec::new(),
                unlocked: position == 0,
            },
        );
    }
    Ok(())
}

fn card_info(id: i32, card: &Card) -> Act246CardInfo {
    Act246CardInfo {
        card_id: Some(id),
        unlocked: Some(card.unlocked),
        opened_blocks: card
            .layout
            .iter()
            .filter(|b| card.opened.contains(&b.top_left_index.unwrap_or(-1)))
            .copied()
            .collect(),
    }
}

pub async fn info(
    db: &SqlitePool,
    user: i64,
    activity: i32,
) -> Result<GetAct246InfoReply, AppError> {
    version4::validate(activity, 246, common::time::ServerTime::now_ms())?;
    let mut tx = db.begin().await?;
    let mut state: State = version4::load(&mut tx, user, activity, version4::SCRATCH).await?;
    initialize(&mut state, activity)?;
    version4::save(&mut tx, user, activity, version4::SCRATCH, &state).await?;
    tx.commit().await?;
    Ok(GetAct246InfoReply {
        activity_id: Some(activity),
        card_infos: state
            .cards
            .iter()
            .map(|(&id, card)| card_info(id, card))
            .collect(),
    })
}

pub struct Scratch {
    pub reply: Act246ScratchReply,
    pub rewards: reward::AppliedRewards,
    pub material_changes: Vec<(u32, u32, i32)>,
    pub consumed: reward::ConsumedRewards,
}

pub async fn scratch(
    db: &SqlitePool,
    user: i64,
    activity: i32,
    card_id: i32,
    index: i32,
) -> Result<Scratch, AppError> {
    scratch_at(
        db,
        user,
        activity,
        card_id,
        index,
        common::time::ServerTime::now_ms(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn version4_scratch_grid_survives_reload_and_cannot_pay_twice() {
        let db = version4::test_pool().await;
        let mut tx = db.begin().await.unwrap();
        let mut state: State = version4::load(&mut tx, 1, 14023, version4::SCRATCH)
            .await
            .unwrap();
        initialize(&mut state, 14023).unwrap();
        let card = state.cards.get(&1).unwrap();
        let mut cells = std::collections::BTreeSet::new();
        for b in &card.layout {
            let top = b.top_left_index.unwrap();
            let end = b.bottom_right_index.unwrap();
            for r in top / 6..=end / 6 {
                for c in top % 6..=end % 6 {
                    assert!(cells.insert(r * 6 + c));
                }
            }
        }
        assert_eq!(cells.len(), 36);
        let index = card
            .layout
            .iter()
            .find(|b| b.reward_id == Some(1010))
            .unwrap()
            .top_left_index
            .unwrap();
        version4::save(&mut tx, 1, 14023, version4::SCRATCH, &state)
            .await
            .unwrap();
        database::db::game::currencies::add_currency_in_transaction(&mut tx, 1, 4003, 1, 0)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let now = super::super::schedule::get(14023).unwrap().start_time as i64;
        let result = scratch_at(&db, 1, 14023, 1, index, now).await.unwrap();
        assert_eq!(result.reply.reward_id, Some(1010));
        assert_eq!(result.reply.card.unwrap().opened_blocks.len(), 1);
        assert!(scratch_at(&db, 1, 14023, 1, index, now).await.is_err());
        let mut tx = db.begin().await.unwrap();
        let state: State = version4::load(&mut tx, 1, 14023, version4::SCRATCH)
            .await
            .unwrap();
        assert_eq!(state.cards[&1].opened, vec![index]);
        assert!(!state.cards[&2].unlocked);
        tx.commit().await.unwrap();
    }
}

async fn scratch_at(
    db: &SqlitePool,
    user: i64,
    activity: i32,
    card_id: i32,
    index: i32,
    now: i64,
) -> Result<Scratch, AppError> {
    version4::validate(activity, 246, now)?;
    let tables = config::configs::get();
    let cfg = tables
        .activity246
        .iter()
        .find(|r| r.activity_id == activity && r.card_id == card_id)
        .ok_or(AppError::InvalidRequest)?;
    let grid = tables
        .activity246_card
        .iter()
        .find(|r| r.card_id == card_id)
        .ok_or(AppError::InvalidRequest)?;
    if !(0..grid.row * grid.column).contains(&index) {
        return Err(AppError::InvalidRequest);
    }
    let mut tx = db.begin().await?;
    let mut state: State = version4::load(&mut tx, user, activity, version4::SCRATCH).await?;
    initialize(&mut state, activity)?;
    let card = state
        .cards
        .get_mut(&card_id)
        .filter(|c| c.unlocked)
        .ok_or(AppError::InvalidRequest)?;
    let block = card
        .layout
        .iter()
        .find(|b| {
            let first = b.top_left_index.unwrap_or(-1);
            let last = b.bottom_right_index.unwrap_or(-1);
            first / grid.column <= index / grid.column
                && index / grid.column <= last / grid.column
                && first % grid.column <= index % grid.column
                && index % grid.column <= last % grid.column
        })
        .ok_or(AppError::InvalidRequest)?;
    let top = block.top_left_index.ok_or(AppError::InvalidRequest)?;
    if card.opened.contains(&top) {
        return Err(AppError::InvalidRequest);
    }
    let reward_id = block.reward_id.ok_or(AppError::InvalidRequest)?;
    let reward_cfg = tables
        .activity246_reward
        .iter()
        .find(|r| r.reward_id == reward_id)
        .ok_or(AppError::InvalidRequest)?;
    let mut set = reward::parse(&reward_cfg.reward);
    card.opened.push(top);
    let complete = card.opened.len() == card.layout.len();
    if complete {
        set.extend(reward::parse(&grid.final_reward));
    }
    let info = card_info(card_id, card);
    let mut unlocked = None;
    if complete {
        if let Some((&id, next)) = state.cards.range_mut(card_id + 1..).next() {
            if !next.unlocked {
                next.unlocked = true;
                unlocked = Some(id);
            }
        }
    }
    let consumed = reward::RewardManager::new(user)
        .consume(&mut tx, &reward::parse(&cfg.cost))
        .await?;
    let material_changes = set.material_changes();
    let rewards = reward::RewardManager::new(user)
        .apply_in_transaction(&mut tx, db, set)
        .await?;
    version4::save(&mut tx, user, activity, version4::SCRATCH, &state).await?;
    tx.commit().await?;
    Ok(Scratch {
        reply: Act246ScratchReply {
            activity_id: Some(activity),
            card_id: Some(card_id),
            card: Some(info),
            reward_id: Some(reward_id),
            unlocked_card_id: unlocked,
        },
        rewards,
        material_changes,
        consumed,
    })
}

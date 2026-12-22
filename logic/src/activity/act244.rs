use super::version4;
use crate::{error::AppError, reward};
use serde::{Deserialize, Serialize};
use sonettobuf::*;
use sqlx::SqlitePool;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    heroes: BTreeMap<i32, i32>,
    items: BTreeMap<i32, i32>,
    talents: BTreeSet<i32>,
    teams: BTreeMap<i32, Vec<i32>>,
    team: i32,
    episodes: BTreeMap<i32, Act244EpisodeNo>,
    scores: BTreeMap<i32, i32>,
    star_bonus: i32,
    challenge_bonus: i32,
    started: Option<i32>,
}

fn update_heroes(state: &mut State) {
    for row in config::configs::get()
        .activity244_character
        .iter()
        .filter(|r| r.is_trial == 0)
    {
        let unlocked = row.unlock_type.is_empty()
            || row
                .unlock_type
                .parse::<i32>()
                .ok()
                .and_then(|id| state.episodes.get(&id))
                .is_some_and(|e| e.is_pass == Some(true));
        if unlocked {
            state.heroes.entry(row.character_id).or_insert(1);
        }
    }
    if state.team == 0 {
        state.team = 1;
    }
}

fn stars(state: &State) -> i32 {
    state.episodes.values().map(|e| e.stars.len() as i32).sum()
}
fn chapter_unlocked(state: &State, chapter: i32) -> bool {
    let Some(row) = config::configs::get().activity244_chapter.get(chapter) else {
        return false;
    };
    row.unlock.split('|').filter(|p| !p.is_empty()).all(|part| {
        let Some((kind, value)) = part.split_once('#') else {
            return false;
        };
        let Ok(value) = value.parse::<i32>() else {
            return false;
        };
        match kind {
            "star" => stars(state) >= value,
            "episode" => state
                .episodes
                .get(&value)
                .is_some_and(|e| e.is_pass == Some(true)),
            _ => false,
        }
    })
}

fn to_info(activity: i32, state: &State) -> GetAct244InfoReply {
    let tables = config::configs::get();
    let challenge_episodes: Vec<_> = tables
        .activity244_episode
        .iter()
        .filter(|r| {
            tables
                .activity244_chapter
                .get(r.chapter_id)
                .is_some_and(|c| c.level_type == 2)
        })
        .map(|r| Act244ChallengeEpisodeNo {
            episode_id: Some(r.id),
            max_score: Some(state.scores.get(&r.id).copied().unwrap_or(0)),
            next_round_time: Some(0),
            is_unlock: Some(chapter_unlocked(state, r.chapter_id)),
        })
        .collect();
    GetAct244InfoReply {
        activity_id: Some(activity),
        heros: state
            .heroes
            .iter()
            .map(|(&id, &level)| Act244HeroNo {
                hero_id: Some(id),
                level: Some(level),
            })
            .collect(),
        items: state
            .items
            .iter()
            .map(|(&id, &num)| Act244ItemNo {
                item_id: Some(id),
                num: Some(num),
            })
            .collect(),
        talents: state
            .talents
            .iter()
            .map(|&id| Act244TalentNo {
                talent_id: Some(id),
            })
            .collect(),
        teams: (1..=3)
            .map(|i| Act244TeamNo {
                index: Some(i),
                hero_id: state.teams.get(&i).cloned().unwrap_or_default(),
            })
            .collect(),
        team_index: Some(state.team),
        received_bonus_id: Some(state.star_bonus),
        episodes: tables
            .activity244_episode
            .iter()
            .filter(|r| {
                tables
                    .activity244_chapter
                    .get(r.chapter_id)
                    .is_some_and(|c| c.level_type == 1)
            })
            .map(|r| {
                state
                    .episodes
                    .get(&r.id)
                    .cloned()
                    .unwrap_or(Act244EpisodeNo {
                        episode_id: Some(r.id),
                        stars: Vec::new(),
                        is_pass: Some(false),
                    })
            })
            .collect(),
        challenge: Some(Act244ChallengeNo {
            curr_episode_ids: challenge_episodes
                .iter()
                .filter_map(|e| e.episode_id)
                .collect(),
            challenge_episodes,
            total_score: Some(state.scores.values().map(|&s| i64::from(s)).sum()),
            received_bonus_id: Some(state.challenge_bonus),
        }),
    }
}

pub async fn info(
    db: &SqlitePool,
    user: i64,
    activity: i32,
) -> Result<GetAct244InfoReply, AppError> {
    version4::validate(activity, 244, common::time::ServerTime::now_ms())?;
    let mut tx = db.begin().await?;
    let mut state: State = version4::load(&mut tx, user, activity, version4::MATCH3).await?;
    update_heroes(&mut state);
    version4::save(&mut tx, user, activity, version4::MATCH3, &state).await?;
    tx.commit().await?;
    Ok(to_info(activity, &state))
}

pub enum Operation {
    Start(i32),
    Settle(Act244SettleEpisodeRequest),
    Team(i32, Vec<i32>),
    TeamIndex(i32),
    Upgrade(i32),
    Talent(i32),
    Reset(i32),
    StarBonus,
    ChallengeBonus,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn version4_match3_checks_sequence_and_keeps_progress() {
        let db = version4::test_pool().await;
        let now = 1_797_501_600_000;
        assert!(
            update_at(&db, 1, 14012, Operation::Start(14010102), now)
                .await
                .is_err()
        );
        update_at(&db, 1, 14012, Operation::Start(14010101), now)
            .await
            .unwrap();
        let request = Act244SettleEpisodeRequest {
            activity_id: Some(14012),
            episode_id: Some(14010101),
            is_pass: Some(true),
            stars: vec![1, 2, 3],
            score: Some(100),
        };
        let result = update_at(&db, 1, 14012, Operation::Settle(request.clone()), now)
            .await
            .unwrap();
        assert!(
            result
                .info
                .episodes
                .iter()
                .any(|e| e.episode_id == Some(14010101) && e.stars == [1, 2, 3])
        );
        assert_eq!(
            result
                .info
                .items
                .iter()
                .find(|i| i.item_id == Some(410002))
                .unwrap()
                .num,
            Some(5)
        );
        assert!(
            update_at(&db, 1, 14012, Operation::Settle(request), now)
                .await
                .is_err()
        );
        update_at(&db, 1, 14012, Operation::Start(14010102), now)
            .await
            .unwrap();
        let mut tx = db.begin().await.unwrap();
        let saved: State = version4::load(&mut tx, 1, 14012, version4::MATCH3)
            .await
            .unwrap();
        assert_eq!(saved.started, Some(14010102));
        assert!(saved.episodes[&14010101].is_pass.unwrap());
        tx.commit().await.unwrap();
    }
}
pub struct Update {
    pub info: GetAct244InfoReply,
    pub rewards: reward::AppliedRewards,
    pub material_changes: Vec<(u32, u32, i32)>,
}

fn internal_items(state: &mut State, value: &str, spending: bool) -> Result<(), AppError> {
    for part in value.split('|').filter(|p| !p.is_empty()) {
        let Some((id, amount)) = part.split_once('#') else {
            return Err(AppError::InvalidRequest);
        };
        let id = id.parse::<i32>().map_err(|_| AppError::InvalidRequest)?;
        let amount = amount
            .parse::<i32>()
            .map_err(|_| AppError::InvalidRequest)?;
        if amount < 0 {
            return Err(AppError::InvalidRequest);
        }
        let current = state.items.entry(id).or_default();
        if spending && *current < amount {
            return Err(AppError::InvalidRequest);
        }
        *current = if spending {
            *current - amount
        } else {
            current
                .checked_add(amount)
                .ok_or(AppError::InvalidRequest)?
        };
    }
    Ok(())
}

pub async fn update(
    db: &SqlitePool,
    user: i64,
    activity: i32,
    op: Operation,
) -> Result<Update, AppError> {
    update_at(db, user, activity, op, common::time::ServerTime::now_ms()).await
}

async fn update_at(
    db: &SqlitePool,
    user: i64,
    activity: i32,
    op: Operation,
    now: i64,
) -> Result<Update, AppError> {
    version4::validate(activity, 244, now)?;
    let tables = config::configs::get();
    let mut tx = db.begin().await?;
    let mut state: State = version4::load(&mut tx, user, activity, version4::MATCH3).await?;
    update_heroes(&mut state);
    let mut set = reward::RewardSet::default();
    match op {
        Operation::Start(id) => {
            let row = tables
                .activity244_episode
                .get(id)
                .ok_or(AppError::InvalidRequest)?;
            if !chapter_unlocked(&state, row.chapter_id)
                || (row.pre_episode > 0
                    && !state
                        .episodes
                        .get(&row.pre_episode)
                        .is_some_and(|e| e.is_pass == Some(true)))
            {
                return Err(AppError::InvalidRequest);
            }
            let level = tables
                .activity244_episode_level
                .iter()
                .find(|r| r.match_level_id == row.match_level_id)
                .ok_or(AppError::InvalidRequest)?;
            if level.use_temp == 0
                && state
                    .teams
                    .get(&state.team)
                    .is_none_or(|team| team.is_empty())
            {
                return Err(AppError::InvalidRequest);
            }
            state.started = Some(id);
        }
        Operation::Settle(msg) => {
            let id = msg.episode_id.ok_or(AppError::InvalidRequest)?;
            if state.started != Some(id)
                || msg.stars.len() > 3
                || msg.stars.iter().any(|s| !(1..=3).contains(s))
                || msg.score.unwrap_or(0) < 0
            {
                return Err(AppError::InvalidRequest);
            }
            let row = tables
                .activity244_episode
                .get(id)
                .ok_or(AppError::InvalidRequest)?;
            let pass = msg.is_pass.unwrap_or(false);
            let first = pass
                && !state
                    .episodes
                    .get(&id)
                    .is_some_and(|e| e.is_pass == Some(true));
            if pass {
                let mut achieved = state
                    .episodes
                    .get(&id)
                    .map(|e| e.stars.clone())
                    .unwrap_or_default();
                achieved.extend(msg.stars);
                achieved.sort_unstable();
                achieved.dedup();
                if !achieved.contains(&1) {
                    achieved.insert(0, 1)
                }
                state.episodes.insert(
                    id,
                    Act244EpisodeNo {
                        episode_id: Some(id),
                        stars: achieved,
                        is_pass: Some(true),
                    },
                );
                internal_items(&mut state, &row.bonus, false)?;
                if first {
                    internal_items(&mut state, &row.first_bonus, false)?;
                }
            }
            if tables
                .activity244_chapter
                .get(row.chapter_id)
                .is_some_and(|c| c.level_type == 2)
            {
                let score = msg.score.unwrap_or(0).min(1_999_999_999);
                state
                    .scores
                    .entry(id)
                    .and_modify(|best| *best = (*best).max(score))
                    .or_insert(score);
            }
            state.started = None;
            update_heroes(&mut state);
        }
        Operation::Team(index, ids) => {
            if !(1..=3).contains(&index)
                || ids.len() > 4
                || ids.iter().any(|id| !state.heroes.contains_key(id))
                || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
            {
                return Err(AppError::InvalidRequest);
            }
            state.teams.insert(index, ids);
        }
        Operation::TeamIndex(index) => {
            if !(1..=3).contains(&index) {
                return Err(AppError::InvalidRequest);
            }
            state.team = index;
        }
        Operation::Upgrade(id) => {
            let level = state
                .heroes
                .get(&id)
                .copied()
                .ok_or(AppError::InvalidRequest)?;
            let hero = tables
                .activity244_character
                .iter()
                .find(|r| r.character_id == id)
                .ok_or(AppError::InvalidRequest)?;
            let current = tables
                .activity244_character_level
                .iter()
                .find(|r| r.level_tpl_id == hero.level_tpl_id && r.level == level)
                .ok_or(AppError::InvalidRequest)?;
            if !tables
                .activity244_character_level
                .iter()
                .any(|r| r.level_tpl_id == hero.level_tpl_id && r.level == level + 1)
            {
                return Err(AppError::InvalidRequest);
            }
            internal_items(&mut state, &current.need_item, true)?;
            state.heroes.insert(id, level + 1);
        }
        Operation::Talent(id) => {
            let node = tables
                .activity244_talent
                .iter()
                .find(|r| r.node_id == id)
                .ok_or(AppError::InvalidRequest)?;
            if state.talents.contains(&id)
                || (node.prev_node_id > 0 && !state.talents.contains(&node.prev_node_id))
            {
                return Err(AppError::InvalidRequest);
            }
            internal_items(&mut state, &node.cost_item_id, true)?;
            state.talents.insert(id);
        }
        Operation::Reset(branch) => {
            if !tables
                .activity244_talent_branch
                .iter()
                .any(|r| r.id == branch)
            {
                return Err(AppError::InvalidRequest);
            }
            for row in tables
                .activity244_talent
                .iter()
                .filter(|r| r.branch == branch)
            {
                if state.talents.remove(&row.node_id) {
                    internal_items(&mut state, &row.cost_item_id, false)?;
                }
            }
        }
        Operation::StarBonus => {
            let mut rows: Vec<_> = tables
                .activity244_star_reward
                .iter()
                .filter(|r| {
                    r.activity_id == activity && r.id > state.star_bonus && r.star <= stars(&state)
                })
                .collect();
            rows.sort_by_key(|r| r.id);
            if rows.is_empty() {
                return Err(AppError::InvalidRequest);
            }
            for row in rows {
                set.extend(reward::parse_reward_id(row.reward_id));
                state.star_bonus = row.id;
            }
        }
        Operation::ChallengeBonus => {
            let total: i64 = state.scores.values().map(|&v| i64::from(v)).sum();
            let mut rows: Vec<_> = tables
                .activity244_challenge_reward
                .iter()
                .filter(|r| {
                    r.activity_id == activity
                        && r.id > state.challenge_bonus
                        && i64::from(r.score) <= total
                })
                .collect();
            rows.sort_by_key(|r| r.id);
            if rows.is_empty() {
                return Err(AppError::InvalidRequest);
            }
            for row in rows {
                set.extend(reward::parse_reward_id(row.reward_id));
                state.challenge_bonus = row.id;
            }
        }
    }
    let material_changes = set.material_changes();
    let rewards = reward::RewardManager::new(user)
        .apply_in_transaction(&mut tx, db, set)
        .await?;
    version4::save(&mut tx, user, activity, version4::MATCH3, &state).await?;
    tx.commit().await?;
    Ok(Update {
        info: to_info(activity, &state),
        rewards,
        material_changes,
    })
}

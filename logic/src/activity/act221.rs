use super::*;
use rand::Rng;
use rand::prelude::IndexedRandom;
use sonettobuf::{
    Act221HeroInfo, Act221Info, Act221SelectReply, Act221SummonReply, Get221InfoReply,
};

const SUMMON_COUNT: usize = 10;
const STATE_KIND: i32 = 29;

#[derive(Deserialize)]
struct SimulationCatalog {
    activities: Vec<config::activity221::Activity221>,
    pools: Vec<config::summon::Summon>,
}

// Simulation banners need their configured candidate lists, not a live paid
// banner or its pity/cost rules. Keep the matching metadata for older server
// data directories that omit those nonstandard banners.
fn catalog() -> &'static SimulationCatalog {
    static CATALOG: std::sync::OnceLock<SimulationCatalog> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("act221_pools.json"))
            .expect("valid bundled simulation metadata")
    })
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Act221State {
    saved_hero_ids: Vec<Vec<i32>>,
    select_index: i32,
}

pub struct Act221Claim {
    pub reply: Act221SelectReply,
    pub rewards: reward::AppliedRewards,
    pub material_changes: Vec<(u32, u32, i32)>,
    pub consumed: reward::ConsumedRewards,
}

pub async fn act221_info(
    db: &SqlitePool,
    player_id: i64,
    activity_id: Option<i32>,
) -> Result<Get221InfoReply, AppError> {
    Ok(Get221InfoReply {
        info: Some(info(db, player_id, activity_id).await?),
    })
}

pub async fn act221_summon(
    db: &SqlitePool,
    player_id: i64,
    activity_id: Option<i32>,
) -> Result<Act221SummonReply, AppError> {
    let cfg = activity_cfg(activity_id)?;
    let mut tx = db.begin().await?;
    let mut state: Act221State =
        super::version4::load(&mut tx, player_id, cfg.activity_id, STATE_KIND).await?;
    let quantity: Option<i32> =
        sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = ? AND item_id = ?")
            .bind(player_id)
            .bind(cfg.item_id)
            .fetch_optional(&mut *tx)
            .await?;
    if quantity.unwrap_or_default() <= 0 {
        return Err(AppError::InsufficientItems);
    }
    // A completed choice belongs to the previously used wheel. Start a fresh
    // three-preview session only when another wheel is actually owned. This
    // also recovers legacy choices that failed to consume their item.
    if state.select_index != 0 {
        state = Act221State::default();
    }
    if left_times(cfg, &state) <= 0 {
        return Err(AppError::InvalidRequest);
    }
    let heroes = summon_heroes(cfg)?;
    state.saved_hero_ids.push(heroes);
    super::version4::save(&mut tx, player_id, cfg.activity_id, STATE_KIND, &state).await?;
    tx.commit().await?;

    Ok(Act221SummonReply {
        info: Some(to_info(cfg.activity_id, left_times(cfg, &state), state)),
    })
}

pub async fn act221_select(
    db: &SqlitePool,
    player_id: i64,
    activity_id: Option<i32>,
    select_index: Option<i32>,
) -> Result<Act221Claim, AppError> {
    let cfg = activity_cfg(activity_id)?;
    let mut tx = db.begin().await?;
    let mut state: Act221State =
        super::version4::load(&mut tx, player_id, cfg.activity_id, STATE_KIND).await?;
    if state.select_index != 0 {
        return Err(AppError::InvalidRequest);
    }

    let select_index = select_index.ok_or(AppError::InvalidRequest)?;
    let heroes = state
        .saved_hero_ids
        .get(
            usize::try_from(
                select_index
                    .checked_sub(1)
                    .ok_or(AppError::InvalidRequest)?,
            )
            .map_err(|_| AppError::InvalidRequest)?,
        )
        .ok_or(AppError::InvalidRequest)?
        .clone();

    let reward_set = reward::RewardSet {
        heroes: heroes.into_iter().map(|hero_id| (hero_id, 1)).collect(),
        ..Default::default()
    };
    let material_changes = reward_set.material_changes();
    let consumed = reward::consume(
        &mut tx,
        player_id,
        &reward::RewardSet {
            items: vec![(cfg.item_id as u32, 1)],
            ..Default::default()
        },
    )
    .await?;
    let rewards = reward::apply_in_transaction(&mut tx, db, player_id, reward_set).await?;

    state.select_index = select_index;
    super::version4::save(&mut tx, player_id, cfg.activity_id, STATE_KIND, &state).await?;
    tx.commit().await?;

    Ok(Act221Claim {
        reply: Act221SelectReply {
            info: Some(to_info(cfg.activity_id, left_times(cfg, &state), state)),
        },
        rewards,
        material_changes,
        consumed,
    })
}

async fn info(
    db: &SqlitePool,
    player_id: i64,
    activity_id: Option<i32>,
) -> Result<Act221Info, AppError> {
    let cfg = activity_cfg(activity_id)?;
    let state = load_state(db, player_id, cfg.activity_id).await?;
    Ok(to_info(cfg.activity_id, left_times(cfg, &state), state))
}

fn activity_cfg(
    activity_id: Option<i32>,
) -> Result<&'static config::activity221::Activity221, AppError> {
    let tables = config::configs::get();
    activity_id
        .and_then(|activity_id| {
            tables
                .activity221
                .iter()
                .find(|row| row.activity_id == activity_id)
        })
        .or_else(|| {
            catalog()
                .activities
                .iter()
                .find(|row| Some(row.activity_id) == activity_id)
        })
        .ok_or(AppError::InvalidRequest)
}

fn to_info(activity_id: i32, left_times: i32, state: Act221State) -> Act221Info {
    Act221Info {
        activity_id: Some(activity_id),
        left_times: Some(left_times),
        saved_hero_ids: state
            .saved_hero_ids
            .into_iter()
            .map(|hero_id| Act221HeroInfo { hero_id })
            .collect(),
        select_index: Some(state.select_index),
    }
}

async fn load_state(
    db: &SqlitePool,
    player_id: i64,
    activity_id: i32,
) -> Result<Act221State, AppError> {
    let states =
        activity_state::get(db, player_id, activity_id, ActivityStateKind::Act221Summon).await?;
    Ok(states
        .get(&0)
        .and_then(|(_, _, ext)| serde_json::from_str(ext).ok())
        .unwrap_or_default())
}

fn left_times(cfg: &config::activity221::Activity221, state: &Act221State) -> i32 {
    (cfg.summon_times - state.saved_hero_ids.len() as i32).max(0)
}

fn summon_heroes(cfg: &config::activity221::Activity221) -> Result<Vec<i32>, AppError> {
    let candidates = candidate_pools(
        cfg.pool_id,
        config::configs::get().summon_entries(cfg.pool_id),
    );
    let choose = |rare: i32, rng: &mut rand::rngs::ThreadRng| -> Result<i32, AppError> {
        candidates
            .get(&rare)
            .and_then(|heroes| heroes.choose(rng))
            .copied()
            .ok_or_else(|| {
                AppError::Custom(format!(
                    "simulation pool {} has no valid rarity {} candidates",
                    cfg.pool_id, rare
                ))
            })
    };
    let weights = parse_weights(&cfg.init_weight);
    if weights.is_empty() {
        return Err(AppError::InvalidRequest);
    }

    let mut rng = rand::rng();
    let extra_top_index =
        (rng.random_range(0..100) < cfg.double_six_rate).then(|| rng.random_range(1..SUMMON_COUNT));
    let mut heroes = vec![choose(5, &mut rng)?];
    while heroes.len() < SUMMON_COUNT {
        let rarity = if extra_top_index == Some(heroes.len()) {
            5
        } else {
            choose_weighted(&weights, &mut rng)?
        };
        heroes.push(choose(rarity, &mut rng)?);
    }

    Ok(heroes)
}

fn candidate_pools<'a>(
    pool_id: i32,
    runtime: impl Iterator<Item = &'a config::summon::Summon>,
) -> std::collections::BTreeMap<i32, Vec<i32>> {
    let tables = config::configs::get();
    let mut candidates = std::collections::BTreeMap::<i32, Vec<i32>>::new();
    for row in runtime {
        candidates.entry(row.rare).or_default().extend(
            row.summon_id
                .split('#')
                .filter_map(|s| s.parse::<i32>().ok()),
        );
    }
    for row in catalog().pools.iter().filter(|row| row.id == pool_id) {
        if candidates.get(&row.rare).is_none_or(Vec::is_empty) {
            candidates.insert(
                row.rare,
                row.summon_id
                    .split('#')
                    .filter_map(|s| s.parse::<i32>().ok())
                    .collect(),
            );
        }
    }
    for (rare, heroes) in &mut candidates {
        heroes.retain(|id| {
            tables
                .character
                .get(*id)
                .is_some_and(|hero| hero.rare == *rare)
        });
        heroes.sort_unstable();
        heroes.dedup();
    }
    candidates
}

fn parse_weights(value: &str) -> Vec<(i32, u32)> {
    value
        .split('|')
        .filter_map(|part| {
            let mut fields = part.split('#');
            Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
        })
        .collect()
}

fn choose_weighted(weights: &[(i32, u32)], rng: &mut impl Rng) -> Result<i32, AppError> {
    let total = weights.iter().map(|(_, weight)| *weight).sum::<u32>();
    if total == 0 {
        return Err(AppError::InvalidRequest);
    }

    let mut roll = rng.random_range(0..total);
    for (rarity, weight) in weights {
        if roll < *weight {
            return Ok(*rarity);
        }
        roll -= *weight;
    }

    Ok(weights[0].0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn golden_wheel_reopens_a_completed_legacy_session_with_an_owned_item() {
        let db = super::super::version4::test_pool().await;
        database::db::game::items::add_item_quantity(&db, 1, 540003, 1)
            .await
            .unwrap();
        // A previous server recorded a choice without consuming the wheel.
        // This is the state found in the uploaded save, including the old columns.
        let legacy = Act221State {
            saved_hero_ids: vec![
                vec![3074, 3005, 3034, 3012, 3034, 3035, 3036, 3050, 3015, 3005],
                vec![3105, 3035, 3006, 3006, 3055, 3030, 3054, 3096, 3026, 3059],
                vec![3073, 3096, 3054, 3004, 3054, 3013, 3058, 3046, 3050, 3012],
            ],
            select_index: 3,
        };
        sqlx::query("INSERT INTO user_activity_state (user_id, activity_id, kind, entry_id, state, progress, ext, updated_at) VALUES (1, 14040, 29, 0, 3, 3, ?, 0)")
            .bind(serde_json::to_string(&legacy).unwrap())
            .execute(&db)
            .await
            .unwrap();
        let before = act221_info(&db, 1, Some(14040))
            .await
            .unwrap()
            .info
            .unwrap();
        assert_eq!(before.select_index, Some(3));
        assert_eq!(before.left_times, Some(0));

        let preview = act221_summon(&db, 1, Some(14040))
            .await
            .unwrap()
            .info
            .unwrap();
        assert_eq!(preview.select_index, Some(0));
        assert_eq!(preview.left_times, Some(2));
        assert_eq!(preview.saved_hero_ids.len(), 1);
        assert_eq!(preview.saved_hero_ids[0].hero_id.len(), 10);
        assert_eq!(
            act221_info(&db, 1, Some(14040)).await.unwrap().info,
            Some(preview)
        );
        assert_eq!(
            database::db::game::items::get_item(&db, 1, 540003)
                .await
                .unwrap()
                .unwrap()
                .quantity,
            1
        );
        let heroes_before_claim: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM heroes WHERE user_id = 1")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(
            heroes_before_claim, 0,
            "reopening must not grant the previous choice again"
        );

        let claim = act221_select(&db, 1, Some(14040), Some(1)).await.unwrap();
        assert_eq!(claim.reply.info.unwrap().select_index, Some(1));
        assert_eq!(
            database::db::game::items::get_item(&db, 1, 540003)
                .await
                .unwrap()
                .unwrap()
                .quantity,
            0
        );
        assert!(act221_select(&db, 1, Some(14040), Some(1)).await.is_err());
    }

    #[tokio::test]
    async fn golden_wheel_uses_multiple_items_as_separate_sessions() {
        let db = super::super::version4::test_pool().await;
        database::db::game::items::add_item_quantity(&db, 1, 540003, 2)
            .await
            .unwrap();
        for remaining in [1, 0] {
            for attempt in 1..=3 {
                let info = act221_summon(&db, 1, Some(14040))
                    .await
                    .unwrap()
                    .info
                    .unwrap();
                assert_eq!(info.saved_hero_ids.len(), attempt);
                assert_eq!(info.left_times, Some(3 - attempt as i32));
                assert_eq!(info.select_index, Some(0));
            }
            let full = act221_info(&db, 1, Some(14040)).await.unwrap();
            assert!(matches!(
                act221_summon(&db, 1, Some(14040)).await,
                Err(AppError::InvalidRequest)
            ));
            assert_eq!(act221_info(&db, 1, Some(14040)).await.unwrap(), full);
            act221_select(&db, 1, Some(14040), Some(2)).await.unwrap();
            assert_eq!(
                database::db::game::items::get_item(&db, 1, 540003)
                    .await
                    .unwrap()
                    .unwrap()
                    .quantity,
                remaining
            );
            assert!(act221_select(&db, 1, Some(14040), Some(2)).await.is_err());
        }
        let completed = act221_info(&db, 1, Some(14040)).await.unwrap();
        assert!(matches!(
            act221_summon(&db, 1, Some(14040)).await,
            Err(AppError::InsufficientItems)
        ));
        assert_eq!(act221_info(&db, 1, Some(14040)).await.unwrap(), completed);
    }

    #[tokio::test]
    async fn golden_wheel_generates_three_ten_pulls_and_claims_one() {
        let db = super::super::version4::test_pool().await;
        database::db::game::items::add_item_quantity(&db, 1, 540003, 1)
            .await
            .unwrap();
        for round in 1..=3 {
            let result = act221_summon(&db, 1, Some(14040)).await.unwrap();
            let info = result.info.unwrap();
            assert_eq!(info.left_times, Some(3 - round));
            assert_eq!(info.saved_hero_ids.len(), round as usize);
            for heroes in &info.saved_hero_ids {
                assert_eq!(heroes.hero_id.len(), 10);
                assert!(
                    heroes.hero_id.iter().any(|id| config::configs::get()
                        .character
                        .get(*id)
                        .unwrap()
                        .rare
                        == 5)
                );
            }
        }
        assert!(act221_summon(&db, 1, Some(14040)).await.is_err());
        let before = act221_info(&db, 1, Some(14040)).await.unwrap();
        for index in [i32::MIN, -1, 0, 4, i32::MAX] {
            assert!(
                act221_select(&db, 1, Some(14040), Some(index))
                    .await
                    .is_err()
            );
            assert_eq!(act221_info(&db, 1, Some(14040)).await.unwrap(), before);
        }
        let claimed = act221_select(&db, 1, Some(14040), Some(2)).await.unwrap();
        assert_eq!(claimed.reply.info.unwrap().select_index, Some(2));
        assert!(act221_select(&db, 1, Some(14040), Some(2)).await.is_err());
        assert_eq!(
            database::db::game::items::get_item(&db, 1, 540003)
                .await
                .unwrap()
                .unwrap()
                .quantity,
            0
        );
    }

    #[test]
    fn golden_wheel_candidates_do_not_require_a_paid_banner_to_exist() {
        config::init(&format!(
            "{}/../data/excel2json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        for cfg in &catalog().activities {
            let fallback = candidate_pools(cfg.pool_id, std::iter::empty());
            let complete = candidate_pools(
                cfg.pool_id,
                config::configs::get().summon_entries(cfg.pool_id),
            );
            assert_eq!(fallback, complete);
            assert!((1..=5).all(|rarity| !fallback[&rarity].is_empty()));
        }
        assert!(activity_cfg(Some(-1)).is_err());
        assert!(activity_cfg(None).is_err());
    }

    #[tokio::test]
    async fn golden_wheel_requires_the_owned_item_and_serializes_selection() {
        let db = super::super::version4::test_pool().await;
        assert!(act221_summon(&db, 1, Some(14040)).await.is_err());
        database::db::game::items::add_item_quantity(&db, 1, 540003, 1)
            .await
            .unwrap();
        act221_summon(&db, 1, Some(14040)).await.unwrap();
        let (a, b) = tokio::join!(
            act221_select(&db, 1, Some(14040), Some(1)),
            act221_select(&db, 1, Some(14040), Some(1))
        );
        assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
        assert_eq!(
            database::db::game::items::get_item(&db, 1, 540003)
                .await
                .unwrap()
                .unwrap()
                .quantity,
            0
        );
        assert_eq!(
            act221_info(&db, 1, Some(14040))
                .await
                .unwrap()
                .info
                .unwrap()
                .select_index,
            Some(1)
        );
    }

    #[test]
    fn activity221_config_loads_simulation_pool() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let row = config::configs::get()
            .activity221
            .iter()
            .next()
            .expect("activity221 config exists");

        assert!(row.pool_id > 0);
        assert!(row.summon_times > 0);
        assert!(
            config::configs::get()
                .summon
                .iter()
                .any(|summon| summon.id == row.pool_id)
        );
    }
}

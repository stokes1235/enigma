//! Rules shared by map interactions and battle settlement. Random choices are
//! seeded per run; no captured account data is used to construct a run.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    /// Snapshot permanent growth at run creation. None marks a pre-upgrade run.
    pub outside_genius: Option<Vec<i32>>,
    pub passed_endings: Option<Vec<i32>>,
    /// Existing runs are populated once; afterwards an explicit empty slot is preserved.
    pub default_psychubes_initialized: bool,
    /// Legacy runs keep their previous seeded candidates. New runs enforce
    /// the captured outside-growth snapshot in every random collection pool.
    pub collection_pool_version: i32,
    /// Run's selected catalyst; None marks a run created by an older build.
    pub catalyst_style: Option<i32>,
    pub battle_reward: Option<BattleReward>,
    pub last_battle_entry: Option<BattleEntry>,
    pub artifact_state: super::artifact_rules::MapState,
    pub artifact_power_limit_bonus: i32,
    pub safe_zone_recovery: Option<i32>,
    pub active_talents: Vec<usize>,
    pub end_episode: i32,
    pub end_id: i32,
    pub consume_power: i32,
    pub repair_shop_num: i32,
    pub displace_num: i32,
    pub special_events: super::special_events::State,
    pub pending_event_transition: Option<PendingEventTransition>,
    pub achievements: super::badges::Progress,
    pub compositions: BTreeMap<i32, i32>,
    pub triggered_talents: Vec<usize>,
    pub effects: Vec<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleEntry {
    pub layer_index: i32,
    pub layer_id: i32,
    pub map_type: i32,
    pub middle_layer_id: i32,
    pub node_id: i32,
    pub episode_id: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingEventTransition {
    pub node_id: i32,
    pub event_id: i32,
    pub choice_id: i32,
    pub next_event_id: i32,
}

pub(super) fn finish_pending_event_transition(run: &mut RougeRun) -> Result<bool, AppError> {
    if run.interactive_index >= 0 { return Ok(false); }
    let mut detail = details(run);
    let Some(pending) = detail.pending_event_transition.take() else { return Ok(false) };
    let mut graph: map::LayerMap = serde_json::from_str(&run.graph)?;
    if run.node_id != pending.node_id || graph.node(run.node_id).map(|node| node.event_id) != Some(pending.event_id) {
        return Err(AppError::InvalidRequest);
    }
    let transition = special_events::transition_current(config::configs::get(), &mut graph,
        pending.node_id, pending.choice_id).map_err(|_| AppError::InvalidRequest)?
        .ok_or(AppError::InvalidRequest)?;
    if transition.event_id != pending.next_event_id { return Err(AppError::InvalidRequest); }
    let mut chosen: HashMap<String, i32> = serde_json::from_str(&run.choices)?;
    if chosen.remove(&pending.node_id.to_string()) != Some(pending.choice_id) {
        return Err(AppError::InvalidRequest);
    }
    let mut finished = json_ids(&run.finished);
    finished.retain(|id| *id != pending.node_id);
    run.choices = serde_json::to_string(&chosen)?;
    run.finished = serde_json::to_string(&finished)?;
    run.graph = serde_json::to_string(&graph)?;
    run.details = serde_json::to_string(&detail)?;
    run.battle_interactive.clear();
    run.interactive_refresh = 0;
    run.retry_num = 0;
    Ok(true)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BattleReward {
    pub node_id: i32,
    pub drop_id: i32,
    pub coin: i32,
    pub exp: i32,
    pub extra_drops: i32,
    pub extra_select: i32,
    #[serde(default)]
    pub disk_choices: i32,
}

pub fn details(run: &RougeRun) -> Details {
    serde_json::from_str(&run.details).unwrap_or_default()
}

pub fn bonuses(run: &RougeRun) -> super::genius_bonuses::Bonuses {
    let state = details(run);
    super::genius_bonuses::from_ids(
        config::configs::get(),
        state.outside_genius.as_deref().unwrap_or_default(),
    )
}

pub fn eligible_collections(run: &RougeRun) -> Option<std::collections::BTreeSet<i32>> {
    let detail = details(run);
    let growth = detail.outside_genius.clone().unwrap_or_default();
    let mut eligible = (detail.collection_pool_version > 0).then(|| {
        super::favorites::unlock_collection_ids(
            config::configs::get(),
            &growth,
        )
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
    });
    if matches!(detail.catalyst_style, Some(5 | 6)) {
        let pool = eligible.get_or_insert_with(|| {
            // Older runs had no unlocked-pool snapshot: they were eligible
            // for every configured reward, shop and repair item. Preserve
            // that behavior for non-Disks when introducing a Disk filter.
            let tables = config::configs::get();
            tables.rouge_drop_group.iter().map(|row| row.collection_id)
                .chain(tables.rouge_goods.iter().map(|row| row.creator))
                .chain(tables.rouge_repair_shop.iter().map(|row| row.collection_id))
                .chain(tables.rouge_collection_unlock.iter().map(|row| row.id))
                .chain(super::artifact_rules::base_item_ids().iter().copied())
                .collect()
        });
        restrict_catalyst_disks(pool, detail.catalyst_style.unwrap());
    }
    eligible
}

/// The two catalysts limit random Disks, never ordinary non-Disk artefacts.
/// A selected style implies its own two Disk types, even in an old run whose
/// saved Genius snapshot is missing; no other unlock is inferred from it.
pub(super) fn restrict_catalyst_disks(pool: &mut std::collections::BTreeSet<i32>, style: i32) {
    let (tag, disks) = match style {
        5 => (4, [8140401, 8240402]),
        6 => (5, [8140501, 8240502]),
        _ => return,
    };
    pool.retain(|id| !super::collection_shapes::is_enchant_item(*id)
        || super::artifact_rules::collection_tags(*id).contains(&tag));
    pool.extend(disks);
}

pub fn completed_layers(run: &RougeRun) -> i32 {
    // Entering an area is not clearing it. The first battle loss in area two
    // is captured as one cleared area (750 credit and two bonus Keepsakes).
    run.layer_index.max(0) + i32::from(run.map_type == MAP_TYPE_MIDDLE || run.terminal_state == 1)
}

pub fn reward(run: &RougeRun, drop_id: i32) -> BattleReward {
    if let Some(quote) = details(run).battle_reward
        && quote.node_id == run.node_id
        && quote.drop_id == drop_id
    {
        return quote;
    }
    let growth = bonuses(run);
    let extra = growth.extra_drops(drop_id);
    let item_effects = serde_json::from_str::<bag::RunBag>(&run.bag)
        .ok()
        .map(|bag| {
            super::artifact_rules::evaluate_battle_with_state(
                config::configs::get(),
                &bag,
                run.coin,
                &details(run).artifact_state,
            )
        })
        .unwrap_or_default();
    BattleReward {
        node_id: run.node_id,
        drop_id,
        coin: configured_drop(config::configs::get(), drop_id)
            .map(|row| {
                ((drop_coin(row) as i64
                    * (1000
                        + 10 * (growth.coin_percent + growth.battle_coin_percent)
                        + item_effects.coin_drop_bonus_per_mille)
                        .max(0) as i64
                    / 1000)
                    .min(i32::MAX as i64)) as i32
            })
            .unwrap_or(0),
        exp: super::genius_bonuses::scale(reward_exp(drop_id), growth.essence_percent),
        extra_drops: extra.0,
        extra_select: extra.1,
        disk_choices: if (1001..=1015).contains(&drop_id) {
            item_effects.extra_disk_choices
        } else {
            0
        },
    }
}

pub fn freeze_battle_reward(run: &mut RougeRun, event_id: i32) -> Result<(), AppError> {
    let tables = config::configs::get();
    let mut detail = details(run);
    detail.battle_reward = None;
    run.details = serde_json::to_string(&detail)?;
    if let Some(drop_id) = tables
        .rouge_fight_event
        .get(event_id)
        .and_then(|event| supported_interactive(&event.advance_interactive))
        .filter(|(kind, _)| *kind == INTERACT_ADVANCE_DROP)
        .map(|(_, id)| id)
    {
        detail.battle_reward = Some(reward(run, drop_id));
    }
    run.details = serde_json::to_string(&detail)?;
    Ok(())
}

/// The settlement includes inlaid Ritual Disks as owned collections too.
pub fn collection_counts(bag: &bag::RunBag) -> BTreeMap<i32, i32> {
    let mut result = BTreeMap::new();
    for item in &bag.items {
        *result.entry(item.item_id).or_default() += 1;
        for id in item.holes.iter().filter(|id| **id > 0) {
            *result.entry(*id).or_default() += 1;
        }
    }
    result
}

pub fn counts_string(counts: &BTreeMap<i32, i32>) -> String {
    counts
        .iter()
        .map(|(id, count)| format!("{id}#{count}"))
        .collect::<Vec<_>>()
        .join("|")
}

pub fn apply_team_life(
    fight: &mut sonettobuf::Fight,
    roster: &RougeTeamInfo,
) -> Result<(), AppError> {
    if let Some(team) = &mut fight.attacker {
        for entity in team.entitys.iter_mut().chain(team.sub_entitys.iter_mut()) {
            let Some(hero) = entity.model_id else {
                continue;
            };
            let life = roster
                .hero_life_list
                .iter()
                .find(|life| life.hero_id == Some(hero))
                .and_then(|life| life.life)
                .filter(|life| *life > 0)
                .ok_or(AppError::InvalidRequest)?;
            let hp = entity
                .attr
                .as_ref()
                .and_then(|attr| attr.hp)
                .ok_or(AppError::InvalidRequest)?;
            entity.current_hp =
                Some(((hp as i64 * life.clamp(0, 1000) as i64 / 1000).max(1)) as i32);
        }
    }
    Ok(())
}

/// Attribute entries use the same per-mille values as the hero builder.
/// Only explicit numeric attributes are interpreted here; scripted talent
/// effects still require their combat implementation.
pub fn attribute_rates(start: &RougeStart, run: &RougeRun) -> BTreeMap<i32, i32> {
    let tables = config::configs::get();
    let tree = talent_tree(start, run);
    let mut rates = bonuses(run).attributes;
    for talent in tree
        .rouge_talent
        .iter()
        .filter(|talent| talent.is_active == Some(1))
    {
        if let Some(row) = talent.id.and_then(|id| tables.rouge_style_talent.get(id)) {
            for raw in row.attribute.split('|') {
                if let Some((id, rate)) = raw.split_once('#')
                    && let (Ok(id), Ok(rate)) = (id.parse::<i32>(), rate.parse::<i32>())
                {
                    *rates.entry(id).or_default() += rate;
                }
            }
        }
    }
    rates
}

pub fn team_capacity(start: &RougeStart, run: &RougeRun) -> i32 {
    config::configs::get()
        .rouge_style(start.season, start.style)
        .map(|style| style.capacity)
        .unwrap_or_default()
        + bonuses(run).initial_capacity
        + (team_progress(run.season, run.team_exp).0 - 1).max(0) * 2
}

pub fn talent_tree(start: &RougeStart, run: &RougeRun) -> sonettobuf::RougeTalentTree {
    let tables = config::configs::get();
    let personal: Vec<i32> = tables
        .rouge_style(start.season, start.style)
        .map(|style| {
            style
                .talent_skill
                .split('#')
                .filter_map(|id| id.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    let active = details(run).active_talents;
    let mut talent = Vec::new();
    for pair in 0..9 {
        let kind = if pair == 3 {
            1
        } else if pair == 1 || pair == 5 {
            2
        } else {
            3
        };
        let mut pool: Vec<i32> = if kind == 1 {
            personal.clone()
        } else {
            tables
                .rouge_style_talent
                .iter()
                .filter(|row| {
                    row.r#type == kind
                        && row.version.is_empty()
                        && row.unlock_type == 0
                        && !row
                            .ban
                            .split('#')
                            .any(|id| id.parse::<i32>().ok() == Some(start.style))
                })
                .map(|row| row.id)
                .collect()
        };
        pool.sort_unstable();
        if pool.is_empty() {
            continue;
        }
        let offset =
            (run.seed.unsigned_abs().wrapping_add(pair as u64 * 7919) % pool.len() as u64) as usize;
        for side in 0..2 {
            let index = pair * 2 + side;
            talent.push(sonettobuf::RougeTalent {
                id: Some(pool[(offset + side) % pool.len()]),
                is_active: Some(i32::from(active.contains(&index))),
            });
        }
    }
    sonettobuf::RougeTalentTree {
        rouge_talent: talent,
    }
}

pub fn talent_points(run: &RougeRun) -> i32 {
    (team_progress(run.season, run.team_exp).0 - 1 - details(run).active_talents.len() as i32)
        .max(0)
}

/// Optimistic update of one complete interaction. In particular, item removal,
/// resource payment, recruitment and map transitions cannot partially commit.
pub async fn save<'e>(
    db: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
    expected: &RougeRun,
    run: &RougeRun,
) -> Result<(), AppError> {
    let changed = sqlx::query("UPDATE user_rouge_run SET graph = ?, retry_num = ?, bag = ?, team = ?, coin = ?, power = ?, power_limit = ?, team_exp = ?, choices = ?, finished = ?, middle_state = ?, details = ?, shop = ?, battle_interactive = ?, interactive_index = ?, interactive_refresh = ?, map_type = ?, middle_layer_id = ?, position_index = ?, terminal_state = ?, spent_coin = ?, stage = ?, node_id = ? WHERE user_id = ? AND season = ? AND bag = ? AND team = ? AND coin = ? AND power = ? AND power_limit = ? AND team_exp = ? AND choices = ? AND finished = ? AND middle_state = ? AND details = ? AND shop = ? AND battle_interactive = ? AND interactive_index = ? AND interactive_refresh = ? AND map_type = ? AND middle_layer_id = ? AND position_index = ? AND terminal_state = ? AND layer_id = ? AND node_id = ? AND seed = ? AND graph = ? AND retry_num = ?")
        .bind(&run.graph).bind(run.retry_num)
        .bind(&run.bag).bind(&run.team).bind(run.coin).bind(run.power).bind(run.power_limit)
        .bind(run.team_exp).bind(&run.choices).bind(&run.finished).bind(&run.middle_state)
        .bind(&run.details).bind(&run.shop).bind(&run.battle_interactive).bind(run.interactive_index)
        .bind(run.interactive_refresh).bind(run.map_type).bind(run.middle_layer_id)
        .bind(run.position_index).bind(run.terminal_state).bind(run.spent_coin)
        .bind(run.stage).bind(run.node_id)
        .bind(expected.user_id).bind(expected.season).bind(&expected.bag).bind(&expected.team)
        .bind(expected.coin).bind(expected.power).bind(expected.power_limit).bind(expected.team_exp)
        .bind(&expected.choices).bind(&expected.finished).bind(&expected.middle_state).bind(&expected.details)
        .bind(&expected.shop).bind(&expected.battle_interactive).bind(expected.interactive_index)
        .bind(expected.interactive_refresh).bind(expected.map_type).bind(expected.middle_layer_id)
        .bind(expected.position_index).bind(expected.terminal_state).bind(expected.layer_id).bind(expected.node_id)
        .bind(expected.seed)
        .bind(&expected.graph).bind(expected.retry_num)
        .execute(db).await?;
    if changed.rows_affected() != 1 {
        return Err(AppError::InvalidRequest);
    }
    Ok(())
}

pub async fn save_action<'e>(
    db: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
    expected: &RougeRun,
    run: &mut RougeRun,
) -> Result<(), AppError> {
    super::artifact_lifecycle::prepare(expected, run)?;
    super::badges::observe_roster(run)?;
    save(db, expected, run).await
}

pub fn place_special_events(run: &mut RougeRun) -> Result<(), AppError> {
    if run.map_type != MAP_TYPE_NORMAL {
        return Ok(());
    }
    let mut detail = details(run);
    if detail.special_events.pending.is_empty() {
        return Ok(());
    }
    let mut graph: map::LayerMap = serde_json::from_str(&run.graph)?;
    let mut resolved: std::collections::BTreeSet<i32> =
        json_ids(&run.finished).into_iter().collect();
    let choices: HashMap<String, i32> = serde_json::from_str(&run.choices)?;
    resolved.extend(choices.keys().filter_map(|id| id.parse::<i32>().ok()));
    super::special_events::place_pending(
        config::configs::get(),
        &mut detail.special_events,
        &mut graph,
        Some(run.node_id),
        &resolved,
    )
    .map_err(|_| AppError::InvalidRequest)?;
    run.graph = serde_json::to_string(&graph)?;
    run.details = serde_json::to_string(&detail)?;
    Ok(())
}

pub(super) fn queue_next_layer_guarantee(run: &mut RougeRun, effect_id: i32) -> Result<(), AppError> {
    let mut detail = details(run);
    super::special_events::queue_next_layer_guarantee(
        config::configs::get(),
        &mut detail.special_events,
        super::special_events::EffectSource {
            layer_id: run.layer_id,
            node_id: run.node_id,
            origin_id: effect_id,
        },
        effect_id,
    ).map_err(|_| AppError::InvalidRequest)?;
    run.details = serde_json::to_string(&detail)?;
    Ok(())
}

/// Change the next reachable non-boss node on each route. The original map
/// generator is unavailable; use a real base-game encounter of the requested
/// type and preserve all node IDs and links.
fn replace_path_nodes(run: &mut RougeRun, target_type: i32, all_future: bool) -> Result<(), AppError> {
    let tables = config::configs::get();
    let mut graph: map::LayerMap = serde_json::from_str(&run.graph)?;
    let start = graph.node(run.node_id).ok_or(AppError::InvalidRequest)?;
    let mut frontier = std::collections::VecDeque::from(start.next.clone());
    let mut visited = std::collections::BTreeSet::new();
    let mut targets = std::collections::BTreeSet::new();
    while let Some(id) = frontier.pop_front() {
        if !visited.insert(id) { continue; }
        let Some(node) = graph.node(id) else { continue };
        if matches!(node.node_type, 3 | 4) || special_events::is_scripted(tables, node.event_id) {
            frontier.extend(node.next.iter().copied());
        } else {
            targets.insert(id);
            if all_future { frontier.extend(node.next.iter().copied()); }
        }
    }
    let mut candidates = super::event_pool(tables).remove(&target_type).unwrap_or_default();
    candidates.retain(|id| {
        if target_type == 6 { *id == 106103 }
        else { special_events::can_spawn_randomly(tables, *id, &[], &[]) }
    });
    candidates.sort_unstable();
    if candidates.is_empty() { return Err(AppError::InvalidRequest); }
    for node in graph.nodes.iter_mut().filter(|node| targets.contains(&node.node_id)) {
        let index = (run.seed as u64 ^ (node.node_id as u64).wrapping_mul(257)) as usize % candidates.len();
        node.node_type = target_type;
        node.event_id = candidates[index];
    }
    run.graph = serde_json::to_string(&graph)?;
    Ok(())
}

fn apply_starry_sky(run: &mut RougeRun, choice: i32) -> Result<(), AppError> {
    let tables = config::configs::get();
    let effect_id = match choice { 10613811 => 10613812, 10613812 => 10613813, _ => return Err(AppError::InvalidRequest) };
    let effect = tables.rouge_effect.get(effect_id).filter(|row| row.r#type == 18)
        .ok_or(AppError::InvalidRequest)?;
    let candidates: Vec<i32> = effect.type_param.split(['#', '|'])
        .filter_map(|raw| raw.parse().ok())
        .filter(|id| tables.rouge_fight_episode(*id).is_some())
        .collect();
    if candidates.is_empty() || tables.rouge_fight_episode(103409).is_none() {
        return Err(AppError::InvalidRequest);
    }
    let mut graph: map::LayerMap = serde_json::from_str(&run.graph)?;
    let reachable = special_events::descendants(&graph, run.node_id).map_err(|_| AppError::InvalidRequest)?;
    for node in graph.nodes.iter_mut().filter(|node| reachable.contains(&node.node_id)) {
        if special_events::is_scripted(tables, node.event_id) { continue; }
        if node.node_type == 2 {
            let index = (run.seed as u64 ^ (node.node_id as u64).wrapping_mul(257)) as usize % candidates.len();
            node.event_id = candidates[index];
        } else if node.node_type == 3 {
            node.event_id = 103409;
        }
    }
    run.graph = serde_json::to_string(&graph)?;
    run.power_limit = run.power_limit.saturating_add(5);
    Ok(())
}

fn replace_terminal_with_treasure(run: &mut RougeRun) -> Result<(), AppError> {
    let tables = config::configs::get();
    if tables.rouge_event(105202).is_none() { return Err(AppError::InvalidRequest); }
    let mut graph: map::LayerMap = serde_json::from_str(&run.graph)?;
    let reachable = special_events::descendants(&graph, run.node_id).map_err(|_| AppError::InvalidRequest)?;
    for node in graph.nodes.iter_mut().filter(|node| reachable.contains(&node.node_id) && node.next.is_empty()) {
        if !special_events::is_scripted(tables, node.event_id) {
            node.event_id = 105202;
            node.node_type = 5;
        }
    }
    run.graph = serde_json::to_string(&graph)?;
    Ok(())
}

pub fn apply_special_reward(
    run: &mut RougeRun,
    reward: super::special_events::FixedReward,
) -> Result<(), AppError> {
    if run.coin < reward.coin_cost {
        return Err(AppError::InsufficientCurrency);
    }
    run.coin -= reward.coin_cost;
    run.spent_coin = run.spent_coin.saturating_add(reward.coin_cost);
    run.coin = run.coin.saturating_add(super::genius_bonuses::scale(
        reward.coin_gain,
        bonuses(run).coin_percent,
    ));
    let spent = run.power.min(reward.power_cost_up_to.max(0));
    run.power -= spent;
    let mut detail = details(run);
    detail.consume_power = detail.consume_power.saturating_add(spent);
    run.details = serde_json::to_string(&detail)?;
    if reward.current_life_cost_per_mille > 0 {
        let mut team: RougeTeamInfo = serde_json::from_str(&run.team)?;
        for life in &mut team.hero_life_list {
            if let Some(hp) = life.life.filter(|hp| *hp > 0) {
                life.life = Some(
                    (hp * (1000 - reward.current_life_cost_per_mille.clamp(0, 1000)) / 1000).max(1),
                );
            }
        }
        run.team = serde_json::to_string(&team)?;
    }
    let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
    for id in reward.grant_items {
        // Ending keys are unique; another source must not create a second copy.
        if !collection_shapes::is_unique(*id)
            || !super::artifact_lifecycle::owned(&bag)
                .values()
                .any(|owned| owned == id)
        {
            bag.add_auto(*id)?;
        }
    }
    run.bag = serde_json::to_string(&bag)?;
    Ok(())
}

pub fn special_battle_victory(run: &mut RougeRun, event_id: i32) -> Result<(), AppError> {
    let mut detail = details(run);
    let mut middle = serde_json::from_str::<MiddleState>(&run.middle_state)
        .unwrap_or_else(|_| middle_state(run));
    let Some(reward) = super::special_events::complete_battle(
        &mut detail.special_events,
        super::special_events::BattleSource {
            layer_id: run.layer_id,
            node_id: run.node_id,
            event_id,
        },
        middle.entrust_id,
        true,
    ) else {
        return Ok(());
    };
    run.details = serde_json::to_string(&detail)?;
    apply_special_reward(run, reward.reward)?;
    if let Some(entrust) = reward.complete_entrust {
        if !middle.completed_entrusts.contains(&entrust) {
            middle.completed_entrusts.push(entrust);
        }
        middle.entrust_id = 0;
        middle.entrust_progress = 0;
        run.middle_state = serde_json::to_string(&middle)?;
    }
    Ok(())
}

/// Completing a leaf enters its safe zone even when it was a treasure/rest
/// event. The final safe zone is still followed by an explicitly chosen fight.
pub fn finish_node(run: &mut RougeRun) -> Result<(), AppError> {
    if run.terminal_state != 0 || run.interactive_index >= 0 || run.map_type != MAP_TYPE_NORMAL {
        return Ok(());
    }
    let graph: map::LayerMap = serde_json::from_str(&run.graph)?;
    if !graph
        .node(run.node_id)
        .is_some_and(|node| node.next.is_empty() && node_is_resolved(run, node))
    {
        return Ok(());
    }
    let board = middle_board(config::configs::get(), run.layer_id)?;
    run.map_type = MAP_TYPE_MIDDLE;
    run.middle_layer_id = board.id;
    run.position_index = 0;
    run.battle_interactive.clear();
    // Catalyst recovery is applied on entering, never on moving around a zone.
    // All current base catalysts state recovery of their initial Stimulus.
    sync_artifact_limit(run)?;
    let before_recovery = run.clone();
    run.power = run
        .power
        .saturating_add(details(run).safe_zone_recovery.unwrap_or(40))
        .min(run.power_limit);
    let heal = bonuses(run).safe_heal;
    if heal > 0 {
        heal_all(run, heal)?;
    }
    apply_map_effects(run, super::artifact_rules::MapTrigger::EnterSafeZone)?;
    run.middle_state = updated_entrust(
        &before_recovery,
        EntrustChange {
            gained_coin: (run.coin - before_recovery.coin).max(0),
            gained_power: (run.power - before_recovery.power).max(0),
            ..Default::default()
        },
    )?;
    let mut state = middle_state(run);
    if let Some(entrust) = config::configs::get().rouge_entrust.get(state.entrust_id) {
        if entrust_completed(entrust, state.entrust_progress) {
            let reward = entrust_effects::apply_reward(
                config::configs::get(),
                state.entrust_id,
                entrust_effects::Resources {
                    coin: run.coin,
                    power: run.power,
                    power_limit: run.power_limit,
                },
            );
            let supported =
                first_supported_interactive(&entrust.interactive, config::configs::get());
            if let Ok(reward) = reward
                && (entrust.interactive.is_empty() || supported.is_some())
            {
                if let Some(reward) = reward {
                    run.coin = run.coin.saturating_add(super::genius_bonuses::scale(
                        reward.coin_delta,
                        bonuses(run).coin_percent,
                    ));
                    run.power = reward.resources.power;
                    run.power_limit = reward.resources.power_limit;
                }
                if let Some(index) = supported {
                    run.battle_interactive = entrust.interactive.clone();
                    run.interactive_index = index;
                }
                if !state.completed_entrusts.contains(&state.entrust_id) {
                    state.completed_entrusts.push(state.entrust_id);
                }
                state.entrust_id = 0;
                state.entrust_progress = 0;
            }
        } else if entrust.incomplete_effect.is_empty() {
            let mut detail = details(run);
            super::special_events::cancel_entrust(&mut detail.special_events, state.entrust_id);
            run.details = serde_json::to_string(&detail)?;
            state.entrust_id = 0;
            state.entrust_progress = 0;
        }
    }
    run.middle_state = serde_json::to_string(&state)?;
    Ok(())
}

pub async fn resume(db: &SqlitePool, expected: RougeRun) -> Result<RougeRun, AppError> {
    let mut run = expected.clone();
    sync_artifact_limit(&mut run)?;
    super::artifact_lifecycle::prepare(&expected, &mut run)?;
    finish_node(&mut run)?;
    if run.map_type == MAP_TYPE_MIDDLE {
        let previous = serde_json::from_str::<MiddleState>(&run.middle_state).ok();
        let state = middle_state(&run);
        // A legacy save can place the player on a fabricated quest follow-up.
        // After removing it, resume at the safe-zone entrance instead of
        // leaving the client positioned at a nonexistent interactive piece.
        if run.position_index > 0
            && previous.as_ref().is_some_and(|old| old.pieces.iter().any(|piece| {
                piece.index == Some(run.position_index)
                    && piece.id.and_then(super::special_events::story_entrust).is_some()
            }))
            && !state.pieces.iter().any(|piece| piece.index == Some(run.position_index))
        {
            run.position_index = 0;
        }
        let normalized = serde_json::to_value(&state)?;
        let changed = previous.as_ref()
            .map(|old| serde_json::to_value(old).map(|old| old != normalized))
            .transpose()?
            .unwrap_or(true);
        if changed {
            // Do not discard unrecognized fields from legacy/newer saves.
            let mut saved = serde_json::from_str::<serde_json::Value>(&run.middle_state)
                .unwrap_or_else(|_| serde_json::json!({}));
            if let (Some(saved), Some(normalized)) = (saved.as_object_mut(), normalized.as_object()) {
                for (key, value) in normalized {
                    saved.insert(key.clone(), value.clone());
                }
                run.middle_state = serde_json::to_string(&saved)?;
            } else {
                run.middle_state = serde_json::to_string(&state)?;
            }
        }
    }
    if run.map_type != expected.map_type
        || run.details != expected.details
        || run.power_limit != expected.power_limit
        || run.power != expected.power
        || run.middle_state != expected.middle_state
        || run.position_index != expected.position_index
    {
        save_action(db, &expected, &mut run).await?;
    }
    Ok(run)
}

pub fn sync_artifact_limit(run: &mut RougeRun) -> Result<(), AppError> {
    let Ok(bag) = serde_json::from_str::<bag::RunBag>(&run.bag) else {
        return Ok(());
    };
    let effects = super::artifact_rules::evaluate_battle_with_state(
        config::configs::get(),
        &bag,
        run.coin,
        &details(run).artifact_state,
    );
    let mut detail = details(run);
    let delta = effects
        .power_limit_bonus
        .saturating_sub(detail.artifact_power_limit_bonus);
    run.power_limit = run.power_limit.saturating_add(delta).max(0);
    run.power = run.power.clamp(0, run.power_limit);
    detail.artifact_power_limit_bonus = effects.power_limit_bonus;
    run.details = serde_json::to_string(&detail)?;
    Ok(())
}

/// Trigger, counter advance, consumption and resource changes are prepared on
/// one run snapshot. The caller commits them with its owning action.
pub fn apply_map_effects(
    run: &mut RougeRun,
    trigger: super::artifact_rules::MapTrigger,
) -> Result<(), AppError> {
    let Ok(bag) = serde_json::from_str::<bag::RunBag>(&run.bag) else {
        return Ok(());
    };
    apply_map_effects_from(run, trigger, &bag)
}

pub(super) fn apply_map_effects_from(
    run: &mut RougeRun,
    trigger: super::artifact_rules::MapTrigger,
    source: &bag::RunBag,
) -> Result<(), AppError> {
    sync_artifact_limit(run)?;
    let Ok(mut bag) = serde_json::from_str::<bag::RunBag>(&run.bag) else {
        return Ok(());
    };
    let mut detail = details(run);
    let change = super::artifact_rules::evaluate_map_with_context(
        config::configs::get(),
        source,
        trigger,
        &detail.artifact_state,
        &super::artifact_rules::MapContext {
            coin: run.coin,
            eligible_items: eligible_collections(run),
            seed: run.seed as u64
                ^ (run.layer_id as u64).rotate_left(32)
                ^ (run.node_id as u64).rotate_left(17)
                ^ (run.retry_num as u64).rotate_left(43),
        },
    );
    let coin = if change.coin > 0 {
        super::genius_bonuses::scale(change.coin, bonuses(run).coin_percent)
    } else {
        change.coin
    };
    run.coin = run.coin.saturating_add(coin).max(0);
    run.power = run
        .power
        .saturating_add(change.power)
        .clamp(0, run.power_limit);
    if change.heal_per_mille > 0 {
        heal_all(run, change.heal_per_mille)?;
    }
    if !change.consume_uids.is_empty() {
        bag.items
            .retain(|item| !change.consume_uids.contains(&item.uid));
    }
    for replacement in change.replace_items {
        super::artifact_lifecycle::replace(&mut bag, replacement.uid, replacement.item_id)?;
    }
    for id in change.grant_items {
        bag.add_auto(id)?;
    }
    run.bag = serde_json::to_string(&bag)?;
    detail.artifact_state = change.state;
    run.details = serde_json::to_string(&detail)?;
    sync_artifact_limit(run)?;
    Ok(())
}

pub fn after_victory(run: &mut RougeRun, event_type: i32) -> Result<(), AppError> {
    let bonus = bonuses(run);
    let (heal, power) = match event_type {
        1 => (bonus.minor_heal, 0),
        2 => (bonus.danger_heal, bonus.danger_power),
        _ => (0, 0),
    };
    if heal > 0 {
        heal_all(run, heal)?;
    }
    run.power = run.power.saturating_add(power).min(run.power_limit);
    apply_map_effects(run, super::artifact_rules::MapTrigger::BattleWin)
}

pub fn shop_price(run: &RougeRun, original: i32) -> i32 {
    let reduction = serde_json::from_str::<bag::RunBag>(&run.bag)
        .ok()
        .map(|bag| {
            super::artifact_rules::evaluate_battle_with_state(
                config::configs::get(),
                &bag,
                run.coin,
                &details(run).artifact_state,
            )
        })
        .map(|effects| {
            effects.shop_price_reduction_per_mille
                + if effects.shop_price_reduction_per_mille > 0 {
                    effects.sale_discount_bonus_per_mille
                } else {
                    0
                }
        })
        .unwrap_or(0)
        .clamp(0, 1000);
    (original.max(0) as i64 * (1000 - reduction) as i64 / 1000).min(i32::MAX as i64) as i32
}

/// Only advertise menu effects whose corresponding server actions exist.
pub fn effect_info(run: &RougeRun) -> Vec<sonettobuf::RougeEffectInfo> {
    let tables = config::configs::get();
    let detail = details(run);
    let mut ids = detail.effects;
    for id in detail.outside_genius.as_deref().unwrap_or_default() {
        if let Some(row) = tables.rouge_genius_branch.get(*id) {
            ids.extend(
                row.effects
                    .split('|')
                    .filter_map(|id| id.parse::<i32>().ok()),
            );
        }
    }
    ids.sort_unstable();
    ids.dedup();
    let mut grouped: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    for id in ids {
        if let Some(effect) = tables
            .rouge_effect
            .get(id)
            .filter(|effect| matches!(effect.r#type, 20 | 21 | 28))
        {
            grouped.entry(effect.r#type).or_default().push(id);
        }
    }
    grouped
        .into_iter()
        .map(|(kind, ids)| sonettobuf::RougeEffectInfo {
            r#type: Some(kind),
            effect_id: ids,
        })
        .collect()
}

pub fn queue_level_recruit(run: &mut RougeRun, old_exp: i32) {
    if team_progress(run.season, run.team_exp).0 > team_progress(run.season, old_exp).0 {
        let at = run.battle_interactive.split('|').count() as i32;
        if run.battle_interactive.is_empty() {
            run.battle_interactive = "5".to_owned();
            run.interactive_index = 0;
        } else {
            run.battle_interactive.push_str("|5");
            if run.interactive_index < 0 {
                run.interactive_index = at;
            }
        }
    }
}

pub(super) fn heal_all(run: &mut RougeRun, rate: i32) -> Result<(), AppError> {
    let mut team: RougeTeamInfo = serde_json::from_str(&run.team)?;
    for life in &mut team.hero_life_list {
        if life.life.unwrap_or(0) > 0 {
            life.life = Some((life.life.unwrap_or(0) + rate).min(1000));
        }
    }
    run.team = serde_json::to_string(&team)?;
    Ok(())
}

pub(super) fn trash_fight(seed: i64, node: i32, event: i32, choice: i32) -> bool {
    let chance = match (event, choice) {
        (106115, 10611501) => 25,
        (1061151, 10611511) => 50,
        (1061152, 10611521) => 75,
        _ => return false,
    };
    use rand::{Rng, SeedableRng};
    let seed = seed as u64 ^ (node as u64).rotate_left(17) ^ (event as u64).rotate_left(31);
    rand::rngs::StdRng::seed_from_u64(seed).random_range(0..100) < chance
}

/// Resolve automatic grants in order, stopping at an actual player selection.
pub fn advance(run: &mut RougeRun, start: usize) -> Result<(), AppError> {
    let tables = config::configs::get();
    let segments: Vec<String> = run
        .battle_interactive
        .split('|')
        .map(str::to_owned)
        .collect();
    run.interactive_index = -1;
    for (index, raw) in segments.iter().enumerate().skip(start) {
        let heal = supported_interactive(raw)
            .filter(|(kind, _)| *kind == INTERACT_HEAL)
            .and_then(|(_, id)| tables.rouge_interactive.get(id))
            .filter(|row| row.r#type == INTERACT_HEAL)
            .and_then(|row| {
                let params = row.type_param.split('#')
                    .map(str::trim).map(str::parse::<i32>)
                    .collect::<Result<Vec<_>, _>>().ok()?;
                match params.as_slice() {
                    [HEAL_ALL, count, rate] if *count > 0 && *rate > 0 => Some(*rate),
                    _ => None,
                }
            });
        if let Some(rate) = heal {
            heal_all(run, rate)?;
            continue;
        }
        if raw == "1#10610203" {
            // Four captured enhanced-rest selections increase the power cap
            // by 20. The 30 base essence is stated by the choice; observed
            // +39 is consistent with the account's +30% permanent growth.
            // Its drop group contains a hidden effect, not an artefact. This
            // same interaction is also used by discovery choice 10610203.
            run.power_limit = run.power_limit.saturating_add(20);
            run.team_exp = run.team_exp.saturating_add(super::genius_bonuses::scale(
                30, bonuses(run).essence_percent,
            ));
            continue;
        }
        if raw == "1#10610206" || raw == "1#10610207" {
            // Neither row is exported; both corresponding options describe
            // 20 essence. The enhanced 10610207 still needs a capture.
            let drop_id = if raw.ends_with("07") { 10610207 } else { 10610206 };
            apply_automatic_drop(run, drop_id)?;
            continue;
        }
        if raw == "1#10610503" || raw == "1#10613702" {
            // These post-loss rewards disagree with the old exported drop
            // amounts. Use the current choice text until captures resolve it.
            if raw == "1#10610503" {
                run.coin = run.coin.saturating_add(super::genius_bonuses::scale(
                    80, bonuses(run).coin_percent,
                ));
            } else {
                run.team_exp = run.team_exp.saturating_add(super::genius_bonuses::scale(
                    40, bonuses(run).essence_percent,
                ));
            }
            continue;
        }
        if raw == "1#10612602" {
            // This row is missing; the parallel paid option uses legendary
            // group 5, matching the current choice's displayed rarity.
            let item = last_reward_drop(
                tables, 5, run.seed as u64,
                (run.node_id as u64).rotate_left(17) ^ 10612602,
                eligible_collections(run).as_ref(),
            ).ok_or(AppError::InvalidRequest)?;
            let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
            bag.add_auto(item)?;
            run.bag = serde_json::to_string(&bag)?;
            continue;
        }
        if raw == "1#10614302" {
            // The captured public-exchange branch grants immediately after
            // selection and adds the received item to the layout. Group 1000
            // is a local stand-in for the server's shared exchange pool.
            let drop = drop_state(run, 10614302, tables).ok_or(AppError::InvalidRequest)?;
            if drop.offers.len() != 1 || drop.select_count != 1 {
                return Err(AppError::InvalidRequest);
            }
            let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
            bag.add_auto(drop.offers[0])?;
            run.bag = serde_json::to_string(&bag)?;
            continue;
        }
        if let Some(item_id) = raw.strip_prefix("8#").and_then(|id| id.parse::<i32>().ok()) {
            // Ending exchanges consume a specific owned key. Return any
            // inlaid items to the warehouse instead of silently deleting them.
            let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
            let index = bag.items.iter().position(|item| item.item_id == item_id)
                .ok_or(AppError::InvalidRequest)?;
            let old = bag.items.remove(index);
            for (id, uid) in old.holes.into_iter().zip(old.hole_ids) {
                if id > 0 && uid > 0 {
                    let mut restored = bag.add(id)?;
                    restored.uid = uid;
                    *bag.items.last_mut().unwrap() = restored;
                }
            }
            run.bag = serde_json::to_string(&bag)?;
            continue;
        }
        if raw == "1#10615006" || raw == "1#10615007" {
            // Both drop rows are absent from the export; the choice display
            // column gives the exact resulting key item.
            let id = if raw.ends_with("06") { 8180502 } else { 8180503 };
            let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
            bag.add_auto(id)?;
            run.bag = serde_json::to_string(&bag)?;
            continue;
        }
        if raw == "1#10611601" || raw == "1#10611602" {
            // Both exported rows point to the same unrestricted pool; the
            // choice text specifies 25%/75% legendary versus a disk.
            use rand::{Rng, SeedableRng};
            let threshold = if raw.ends_with("01") { 25 } else { 75 };
            let salt = if threshold == 25 { 10611601u64 } else { 10611602u64 };
            let mut rng = rand::rngs::StdRng::seed_from_u64(
                run.seed as u64 ^ (run.node_id as u64).rotate_left(17) ^ salt.rotate_left(7),
            );
            let group = if rng.random_range(0..100) < threshold { 5 } else { 1 };
            let item = last_reward_drop(tables, group, run.seed as u64, salt,
                eligible_collections(run).as_ref()).ok_or(AppError::InvalidRequest)?;
            let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
            bag.add_auto(item)?;
            run.bag = serde_json::to_string(&bag)?;
            continue;
        }
        if let Some((kind, id)) = supported_interactive(raw) {
            if kind == INTERACT_DROP {
                if let Some(drop) = drop_state(run, id, tables) {
                    if drop.offers.len() == drop.select_count as usize {
                        apply_automatic_drop(run, id)?;
                        continue;
                    }
                } else if configured_drop(tables, id).is_some() || promised_drop_category(id).is_some() {
                    apply_automatic_drop(run, id)?;
                    continue;
                }
            }
        }
        if interactive_requires_response(raw, tables) {
            run.interactive_index = index as i32;
            break;
        }
    }
    Ok(())
}

/// Captured 3.9 base rewards supersede the older exported experience values.
/// Other drop rows retain their configured values (no universal multiplier is
/// inferred from one party's bonuses).
pub fn reward_exp(drop_id: i32) -> i32 {
    match drop_id {
        1001 => 12,
        1002 => 15,
        1003 => 18,
        1006 => 16,
        1009 => 40,
        1010 => 48,
        1012 => 50,
        1013 => 80,
        _ => configured_drop(config::configs::get(), drop_id)
            .map(|row| row.exp.max(0))
            .unwrap_or(0),
    }
}

impl RougeManager {
    pub(super) async fn resolve_choice(
        self,
        db: &SqlitePool,
        season: i32,
        layer: i32,
        node: i32,
        event: i32,
        choice_id: i32,
    ) -> Result<RougeMapInfo, AppError> {
        let expected = rouge::get_run(db, self.player_id, season)
            .await?
            .ok_or(AppError::InvalidRequest)?;
        let mut run = expected.clone();
        let tables = config::configs::get();
        let graph: map::LayerMap = serde_json::from_str(&run.graph)?;
        if season != 1
            || run.map_type != MAP_TYPE_NORMAL
            || run.layer_id != layer
            || run.node_id != node
            || run.terminal_state != 0
            || pending_interactive(&run, tables).is_some()
            || !graph
                .node(node)
                .is_some_and(|node| node.event_id == event && node.node_type != 0)
        {
            return Err(AppError::InvalidRequest);
        }
        let choice = choices_for_node(tables, &run, node, event)
            .into_iter()
            .find(|choice| choice.id == choice_id)
            .ok_or(AppError::InvalidRequest)?;
        if !choice.version.is_empty() || !choice_is_unlocked(&run, choice) {
            return Err(AppError::InvalidRequest);
        }
        if super::special_events::fountain_choice_ids(event).is_some() {
            return self
                .resolve_fountain_choice(db, expected, event, choice_id)
                .await;
        }
        let mut chosen: HashMap<String, i32> = serde_json::from_str(&run.choices)?;
        if chosen.insert(node.to_string(), choice_id).is_some() {
            return Err(AppError::InvalidRequest);
        }
        run.choices = serde_json::to_string(&chosen)?;
        if matches!(choice_id, 10611101 | 10612001 | 10612101 | 10612401 | 10612402
            | 10612403 | 10614301)
        {
            // Explicit local placeholders for unimplemented event branches.
            // Persist the selection so the node can be left, without starting
            // the configured interaction, battle, cost, or reward.
            run.battle_interactive.clear();
            run.interactive_index = -1;
            run.interactive_refresh = 0;
            finish_node(&mut run)?;
            save_action(db, &expected, &mut run).await?;
            return Ok(map_info(&run));
        }
        let cost = super::special_events::initial_choice_cost(event, choice_id);
        if cost != super::special_events::FixedReward::default() {
            apply_special_reward(&mut run, cost)?;
        }
        // The refuse-bin event explicitly publishes 25%/50%/75% fight
        // chances. The exact server-side enemy rotation is unavailable, so the
        // configured first battle is used as a stable local fallback.
        let trash_fight = trash_fight(run.seed, node, event, choice_id);
        let choice_action = if trash_fight {
            Some(super::special_events::ChoiceAction::ChangeCurrentEvent { event_id: 101902, effect_id: None })
        } else {
            super::special_events::choice_action(event, choice_id)
        };
        if let Some(super::special_events::ChoiceAction::ChangeCurrentEvent { event_id: next_event_id, .. }) = choice_action {
            // A continuation may also have an immediate resource or item drop.
            // Commit the cost and grant together with the new event, so a
            // reconnect cannot replay just one part of the operation.
            run.battle_interactive = if trash_fight { String::new() } else { choice.interactive.clone() };
            advance(&mut run, 0)?;
            run.middle_state = updated_entrust(
                &expected,
                EntrustChange {
                    gained_coin: (run.coin - expected.coin).max(0),
                    spent_coin: (expected.coin - run.coin).max(0),
                    gained_power: (run.power - expected.power).max(0),
                    spent_power: (expected.power - run.power).max(0),
                    collections: serde_json::from_str::<bag::RunBag>(&run.bag)
                        .ok().map(|bag| collection_counts(&bag).values().sum::<i32>()).unwrap_or(0)
                        - serde_json::from_str::<bag::RunBag>(&expected.bag)
                            .ok().map(|bag| collection_counts(&bag).values().sum::<i32>()).unwrap_or(0),
                    ..Default::default()
                },
            )?;
            if run.interactive_index >= 0 {
                let mut detail = details(&run);
                detail.pending_event_transition = Some(PendingEventTransition {
                    node_id: node, event_id: event, choice_id, next_event_id,
                });
                run.details = serde_json::to_string(&detail)?;
                save_action(db, &expected, &mut run).await?;
                return Ok(map_info(&run));
            }
            let mut graph: map::LayerMap = serde_json::from_str(&run.graph)?;
            if trash_fight {
                super::special_events::transition_to(tables, &mut graph, node, next_event_id, None)
                    .map_err(|_| AppError::InvalidRequest)?;
            } else {
                super::special_events::transition_current(tables, &mut graph, node, choice_id)
                    .map_err(|_| AppError::InvalidRequest)?.ok_or(AppError::InvalidRequest)?;
            }
            chosen.remove(&node.to_string());
            run.choices = serde_json::to_string(&chosen)?;
            let mut finished: Vec<i32> = json_ids(&run.finished);
            finished.retain(|id| *id != node);
            run.finished = serde_json::to_string(&finished)?;
            run.graph = serde_json::to_string(&graph)?;
            run.battle_interactive.clear();
            run.interactive_index = -1;
            run.interactive_refresh = 0;
            run.retry_num = 0;
            save_action(db, &expected, &mut run).await?;
            return Ok(map_info(&run));
        }
        run.battle_interactive = choice.interactive.clone();
        run.interactive_refresh = 0;
        if event == 1061441 && matches!(choice_id, 10614411 | 10614412) {
            // Resolve the item saved by this exact earlier Stormtail choice.
            // `9#2` means return plus a copy, not a request to discard two.
            let mut detail = details(&run);
            let source = detail.special_events.placements.iter().find(|placement| {
                placement.layer_id == run.layer_id && placement.node_id == run.node_id
                    && placement.effect_id == 10614401
            }).map(|placement| placement.source).ok_or(AppError::InvalidRequest)?;
            let mut item = detail.special_events.trade_items
                .remove(&super::special_events::trade_key(source))
                .ok_or(AppError::InvalidRequest)?;
            if choice_id == 10614411 {
                let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
                if bag.items.iter().any(|owned| owned.uid == item.uid) {
                    return Err(AppError::InvalidRequest);
                }
                item.row = -1;
                item.col = -1;
                let item_id = item.item_id;
                let returned_uid = item.uid;
                bag.items.push(item);
                let _ = bag.auto_place(returned_uid);
                bag.add_auto(item_id)?;
                run.bag = serde_json::to_string(&bag)?;
                run.battle_interactive.clear();
            }
            run.details = serde_json::to_string(&detail)?;
        }
        match super::special_events::choice_action(event, choice_id) {
            Some(super::special_events::ChoiceAction::Reward(reward)) => {
                apply_special_reward(&mut run, reward)?;
                run.battle_interactive.clear();
            }
            Some(super::special_events::ChoiceAction::Finish) => run.battle_interactive.clear(),
            _ => {}
        }
        if event == 1061381 && matches!(choice_id, 10613811 | 10613812) {
            apply_starry_sky(&mut run, choice_id)?;
        }
        if event == 106136 && choice_id == 10613602 {
            run.power_limit = run.power_limit.saturating_sub(5).max(0);
            run.power = run.power.min(run.power_limit);
        }
        // Observed 3.9 choice cost differs from the unlock threshold (100).
        if choice_id == 10611002 {
            if run.coin < 60 {
                return Err(AppError::InvalidRequest);
            }
            run.coin -= 60;
            run.spent_coin += 60;
        }
        advance(&mut run, 0)?;
        if run.interactive_index < 0 && choice_id == 10611002 {
            queue_next_layer_guarantee(&mut run, choice_id)?;
        }
        // Later encounters are only placed after all required selections have
        // completed. Loss-dependent choices are handled by the loss handler.
        if run.interactive_index < 0 && choice_id == 10612201 {
            replace_terminal_with_treasure(&mut run)?;
        }
        if run.interactive_index < 0 && choice_id != 10612201
            && tables.rouge_effect.get(choice_id).is_some_and(|effect| matches!(effect.r#type, 10 | 12))
        {
            apply_effect(&mut run, choice_id)?;
        }
        if run.interactive_index < 0
            && matches!(choice_id, 10610703 | 10610713 | 10611901 | 10611903 | 10612811 | 10612812)
        {
            let target_type = tables.rouge_effect.get(choice_id)
                .and_then(|effect| effect.type_param.parse::<i32>().ok())
                .ok_or(AppError::InvalidRequest)?;
            replace_path_nodes(&mut run, target_type, false)?;
        }
        if run.interactive_index < 0 && matches!(choice_id, 10614201 | 10614202 | 10614203) {
            let target_type = tables.rouge_effect.get(choice_id)
                .and_then(|effect| effect.type_param.parse::<i32>().ok())
                .ok_or(AppError::InvalidRequest)?;
            replace_path_nodes(&mut run, target_type, true)?;
        }
        queue_level_recruit(&mut run, expected.team_exp);
        run.middle_state = updated_entrust(
            &expected,
            EntrustChange {
                gained_coin: (run.coin - expected.coin).max(0),
                spent_coin: (expected.coin - run.coin).max(0),
                gained_power: (run.power - expected.power).max(0),
                spent_power: (expected.power - run.power).max(0),
                collections: collection_counts(&serde_json::from_str(&run.bag)?)
                    .values()
                    .sum::<i32>()
                    - collection_counts(&serde_json::from_str(&expected.bag)?)
                        .values()
                        .sum::<i32>(),
                finished_event: (run.interactive_index < 0).then_some(event),
                ..Default::default()
            },
        )?;
        super::artifact_lifecycle::prepare(&expected, &mut run)?;
        finish_node(&mut run)?;
        save_action(db, &expected, &mut run).await?;
        Ok(map_info(&run))
    }
    async fn resolve_fountain_choice(
        self,
        db: &SqlitePool,
        expected: RougeRun,
        event: i32,
        choice: i32,
    ) -> Result<RougeMapInfo, AppError> {
        use super::special_events::{self, FountainResolution, FountainSource};
        let mut run = expected.clone();
        let mut detail = details(&run);
        let outcome = match special_events::resolve_fountain(
            &mut detail.special_events,
            FountainSource {
                run_seed: run.seed as u64,
                layer_id: run.layer_id,
                node_id: run.node_id,
            },
            event,
            choice,
            run.coin,
        )
        .map_err(|_| AppError::InvalidRequest)?
        {
            FountainResolution::Replayed(_) => return Ok(map_info(&run)),
            FountainResolution::Apply(outcome) => outcome,
        };
        // Only the explicit net outcome is charged; the displayed eligibility
        // threshold is not an additional stake. Positive grants follow the
        // same outside-growth scaling as other event coin grants.
        if outcome.coin_delta < 0 {
            let cost = outcome.coin_delta.saturating_neg();
            if run.coin < cost {
                return Err(AppError::InvalidRequest);
            }
            run.coin -= cost;
            run.spent_coin = run.spent_coin.saturating_add(cost);
        } else {
            run.coin = run.coin.saturating_add(super::genius_bonuses::scale(
                outcome.coin_delta,
                bonuses(&run).coin_percent,
            ));
        }
        if let Some(id) = outcome.badge_choice.filter(|_| run.coin > expected.coin) {
            super::badges::record_fountain_gain(&mut detail.achievements, outcome.source, id);
        }
        run.details = serde_json::to_string(&detail)?;
        let mut graph: map::LayerMap = serde_json::from_str(&run.graph)?;
        let transition = special_events::fountain_transition_current(
            config::configs::get(),
            &mut graph,
            &outcome,
        )
        .map_err(|_| AppError::InvalidRequest)?;
        let mut choices: HashMap<String, i32> = serde_json::from_str(&run.choices)?;
        let mut finished: Vec<i32> = json_ids(&run.finished);
        if transition.is_some() {
            choices.remove(&run.node_id.to_string());
            finished.retain(|id| *id != run.node_id);
        } else if choices.insert(run.node_id.to_string(), choice).is_some() {
            return Err(AppError::InvalidRequest);
        }
        run.choices = serde_json::to_string(&choices)?;
        run.finished = serde_json::to_string(&finished)?;
        run.graph = serde_json::to_string(&graph)?;
        run.battle_interactive.clear();
        run.interactive_index = -1;
        run.interactive_refresh = 0;
        run.retry_num = 0;
        run.middle_state = updated_entrust(
            &expected,
            EntrustChange {
                gained_coin: (run.coin - expected.coin).max(0),
                spent_coin: (expected.coin - run.coin).max(0),
                finished_event: transition.is_none().then_some(event),
                ..Default::default()
            },
        )?;
        super::artifact_lifecycle::prepare(&expected, &mut run)?;
        if transition.is_none() {
            finish_node(&mut run)?;
        }
        save_action(db, &expected, &mut run).await?;
        Ok(map_info(&run))
    }

    pub async fn compose(
        self,
        db: &SqlitePool,
        season: i32,
        recipe_id: i32,
        ids: &[i64],
    ) -> Result<sonettobuf::RougeItem, AppError> {
        let expected = rouge::get_run(db, self.player_id, season)
            .await?
            .ok_or(AppError::InvalidRequest)?;
        let mut run = expected.clone();
        let recipe = config::configs::get()
            .rouge_synthesis
            .get(recipe_id)
            .ok_or(AppError::InvalidRequest)?;
        if season != 1
            || run.terminal_state != 0
            || run.map_type != MAP_TYPE_MIDDLE
            || pending_interactive(&run, config::configs::get()).is_some()
            || !recipe.version.is_empty()
            || ids.iter().copied().collect::<HashSet<_>>().len() != ids.len()
        {
            return Err(AppError::InvalidRequest);
        }
        let state = middle_state(&run);
        if !state.pieces.iter().any(|piece| {
            piece.index == Some(run.position_index)
                && config::configs::get()
                    .rouge_piece
                    .get(piece.id.unwrap_or_default())
                    .is_some_and(|piece| piece.entrust_type == 1)
        }) {
            return Err(AppError::InvalidRequest);
        }
        let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
        let mut needed: Vec<i32> = recipe
            .synthetics
            .split('#')
            .filter_map(|id| id.parse().ok())
            .collect();
        let mut offered = Vec::new();
        for id in ids {
            let item = bag.item(*id).ok_or(AppError::InvalidRequest)?;
            if collection_shapes::get(item.item_id).is_some_and(|shape| shape.unremovable) {
                return Err(AppError::InvalidRequest);
            }
            offered.push(item.item_id);
        }
        needed.sort_unstable();
        offered.sort_unstable();
        if offered != needed || needed.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        // Add before deleting: the new item's UID must be above every consumed
        // UID. Inlaid disks are returned rather than silently destroyed.
        let mut product = bag.add(recipe.product)?;
        let holes: Vec<(i64, i32)> = bag
            .items
            .iter()
            .filter(|item| ids.contains(&item.uid))
            .flat_map(|item| {
                item.hole_ids
                    .iter()
                    .copied()
                    .zip(item.holes.iter().copied())
            })
            .filter(|(_, item)| *item > 0)
            .collect();
        bag.items.retain(|item| !ids.contains(&item.uid));
        for (uid, item_id) in holes {
            let mut returned = bag.add(item_id)?;
            returned.uid = uid;
            *bag.items.last_mut().unwrap() = returned;
        }
        product = bag.auto_place(product.uid).unwrap_or(product);
        run.bag = serde_json::to_string(&bag)?;
        let mut detail = details(&run);
        *detail.compositions.entry(recipe.product).or_default() += 1;
        run.details = serde_json::to_string(&detail)?;
        save_action(db, &expected, &mut run).await?;
        Ok(bag::RunBag::to_client_item(&product))
    }

    pub async fn active_talent(
        self,
        db: &SqlitePool,
        season: i32,
        index: i32,
    ) -> Result<sonettobuf::RougeTalentTree, AppError> {
        let expected = rouge::get_run(db, self.player_id, season)
            .await?
            .ok_or(AppError::InvalidRequest)?;
        let mut run = expected.clone();
        let start = load_original(db, self.player_id, season).await?;
        let mut detail = details(&run);
        let tree = talent_tree(&start, &run);
        let index = usize::try_from(index).map_err(|_| AppError::InvalidRequest)?;
        if run.terminal_state != 0
            || talent_points(&run) < 1
            || index >= tree.rouge_talent.len()
            || detail
                .active_talents
                .iter()
                .any(|active| active / 2 == index / 2)
            || index >= 2
                && !detail
                    .active_talents
                    .iter()
                    .any(|active| active / 2 + 1 == index / 2)
            || pending_interactive(&run, config::configs::get()).is_some()
        {
            return Err(AppError::InvalidRequest);
        }
        let talent = config::configs::get()
            .rouge_style_talent
            .get(tree.rouge_talent[index].id.unwrap_or_default())
            .ok_or(AppError::InvalidRequest)?;
        detail.active_talents.push(index);
        // The export contains some 3.9 talent references without drop rows.
        // Captured fallback: Pomegranate talent 113 grants a random Legendary
        // artefact. Other missing rows stay explicit, without invented rewards.
        let raw = &talent.interactive;
        if let Some(drop_id) = raw.strip_prefix("1#").and_then(|id| id.parse::<i32>().ok()) {
            if let Some(row) = config::configs::get().rouge_drop.get(drop_id) {
                apply_automatic_drop(&mut run, row.id)?;
            } else if talent.id == 113 {
                let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
                let item_id = last_reward_drop(
                    config::configs::get(),
                    5,
                    run.seed as u64,
                    index as u64,
                    eligible_collections(&run).as_ref(),
                )
                .ok_or(AppError::InvalidRequest)?;
                bag.add_auto(item_id)?;
                run.bag = serde_json::to_string(&bag)?;
            }
        }
        run.details = serde_json::to_string(&detail)?;
        save_action(db, &expected, &mut run).await?;
        Ok(talent_tree(&start, &run))
    }
}

/// Fixed-size grants do not open a selection UI in the captured client.
pub fn apply_automatic_drop(run: &mut RougeRun, drop_id: i32) -> Result<(), AppError> {
    let tables = config::configs::get();
    if drop_id == 10510104 && tables.rouge_drop.get(drop_id).is_none() {
        let drop = drop_state(run, drop_id, tables).ok_or(AppError::InvalidRequest)?;
        if drop.offers.len() != drop.select_count as usize {
            return Err(AppError::InvalidRequest);
        }
        let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
        for id in drop.offers { bag.add_auto(id)?; }
        run.bag = serde_json::to_string(&bag)?;
        return Ok(());
    }
    // This respite reward is referenced by 3.9 but absent from the export.
    if matches!(drop_id, 10610206 | 10610207) {
        run.team_exp = run.team_exp.saturating_add(super::genius_bonuses::scale(
            20,
            bonuses(run).essence_percent,
        ));
        return Ok(());
    }
    let row = configured_drop(tables, drop_id).ok_or(AppError::InvalidRequest)?;
    let drop = drop_state(run, drop_id, tables);
    if (matches!(drop_id, 10610204 | 10610205) || promised_drop_category(drop_id).is_some()) && drop.is_none() {
        // Do not mark a rest reward complete if its configured pool cannot
        // produce the promised items. The choice transaction remains intact.
        return Err(AppError::InvalidRequest);
    }
    if let Some(drop) = drop {
        if drop.offers.len() != drop.select_count as usize {
            return Err(AppError::InvalidRequest);
        }
        let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
        for id in drop.offers {
            bag.add_auto(id)?;
        }
        run.bag = serde_json::to_string(&bag)?;
    }
    run.coin = run.coin.saturating_add(super::genius_bonuses::scale(
        drop_coin(row),
        bonuses(run).coin_percent,
    ));
    run.power = run
        .power
        .saturating_add(row.power)
        .clamp(0, run.power_limit);
    run.team_exp = run.team_exp.saturating_add(super::genius_bonuses::scale(
        row.exp.max(0),
        bonuses(run).essence_percent,
    ));
    Ok(())
}

pub fn apply_effect(run: &mut RougeRun, effect_id: i32) -> Result<(), AppError> {
    let tables = config::configs::get();
    let effect = tables
        .rouge_effect
        .get(effect_id)
        .ok_or(AppError::InvalidRequest)?;
    if matches!(effect.r#type, 10 | 12 | 30) {
        let mut detail = details(run);
        super::special_events::queue_effect(
            tables,
            &mut detail.special_events,
            super::special_events::EffectSource {
                layer_id: run.layer_id,
                node_id: run.node_id,
                origin_id: effect_id,
            },
            effect_id,
        )
        .map_err(|_| AppError::InvalidRequest)?;
        run.details = serde_json::to_string(&detail)?;
        place_special_events(run)?;
        return Ok(());
    }
    let value = effect.type_param.parse::<i32>().ok();
    match (effect.r#type, value) {
        (13, Some(id)) if collection_shapes::get(id).is_some() => {
            let mut bag: bag::RunBag = serde_json::from_str(&run.bag)?;
            bag.add_auto(id)?;
            run.bag = serde_json::to_string(&bag)?;
        }
        (14, Some(amount)) => {
            let amount = if amount > 0 {
                super::genius_bonuses::scale(amount, bonuses(run).coin_percent)
            } else {
                amount
            };
            run.coin = run.coin.saturating_add(amount).max(0);
        }
        (15, Some(amount)) => {
            let amount = if amount > 0 {
                super::genius_bonuses::scale(amount, bonuses(run).essence_percent)
            } else {
                amount
            };
            run.team_exp = run.team_exp.saturating_add(amount).max(0);
        }
        (16, Some(amount)) => run.power_limit = run.power_limit.saturating_add(amount).max(0),
        (17, Some(amount)) => {
            run.power = run.power.saturating_add(amount).clamp(0, run.power_limit)
        }
        _ => {}
    }
    let mut detail = details(run);
    detail.effects.push(effect_id);
    run.details = serde_json::to_string(&detail)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rouge::original_tests::{init_config, insert_hero, test_db};

    async fn started() -> (SqlitePool, RougeManager) {
        init_config();
        let db = test_db().await;
        insert_hero(&db, 1, 1, 3003).await;
        insert_hero(&db, 1, 2, 3051).await;
        let manager = RougeManager::new(1);
        manager
            .select_difficulty(&db, 1, 1, &[], false)
            .await
            .unwrap();
        manager.select_style(&db, 1, 1).await.unwrap();
        manager.select_heroes(&db, 1, &[3003], 0).await.unwrap();
        (db, manager)
    }

    #[test]
    fn battle_life_uses_the_saved_ratio_and_rejects_unrecruited_or_dead_heroes() {
        let mut fight = sonettobuf::Fight {
            attacker: Some(sonettobuf::FightTeam {
                entitys: vec![sonettobuf::FightEntityInfo {
                    model_id: Some(3003),
                    current_hp: Some(1250),
                    attr: Some(sonettobuf::HeroAttribute {
                        hp: Some(1250),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut roster = RougeTeamInfo {
            hero_life_list: vec![RougeHeroLife {
                hero_id: Some(3003),
                life: Some(400),
            }],
            ..Default::default()
        };
        apply_team_life(&mut fight, &roster).unwrap();
        assert_eq!(
            fight.attacker.as_ref().unwrap().entitys[0].current_hp,
            Some(500)
        );
        roster.hero_life_list[0].life = Some(0);
        assert!(apply_team_life(&mut fight, &roster).is_err());
        roster.hero_life_list.clear();
        assert!(apply_team_life(&mut fight, &roster).is_err());
    }

    #[tokio::test]
    async fn refresh_spends_50_then_75_and_insufficient_funds_preserve_stock() {
        let (db, manager) = started().await;
        let expected = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        let mut run = expected.clone();
        let mut graph: map::LayerMap = serde_json::from_str(&run.graph).unwrap();
        let node = graph
            .nodes
            .iter_mut()
            .find(|node| node.node_id == run.node_id)
            .unwrap();
        node.node_type = 7;
        node.event_id = 107010;
        run.graph = serde_json::to_string(&graph).unwrap();
        sqlx::query(
            "UPDATE user_rouge_run SET graph = ?, coin = 125 WHERE user_id = 1 AND season = 1",
        )
        .bind(&run.graph)
        .execute(&db)
        .await
        .unwrap();
        manager
            .shop_refresh(&db, 1, 111, run.node_id, 107010)
            .await
            .unwrap();
        let first = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        assert_eq!(first.coin, 75);
        assert_eq!(
            serde_json::from_str::<shop::ShopState>(&first.shop)
                .unwrap()
                .stock
                .len(),
            8
        );
        manager
            .shop_refresh(&db, 1, 111, run.node_id, 107010)
            .await
            .unwrap();
        let second = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        assert_eq!((second.coin, second.spent_coin), (0, 125));
        assert!(
            manager
                .shop_refresh(&db, 1, 111, run.node_id, 107010)
                .await
                .is_err()
        );
        assert_eq!(
            rouge::get_run(&db, 1, 1).await.unwrap().unwrap().shop,
            second.shop
        );
    }

    #[tokio::test]
    async fn five_areas_allow_choice_exits_and_authorize_the_ending_piece() {
        let (db, manager) = started().await;
        for (layer, next) in [
            (111, Some(122)),
            (122, Some(132)),
            (132, Some(142)),
            (142, Some(151)),
            (151, None),
        ] {
            let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
            assert_eq!(run.layer_id, layer);
            let graph: map::LayerMap = serde_json::from_str(&run.graph).unwrap();
            assert_eq!(
                graph.stages,
                match layer {
                    111 => 5,
                    122 => 6,
                    132 => 7,
                    142 => 8,
                    _ => 6,
                }
            );
            // A sanitized one-node map isolates the exit transition. Captured
            // treasure/rest ids deliberately differ from their shared menu ids.
            let (event, choice, kind) = if layer == 151 {
                // The two supply choices are alternatives for each seeded
                // run. Exercise the one actually advertised by this menu.
                let choice = choices_for_node(config::configs::get(), &run, run.node_id, 108014)
                    .into_iter()
                    .find(|choice| matches!(choice.id, 10810104 | 10810105))
                    .expect("rest menu must contain a supply choice")
                    .id;
                (108014, choice, 8)
            } else {
                (105030, 10510101, 5)
            };
            let graph = map::LayerMap {
                layer_id: layer,
                stages: 1,
                nodes: vec![map::MapNode {
                    stage: 0,
                    node_id: run.node_id,
                    last: vec![],
                    next: vec![],
                    event_id: event,
                    node_type: kind,
                }],
            };
            sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = 1 AND season = 1")
                .bind(serde_json::to_string(&graph).unwrap())
                .execute(&db)
                .await
                .unwrap();
            let result = manager
                .choice_event(&db, 1, layer, run.node_id, event, choice)
                .await
                .unwrap();
            assert_eq!(result.map_type, Some(2));
            assert!(result.cur_interactive.is_none());
            assert!(manager.select_drop(&db, 1, &[0]).await.is_err());
            let middle = result.middle_layer_info.unwrap();
            let mid = middle.middle_layer_id.unwrap();
            manager.piece_move(&db, 1, layer, mid, 1).await.unwrap();
            // Opening and reopening the crafting UI is not a one-shot grant.
            manager
                .piece_talk_select(&db, 1, layer, mid, 1, 1001)
                .await
                .unwrap();
            manager
                .piece_talk_select(&db, 1, layer, mid, 1, 1001)
                .await
                .unwrap();
            if let Some(next) = next {
                assert!(
                    manager
                        .leave_middle_layer(&db, 1, layer, mid, next)
                        .await
                        .is_err()
                );
                if mid == 141 {
                    let priest = middle
                        .piece_info
                        .iter()
                        .find(|piece| piece.id == Some(1410201))
                        .unwrap();
                    manager
                        .piece_move(&db, 1, layer, mid, priest.index.unwrap())
                        .await
                        .unwrap();
                    manager
                        .piece_talk_select(&db, 1, layer, mid, priest.index.unwrap(), 1410201)
                        .await
                        .unwrap();
                }
                manager.piece_move(&db, 1, layer, mid, -1).await.unwrap();
                manager
                    .leave_middle_layer(&db, 1, layer, mid, next)
                    .await
                    .unwrap();
            } else {
                let boss = middle
                    .piece_info
                    .iter()
                    .find(|piece| piece.id == Some(1510501))
                    .unwrap();
                manager
                    .piece_move(&db, 1, layer, mid, boss.index.unwrap())
                    .await
                    .unwrap();
                let map = manager
                    .piece_talk_select(&db, 1, layer, mid, boss.index.unwrap(), 1510501)
                    .await
                    .unwrap();
                assert_eq!(map.map_type, Some(2));
                let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
                assert_eq!(details(&run).end_episode, 2902317);
                assert_eq!(details(&run).end_id, 101);
                assert_eq!(
                    run.terminal_state, 0,
                    "selecting an ending does not win the fight"
                );
            }
        }
    }

    #[tokio::test]
    async fn upgrade_recruits_on_an_ordinary_node_and_talents_have_sibling_gates() {
        let (db, manager) = started().await;
        sqlx::query("UPDATE user_rouge_run SET team_exp = 19, battle_interactive = '12#1001', interactive_index = 0 WHERE user_id = 1 AND season = 1")
            .execute(&db).await.unwrap();
        let (map, _, _, _) = manager.select_drop(&db, 1, &[0]).await.unwrap();
        assert_eq!(map.cur_interactive.as_deref(), Some("5"));
        let info = manager
            .original_info(&db, 1)
            .await
            .unwrap()
            .rouge_info
            .unwrap();
        assert_eq!(
            (
                info.team_level,
                info.team_exp,
                info.team_size,
                info.talent_point
            ),
            (Some(2), Some(11), Some(17), Some(1))
        );
        assert_eq!(info.talent_tree.unwrap().rouge_talent.len(), 18);
        let (_, map) = manager.recruit_heroes(&db, 1, &[3051]).await.unwrap();
        assert_eq!(map.map_type, Some(1));
        assert!(map.cur_interactive.is_none());
        assert!(manager.recruit_heroes(&db, 1, &[]).await.is_err());
        assert!(manager.active_talent(&db, 1, 2).await.is_err());
        let tree = manager.active_talent(&db, 1, 0).await.unwrap();
        assert_eq!(tree.rouge_talent[0].is_active, Some(1));
        assert!(manager.active_talent(&db, 1, 0).await.is_err());
        assert!(manager.active_talent(&db, 1, 1).await.is_err());
        assert_eq!(
            manager
                .original_info(&db, 1)
                .await
                .unwrap()
                .rouge_info
                .unwrap()
                .talent_tree,
            Some(tree)
        );
    }

    #[tokio::test]
    async fn composition_checks_material_instances_and_preserves_recipe_history() {
        let (db, manager) = started().await;
        let expected = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        let mut run = expected.clone();
        run.map_type = 2;
        run.middle_layer_id = 111;
        run.position_index = 1;
        let mut bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
        let a = bag.add(8150014).unwrap();
        let b = bag.add(8150014).unwrap();
        run.bag = serde_json::to_string(&bag).unwrap();
        save(&db, &expected, &run).await.unwrap();
        assert!(manager.compose(&db, 1, 13, &[a.uid, a.uid]).await.is_err());
        assert!(manager.compose(&db, 1, 14, &[a.uid, b.uid]).await.is_err());
        assert_eq!(
            rouge::get_run(&db, 1, 1).await.unwrap().unwrap().bag,
            run.bag
        );
        let product = manager.compose(&db, 1, 13, &[a.uid, b.uid]).await.unwrap();
        assert_eq!(product.item_id, Some(8250015));
        assert!(product.id.unwrap() > b.uid);
        assert!(manager.compose(&db, 1, 13, &[a.uid, b.uid]).await.is_err());
        let run = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        assert_eq!(details(&run).compositions.get(&8250015), Some(&1));
        let bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
        assert!(bag.item(a.uid).is_none() && bag.item(b.uid).is_none());
    }

    #[tokio::test]
    async fn captured_score_components_total_8990_and_rewards_are_credited_once() {
        let (db, manager) = started().await;
        let expected = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        let mut run = expected.clone();
        let mut bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
        for _ in 0..45 {
            bag.add(8130804).unwrap();
        }
        run.bag = serde_json::to_string(&bag).unwrap();
        run.details = serde_json::to_string(&Details {
            end_id: 101,
            compositions: BTreeMap::from([(8250015, 1), (8250017, 1), (8310810, 1)]),
            consume_power: 48,
            ..Default::default()
        })
        .unwrap();
        run.middle_state = serde_json::to_string(&MiddleState {
            pieces: vec![],
            middle_layer_id: 151,
            entrust_id: 0,
            entrust_progress: 0,
            completed_entrusts: vec![1310233, 1110207],
        })
        .unwrap();
        run.spent_coin = 1160;
        run.terminal_state = 1;
        save(&db, &expected, &run).await.unwrap();
        sqlx::query("UPDATE user_rouge_run SET layer_index = 4, minor_count = 3, danger_count = 5, crisis_count = 2, step_count = 27 WHERE user_id = 1 AND season = 1").execute(&db).await.unwrap();
        sqlx::query(
            "UPDATE user_rouge_start SET genius_remainder = 410 WHERE user_id = 1 AND season = 1",
        )
        .execute(&db)
        .await
        .unwrap();
        let (info, result) = manager.end(&db, 1).await.unwrap();
        assert_eq!(info.state, Some(5));
        assert_eq!(result.final_score, Some(8990));
        assert_eq!(result.before_score, Some(8990));
        assert_eq!(result.collection2_score.as_deref(), Some("46#920"));
        assert_eq!(result.end2_score.as_deref(), Some("101#400"));
        assert_eq!(result.badge2_score.as_deref(), Some("2#150|3#150|5#150"));
        assert_eq!(result.add_point, Some(3));
        assert_eq!(result.remain_score2_point, Some(1490));
        assert_eq!(result.add_genius_point, Some(13));
        assert_eq!(result.remain_score2_genius_point, Some(300));
        assert_eq!(manager.end(&db, 1).await.unwrap(), (info, result));
        let outside = manager
            .original_outside_info(&db, 1)
            .await
            .unwrap()
            .rouge_info
            .unwrap();
        assert_eq!(outside.point, Some(11)); // 3 score rewards + 8 Craftmaster's Favors.
        assert_eq!(outside.genius_point, Some(13));
        assert_eq!(
            manager
                .original_info(&db, 1)
                .await
                .unwrap()
                .rouge_info
                .unwrap()
                .state,
            Some(2)
        );
    }

    #[tokio::test]
    async fn difficulty_six_screenshot_score_with_growth_and_carried_remainder() {
        // The screenshot establishes the totals, not the exact growth nodes,
        // earlier remainders or badge telemetry. These synthetic facts exercise
        // one possible explanation without treating it as captured account data.
        let (db, manager) = started().await;
        let expected = rouge::get_run(&db, 1, 1).await.unwrap().unwrap();
        let mut run = expected.clone();
        let mut bag: bag::RunBag = serde_json::from_str(&run.bag).unwrap();
        for _ in 0..65 {
            bag.add(8130804).unwrap();
        }
        run.bag = serde_json::to_string(&bag).unwrap();
        run.details = serde_json::to_string(&Details {
            outside_genius: Some(vec![104, 406, 502, 507]),
            end_id: 103,
            compositions: BTreeMap::from([(8250015, 3)]),
            consume_power: 120,
            achievements: super::super::badges::Progress {
                disk_uids: (1..=15).collect(),
                max_action_damage: 150_000,
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        run.middle_state = serde_json::to_string(&MiddleState {
            pieces: vec![],
            middle_layer_id: 151,
            entrust_id: 0,
            entrust_progress: 0,
            completed_entrusts: vec![1310233, 1110207, 1210207],
        })
        .unwrap();
        run.spent_coin = 1_000;
        run.terminal_state = 1;
        save(&db, &expected, &run).await.unwrap();
        sqlx::query("UPDATE user_rouge_run SET layer_index = 4, minor_count = 4, danger_count = 9, crisis_count = 2 WHERE user_id = 1 AND season = 1")
            .execute(&db).await.unwrap();
        sqlx::query("UPDATE user_rouge_start SET difficulty = 6, point_remainder = 960 WHERE user_id = 1 AND season = 1")
            .execute(&db).await.unwrap();

        let (info, result) = manager.end(&db, 1).await.unwrap();
        assert_eq!(result.normal_fight2_score.as_deref(), Some("4#400"));
        assert_eq!(result.difficult_fight2_score.as_deref(), Some("9#1800"));
        assert_eq!(result.dangerous_fight2_score.as_deref(), Some("2#600"));
        assert_eq!(result.collection2_score.as_deref(), Some("66#1320"));
        assert_eq!(result.layer2_score.as_deref(), Some("5#5000"));
        assert_eq!(result.entrust2_score.as_deref(), Some("3#480"));
        assert_eq!(result.end2_score.as_deref(), Some("103#400"));
        assert_eq!(
            result.badge2_score.as_deref(),
            Some("1#150|2#150|3#150|4#150|5#150|6#150|9#150|12#150")
        );
        assert_eq!(
            (result.before_score, result.score_reward, result.final_score),
            (Some(11_200), Some(170), Some(19_040))
        );
        assert_eq!(
            (result.add_point, result.remain_score2_point),
            (Some(8), Some(0))
        );
        assert_eq!(
            (result.add_genius_point, result.remain_score2_genius_point),
            (Some(27), Some(140))
        );
        assert_eq!(manager.end(&db, 1).await.unwrap(), (info, result));
    }
}

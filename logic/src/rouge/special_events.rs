//! Original-Rouge story branches whose server scripts were not fully exported.
//!
//! Event/choice/item IDs and fixed resource amounts come from `rouge_effect`,
//! `rouge_choice`, `rouge_entrust`, and the supplied Wiki. Local conventions are
//! explicit: type-30 replacements use the first suitable reachable node, nested
//! choices change the current event, and an ambiguous HP cost uses current HP
//! with a nonlethal floor. No official spawn probability is inferred.
//!
//! The caller persists State inside Details and applies grants in the same
//! transaction as the originating choice/victory. This module does not save a
//! run or apply resource/inventory mutations.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::map::{LayerMap, MapNode};

pub const CHALICE_ENTRUST: i32 = 1_310_234;
pub const CHALICE_DISCOVERY: i32 = 106_141;
pub const CHALICE_BATTLE: i32 = 110_109;
pub const ANCIENT_CHALICE: i32 = 8_320_025;
pub const AACHEN_ROSE: i32 = 8_320_907;
pub const LITTLE_CONCH: i32 = 8_180_501;
pub const TEA_PIPE: i32 = 8_230_040;
pub const FOUNTAIN_EVENTS: [i32; 3] = [106113, 1061131, 1061132];

/// A quest giver in one safe zone returns in the next as a reward dialogue.
/// 1210232 -> 1310432 is confirmed by the supplied complete-run capture;
/// the other pairs are identified by their matching character and story text.
/// These follow-ups are not random encounters and must not be spawned without
/// a successful matching entrust.
pub const STORY_FOLLOWUPS: [(i32, i32); 8] = [
    (1110231, 1210431),
    (1110232, 1210432),
    (1210231, 1310431),
    (1210232, 1310432),
    (1210233, 1310433),
    (1310231, 1410431),
    (1310232, 1410432),
    (1310233, 1410433),
];

pub fn story_followup(entrust_id: i32) -> Option<i32> {
    STORY_FOLLOWUPS.iter().find_map(|&(quest, piece)| (quest == entrust_id).then_some(piece))
}

pub fn story_entrust(piece_id: i32) -> Option<i32> {
    STORY_FOLLOWUPS.iter().find_map(|&(quest, piece)| (piece == piece_id).then_some(quest))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EffectSource {
    pub layer_id: i32,
    pub node_id: i32,
    /// The validated choice/piece ID, not an arbitrary client-provided token.
    pub origin_id: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementRequest {
    pub source: EffectSource,
    pub effect_id: i32,
    pub event_id: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextLayerGuarantee {
    pub source: EffectSource,
    pub effect_id: i32,
    pub count: i32,
    pub node_type: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub source: EffectSource,
    pub effect_id: i32,
    pub layer_id: i32,
    pub node_id: i32,
    pub previous_event: i32,
    pub event_id: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BattleSource {
    pub layer_id: i32,
    pub node_id: i32,
    pub event_id: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub pending: Vec<ReplacementRequest>,
    /// Cave effects apply once to the next area, after the cost is paid.
    pub next_layer_guarantees: Vec<NextLayerGuarantee>,
    pub seen_effects: BTreeSet<(EffectSource, i32)>,
    pub placements: Vec<Placement>,
    pub rewarded_battles: BTreeSet<BattleSource>,
    /// Keys are run-seed/layer/node strings so JSON map serialization is stable.
    /// Receipts prevent reconnects from rerolling or applying the same reward.
    pub fountains: BTreeMap<String, FountainProgress>,
    /// Items temporarily surrendered to the Stormtail trade encounter. Keep
    /// the original instance and its inlays until the follow-up is resolved.
    pub trade_items: BTreeMap<String, super::bag::BagItem>,
}

pub fn trade_key(source: EffectSource) -> String {
    format!("{}:{}:{}", source.layer_id, source.node_id, source.origin_id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FountainSource {
    pub run_seed: u64,
    pub layer_id: i32,
    pub node_id: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FountainOutcome {
    pub source: FountainSource,
    pub event_id: i32,
    pub choice_id: i32,
    /// Net change from the displayed outcome, with no hidden upfront stake.
    pub coin_delta: i32,
    /// None means the player selected Leave and no random roll occurred.
    pub won: Option<bool>,
    pub next_event_id: Option<i32>,
    /// Candidate only: caller also checks the actual applied balance increased.
    /// Observation choices are absent from badge 19's configured three IDs.
    pub badge_choice: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FountainProgress {
    /// None means the event has ended.
    pub current_event: Option<i32>,
    pub outcomes: BTreeMap<i32, FountainOutcome>,
}

impl Default for FountainProgress {
    fn default() -> Self {
        Self {
            current_event: Some(FOUNTAIN_EVENTS[0]),
            outcomes: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FountainResolution {
    Apply(FountainOutcome),
    /// Return current map info without applying this old currency delta again.
    Replayed(FountainOutcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FountainError {
    #[error("invalid Fountain source")]
    InvalidSource,
    #[error("unknown Fountain phase")]
    InvalidPhase,
    #[error("choice does not belong to this Fountain phase")]
    InvalidChoice,
    #[error("Fountain phase was skipped or has already ended")]
    PhaseMismatch,
    #[error("insufficient coins for the displayed Fountain threshold")]
    InsufficientCoin,
}

pub fn fountain_choice_ids(event: i32) -> Option<&'static [i32]> {
    match event {
        106113 => Some(&[10611301, 10611302, 10611303]),
        1061131 => Some(&[10611311, 10611312, 10611313]),
        1061132 => Some(&[10611321, 10611322, 10611323]),
        _ => None,
    }
}

fn fountain_won(source: FountainSource, choice: i32) -> bool {
    // The 50/50 chance is explicit in both Throw and Observe descriptions.
    // Only the deterministic sampler/seed derivation is a local convention.
    let mut value = source.run_seed
        ^ (source.layer_id as u64).rotate_left(13)
        ^ (source.node_id as u64).rotate_left(29)
        ^ (choice as u64).rotate_left(43);
    value = value.wrapping_add(0x9e3779b97f4a7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    (value ^ (value >> 31)) & 1 == 0
}

/// Resolve only this three-stage chain. All currency changes and the receipt
/// must be committed with the owning action. The data has no next-stage field:
/// advancing after each Throw/Observe, on either win or loss, is an explicit
/// local convention; it is not claimed as a captured official transition.
///
/// Stage two uses the displayed +60, not the conflicting rouge_drop +80.
/// Thresholds 30/80/120 are eligibility gates, never additional charges.
pub fn resolve_fountain(
    state: &mut State,
    source: FountainSource,
    event: i32,
    choice: i32,
    coin: i32,
) -> Result<FountainResolution, FountainError> {
    if source.layer_id <= 0 || source.node_id < 0 {
        return Err(FountainError::InvalidSource);
    }
    let phase = FOUNTAIN_EVENTS
        .iter()
        .position(|id| *id == event)
        .ok_or(FountainError::InvalidPhase)?;
    let menu = fountain_choice_ids(event).ok_or(FountainError::InvalidPhase)?;
    let selected = menu
        .iter()
        .position(|id| *id == choice)
        .ok_or(FountainError::InvalidChoice)?;
    let key = format!("{}:{}:{}", source.run_seed, source.layer_id, source.node_id);
    if let Some(previous) = state.fountains.get(&key) {
        if let Some(outcome) = previous
            .outcomes
            .get(&choice)
            .filter(|outcome| outcome.event_id == event)
        {
            return Ok(FountainResolution::Replayed(*outcome));
        }
        if previous.current_event != Some(event) {
            return Err(FountainError::PhaseMismatch);
        }
    } else if phase != 0 {
        return Err(FountainError::PhaseMismatch);
    }
    let leave = selected == 2;
    if !leave && coin < [30, 80, 120][phase] {
        return Err(FountainError::InsufficientCoin);
    }
    let won = (!leave).then(|| fountain_won(source, choice));
    let delta = match won {
        Some(true) => [30, 60, 120][phase],
        Some(false) => -[20, 40, 100][phase],
        None => 0,
    };
    let next = if leave {
        None
    } else {
        FOUNTAIN_EVENTS.get(phase + 1).copied()
    };
    let outcome = FountainOutcome {
        source,
        event_id: event,
        choice_id: choice,
        coin_delta: delta,
        won,
        next_event_id: next,
        badge_choice: (selected == 0 && won == Some(true) && delta > 0).then_some(choice),
    };
    let progress = state.fountains.entry(key).or_default();
    progress.current_event = next;
    progress.outcomes.insert(choice, outcome);
    Ok(FountainResolution::Apply(outcome))
}

/// Preserve the current node's path/position while changing its Fountain
/// phase. Caller clears the old choices/finished entry and interaction cursor.
/// A terminal result returns None; caller finishes the existing node normally.
pub fn fountain_transition_current(
    tables: &config::GameDB,
    graph: &mut LayerMap,
    outcome: &FountainOutcome,
) -> Result<Option<Transition>, RuleError> {
    let source = outcome.source;
    if graph.layer_id != source.layer_id {
        return Err(RuleError::InvalidNode(source.node_id));
    }
    let node = graph
        .nodes
        .iter_mut()
        .find(|node| node.node_id == source.node_id)
        .ok_or(RuleError::InvalidNode(source.node_id))?;
    if node.event_id != outcome.event_id
        || fountain_choice_ids(outcome.event_id).is_none_or(|ids| !ids.contains(&outcome.choice_id))
    {
        return Err(RuleError::InvalidEvent(outcome.event_id));
    }
    let Some(next) = outcome.next_event_id else {
        return Ok(None);
    };
    let expected = FOUNTAIN_EVENTS
        .iter()
        .position(|id| *id == outcome.event_id)
        .and_then(|index| FOUNTAIN_EVENTS.get(index + 1))
        .copied();
    if expected != Some(next) {
        return Err(RuleError::InvalidEvent(next));
    }
    let kind = event_type(tables, next)?;
    node.event_id = next;
    node.node_type = kind;
    Ok(Some(Transition {
        node_id: source.node_id,
        previous_event: outcome.event_id,
        event_id: next,
        effect_id: None,
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueResult {
    NotType30,
    AlreadyRequested,
    Queued,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RuleError {
    #[error("unknown or expansion-only target event {0}")]
    InvalidEvent(i32),
    #[error("invalid type-30 effect {0}")]
    InvalidEffect(i32),
    #[error("unknown current node {0}")]
    InvalidNode(i32),
}

fn event_type(tables: &config::GameDB, event: i32) -> Result<i32, RuleError> {
    tables
        .rouge_event(event)
        .filter(|row| row.version.is_empty() && (1..=8).contains(&row.r#type))
        .map(|row| row.r#type)
        .ok_or(RuleError::InvalidEvent(event))
}

/// Queue a configured map replacement exactly once per originating action.
/// The request survives a reconnect or a layer that has no suitable node.
pub fn queue_effect(
    tables: &config::GameDB,
    state: &mut State,
    source: EffectSource,
    effect_id: i32,
) -> Result<QueueResult, RuleError> {
    let Some(row) = tables.rouge_effect.get(effect_id) else {
        return Ok(QueueResult::NotType30);
    };
    // Type 10 schedules a later discovery; type 12 targets a future boss;
    // type 30 is the quest placement already supported by this mode.
    if !matches!(row.r#type, 10 | 12 | 30) {
        return Ok(QueueResult::NotType30);
    }
    if !row.version.is_empty() {
        return Err(RuleError::InvalidEffect(effect_id));
    }
    let event_id = row
        .type_param
        .trim()
        .parse::<i32>()
        .map_err(|_| RuleError::InvalidEffect(effect_id))?;
    let target_type = event_type(tables, event_id)?;
    if row.r#type == 12 && target_type != 3 {
        return Ok(QueueResult::NotType30);
    }
    if !state.seen_effects.insert((source, effect_id)) {
        return Ok(QueueResult::AlreadyRequested);
    }
    state.pending.push(ReplacementRequest {
        source,
        effect_id,
        event_id,
    });
    Ok(QueueResult::Queued)
}

/// The cave's type-8 effect specifies a minimum count and a node type.
pub fn queue_next_layer_guarantee(
    tables: &config::GameDB,
    state: &mut State,
    source: EffectSource,
    effect_id: i32,
) -> Result<QueueResult, RuleError> {
    let row = tables.rouge_effect.get(effect_id).ok_or(RuleError::InvalidEffect(effect_id))?;
    if !matches!(effect_id, 10611001 | 10611002) || source.origin_id != effect_id
        || row.r#type != 8 || !row.version.is_empty()
    {
        return Err(RuleError::InvalidEffect(effect_id));
    }
    let (count, kind) = row.type_param.split_once('#').ok_or(RuleError::InvalidEffect(effect_id))?;
    let count = count.parse::<i32>().map_err(|_| RuleError::InvalidEffect(effect_id))?;
    let node_type = kind.parse::<i32>().map_err(|_| RuleError::InvalidEffect(effect_id))?;
    if count <= 0 || !matches!(node_type, 5 | 7) {
        return Err(RuleError::InvalidEffect(effect_id));
    }
    if !state.seen_effects.insert((source, effect_id)) {
        return Ok(QueueResult::AlreadyRequested);
    }
    state.next_layer_guarantees.push(NextLayerGuarantee { source, effect_id, count, node_type });
    Ok(QueueResult::Queued)
}

/// Apply queued cave guarantees to the next area's generated graph. The
/// captured server converts existing nodes; candidate ordering and, when the
/// local graph is too small, added parallel nodes are local approximations.
pub fn apply_next_layer_guarantees(
    tables: &config::GameDB,
    state: &mut State,
    graph: &mut LayerMap,
    seed: u64,
) -> Result<(), RuleError> {
    let requests: Vec<_> = state.next_layer_guarantees.iter().copied()
        .filter(|request| request.source.layer_id != graph.layer_id).collect();
    if requests.is_empty() {
        return Ok(());
    }
    let pool = super::event_pool(tables);
    let mut required = BTreeMap::from([(1, 1), (2, 1), (5, 1), (6, 1), (7, 1), (8, 1)]);
    for request in &requests {
        let minimum = required.entry(request.node_type).or_insert(0);
        *minimum = (*minimum).max(request.count);
        if !pool.get(&request.node_type).is_some_and(|ids| !ids.is_empty()) {
            return Err(RuleError::InvalidEffect(request.effect_id));
        }
    }
    for request in &requests {
        let events = &pool[&request.node_type];
        while graph.nodes.iter().filter(|node| node.node_type == request.node_type).count()
            < request.count as usize
        {
            let mut counts = BTreeMap::<i32, i32>::new();
            for node in &graph.nodes {
                *counts.entry(node.node_type).or_default() += 1;
            }
            let candidate = graph.nodes.iter().enumerate()
                .filter(|(_, node)| node.stage > 0 && !node.next.is_empty()
                    && node.node_type != request.node_type
                    && !is_scripted(tables, node.event_id)
                    && !state.placements.iter().any(|p| p.layer_id == graph.layer_id && p.node_id == node.node_id)
                    && counts.get(&node.node_type).copied().unwrap_or(0)
                        > required.get(&node.node_type).copied().unwrap_or(0))
                .min_by_key(|(_, node)| (node.stage, node.node_id))
                .map(|(index, _)| index);
            if let Some(index) = candidate {
                let node = &mut graph.nodes[index];
                let pick = seed.wrapping_add(node.node_id as u64) as usize % events.len();
                node.node_type = request.node_type;
                node.event_id = events[pick];
                continue;
            }

            // The local graph may contain fewer eligible nodes than the
            // configured minimum. Add a connected sibling, not an isolated
            // node or an overwrite of a scripted event / terminal.
            let sibling = graph.nodes.iter().filter(|node| node.stage > 0 && !node.next.is_empty())
                .find_map(|node| {
                    (1..=9).map(|suffix| node.stage * 10 + suffix)
                        .find(|id| graph.node(*id).is_none())
                        .map(|id| ((*node).clone(), id))
                })
                .ok_or(RuleError::InvalidEffect(request.effect_id))?;
            let (mut new_node, new_id) = sibling;
            for id in &new_node.last {
                let previous = graph.nodes.iter_mut().find(|node| node.node_id == *id)
                    .ok_or(RuleError::InvalidNode(*id))?;
                previous.next.push(new_id);
            }
            for id in &new_node.next {
                let following = graph.nodes.iter_mut().find(|node| node.node_id == *id)
                    .ok_or(RuleError::InvalidNode(*id))?;
                following.last.push(new_id);
            }
            new_node.node_id = new_id;
            new_node.node_type = request.node_type;
            new_node.event_id = events[seed.wrapping_add(new_id as u64) as usize % events.len()];
            graph.nodes.push(new_node);
            graph.nodes.sort_by_key(|node| (node.stage, node.node_id));
        }
    }
    state.next_layer_guarantees.retain(|request| request.source.layer_id == graph.layer_id);
    Ok(())
}

pub(super) fn descendants(graph: &LayerMap, from: i32) -> Result<BTreeSet<i32>, RuleError> {
    let start = graph.node(from).ok_or(RuleError::InvalidNode(from))?;
    let mut queue: VecDeque<i32> = start.next.iter().copied().collect();
    let mut reached = BTreeSet::new();
    while let Some(id) = queue.pop_front() {
        if reached.insert(id)
            && let Some(node) = graph.node(id)
        {
            queue.extend(node.next.iter().copied());
        }
    }
    reached.remove(&from);
    Ok(reached)
}

pub(super) fn is_scripted(tables: &config::GameDB, event: i32) -> bool {
    matches!(event, 106_151..=106_154 | 1_061_511 | 1_061_521 | 301_901)
        || tables.rouge_effect.iter().any(|effect| {
            matches!(effect.r#type, 10 | 30) && effect.type_param.trim().parse::<i32>().ok() == Some(event)
        })
}

fn replaceable(tables: &config::GameDB, node: &MapNode) -> bool {
    // Preserve start/leaf and the layer's guaranteed shop, respite and treasure.
    node.stage > 0
        && !node.next.is_empty()
        && matches!(node.node_type, 1 | 2 | 6)
        && !is_scripted(tables, node.event_id)
}

/// Place requests in stable order, preferring an existing node of the target
/// type. `after_node=None` means a newly generated layer, starting at its entry.
/// `resolved` must contain both finished nodes and choices already completed.
/// Missing space leaves the request queued; it never overwrites a resolved or
/// unreachable branch, a previously placed story, or the mandatory leaf.
pub fn place_pending(
    tables: &config::GameDB,
    state: &mut State,
    graph: &mut LayerMap,
    after_node: Option<i32>,
    resolved: &BTreeSet<i32>,
) -> Result<Vec<Placement>, RuleError> {
    let from = after_node
        .or_else(|| graph.start_node().map(|node| node.node_id))
        .ok_or(RuleError::InvalidNode(0))?;
    let from_stage = graph.node(from).ok_or(RuleError::InvalidNode(from))?.stage;
    let reachable = descendants(graph, from)?;
    // Validate first so an invalid later request cannot partially consume work.
    let types = state
        .pending
        .iter()
        .map(|request| event_type(tables, request.event_id))
        .collect::<Result<Vec<_>, _>>()?;
    let mut placed = Vec::new();
    let mut remaining = Vec::new();
    for (request, target_type) in state.pending.iter().copied().zip(types) {
        let candidate = graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                node.stage > from_stage
                    && reachable.contains(&node.node_id)
                    && !resolved.contains(&node.node_id)
                    && (if target_type == 3 {
                        node.node_type == 3
                    } else {
                        replaceable(tables, node)
                    })
                    && !state.placements.iter().any(|placement| {
                        placement.layer_id == graph.layer_id && placement.node_id == node.node_id
                    })
            })
            .min_by_key(|(_, node)| (node.node_type != target_type, node.stage, node.node_id))
            .map(|(index, _)| index);
        let Some(index) = candidate else {
            remaining.push(request);
            continue;
        };
        let node = &mut graph.nodes[index];
        let placement = Placement {
            source: request.source,
            effect_id: request.effect_id,
            layer_id: graph.layer_id,
            node_id: node.node_id,
            previous_event: node.event_id,
            event_id: request.event_id,
        };
        node.event_id = request.event_id;
        node.node_type = target_type;
        placed.push(placement);
        state.placements.push(placement);
    }
    state.pending = remaining;
    Ok(placed)
}

/// Stop an unplaced quest event when its entrust is explicitly abandoned.
pub fn cancel_entrust(state: &mut State, entrust_id: i32) {
    state
        .pending
        .retain(|request| request.effect_id != entrust_id);
}

/// Explicit phase menus: dividing the exported choice IDs by 100 incorrectly
/// exposes the second-stage rewards in the first stage, and gives stage two no
/// choices at all (`1061511 -> 10615111/12`, likewise for `1061521`).
pub fn choice_ids(event: i32) -> Option<&'static [i32]> {
    if let Some(ids) = fountain_choice_ids(event) {
        return Some(ids);
    }
    Some(match event {
        CHALICE_DISCOVERY => &[10_614_101, 10_614_102],
        106_151 => &[10_615_101, 10_615_102],
        1_061_511 => &[10_615_111, 10_615_112],
        106_152 => &[10_615_201, 10_615_202],
        1_061_521 => &[10_615_211, 10_615_212],
        106_153 => &[10_615_301, 10_615_302],
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FixedReward {
    pub grant_items: &'static [i32],
    pub coin_gain: i32,
    /// A strict cost: reject when the current balance is below this amount.
    pub coin_cost: i32,
    /// Consume up to this amount; the conch choice explicitly permits zero.
    pub power_cost_up_to: i32,
    /// Local convention matches the base repair shop: lose this fraction of
    /// current life, keep dead heroes dead and living heroes at >=1 life unit.
    pub current_life_cost_per_mille: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceAction {
    ChangeCurrentEvent {
        event_id: i32,
        /// Present for a table-confirmed type-30 transition.
        effect_id: Option<i32>,
    },
    Reward(FixedReward),
    Finish,
}

/// Fixed outcomes from the displayed choice data. Returning None means this
/// module owns neither that event nor that choice/phase combination.
pub fn choice_action(event: i32, choice: i32) -> Option<ChoiceAction> {
    // Fountain requires its persisted random resolver, not the generic fixed
    // drop path. In particular the exported +80 stage-two row is not applied.
    if fountain_choice_ids(event).is_some() {
        return None;
    }
    // These transitions are supported by the supplied normal-server captures
    // or by unambiguous two-menu choices in the shipped event text. In cases
    // where the original server's random branch is unknown, use the observed
    // continuation rather than claiming to reproduce its probability.
    let next = match (event, choice) {
        (106109, 10610901) => Some(1061091),
        (1061091, 10610911) => Some(1061092),
        (106115, 10611501) => Some(1061151),
        (1061151, 10611511) => Some(1061152),
        (106125, 10612501) => Some(1061251),
        (106125, 10612502) => Some(1061252),
        (106128, 10612801) => Some(1061281),
        (106133, 10613301) => Some(1061331),
        (106134, 10613401) => Some(1061341),
        (106135, 10613501) => Some(1061351),
        (106138, 10613801) => Some(1061381),
        (106107, 10610701) | (1061071, 10610711) => Some(101901),
        (106123, 10612302) => Some(101906),
        (1061331, 10613311 | 10613312) => Some(101907),
        (1061341, 10613411) => Some(101908),
        (1061342, 10613421) => Some(101909),
        (1061343, 10613431) => Some(101910),
        (1061351, 10613514) => Some(101911),
        (106137, 10613701) => Some(101912),
        // Illustration 36 links Gliding Adventure to Emergency Landing.
        (106139, 10613901) => Some(101915),
        (1061311, 10613113) => Some(101914),
        (1061451, 10614511) => Some(101913),
        (1061452, 10614521) => Some(101926),
        (1061471, 10614711) => Some(101927),
        (1061472, 10614721) => Some(101928),
        (1061491, 10614911) => Some(101929),
        (1061492, 10614921) => Some(101930),
        _ => None,
    };
    if let Some(event_id) = next {
        return Some(ChoiceAction::ChangeCurrentEvent { event_id, effect_id: None });
    }
    if event == 1061351 {
        // The displayed descriptions identify the reward; the exported drop
        // rows for these two choices instead point to unrelated rewards.
        return match choice {
            10613512 => Some(ChoiceAction::Reward(FixedReward {
                grant_items: &[TEA_PIPE], power_cost_up_to: 20, ..Default::default()
            })),
            10613513 => Some(ChoiceAction::Reward(FixedReward {
                grant_items: &[TEA_PIPE], ..Default::default()
            })),
            _ => None,
        };
    }
    if event == 106142 {
        let item = match choice {
            10614201 => 8_220_409, // Black Goat's Horn
            10614202 => 8_220_051, // Coffee and Numbers
            10614203 => 8_230_714, // Cat's Eye Ring
            _ => return None,
        };
        let grant_items: &'static [i32] = match item {
            8_220_409 => &[8_220_409],
            8_220_051 => &[8_220_051],
            _ => &[8_230_714],
        };
        return Some(ChoiceAction::Reward(FixedReward { grant_items, ..Default::default() }));
    }
    if !choice_ids(event)?.contains(&choice) {
        return None;
    }
    Some(match choice {
        10_614_101 => ChoiceAction::ChangeCurrentEvent {
            event_id: CHALICE_BATTLE,
            effect_id: Some(10_614_101),
        },
        10_615_101 => ChoiceAction::ChangeCurrentEvent {
            event_id: 1_061_511,
            effect_id: None,
        },
        10_615_201 => ChoiceAction::ChangeCurrentEvent {
            event_id: 1_061_521,
            effect_id: None,
        },
        10_615_102 => ChoiceAction::Reward(FixedReward {
            coin_gain: 100,
            ..Default::default()
        }),
        10_615_111 => ChoiceAction::Reward(FixedReward {
            grant_items: &[LITTLE_CONCH],
            power_cost_up_to: 50,
            ..Default::default()
        }),
        10_615_211 => ChoiceAction::Reward(FixedReward {
            grant_items: &[ANCIENT_CHALICE],
            current_life_cost_per_mille: 750,
            ..Default::default()
        }),
        10_615_301 => ChoiceAction::Reward(FixedReward {
            grant_items: &[AACHEN_ROSE],
            coin_cost: 300,
            ..Default::default()
        }),
        _ => ChoiceAction::Finish,
    })
}

/// Choice costs omitted by the exported drop rows. The reward/drop pipeline
/// still runs after these are charged, so the two operations commit together.
pub fn initial_choice_cost(event: i32, choice: i32) -> FixedReward {
    let coin_cost = match (event, choice) {
        (106105, 10610502) | (106114, 10611401) | (106132, 10613202) => 80,
        (106107, 10610702) | (1061321, 10613211) => 30,
        (106114, 10611402) => 120,
        (106121, 10612103) | (1061311, 10613111) | (106134, 10613401)
            | (106145, 10614501) | (106147, 10614701) | (106149, 10614901) => 50,
        (1061252, 10612521 | 10612522 | 10612523) => 60,
        (106126, 10612601) | (106145, 10614502) | (106147, 10614702)
            | (106149, 10614902) => 150,
        (106132, 10613201) => 40,
        (1061321, 10613212) | (1061322, 10613221) => 70,
        (1061322, 10613222) => 140,
        _ => 0,
    };
    let current_life_cost_per_mille = match (event, choice) {
        (106106, 10610601) | (106112, 10611202) => 400,
        (106108, 10610801) | (1061091, 10610911) | (106128, 10612801)
            | (106136, 10613601) => 300,
        (106109, 10610901) | (1061381, 10613813) => 150,
        (1061092, 10610921) => 600,
        (106116, 10611601) | (106137, 10613703) => 250,
        (106116, 10611602) => 750,
        (106120, 10612002) => 800,
        (1061351, 10613511) => 500,
        _ => 0,
    };
    let power_cost_up_to = match (event, choice) {
        (106107, 10610703) => 30,
        (106112, 10611201) => 10,
        (106120, 10612004) | (106127, 10612702) | (106130, 10613003) => 20,
        _ => 0,
    };
    FixedReward { coin_cost, current_life_cost_per_mille, power_cost_up_to, ..Default::default() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    pub node_id: i32,
    pub previous_event: i32,
    pub event_id: i32,
    pub effect_id: Option<i32>,
}

/// Change the current node's script without changing its path or position.
/// The caller must remove this node from `choices`/`finished`, reset the old
/// interactive pipeline/retry count, and save everything atomically. Otherwise
/// the old phase's selection incorrectly marks the new phase as finished.
pub fn transition_current(
    tables: &config::GameDB,
    graph: &mut LayerMap,
    node_id: i32,
    choice: i32,
) -> Result<Option<Transition>, RuleError> {
    let index = graph
        .nodes
        .iter()
        .position(|node| node.node_id == node_id)
        .ok_or(RuleError::InvalidNode(node_id))?;
    let previous_event = graph.nodes[index].event_id;
    let Some(ChoiceAction::ChangeCurrentEvent {
        event_id,
        effect_id,
    }) = choice_action(previous_event, choice)
    else {
        return Ok(None);
    };
    transition_to(tables, graph, node_id, event_id, effect_id).map(Some)
}

pub fn transition_to(
    tables: &config::GameDB, graph: &mut LayerMap, node_id: i32,
    event_id: i32, effect_id: Option<i32>,
) -> Result<Transition, RuleError> {
    let index = graph.nodes.iter().position(|node| node.node_id == node_id)
        .ok_or(RuleError::InvalidNode(node_id))?;
    let previous_event = graph.nodes[index].event_id;
    let target_type = event_type(tables, event_id)?;
    graph.nodes[index].event_id = event_id;
    graph.nodes[index].node_type = target_type;
    Ok(Transition { node_id, previous_event, event_id, effect_id })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattleKeyReward {
    pub reward: FixedReward,
    pub complete_entrust: Option<i32>,
}

/// Extra story keys, separate from the battle's ordinary coin/drop reward.
/// Grant timing is a local convention: once at successful battle completion.
/// No key or completion is issued on failure or for an unrelated active quest.
pub fn complete_battle(
    state: &mut State,
    source: BattleSource,
    entrust_id: i32,
    won: bool,
) -> Option<BattleKeyReward> {
    if !won || state.rewarded_battles.contains(&source) {
        return None;
    }
    let (item, complete_entrust) = match source.event_id {
        CHALICE_BATTLE if entrust_id == CHALICE_ENTRUST => (ANCIENT_CHALICE, Some(CHALICE_ENTRUST)),
        301_901 => (AACHEN_ROSE, None),
        101_911 => (TEA_PIPE, None),
        _ => return None,
    };
    state.rewarded_battles.insert(source);
    Some(BattleKeyReward {
        reward: FixedReward {
            grant_items: match item {
                ANCIENT_CHALICE => &[ANCIENT_CHALICE],
                TEA_PIPE => &[TEA_PIPE],
                _ => &[AACHEN_ROSE],
            },
            ..Default::default()
        },
        complete_entrust,
    })
}

/// The three initial variants are exchanged by growth effects 34001/35001.
/// The remaining IDs are subsequent phases, never independent map encounters.
pub fn birds_spawn_variant(genius: &[i32]) -> Option<i32> {
    if !genius.contains(&801) {
        None
    } else if genius.contains(&807) {
        Some(106_118)
    } else if genius.contains(&804) {
        Some(1_061_184)
    } else {
        Some(1_061_187)
    }
}

pub fn is_birds_event(event: i32) -> bool {
    event == 106_118 || (1_061_181..=1_061_188).contains(&event)
}

/// A donation progresses only after the selected collection was actually lost.
pub fn birds_donation_target(event: i32, choice: i32) -> Option<i32> {
    match (event, choice) {
        (106_118, 10_611_801) => Some(1_061_181),
        (1_061_181, 10_611_811) => Some(1_061_182),
        (1_061_182, 10_611_821) => Some(1_061_183),
        (1_061_184, 10_611_841) => Some(1_061_185),
        (1_061_185, 10_611_851) => Some(1_061_186),
        (1_061_187, 10_611_871) => Some(1_061_188),
        _ => None,
    }
}

/// Bounded local spawn rules for the missing server-side story prerequisites.
/// Entrust targets and nested phases only enter through their owning scripts.
/// The Wiki requires prior101 for103/104. The conch references in the text are
/// honored by requiring it before randomly offering106152/106153. Their exact
/// official ordering/weights are unknown, so no probability is invented here.
pub fn can_spawn_randomly(
    tables: &config::GameDB,
    event: i32,
    passed_endings: &[i32],
    owned_items: &[i32],
) -> bool {
    if event_type(tables, event).is_err() {
        return false;
    }
    if event >= 1_000_000
        && tables.rouge_choice_event.get(event).is_some()
        && tables.rouge_choice_event.get(event / 10).is_some()
    {
        return false;
    }
    if matches!(event, 1_061_511 | 1_061_521 | 1_061_131 | 1_061_132)
        || tables.rouge_effect.iter().any(|effect| {
            effect.r#type == 30 && effect.type_param.trim().parse::<i32>().ok() == Some(event)
        })
    {
        return false;
    }
    match event {
        301_901 | 106_151 => passed_endings.contains(&101),
        106_152 | 106_153 => passed_endings.contains(&101) && owned_items.contains(&LITTLE_CONCH),
        _ => true,
    }
}

#[cfg(test)]
#[path = "fountain_tests.rs"]
mod fountain_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> &'static config::GameDB {
        super::super::original_tests::init_config();
        config::configs::get()
    }

    fn source(origin_id: i32) -> EffectSource {
        EffectSource {
            layer_id: 131,
            node_id: 0,
            origin_id,
        }
    }

    fn graph() -> LayerMap {
        LayerMap {
            layer_id: 141,
            stages: 5,
            nodes: vec![
                MapNode {
                    stage: 0,
                    node_id: 1,
                    last: vec![],
                    next: vec![11, 12],
                    event_id: 0,
                    node_type: 0,
                },
                MapNode {
                    stage: 1,
                    node_id: 11,
                    last: vec![1],
                    next: vec![21],
                    event_id: 106103,
                    node_type: 6,
                },
                MapNode {
                    stage: 1,
                    node_id: 12,
                    last: vec![1],
                    next: vec![21],
                    event_id: 101101,
                    node_type: 1,
                },
                MapNode {
                    stage: 2,
                    node_id: 21,
                    last: vec![11, 12],
                    next: vec![31],
                    event_id: 107010,
                    node_type: 7,
                },
                MapNode {
                    stage: 3,
                    node_id: 31,
                    last: vec![21],
                    next: vec![41],
                    event_id: 106103,
                    node_type: 6,
                },
                MapNode {
                    stage: 4,
                    node_id: 41,
                    last: vec![31],
                    next: vec![],
                    event_id: 103401,
                    node_type: 3,
                },
            ],
        }
    }

    #[test]
    fn cave_guarantees_survive_reload_and_apply_only_to_the_next_area() {
        let tables = tables();
        let mut state = State::default();
        for choice in [10611001, 10611002] {
            assert_eq!(
                queue_next_layer_guarantee(tables, &mut state, source(choice), choice).unwrap(),
                QueueResult::Queued,
            );
        }
        let mut state: State = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        let mut same_area = graph();
        same_area.layer_id = 131;
        let unchanged = same_area.clone();
        apply_next_layer_guarantees(tables, &mut state, &mut same_area, 42).unwrap();
        assert_eq!(same_area, unchanged);
        assert_eq!(state.next_layer_guarantees.len(), 2);

        let mut next = graph();
        let terminal = next.node(41).unwrap().clone();
        apply_next_layer_guarantees(tables, &mut state, &mut next, 42).unwrap();
        assert!(state.next_layer_guarantees.is_empty());
        assert!(next.nodes.iter().filter(|node| node.node_type == 7).count() >= 4);
        assert!(next.nodes.iter().filter(|node| node.node_type == 5).count() >= 5);
        assert_eq!(next.node(41).unwrap(), &terminal);
        for node in &next.nodes {
            for next_id in &node.next {
                assert!(next.node(*next_id).unwrap().last.contains(&node.node_id));
            }
            for last_id in &node.last {
                assert!(next.node(*last_id).unwrap().next.contains(&node.node_id));
            }
        }
        let after = next.clone();
        apply_next_layer_guarantees(tables, &mut state, &mut next, 42).unwrap();
        assert_eq!(next, after);
        assert_eq!(
            queue_next_layer_guarantee(tables, &mut state, source(10611002), 10611002).unwrap(),
            QueueResult::AlreadyRequested,
        );
    }

    #[test]
    fn accepted_chalice_entrust_survives_reconnect_and_places_only_once() {
        let tables = tables();
        let mut state = State::default();
        assert_eq!(
            queue_effect(tables, &mut state, source(CHALICE_ENTRUST), CHALICE_ENTRUST).unwrap(),
            QueueResult::Queued
        );
        let saved = serde_json::to_string(&state).unwrap();
        let mut state: State = serde_json::from_str(&saved).unwrap();
        let mut graph = graph();
        let original = graph.clone();
        let placed = place_pending(tables, &mut state, &mut graph, None, &BTreeSet::new()).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].node_id, 11);
        assert_eq!(graph.node(11).unwrap().event_id, CHALICE_DISCOVERY);
        assert!(state.pending.is_empty());
        for (before, after) in original.nodes.iter().zip(&graph.nodes) {
            assert_eq!((&before.last, &before.next), (&after.last, &after.next));
            if before.node_id != 11 {
                assert_eq!(before, after);
            }
        }
        assert_eq!(
            queue_effect(tables, &mut state, source(CHALICE_ENTRUST), CHALICE_ENTRUST).unwrap(),
            QueueResult::AlreadyRequested
        );
        assert!(
            place_pending(tables, &mut state, &mut graph, None, &BTreeSet::new())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn replacements_preserve_resolved_nodes_sibling_branches_and_utility_leaf() {
        let tables = tables();
        let mut state = State::default();
        queue_effect(tables, &mut state, source(CHALICE_ENTRUST), CHALICE_ENTRUST).unwrap();
        let mut graph = graph();
        let placed = place_pending(
            tables,
            &mut state,
            &mut graph,
            Some(11),
            &BTreeSet::from([21]),
        )
        .unwrap();
        assert_eq!(placed[0].node_id, 31);
        assert_eq!(graph.node(12).unwrap().event_id, 101101);
        assert_eq!(graph.node(21).unwrap().node_type, 7);
        assert_eq!(graph.node(41).unwrap().node_type, 3);

        let mut blocked = State::default();
        queue_effect(
            tables,
            &mut blocked,
            source(CHALICE_ENTRUST),
            CHALICE_ENTRUST,
        )
        .unwrap();
        assert!(
            place_pending(tables, &mut blocked, &mut graph, Some(31), &BTreeSet::new())
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            blocked.pending.len(),
            1,
            "carry forward rather than overwrite the leaf"
        );
        cancel_entrust(&mut blocked, CHALICE_ENTRUST);
        assert!(blocked.pending.is_empty());
    }

    #[test]
    fn current_discovery_changes_into_the_configured_quest_fight() {
        let tables = tables();
        let mut graph = graph();
        graph.nodes[1].event_id = CHALICE_DISCOVERY;
        let change = transition_current(tables, &mut graph, 11, 10_614_101)
            .unwrap()
            .unwrap();
        assert_eq!(change.event_id, CHALICE_BATTLE);
        assert_eq!(change.effect_id, Some(10_614_101));
        assert_eq!(
            tables.rouge_fight_episode(graph.node(11).unwrap().event_id),
            Some(2902507)
        );
        assert_eq!(graph.node(11).unwrap().node_type, 2);
        assert!(
            transition_current(tables, &mut graph, 11, 10_614_101)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn boss_discovery_effect_targets_the_future_boss_and_survives_reload() {
        let tables = tables();
        let mut state = State::default();
        let origin = EffectSource { layer_id: 141, node_id: 11, origin_id: 10613101 };
        assert_eq!(queue_effect(tables, &mut state, origin, 10613101).unwrap(), QueueResult::Queued);
        let mut state: State = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        let mut graph = graph();
        let placed = place_pending(tables, &mut state, &mut graph, Some(11), &BTreeSet::new()).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].node_id, 41);
        assert_eq!(graph.node(41).unwrap().event_id, 103403);
        assert_eq!(graph.node(41).unwrap().node_type, 3);
        assert!(state.pending.is_empty());
    }

    #[test]
    fn nested_menus_cannot_skip_directly_to_rewards() {
        let tables = tables();
        for (first, second, next, terminal) in [
            (106151, 10615101, 1061511, 10615111),
            (106152, 10615201, 1061521, 10615211),
        ] {
            assert!(!choice_ids(first).unwrap().contains(&terminal));
            assert!(choice_action(first, terminal).is_none());
            let mut graph = graph();
            graph.nodes[1].event_id = first;
            transition_current(tables, &mut graph, 11, second)
                .unwrap()
                .unwrap();
            assert_eq!(graph.node(11).unwrap().event_id, next);
            assert!(choice_ids(next).unwrap().contains(&terminal));
            assert!(matches!(
                choice_action(next, terminal),
                Some(ChoiceAction::Reward(_))
            ));
        }
        for event in [106141, 106151, 1061511, 106152, 1061521, 106153] {
            for id in choice_ids(event).unwrap() {
                assert!(
                    tables.rouge_choice.get(*id).is_some(),
                    "choice{id} must be real"
                );
            }
        }
    }

    #[test]
    fn key_choice_costs_are_bounded_by_the_displayed_data() {
        let Some(ChoiceAction::Reward(conch)) = choice_action(1061511, 10615111) else {
            panic!()
        };
        assert_eq!(conch.grant_items, &[LITTLE_CONCH]);
        assert_eq!(conch.power_cost_up_to, 50);
        let Some(ChoiceAction::Reward(chalice)) = choice_action(1061521, 10615211) else {
            panic!()
        };
        assert_eq!(chalice.grant_items, &[ANCIENT_CHALICE]);
        assert_eq!(chalice.current_life_cost_per_mille, 750);
        let Some(ChoiceAction::Reward(rose)) = choice_action(106153, 10615301) else {
            panic!()
        };
        assert_eq!(rose.grant_items, &[AACHEN_ROSE]);
        assert_eq!(rose.coin_cost, 300);
        assert_eq!(choice_action(1061511, 10615112), Some(ChoiceAction::Finish));
        assert_eq!(choice_action(106141, 10614102), Some(ChoiceAction::Finish));
    }

    #[test]
    fn successful_battle_keys_are_extra_once_only_and_match_the_active_entrust() {
        let mut state = State::default();
        let source = BattleSource {
            layer_id: 141,
            node_id: 11,
            event_id: CHALICE_BATTLE,
        };
        assert!(complete_battle(&mut state, source, CHALICE_ENTRUST, false).is_none());
        assert!(complete_battle(&mut state, source, 0, true).is_none());
        let reward = complete_battle(&mut state, source, CHALICE_ENTRUST, true).unwrap();
        assert_eq!(reward.reward.grant_items, &[ANCIENT_CHALICE]);
        assert_eq!(reward.complete_entrust, Some(CHALICE_ENTRUST));
        let mut state: State =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        assert!(complete_battle(&mut state, source, CHALICE_ENTRUST, true).is_none());
        let aachen = BattleSource {
            event_id: 301901,
            ..source
        };
        assert_eq!(
            complete_battle(&mut state, aachen, 0, true)
                .unwrap()
                .reward
                .grant_items,
            &[AACHEN_ROSE]
        );
    }

    #[test]
    fn random_generation_never_spawns_internal_phases_or_locked_story_keys() {
        let tables = tables();
        for event in [106141, 110109, 1061511, 1061521] {
            assert!(!can_spawn_randomly(tables, event, &[101], &[LITTLE_CONCH]));
        }
        for event in [106151, 301901] {
            assert!(!can_spawn_randomly(tables, event, &[], &[]));
            assert!(!can_spawn_randomly(tables, event, &[102], &[LITTLE_CONCH]));
            assert!(can_spawn_randomly(tables, event, &[101], &[]));
        }
        for event in [106152, 106153] {
            assert!(!can_spawn_randomly(tables, event, &[101], &[]));
            assert!(!can_spawn_randomly(tables, event, &[], &[LITTLE_CONCH]));
            assert!(!can_spawn_randomly(tables, event, &[102], &[LITTLE_CONCH]));
            assert!(can_spawn_randomly(tables, event, &[101], &[LITTLE_CONCH]));
        }
        assert!(can_spawn_randomly(tables, 106103, &[], &[]));
        assert!(!can_spawn_randomly(tables, -1, &[101], &[LITTLE_CONCH]));
        for event in tables
            .rouge_event
            .iter()
            .filter(|event| !event.version.is_empty())
        {
            assert!(!can_spawn_randomly(
                tables,
                event.id,
                &[101],
                &[LITTLE_CONCH]
            ));
        }
    }
}

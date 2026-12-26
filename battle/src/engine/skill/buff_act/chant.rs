use super::registry::{BuffActKind, RuntimeContext};
use crate::engine::{
    event::{kind::EventKind, payload::BattleEvent},
    manager::{
        BattleManagers,
        buff::{
            BuffActInfoMarkerResult, BuffCommand, BuffGrant, BuffRemove, BuffRemoveSelector,
            BuffSetState, BuffStatus,
        },
    },
    skill::{
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        effect::{ParsedBehavior, SkillEffectCatalog},
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};

fn grant(
    origin: crate::engine::skill::rule::CommandOrigin,
    source: i64,
    target: i64,
    buff: i32,
    amount: Option<i32>,
) -> RuleOp {
    RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
        origin,
        source_uid: source,
        target_uid: target,
        buff_id: buff,
        amount,
        occurrences: 1,
        child_uid_reservations: 0,
    })))
}
fn remove(
    origin: crate::engine::skill::rule::CommandOrigin,
    target: i64,
    selector: BuffRemoveSelector,
) -> RuleOp {
    RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(BuffRemove {
        origin,
        target_uid: target,
        selector,
    })))
}

pub(crate) struct Handler;
impl BehaviorHandler for Handler {
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        if behavior.spec.kind != BehaviorKind::DescendRitualAddProgress {
            return None;
        }
        let delta = behavior.arg(0)?;
        let origin = crate::engine::skill::behavior::command_origin(behavior)?;
        let mut ops = Vec::new();
        for feature in context
            .managers
            .buff
            .active_features_for_owner(&context.managers.hp, context.target_uid)
            .iter()
            .filter(|f| super::is_kind(f, BuffActKind::DescendRitual))
        {
            let mut buff = context
                .managers
                .buff
                .snapshot(feature.owner_uid, feature.buff_uid)?;
            let threshold = *feature.values.get(1)?;
            let previous = buff
                .act_info
                .iter()
                .find(|a| a.act_id == Some(1171))
                .and_then(|a| a.param.first())
                .copied()
                .unwrap_or(0);
            let value = previous.saturating_add(delta).clamp(0, threshold);
            buff.act_info.retain(|a| a.act_id != Some(1171));
            buff.act_info.push(sonettobuf::BuffActInfo {
                act_id: Some(1171),
                param: vec![value],
                str_param: Some(String::new()),
            });
            ops.push(RuleOp::Command(BattleCommand::Buff(
                BuffCommand::SetInternalState(BuffSetState {
                    origin,
                    target_uid: feature.owner_uid,
                    buff_uid: feature.buff_uid,
                    ex_info: None,
                    params: None,
                    act_info: Some(buff.act_info),
                }),
            )));
            ops.push(RuleOp::BuffActInfoMarker(BuffActInfoMarkerResult {
                target_uid: feature.owner_uid,
                buff_uid: feature.buff_uid,
                act_id: 1171,
                params: vec![value],
                str_param: Some(String::new()),
                team_type: feature.team_type,
            }));
        }
        Some(ops)
    }
}

pub fn ritual(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let sub = context.subscriber;
    if !sub.owner_alive {
        return Some(Vec::new());
    }
    let [threshold, replacement] = sub.args.as_slice() else {
        return None;
    };
    let buff = context
        .managers
        .buff
        .snapshot(sub.owner_uid, sub.buff_uid)?;
    let progress = buff
        .act_info
        .iter()
        .find(|a| a.act_id == Some(1171))
        .and_then(|a| a.param.first())
        .copied()
        .unwrap_or(0);
    if progress < *threshold {
        return Some(Vec::new());
    }
    let origin = super::command_origin(sub)?;
    Some(vec![
        // Rebellious Act cleanses Control. Positive statuses such as True Will
        // and Discipline Forged keep their existing stacks and duration.
        remove(
            origin,
            sub.owner_uid,
            BuffRemoveSelector::Status(BuffStatus::Control as i32),
        ),
        remove(origin, sub.owner_uid, BuffRemoveSelector::Uid(sub.buff_uid)),
        grant(origin, sub.owner_uid, sub.owner_uid, *replacement, None),
    ])
}

pub fn pressure(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let sub = context.subscriber;
    if !sub.owner_alive {
        return Some(Vec::new());
    }
    let [counter, gain, threshold, replacement] = sub.args.as_slice() else {
        return None;
    };
    let origin = super::command_origin(sub)?;
    if context.event?.kind() == EventKind::RoundEnd {
        return Some(vec![grant(
            origin,
            sub.owner_uid,
            sub.owner_uid,
            *counter,
            Some(*gain),
        )]);
    }
    if context
        .managers
        .buff
        .buff_id_or_type_amount(sub.owner_uid, *counter)
        < *threshold
    {
        return Some(Vec::new());
    }
    Some(vec![
        remove(origin, sub.owner_uid, BuffRemoveSelector::Uid(sub.buff_uid)),
        grant(origin, sub.owner_uid, sub.owner_uid, *replacement, None),
    ])
}

pub fn clear_parser(cells: &[String]) -> Option<Vec<i32>> {
    cells
        .iter()
        .flat_map(|c| c.split(','))
        .map(|id| id.parse().ok())
        .collect()
}
pub fn clear_transaction(
    managers: &BattleManagers,
    event: &BattleEvent,
) -> Vec<(crate::engine::manager::buff::ActiveBuffFeature, RuleOp)> {
    if !matches!(event, BattleEvent::BuffRemoved(_)) {
        return Vec::new();
    }
    let mut ops = Vec::new();
    for (feature, _) in
        super::changed_features(managers, event, BuffActKind::ChantClearBuffOnRemove)
    {
        let Some(origin) = super::feature_command_origin(&feature) else {
            continue;
        };
        for &id in feature.values.iter().skip(1) {
            ops.push((
                feature.clone(),
                remove(origin, feature.owner_uid, BuffRemoveSelector::IdOrType(id)),
            ));
        }
    }
    ops
}

pub fn multi_cast(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let action = context.event?.skill_action_event()?;
    if context.pool.team_type(action.source_uid) != Some(context.subscriber.team_type) {
        return Some(Vec::new());
    }
    ready_casts(context.managers, context.catalog, context.subscriber)
}

pub(crate) fn ready_casts(
    managers: &BattleManagers,
    catalog: &SkillEffectCatalog,
    sub: &BuffActSubscriber,
) -> Option<Vec<RuleOp>> {
    use crate::engine::{
        mechanic::lingering_glow,
        skill::{
            action::{SkillExecutionMode, SkillInvocation, SkillRequest},
            condition::extra::skill_kind_from_is_extra,
        },
    };
    if !sub.owner_alive {
        return Some(Vec::new());
    }
    let [threshold, skill] = sub.args.as_slice() else {
        return None;
    };
    if *threshold <= 0 {
        return None;
    }
    let key = lingering_glow::key(sub.team_type);
    let raw = managers.gauge.raw_value(key).unwrap_or(0);
    let mut buff = managers.buff.snapshot(sub.owner_uid, sub.buff_uid)?;
    let released = buff
        .act_info
        .iter()
        .find(|info| info.act_id == Some(1172))
        .and_then(|info| info.param.first().copied())
        .unwrap_or(0)
        .max(0);
    let casts = (raw / threshold).saturating_sub(released).clamp(0, 50);
    if casts == 0 {
        return Some(Vec::new());
    }
    let origin = super::command_origin(sub)?;
    // The chant releases newly reached notches. The shared pool remains
    // available to every ally, including the damage of these follow-ups.
    // Reserve the notches before executing child skills so an allied reaction
    // cannot reuse them; keeping the counter on the buff also preserves it
    // through checkpoints and starts a fresh count for the next chant.
    buff.act_info.retain(|info| info.act_id != Some(1172));
    buff.act_info.push(sonettobuf::BuffActInfo {
        act_id: Some(1172),
        param: vec![released.saturating_add(casts)],
        str_param: Some(String::new()),
    });
    let mut ops = vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::SetInternalState(BuffSetState {
            origin,
            target_uid: sub.owner_uid,
            buff_uid: sub.buff_uid,
            ex_info: None,
            params: None,
            act_info: Some(buff.act_info),
        }),
    ))];
    for _ in 0..casts {
        let mut invocation = SkillInvocation::from(SkillRequest {
            source_uid: sub.owner_uid,
            skill_id: *skill,
        });
        invocation.mode = SkillExecutionMode::NestedExtra;
        invocation.extra_skill_kind = skill_kind_from_is_extra(catalog.extra_kind(*skill));
        ops.push(RuleOp::Skill(invocation));
    }
    Some(ops)
}

pub fn plugin_max_transaction(
    managers: &BattleManagers,
    event: &BattleEvent,
) -> Vec<(crate::engine::manager::buff::ActiveBuffFeature, RuleOp)> {
    use crate::engine::{
        manager::gauge::{GaugeCommand, GaugeOperation},
        mechanic::{bloodtithe, lingering_glow},
    };
    super::changed_features(managers, event, BuffActKind::FixFightPluginMaxValue)
        .into_iter()
        .filter_map(|(feature, layers)| {
            let [_, kind, amount] = feature.values.as_slice() else {
                return None;
            };
            let team = managers.entity.team_type(feature.owner_uid)?;
            let (key, delta) = match kind {
                0 => (bloodtithe::rule::key(team), amount.saturating_mul(layers)),
                1 => (
                    lingering_glow::key(team),
                    (amount / 1000).saturating_mul(layers),
                ),
                _ => return None,
            };
            if delta == 0 || managers.gauge.get(key).is_none() {
                return None;
            }
            let op = RuleOp::Command(BattleCommand::Gauge(GaugeCommand::new(
                super::feature_command_origin(&feature)?,
                key,
                GaugeOperation::ChangeMax { delta },
            )));
            Some((feature, op))
        })
        .collect()
}

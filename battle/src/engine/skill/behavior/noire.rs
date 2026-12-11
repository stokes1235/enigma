use crate::engine::{
    manager::buff::{
        BuffChangeDuration, BuffCommand, BuffConsume, BuffGrant, BuffGrantChild, BuffRemove,
        BuffRemoveSelector, BuffSelector, DepletedBuff,
    },
    skill::{
        action::{
            SkillExecutionMode, SkillInvocation, SkillRateModifier, SkillRequest, SkillStart,
            SkillTarget,
        },
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        buff_act::{self, registry::BuffActKind},
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

pub(super) struct Handler;

/// A used Scene Direction survives all actions until the round transition.
/// The marker is carried in the existing buff snapshot across reconnects.
pub(crate) fn direction_round_end_ops(
    managers: &crate::engine::manager::BattleManagers,
    pool: &crate::engine::skill::target::TargetPool,
) -> Vec<RuleOp> {
    let origin = crate::engine::skill::rule::CommandOrigin {
        domain: crate::engine::skill::rule::RuleDomain::Behavior,
        key: crate::engine::skill::rule::DefinitionKey::new(60010, "DisperseForce2"),
    };
    pool.attacker_main.iter().chain(&pool.defender_main).flat_map(|entity| {
        managers.buff.active_for(entity.uid).filter_map(move |buff| {
            (matches!(buff.buff_id, Some(31110202 | 31110203)) && buff.ex_info == Some(1))
                .then(|| buff.uid.map(|uid| RuleOp::Command(BattleCommand::Buff(
                    BuffCommand::ForceExpire(BuffRemove {
                        origin, target_uid: entity.uid, selector: BuffRemoveSelector::Uid(uid),
                    }),
                ))))
                .flatten()
        })
    }).collect()
}

pub(super) fn supports_spotlight(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [buff, count] if *buff > 0 && (1..=3).contains(count))
}

pub(super) fn supports_focus(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [6])
}

pub(super) fn supports_repeat(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [buff, chance, threshold, bonus, cost, skill]
        if *buff > 0 && *chance >= 0 && *threshold > 0 && *bonus >= 0 && *cost > 0 && *skill > 0)
}

pub(super) fn supports_layer_chance(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [source, chance, target, amount] if *source > 0 && *chance > 0 && *target > 0 && *amount > 0)
}

pub(super) fn supports_consume_limit(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [source, cost, target, amount, 1] if *source > 0 && *cost > 0 && *target > 0 && *amount > 0)
}

pub(super) fn supports_status_scaling(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [buff, minimum, status, divisor, cap, rate, attr, delta]
        if *buff > 0 && *minimum > 0 && *status > 0 && *divisor > 0 && *cap > 0 && *rate > 0
            && crate::engine::entity::attr::AttrId::from_raw(*attr).is_some() && *delta >= 0)
}

impl BehaviorHandler for Handler {
    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        match behavior.spec.kind {
            BehaviorKind::DirectUseSkillByBuff => RuleReferences {
                skills: behavior.arg(5).into_iter().collect(),
                buffs: behavior.arg(0).into_iter().collect(),
                ..Default::default()
            },
            BehaviorKind::NoireTriggerSpotlight => RuleReferences {
                buffs: behavior.arg(0).into_iter().collect(),
                ..Default::default()
            },
            BehaviorKind::AddBuffByBuffLayerChance | BehaviorKind::ConsumeBuffAddBuffLimit => {
                RuleReferences {
                    buffs: [behavior.arg(0), behavior.arg(2)]
                        .into_iter()
                        .flatten()
                        .collect(),
                    ..Default::default()
                }
            }
            _ => RuleReferences::default(),
        }
    }
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        match behavior.spec.kind {
            BehaviorKind::NoireTriggerSpotlight => {
                let [buff_id, count] = behavior.args.as_slice() else {
                    return None;
                };
                let feature = context
                    .managers
                    .buff
                    .active_features_for_owner(&context.managers.hp, context.target_uid)
                    .into_iter()
                    .find(|feature| {
                        feature.buff_id == *buff_id
                            && feature.source_uid == context.source_uid
                            && buff_act::is_kind(feature, BuffActKind::RandomBuffByCasterDamage)
                    });
                let Some(feature) = feature else {
                    return Some(Vec::new());
                };
                buff_act::noire_spotlight::apply_random(
                    &feature.values[1..],
                    context.source_uid,
                    context.target_uid,
                    super::command_origin(behavior)?,
                    context.determinism,
                    *count,
                )
            }
            BehaviorKind::DirectUseSkillByBuff => {
                let [buff, per_layer, threshold, bonus, cost, skill] = behavior.args.as_slice()
                else {
                    return None;
                };
                let mut layers = context
                    .managers
                    .buff
                    .buff_id_or_type_amount(context.source_uid, *buff);
                let origin = super::command_origin(behavior)?;
                let mut ops = Vec::new();
                while layers > 0 {
                    let chance = layers
                        .saturating_mul(*per_layer)
                        .saturating_add(if layers >= *threshold { *bonus } else { 0 })
                        .min(1000);
                    if !context.determinism.roll_permille(chance) {
                        break;
                    }
                    let spent = (*cost).min(layers);
                    layers -= spent;
                    ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(
                        BuffConsume {
                            origin,
                            target_uid: context.source_uid,
                            selector: BuffSelector::IdOrType(*buff),
                            amount: spent,
                            depleted: DepletedBuff::Remove,
                        },
                    ))));
                    let mut invocation: SkillInvocation = SkillRequest {
                        source_uid: context.source_uid,
                        skill_id: *skill,
                    }
                    .into();
                    invocation.target = SkillTarget::Explicit(context.target_uid);
                    invocation.extra_skill_kind =
                        Some(crate::engine::skill::condition::extra::ExtraSkillKind::FollowUp);
                    invocation.mode = SkillExecutionMode::Active;
                    invocation.start = SkillStart::AfterCurrentAction;
                    ops.push(RuleOp::Skill(invocation));
                }
                Some(ops)
            }
            BehaviorKind::NoireBuffFocus => {
                let category = behavior.arg(0)?;
                let origin = super::command_origin(behavior)?;
                let mut commands = Vec::new();
                let mut desired = std::collections::BTreeMap::<i32, i32>::new();
                for donor in context
                    .pool
                    .enemies(context.source_uid, true)
                    .iter()
                    .filter(|e| e.uid != context.target_uid)
                {
                    for snap in context
                        .managers
                        .buff
                        .category_snapshots(donor.uid, category)
                    {
                        let id = snap.buff_id?;
                        let old = context
                            .managers
                            .buff
                            .buff_id_uid(context.target_uid, id)
                            .and_then(|uid| context.managers.buff.snapshot(context.target_uid, uid))
                            .and_then(|buff| buff.duration)
                            .unwrap_or(0);
                        let duration = desired.entry(id).or_insert(old);
                        *duration = (*duration).max(snap.duration.unwrap_or(0));
                        commands.push(BuffCommand::GrantStateful(BuffGrantChild {
                            origin,
                            source_uid: snap.from_uid.unwrap_or(context.source_uid),
                            target_uid: context.target_uid,
                            buff_id: id,
                            amount: snap.layer.or(snap.count).filter(|n| *n > 0),
                            params: snap.act_common_params,
                            act_info: Some(snap.act_info),
                        }));
                        commands.push(BuffCommand::Remove(BuffRemove {
                            origin,
                            target_uid: donor.uid,
                            selector: BuffRemoveSelector::Uid(snap.uid?),
                        }));
                    }
                }
                for (id, duration) in desired {
                    let base = context
                        .managers
                        .catalog()
                        .game_data()
                        .skill_buff
                        .get(id)?
                        .during_time;
                    let old = context
                        .managers
                        .buff
                        .buff_id_uid(context.target_uid, id)
                        .and_then(|uid| context.managers.buff.snapshot(context.target_uid, uid))
                        .and_then(|buff| buff.duration)
                        .unwrap_or(0);
                    let delta = duration - base.max(old);
                    if delta != 0 {
                        commands.push(BuffCommand::ChangeDuration(BuffChangeDuration {
                            origin,
                            target_uid: context.target_uid,
                            selector: BuffSelector::ExactId(id),
                            delta,
                        }));
                    }
                }
                Some(if commands.is_empty() {
                    Vec::new()
                } else {
                    vec![RuleOp::Command(BattleCommand::BuffBatch(commands))]
                })
            }
            BehaviorKind::AddBuffByBuffLayerChance => {
                let [source, chance, target, amount] = behavior.args.as_slice() else {
                    return None;
                };
                let layers = context
                    .managers
                    .buff
                    .buff_id_or_type_amount(context.source_uid, *source);
                // The round-start conversion guarantees one Fountain layer
                // for a payment before its optional extra layer. The config
                // lists the chance slot first; reserve space for the paid
                // layer and never roll if the payment cannot be made.
                let required = match *source {
                    311101611 | 311101612 => 5,
                    311101613 | 311101614 => 4,
                    _ => 0,
                };
                if required > 0
                    && (layers < required
                        || context.managers.buff.buff_id_or_type_amount(context.target_uid, *target) >= 3)
                {
                    return Some(Vec::new());
                }
                if layers <= 0
                    || !context
                        .determinism
                        .roll_permille(layers.saturating_mul(*chance).min(1000))
                {
                    return Some(Vec::new());
                }
                Some(vec![RuleOp::Command(BattleCommand::Buff(
                    BuffCommand::Grant(BuffGrant {
                        origin: super::command_origin(behavior)?,
                        source_uid: context.source_uid,
                        target_uid: context.target_uid,
                        buff_id: *target,
                        amount: Some(*amount),
                        occurrences: 1,
                        child_uid_reservations: 0,
                    }),
                ))])
            }
            BehaviorKind::ConsumeBuffAddBuffLimit => {
                let [source, cost, target, amount, 1] = behavior.args.as_slice() else {
                    return None;
                };
                if context
                    .managers
                    .buff
                    .buff_id_or_type_amount(context.source_uid, *source)
                    < *cost
                {
                    return Some(Vec::new());
                }
                let origin = super::command_origin(behavior)?;
                Some(vec![
                    RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(BuffConsume {
                        origin,
                        target_uid: context.source_uid,
                        selector: BuffSelector::IdOrType(*source),
                        amount: *cost,
                        depleted: DepletedBuff::Remove,
                    }))),
                    RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
                        origin,
                        source_uid: context.source_uid,
                        target_uid: context.target_uid,
                        buff_id: *target,
                        amount: Some(*amount),
                        occurrences: 1,
                        child_uid_reservations: 0,
                    }))),
                ])
            }
            BehaviorKind::SkillRateAttrByTargetBuffType => {
                let [buff, minimum, status, divisor, cap, rate, attr, delta] =
                    behavior.args.as_slice()
                else {
                    return None;
                };
                if context
                    .managers
                    .buff
                    .buff_id_or_type_amount(context.source_uid, *buff)
                    < *minimum
                {
                    return Some(Vec::new());
                }
                let target = context.target.runtime_target_uid;
                let count = (context
                    .managers
                    .buff
                    .team_buff_status_type_count(&[target], &[*status])
                    / *divisor)
                    .min(*cap);
                if count > 0 {
                    context.modifiers.rates.push(SkillRateModifier::fixed(
                        target,
                        behavior.spec.key.opcode,
                        rate.saturating_mul(count),
                        true,
                    ));
                    context.modifiers.attack_attributes.push((
                        crate::engine::entity::attr::AttrId::from_raw(*attr)?,
                        delta.saturating_mul(count),
                    ));
                }
                Some(Vec::new())
            }
            _ => None,
        }
    }
}

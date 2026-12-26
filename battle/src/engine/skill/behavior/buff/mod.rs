use crate::engine::{
    manager::{
        BattleManagers,
        buff::{
            BuffAmount, BuffChangeDuration, BuffChildUidReservation, BuffCommand, BuffConsume,
            BuffConvert, BuffDispel, BuffGrant, BuffGrantChild, BuffRefreshDurationBySelector,
            BuffRemove, BuffRemoveSelector, BuffReplace, BuffSelector, BuffSetAmount, BuffSetState,
            BuffStatus, CommandOrigin, DepletedBuff,
        },
        card::{CardCommand, CardConsumeForEffect},
        eureka::{EUREKA_RESOURCE_ID, EurekaChange, EurekaCommand},
        shield::ShieldCommand,
    },
    skill::{
        behavior::{
            BehaviorOpContext,
            classify::BehaviorKind,
            registry::{BehaviorHandler, OutputOwner},
        },
        buff_act::{is_kind, registry::BuffActKind},
        effect::ParsedBehavior,
        rule::{
            RuleDomain, RuleReferences,
            output::{BattleCommand, RuleOp},
        },
        target::{TargetRequest, TargetResolver},
    },
};

#[cfg(test)]
use crate::engine::skill::target::TargetPool;

mod application;
mod copy;
mod dispel;
mod distribute;
mod arsenal;
mod grant;

pub(super) fn supports_random_pool(behavior: &ParsedBehavior) -> bool {
    grant::supports_random_pool(behavior)
}
mod layer;
mod poison;
mod replace;

pub(super) use super::{command_origin, registry};
use application::*;
use copy::copy_status_ops;
pub(super) use copy::supports_status_copy;
use dispel::{
    damage_window_remove_ops, dispel_commands, excluded_dispel_command,
    remove_each_buff_family_ops, sort_buff_by_hp_ops, spread_buff_ops,
};
pub(super) use dispel::{
    supports_dispel, supports_disperse_force, supports_disperse_force3, supports_exact_buff_dispel,
    supports_excluded_dispel, supports_status_dispel, supports_type_family_dispel,
};
use distribute::*;
pub use arsenal::bullet_pool_ids;
pub use grant::random_buff_pool;
use grant::{grant_command, random_pool_grant_commands};
pub(super) use layer::supports_team_layer;
use layer::{
    add_buff_by_layer_ops, add_buff_by_layer_range_ops, add_buff_by_team_layer_ops,
    add_buff_from_enemy_burn_ops, consume_buff_layer_and_team_grant_ops, multiply_buff_count_ops,
};
pub(super) use poison::supports_add_target_buff_by_poison;
use poison::*;
use replace::*;

pub(super) fn supports_consume_power_add_buff(behavior: &ParsedBehavior) -> bool {
    let exact_shape =
        behavior.raw_args.is_empty() && behavior.args.len() == 2 || behavior.raw_args.len() == 2;
    exact_shape
        && behavior.arg(0).is_some_and(|cost| cost > 0)
        && behavior
            .arg_list(1)
            .is_some_and(|buffs| buffs.iter().all(|buff_id| *buff_id > 0))
}

/// Listed heroes, then the buff for listed heroes and the buff for everyone else.
pub(super) fn supports_random_add_by_target_buff_type(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [category, buff, amount]
        if *category > 0 && *buff > 0 && *amount > 0)
}

pub(super) fn supports_add_buff_by_hero_id(behavior: &ParsedBehavior) -> bool {
    let Some(heroes) = behavior.arg_list(0) else {
        return false;
    };
    let buffs = behavior
        .raw_args
        .iter()
        .skip(1)
        .map(|raw| raw.trim().parse::<i32>().ok())
        .collect::<Option<Vec<_>>>();
    buffs.is_some_and(|buffs| {
        !heroes.is_empty() && buffs.len() == 2 && heroes.iter().chain(&buffs).all(|id| *id > 0)
    })
}

pub(super) fn supports_consume_card_add_buff(behavior: &ParsedBehavior) -> bool {
    let rewards = if behavior.raw_args.is_empty() {
        behavior.args.get(1..).map(<[i32]>::to_vec)
    } else if behavior.raw_args.len() == 2 {
        behavior.arg_list(1)
    } else {
        None
    };
    let (Some(buff_id), Some(rewards)) = (behavior.arg(0), rewards) else {
        return false;
    };

    rewards.len() == 3
        && (buff_id > 0 && rewards.iter().all(|reward| *reward > 0)
            || buff_id == 0 && rewards.iter().all(|reward| *reward == 0))
}

pub(super) fn supports_consume_power_add_multi_buff(behavior: &ParsedBehavior) -> bool {
    matches!(
        behavior.args.as_slice(),
        [cost, required_allies, required_buff, base_layer, bonus_layer, base_buff, bonus_buff]
            if *cost > 0
                && *required_allies > 0
                && *required_buff > 0
                && *base_layer > 0
                && *bonus_layer > 0
                && *base_buff > 0
                && *bonus_buff > 0
    )
}

pub(super) struct Handler;

pub(super) fn supports_layer_range(behavior: &ParsedBehavior) -> bool {
    let (Some(source_buff_id), Some(buff_ids), Some(thresholds)) =
        (behavior.arg(0), behavior.arg_list(1), behavior.arg_list(2))
    else {
        return false;
    };

    source_buff_id > 0
        && buff_ids.iter().all(|id| *id > 0)
        && thresholds.len() == buff_ids.len() + 1
        && thresholds.iter().all(|value| *value > 0)
        && thresholds.windows(2).all(|pair| pair[0] < pair[1])
}

pub(super) fn supports_distribute(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [source, output] if *source > 0 && *output > 0)
}

pub(super) fn supports_duration_change(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [buff_id_or_type, delta] if *buff_id_or_type > 0 && *delta != 0)
}

pub(super) fn supports_channel_count_reduction(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [buff_id_or_type, amount] if *buff_id_or_type > 0 && *amount > 0)
}

pub(super) fn supports_replace_buff2(behavior: &ParsedBehavior) -> bool {
    let count = if behavior.raw_args.is_empty() {
        behavior.args.len()
    } else {
        behavior.raw_args.len()
    };
    count == 4
        && behavior
            .arg_list(0)
            .is_some_and(|ids| ids.iter().all(|id| *id > 0))
        && (1..4).all(|index| behavior.arg(index).is_some_and(|n| n > 0))
}

pub(super) fn supports_change_buff_by_id(behavior: &ParsedBehavior) -> bool {
    replace::buff_id_transitions(behavior).is_some()
}

pub(super) fn supports_count_multiplier(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [buff_id, multiplier] if *buff_id > 0 && *multiplier == 2)
}

impl BehaviorHandler for Handler {
    fn emit_ops(
        mut context: BehaviorOpContext<'_>,
        behavior: &ParsedBehavior,
    ) -> Option<Vec<RuleOp>> {
        match behavior.spec.kind {
            BehaviorKind::AddTargetBuffByPoison => {
                add_target_buff_by_poison_ops(&context, behavior)
            }
            BehaviorKind::AddBuffRanId
            | BehaviorKind::AddBuffRanTypeId
            | BehaviorKind::AddBuffRanTypeGroup => {
                random_pool_grant_commands(&mut context, behavior)
            }
            BehaviorKind::RandomAddBuffByTargetBuffType => {
                distribute::random_by_target_buff_type(&mut context, behavior)
            }
            BehaviorKind::AddBuffByHeroId => hero_grant_command(&context, behavior)
                .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))]),
            BehaviorKind::DisperseForce2 => damage_window_remove_ops(&context, behavior),
            BehaviorKind::DisperseForce1 => {
                let origin = command_origin(behavior)?;
                Some(behavior.arg_list(0)?.into_iter().map(|status| {
                    RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(BuffRemove {
                        origin,
                        target_uid: context.target_uid,
                        selector: BuffRemoveSelector::Status(status),
                    })))
                }).collect())
            }
            BehaviorKind::DisperseForce3 | BehaviorKind::DisperseTypeId => {
                remove_each_buff_family_ops(context.target_uid, behavior)
            }
            BehaviorKind::Purify2 => remove_each_buff_family_ops(context.target_uid, behavior),
            BehaviorKind::DisperseExclude => excluded_dispel_command(context.target_uid, behavior)
                .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))]),
            BehaviorKind::Disperse1
            | BehaviorKind::Disperse2
            | BehaviorKind::Purify1
            | BehaviorKind::PurifyX => {
                dispel_commands(context.target_uid, behavior).map(|commands| {
                    commands
                        .into_iter()
                        .map(|command| RuleOp::Command(BattleCommand::Buff(command)))
                        .collect()
                })
            }
            BehaviorKind::ReplaceBuff2 => replace_buff2_ops(&context, behavior),
            BehaviorKind::ChangeBuffById => replace::change_buff_by_id(&context, behavior),
            BehaviorKind::ConsumePowerAddBuff => consume_power_add_buff_ops(&context, behavior),
            BehaviorKind::ReplaceBuff => replace_buff_ops(&context, behavior),
            BehaviorKind::ConsumePowerAddMultiBuff1 => {
                consume_power_add_multi_buff_ops(&context, behavior)
            }
            BehaviorKind::AddBuffBasedOnEnemyBurnUseCount => {
                add_buff_from_enemy_burn_ops(&context, behavior)
            }
            BehaviorKind::AddBuffBySkillBuffAdditions => {
                add_buff_from_skill_additions_ops(&context, behavior)
            }
            BehaviorKind::AddBuffByBuffLayer => add_buff_by_layer_ops(&mut context, behavior),
            BehaviorKind::PerBuffTypeIdAddRateBuffId => {
                add_buff_by_team_layer_ops(&context, behavior)
            }
            BehaviorKind::BuffSpread => spread_buff_ops(&context, behavior),
            BehaviorKind::BuffCountMulti => multiply_buff_count_ops(&context, behavior),
            BehaviorKind::BuffSortByHp => sort_buff_by_hp_ops(&context, behavior),
            BehaviorKind::AddBuffByBuffLayerRange => {
                add_buff_by_layer_range_ops(&context, behavior)
            }
            BehaviorKind::ConsumeBuffLayerAndOtherAddBuff => {
                consume_buff_layer_and_team_grant_ops(&mut context, behavior)
            }
            BehaviorKind::DistributeBuff => distribute_buff_ops(&context, behavior),
            BehaviorKind::SelfRandomCopyBuffs => copy_status_ops(&mut context, behavior),
            BehaviorKind::ConsumeCardAddBuff => {
                consume_card_grant_ops(&context, context.target_uid, behavior)
            }
            BehaviorKind::ConsumeBuffByTypeId | BehaviorKind::ConsumeBuffByTypeId2 => {
                consume_buff_command(context.target_uid, behavior)
                    .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))])
            }
            BehaviorKind::AddBuffDuration => refresh_duration_command(context.target_uid, behavior)
                .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))]),
            BehaviorKind::AddBuffRound => change_duration_command(context.target_uid, behavior)
                .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))]),
            BehaviorKind::ReduceCastChannelCount => {
                reduce_channel_count_command(context.managers, context.target_uid, behavior)
                    .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))])
            }
            BehaviorKind::AddBuff | BehaviorKind::AddBuffPowerUse | BehaviorKind::AddBuffRound2 => {
                // BurnOverflow belongs to this action's main enemy. Plain
                // Burn grants need the same accounting as copied Burn layers.
                if behavior.arg(0) == Some(4150001)
                    && context.target_uid == context.target.runtime_target_uid
                {
                    context.target.buff_overflow_amount = context.managers.buff.grant_overflow(
                        context.source_uid,
                        context.target_uid,
                        4150001,
                        behavior
                            .arg(1)
                            .unwrap_or(1)
                            .saturating_mul(context.transfer_count.max(0)),
                    );
                }
                if context.target.ignored_stun_resistance > 0 && behavior.arg(0) == Some(4010) {
                    let BuffCommand::Grant(grant) = grant_command(
                        context.source_uid, context.target_uid, 1, context.event, behavior,
                    )? else {
                        return None;
                    };
                    return Some(vec![RuleOp::Command(BattleCommand::GrantWithReducedResistance {
                        grant, ignore_permille: context.target.ignored_stun_resistance,
                    })]);
                }
                shield_grant_ops(&context, behavior)
                    .or_else(|| grant::independent_grant_ops(&context, behavior))
                    .or_else(|| grant::heat_threshold_ops(&context, behavior))
                    .or_else(|| grant::move_mark(&context, behavior))
                    .or_else(|| super::brimley::rider_grant(&context, behavior))
                    .or_else(|| synchronization_cycle_grant_ops(&context, behavior))
                    .or_else(|| heat_scale_snapshot_grant_ops(&context, behavior))
                    .or_else(|| team_energy_snapshot_grant_ops(&context, behavior))
                    .or_else(|| source_relative_attribute_snapshot_grant_ops(&context, behavior))
                    .or_else(|| {
                        grant_command(
                            context.source_uid,
                            context.target_uid,
                            context.transfer_count.max(0) as u32,
                            context.event,
                            behavior,
                        )
                        .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))])
                    })
            }
            BehaviorKind::RemoveBuffToAddBuff => remove_buff_to_add_buff_ops(&context, behavior),
            _ => None,
        }
    }

    fn output_owner(behavior: &ParsedBehavior, _op: &RuleOp, index: usize) -> Option<OutputOwner> {
        matches!(
            (behavior.spec.kind, index),
            (BehaviorKind::ConsumePowerAddBuff, 0)
        )
        .then_some(OutputOwner::Parent)
    }

    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        references(behavior)
    }
}

fn references(behavior: &ParsedBehavior) -> RuleReferences {
    let buffs = match behavior.spec.kind {
        BehaviorKind::AddBuff
        | BehaviorKind::AddBuffPowerUse
        | BehaviorKind::AddBuffRound2
        | BehaviorKind::ConsumeCardAddBuff => behavior.arg(0).into_iter().collect(),
        BehaviorKind::AddTargetBuffByPoison => behavior.arg(2).into_iter().collect(),
        BehaviorKind::AddBuffRanTypeGroup => random_buff_pool(behavior).unwrap_or_default(),
        BehaviorKind::ConsumePowerAddBuff => behavior.arg_list(1).unwrap_or_default(),
        BehaviorKind::ChangeBuffById => replace::buff_id_transitions(behavior)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|(source, target)| [source, target])
            .collect(),
        BehaviorKind::ConsumePowerAddMultiBuff1 => [2, 5, 6]
            .into_iter()
            .filter_map(|index| behavior.arg(index))
            .collect(),
        BehaviorKind::RemoveBuffToAddBuff => [0, 1]
            .into_iter()
            .filter_map(|index| behavior.arg(index))
            .collect(),
        // Both select existing buff state by id or type; neither introduces a
        // concrete buff dependency.
        BehaviorKind::AddBuffRound
        | BehaviorKind::AddBuffDuration
        | BehaviorKind::ReduceCastChannelCount => Vec::new(),
        // These own id-or-type selectors, so their operands are not necessarily
        // concrete buff dependencies (for example type 8112).
        BehaviorKind::DisperseForce1 | BehaviorKind::DisperseForce2 | BehaviorKind::DisperseForce3 => Vec::new(),
        BehaviorKind::BuffSortByHp | BehaviorKind::BuffSpread => {
            behavior.arg(0).into_iter().collect()
        }
        BehaviorKind::BuffCountMulti => behavior.arg(0).into_iter().collect(),
        BehaviorKind::ReplaceBuff => [0, 2, 3]
            .into_iter()
            .filter_map(|index| behavior.arg(index))
            .collect(),
        BehaviorKind::ReplaceBuff2 => behavior
            .arg_list(0)
            .into_iter()
            .flatten()
            .chain(behavior.arg(1))
            .collect(),
        BehaviorKind::AddBuffBasedOnEnemyBurnUseCount => behavior.arg(0).into_iter().collect(),
        BehaviorKind::AddBuffBySkillBuffAdditions => behavior.arg(0).into_iter().collect(),
        BehaviorKind::AddBuffByBuffLayer => [0, 1]
            .into_iter()
            .filter_map(|index| behavior.arg(index))
            .collect(),
        BehaviorKind::AddBuffByBuffLayerRange => behavior
            .arg(0)
            .into_iter()
            .chain(behavior.arg_list(1).into_iter().flatten())
            .collect(),
        BehaviorKind::ConsumeBuffLayerAndOtherAddBuff => [1, 3]
            .into_iter()
            .filter_map(|index| behavior.arg(index))
            .collect(),
        BehaviorKind::DistributeBuff => behavior.args.clone(),
        BehaviorKind::RandomAddBuffByTargetBuffType => behavior.arg(1).into_iter().collect(),
        BehaviorKind::AddBuffByHeroId => behavior
            .raw_args
            .iter()
            .skip(1)
            .flat_map(|raw| raw.split(','))
            .filter_map(|raw| raw.trim().parse().ok())
            .collect(),
        _ => Vec::new(),
    };
    RuleReferences {
        skills: Vec::new(),
        buffs,
        models: Vec::new(),
        summons: Vec::new(),
    }
}

fn add_buff_from_skill_additions_ops(
    context: &BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let buff_id = behavior.arg(0)?;
    let count = match context.event? {
        crate::engine::event::payload::BattleEvent::SkillAction(action) => {
            // J's ultimate explicitly excludes its own copied Burn from this
            // passive. Its temporary exclusion marker can already have been
            // removed when after-hit passive reactions are dispatched.
            if buff_id == 4150001
                && matches!(action.skill_id, 30940131 | 30940132 | 30941131 | 30941132)
            {
                return Some(Vec::new());
            }
            action
                .buff_additions
                .iter()
                .find_map(|(added_id, amount)| (*added_id == buff_id).then_some(*amount))
                .unwrap_or_default()
        }
        _ => 0,
    };
    if count <= 0 {
        return Some(Vec::new());
    }
    grant_command(
        context.source_uid,
        context.target_uid,
        count as u32,
        context.event,
        behavior,
    )
    .map(|command| vec![RuleOp::Command(BattleCommand::Buff(command))])
}

fn reduce_channel_count_command(
    managers: &BattleManagers,
    target_uid: i64,
    behavior: &ParsedBehavior,
) -> Option<BuffCommand> {
    let [buff_id_or_type, amount] = behavior.args.as_slice() else {
        return None;
    };
    let buff_uid = managers
        .buff
        .buff_id_or_type_uid(target_uid, *buff_id_or_type)?;
    let current = managers
        .buff
        .snapshot(target_uid, buff_uid)?
        .ex_info
        .unwrap_or_default();
    Some(BuffCommand::SetState(BuffSetState {
        origin: command_origin(behavior)?,
        target_uid,
        buff_uid,
        ex_info: Some(current.saturating_sub(*amount).max(0)),
        params: None,
        act_info: None,
    }))
}

#[cfg(test)]
mod tests;

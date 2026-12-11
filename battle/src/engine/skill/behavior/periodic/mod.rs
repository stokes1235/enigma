use crate::engine::{
    event::kind::EventKind,
    manager::{
        buff::{BuffCommand, BuffDurationAdvance},
        hp::HpCommand,
    },
    skill::{
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        buff_act::{self, registry::BuffActKind},
        effect::ParsedBehavior,
        rule::output::{BattleCommand, RuleOp},
        subscriber,
    },
};

pub(super) struct Handler;

pub(super) fn supports(behavior: &ParsedBehavior) -> bool {
    (behavior.spec.key.opcode == 60083
        && matches!(
            behavior.args.as_slice(),
            [rounds @ (1 | 2), 1, rate] if *rounds > 0 && *rate > 0
        )
        || behavior.spec.key.opcode == 60073
            && matches!(behavior.args.as_slice(), [1, 0, rate] if *rate > 0))
        && behavior.raw_args.len() <= 3
}

impl BehaviorHandler for Handler {
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        if behavior.spec.kind != BehaviorKind::SettleDotAndCostDotDuration || !supports(behavior) {
            return None;
        }
        let [rounds, mode, rate] = behavior.args.as_slice() else {
            return None;
        };
        let origin = super::command_origin(behavior)?;
        let mut ops = Vec::new();
        let mut poison_cache = buff_act::damage_over_time::PoisonCalculationCache::default();
        let dots = subscriber::active_buffs_for_owners(
            context.managers,
            EventKind::RoundEnd,
            &[context.target_uid],
        )
        .into_iter()
        .filter(|dot| {
            matches!(
                buff_act::subscriber_kind(dot),
                Some(BuffActKind::Poison | BuffActKind::PowerfulPoison)
            )
        })
        .collect::<Vec<_>>();
        for _ in 0..*rounds {
            for dot in &dots {
                let damage = if buff_act::subscriber_kind(dot) == Some(BuffActKind::PowerfulPoison)
                {
                    buff_act::powerful_poison::settlement_ops_cached(
                        context.managers,
                        context.pool,
                        context.determinism,
                        dot,
                        false,
                        Some(&mut poison_cache),
                    )
                    .and_then(|ops| ops.into_iter().next())
                } else {
                    buff_act::damage_over_time::detonation_rule_op_cached(
                        context.managers,
                        context.pool,
                        context.determinism,
                        dot,
                        false,
                        &mut poison_cache,
                    )
                };
                let Some(RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(mut loss)))) = damage
                else {
                    continue;
                };
                loss.amount = loss.amount.saturating_mul(*rate) / 1000;
                if loss.amount <= 0 {
                    continue;
                }
                loss.origin = origin;
                loss.config_effect = behavior.config_effect;
                if let Some(hurt) = &mut loss.hurt {
                    hurt.display_amount = Some(loss.amount);
                }
                ops.push(RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(loss))));
                if *mode == 0
                    && !context
                        .managers
                        .buff
                        .has_buff_act_kind(context.target_uid, BuffActKind::LockPoison)
                    && context
                        .managers
                        .buff
                        .snapshot(context.target_uid, dot.buff_uid)
                        .and_then(|buff| buff.duration)
                        .unwrap_or(0)
                        > 0
                {
                    let advance = BuffDurationAdvance::new(
                        buff_act::effect_time::ROUND_END_ENTITY_SETTLEMENT,
                        vec![context.target_uid],
                        Some(vec![dot.buff_uid]),
                    )?;
                    ops.push(RuleOp::Command(BattleCommand::Buff(
                        BuffCommand::AdvanceDuration(advance),
                    )));
                }
            }
        }
        Some(ops)
    }
}

#[cfg(test)]
mod tests;

use crate::engine::{
    manager::buff::{BuffCommand, BuffConsume, BuffGrant, BuffSelector, DepletedBuff},
    skill::{
        behavior::{BehaviorOpContext, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

pub(super) struct Handler;

pub(super) fn supports(behavior: &ParsedBehavior) -> bool {
    matches!(behavior.args.as_slice(), [limit, nest, scale, a, b, c]
        if *limit > 0 && [nest, scale, a, b, c].iter().all(|value| **value > 0))
}

impl BehaviorHandler for Handler {
    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        RuleReferences {
            buffs: behavior.args.iter().skip(1).take(2).copied().collect(),
            skills: behavior.args.iter().skip(3).take(3).copied().collect(),
            ..Default::default()
        }
    }
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        let [limit, nest, scale, rank1, rank2, rank3] = behavior.args.as_slice() else {
            return None;
        };
        let deployed_scales: i32 = context
            .pool
            .active_entities()
            .map(|entity| {
                context.managers.buff.buff_id_amount_from_source(
                    entity.uid,
                    *scale,
                    context.source_uid,
                )
            })
            .sum();
        // One merged snake card corresponds to 1, 2 or 4 single-rank cards.
        let cards: i32 = context
            .managers
            .card
            .hand()
            .iter()
            .filter(|card| card.uid == Some(context.source_uid))
            .map(|card| match card.skill_id {
                Some(id) if id == *rank1 => 1,
                Some(id) if id == *rank2 => 2,
                Some(id) if id == *rank3 => 4,
                _ => 0,
            })
            .sum();
        let expected = limit
            .saturating_sub(deployed_scales.saturating_add(cards))
            .max(0);
        let current = context
            .managers
            .buff
            .buff_id_or_type_amount(context.source_uid, *nest);
        let origin = super::command_origin(behavior)?;
        let command = if expected > current {
            BuffCommand::Grant(BuffGrant {
                origin,
                source_uid: context.source_uid,
                target_uid: context.source_uid,
                buff_id: *nest,
                amount: Some(expected - current),
                occurrences: 1,
                child_uid_reservations: 0,
            })
        } else if current > expected {
            BuffCommand::Consume(BuffConsume {
                origin,
                target_uid: context.source_uid,
                selector: BuffSelector::IdOrType(*nest),
                amount: current - expected,
                depleted: DepletedBuff::Remove,
            })
        } else {
            return Some(Vec::new());
        };
        Some(vec![RuleOp::Command(BattleCommand::Buff(command))])
    }
}

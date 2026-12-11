use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        buff::{BuffCommand, BuffGrant},
        ex_point::ExPointKind,
    },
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
    matches!(behavior.args.as_slice(), [buff_id] if *buff_id > 0)
}

impl BehaviorHandler for Handler {
    fn supports_slot(slot: &crate::engine::skill::effect::SkillEffectSlot) -> bool {
        slot.condition_target.code == 101
            && slot.condition_target.raw.is_empty()
            && slot.target.code == crate::engine::skill::target::request::SOURCE_TARGET_CODE
            && slot.target.raw.is_empty()
            && !slot.target_from_condition
            && matches!(slot.conditions.as_slice(), [condition] if condition.opcode == 52008 &&
                        condition.type_name == "None" && condition.raw_args.is_empty())
    }

    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        RuleReferences {
            buffs: behavior.arg(0).into_iter().collect(),
            ..Default::default()
        }
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        let [buff_id] = behavior.args.as_slice() else {
            return None;
        };
        let Some(BattleEvent::ExPointChanged(payment)) = context.event else {
            return Some(Vec::new());
        };
        if !payment.spent
            || payment.kind != ExPointKind::Common
            || payment.applied_delta >= 0
            || !context
                .pool
                .main_allies(context.source_uid)
                .iter()
                .any(|ally| ally.uid == payment.target_uid)
        {
            return Some(Vec::new());
        }
        Some(vec![RuleOp::Command(BattleCommand::Buff(
            BuffCommand::Grant(BuffGrant {
                origin: super::command_origin(behavior)?,
                source_uid: context.source_uid,
                target_uid: context.target_uid,
                buff_id: *buff_id,
                amount: Some(-payment.applied_delta),
                occurrences: 1,
                child_uid_reservations: 0,
            }),
        ))])
    }
}

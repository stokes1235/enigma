use crate::engine::{
    manager::buff::{
        BuffCommand, BuffConsume, BuffGrant, BuffRemove, BuffRemoveSelector, BuffSelector,
        DepletedBuff,
    },
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest},
        behavior::{BehaviorOpContext, classify::BehaviorKind, registry::BehaviorHandler},
        condition::extra::ExtraSkillKind,
        effect::ParsedBehavior,
        rule::{
            RuleReferences,
            output::{BattleCommand, RuleOp},
        },
    },
};

pub(super) struct Handler;

pub(super) fn supports(behavior: &ParsedBehavior) -> bool {
    matches!(
        behavior.args.as_slice(),
        [31060001, 3, 31060002, 2, 1] | [31060001, 0, 31060002, 1, 1]
    )
}

impl BehaviorHandler for Handler {
    fn references(behavior: &ParsedBehavior) -> RuleReferences {
        RuleReferences {
            buffs: [behavior.arg(0), behavior.arg(2)]
                .into_iter()
                .flatten()
                .collect(),
            ..Default::default()
        }
    }

    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        let [resource, cost, buff_type, slot, rank] = behavior.args.as_slice() else {
            return None;
        };
        let caster = context.source_uid;
        let buffs = &context.managers.buff;
        let Some(rider) = context.pool.main_allies(caster).iter().find(|ally| {
            context.managers.hp.current(ally.uid) > 0
                && buffs.buff_type_amount(ally.uid, *buff_type) > 0
        }) else {
            return Some(Vec::new());
        };
        let spells = match slot {
            1 => &rider.skill_group1,
            2 => &rider.skill_group2,
            _ => return None,
        };
        let Some(&skill_id) = spells.get(usize::try_from(*rank - 1).ok()?) else {
            return Some(Vec::new());
        };
        if skill_id <= 0 || buffs.buff_id_or_type_amount(caster, *resource) < *cost {
            return Some(Vec::new());
        }
        let mut ops = Vec::new();
        if *cost > 0 {
            // All three ranks share one riding trigger per round. The
            // ultimate has a separate free activation.
            let owner = crate::engine::skill::effect::RuleLimitOwner::from_slot(usize::from(
                behavior.slot.saturating_sub(1),
            ));
            if context
                .pool
                .entity(caster)?
                .skill_group1
                .iter()
                .any(|&id| !context.managers.can_fire_rule(caster, id, owner, 0, 1))
            {
                return Some(Vec::new());
            }
            ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(
                BuffConsume {
                    origin: super::command_origin(behavior)?,
                    target_uid: caster,
                    selector: BuffSelector::IdOrType(*resource),
                    amount: *cost,
                    depleted: DepletedBuff::Remove,
                },
            ))));
        }
        let mut cast = SkillInvocation::from(SkillRequest {
            source_uid: rider.uid,
            skill_id,
        });
        cast.mode = SkillExecutionMode::Active;
        cast.extra_skill_kind = Some(ExtraSkillKind::ExtraAction);
        ops.push(RuleOp::Skill(cast));
        Some(ops)
    }
}

pub(super) fn rider_grant(
    context: &BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
) -> Option<Vec<RuleOp>> {
    let buff_id = behavior.arg(0)?;
    if behavior.spec.kind != BehaviorKind::AddBuff || !matches!(buff_id, 31060002 | 31060005) {
        return None;
    }
    let origin = super::command_origin(behavior)?;
    let mut ops = Vec::new();
    for ally in context.pool.main_allies(context.source_uid) {
        if context.managers.buff.buff_type_amount(ally.uid, 31060002) > 0 {
            ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
                BuffRemove {
                    origin,
                    target_uid: ally.uid,
                    selector: BuffRemoveSelector::IdOrType(31060002),
                },
            ))));
        }
    }
    ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
        BuffGrant {
            origin,
            source_uid: context.source_uid,
            target_uid: context.target_uid,
            buff_id,
            amount: None,
            occurrences: 1,
            child_uid_reservations: 0,
        },
    ))));
    Some(ops)
}

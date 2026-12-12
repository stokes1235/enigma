use crate::engine::{
    event::kind::EventKind,
    manager::{
        buff::{BuffCommand, BuffRemove, BuffRemoveSelector},
        eureka::{EUREKA_RESOURCE_ID, EurekaChange, EurekaCommand},
    },
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        buff_act::registry::{BuffActKind, RuntimeContext},
        condition::extra::skill_kind_from_is_extra,
        rule::output::{BattleCommand, RuleOp},
    },
};
use sonettobuf::effect_type_enum::EffectType;

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [skill_id, 0, 202, 2, cost] if *skill_id > 0 && *cost > 0)
        || matches!(args, [skill_id, 0, 202, 0, 0] if *skill_id > 0)
}

pub fn rule_ops(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let subscriber = context.subscriber;
    let opening = subscriber.key.definition.opcode == 733;
    if !opening && !supports(&subscriber.args) {
        return None;
    }
    let owner = subscriber.owner_uid;
    let timing = if opening { EventKind::RoundStart } else { EventKind::RoundEnd };
    if context.event?.kind() != timing
        || !subscriber.owner_alive
        || context.pool.is_reserve(owner)
    {
        return Some(Vec::new());
    }
    let origin = super::command_origin(subscriber)?;
    let skill_id = subscriber.args[0];
    let cost = subscriber.args[4];
    let mut ops = Vec::new();
    // The euphoria version has a duration and no Eureka cost. Only the
    // original channel ends when the final cast spends the available Eureka.
    let mut depleted = false;
    if cost > 0 {
        let available = context
            .managers
            .eureka
            .get(owner, EUREKA_RESOURCE_ID)
            .current;
        let protected = context
            .managers
            .buff
            .has_buff_act_kind(owner, BuffActKind::PowerCantDecr);
        let spent = if protected { 0 } else { available.min(cost) };
        if spent > 0 {
            ops.push(RuleOp::Command(BattleCommand::Eureka(
                EurekaCommand::Change(EurekaChange {
                    origin,
                    source_uid: owner,
                    target_uid: owner,
                    power_id: EUREKA_RESOURCE_ID,
                    delta: -spent,
                    effect_type: EffectType::Powerchange as i32,
                }),
            )));
        }
        depleted = available == spent;
    }
    let mut cast = SkillInvocation::from(SkillRequest {
        source_uid: owner,
        skill_id,
    });
    // The skill's own target rule limits Admonition to enemies with Shape of
    // Bones where applicable. A forced area target would bypass this filter.
    cast.target = SkillTarget::Configured;
    cast.mode = SkillExecutionMode::Active;
    cast.extra_skill_kind = skill_kind_from_is_extra(context.catalog.extra_kind(skill_id));
    ops.push(RuleOp::Skill(cast));
    if depleted {
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
            BuffRemove {
                origin,
                target_uid: owner,
                selector: BuffRemoveSelector::Uid(subscriber.buff_uid),
            },
        ))));
    }
    Some(ops)
}

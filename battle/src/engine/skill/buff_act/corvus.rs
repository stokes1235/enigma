use crate::engine::{
    event::{kind::EventKind, payload::BattleEvent},
    manager::buff::{BuffAccumulateActValue, BuffCommand, BuffGrant},
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest},
        condition::extra::skill_kind_from_is_extra,
        rule::output::{BattleCommand, RuleOp},
    },
};

use super::registry::RuntimeContext;

pub fn on_hit(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let BattleEvent::Hit(hit) = context.event? else {
        return None;
    };
    let subscriber = context.subscriber;
    if hit.target_uid != subscriber.owner_uid
        || context.managers.hp.current(subscriber.source_uid) <= 0
    {
        return Some(Vec::new());
    }
    let origin = super::command_origin(subscriber)?;
    let damage_type = context.pool.entity(hit.source_uid).map(|source| {
        super::emitter_damage_type::resolve(
            source.damage_type,
            source.uid,
            &context.managers.buff,
            &context.managers.hp,
        )
        .id()
    });
    let command = match subscriber.args.as_slice() {
        [104, 0, required_type, _, limit] => {
            let act_id = subscriber.key.definition.opcode;
            if damage_type != Some(*required_type)
                || context.managers.buff.act_value(subscriber.buff_uid, act_id) >= *limit
            {
                return Some(Vec::new());
            }
            BuffCommand::AccumulateActValue(BuffAccumulateActValue {
                origin,
                target_uid: subscriber.owner_uid,
                buff_uid: subscriber.buff_uid,
                act_id,
                delta: 1,
            })
        }
        [buff_id, base, required_type, bonus] => {
            let amount = *base
                + if damage_type == Some(*required_type) {
                    *bonus
                } else {
                    0
                };
            BuffCommand::Grant(BuffGrant {
                origin,
                source_uid: subscriber.source_uid,
                target_uid: subscriber.source_uid,
                buff_id: *buff_id,
                amount: Some(amount),
                occurrences: 1,
                child_uid_reservations: 0,
            })
        }
        _ => return None,
    };
    Some(vec![RuleOp::Command(BattleCommand::Buff(command))])
}

pub fn channel(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let subscriber = context.subscriber;
    if !subscriber.owner_alive || context.event?.kind() != EventKind::RoundEnd {
        return Some(Vec::new());
    }
    let level = context
        .managers
        .field
        .get(subscriber.team_type)
        .filter(|field| matches!(field.definition.field_id, 30001..=30003))
        .map_or(0, |field| field.level.clamp(1, 3));
    let skill_id = *subscriber.args.get(level as usize)?;
    let mut skill = SkillInvocation::from(SkillRequest {
        source_uid: subscriber.owner_uid,
        skill_id,
    });
    skill.mode = SkillExecutionMode::Active;
    skill.extra_skill_kind = skill_kind_from_is_extra(context.catalog.extra_kind(skill_id));
    Some(vec![RuleOp::Skill(skill)])
}

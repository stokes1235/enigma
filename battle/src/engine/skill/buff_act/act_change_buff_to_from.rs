use crate::engine::{
    manager::buff::{BuffCommand, BuffGrant},
    skill::{
        action::SkillExecutionMode,
        buff_act::registry::RuntimeContext,
        rule::output::{BattleCommand, RuleOp},
    },
};

pub fn rule_ops(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let subscriber = context.subscriber;
    let [active_only, buff_id, amount] = subscriber.args.as_slice() else {
        return None;
    };
    let action = context.event?.skill_action_event()?;
    if action.source_uid != subscriber.owner_uid
        || !subscriber.owner_alive
        || context.managers.hp.current(subscriber.source_uid) <= 0
    {
        return Some(Vec::new());
    }
    if *active_only != 0
        && (action.extra_skill_kind != 0
            || !matches!(
                action.mode,
                SkillExecutionMode::Active
                    | SkillExecutionMode::DirectBig
                    | SkillExecutionMode::Device
                    | SkillExecutionMode::DeviceCard
            ))
    {
        return Some(Vec::new());
    }
    Some(vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::Grant(BuffGrant {
            origin: super::command_origin(subscriber)?,
            source_uid: subscriber.owner_uid,
            target_uid: subscriber.source_uid,
            buff_id: *buff_id,
            amount: Some(*amount),
            occurrences: 1,
            child_uid_reservations: 0,
        }),
    ))])
}

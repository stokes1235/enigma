use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        buff::{BuffCommand, BuffGrant},
        eureka::EUREKA_RESOURCE_ID,
    },
    skill::{
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};

pub fn rule_ops(subscriber: &BuffActSubscriber, event: &BattleEvent) -> Option<Vec<RuleOp>> {
    let BattleEvent::EurekaChanged(change) = event else {
        return None;
    };
    let [buff_id, per_point] = subscriber.args.as_slice() else {
        return None;
    };
    if change.target_uid != subscriber.owner_uid
        || change.power_id != EUREKA_RESOURCE_ID
        || change.overflow <= 0
    {
        return Some(Vec::new());
    }
    let grant = BuffGrant {
        origin: super::command_origin(subscriber)?,
        source_uid: subscriber.owner_uid,
        target_uid: subscriber.owner_uid,
        buff_id: *buff_id,
        amount: Some(change.overflow.saturating_mul(*per_point)),
        occurrences: 1,
        child_uid_reservations: 0,
    };
    Some(vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::Grant(grant),
    ))])
}

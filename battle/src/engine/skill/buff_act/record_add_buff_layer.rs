use crate::engine::{
    event::{kind::EventKind, payload::BattleEvent},
    manager::{
        BattleManagers,
        buff::{BuffAccumulateActValue, BuffCommand, BuffGrant},
    },
    skill::{
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
    },
};

pub fn rule_ops(
    managers: &BattleManagers,
    subscriber: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    let &[threshold, watched, buff_id] = subscriber.args.as_slice() else {
        return None;
    };
    if event.kind() != EventKind::RoundEndAfterSettlement
        || !subscriber.owner_alive
        || threshold <= 0
    {
        return Some(Vec::new());
    }
    let owner = subscriber.owner_uid;
    let act_id = subscriber.key.definition.opcode;
    // Read committed gains, not current stacks. Spending experience on
    // prepared cards does not erase progress toward the next action point.
    let gained = managers.buff.added_count_for_owner(owner, &[watched]);
    let redeemed = managers.buff.act_value(subscriber.buff_uid, act_id);
    let awards = gained.saturating_sub(redeemed) / threshold;
    if awards <= 0 {
        return Some(Vec::new());
    }
    let origin = super::command_origin(subscriber)?;
    Some(vec![
        RuleOp::Command(BattleCommand::Buff(BuffCommand::AccumulateActValue(
            BuffAccumulateActValue {
                origin,
                target_uid: owner,
                buff_uid: subscriber.buff_uid,
                act_id,
                delta: awards * threshold,
            },
        ))),
        RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
            origin,
            source_uid: owner,
            target_uid: owner,
            buff_id,
            amount: Some(awards),
            occurrences: 1,
            child_uid_reservations: 0,
        }))),
    ])
}

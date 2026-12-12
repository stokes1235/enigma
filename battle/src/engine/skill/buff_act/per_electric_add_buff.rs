use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        buff::{BuffAccumulateActValue, BuffCommand, BuffGrant},
        field::FieldChangeKind,
    },
    skill::rule::output::{BattleCommand, RuleOp},
};

pub fn rule_ops(context: &mut super::registry::RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let BattleEvent::FieldChanged(change) = context.event? else {
        return None;
    };
    let subscriber = context.subscriber;
    let [threshold, buff_id, layers] = subscriber.args.as_slice() else {
        return None;
    };
    if !subscriber.owner_alive
        || change.kind != FieldChangeKind::Progress
        || change.origin.key.opcode != 60195
        || context.managers.buff.team_type(subscriber.owner_uid) != Some(change.team)
    {
        return Some(Vec::new());
    }
    // Keep the partial contribution between transfers, even when the
    // electric field subsequently changes levels or is replaced.
    let delta = change.after_progress.saturating_sub(change.before_progress);
    if delta <= 0 {
        return Some(Vec::new());
    }
    let origin = super::command_origin(subscriber)?;
    let act_id = subscriber.key.definition.opcode;
    let before = context.managers.buff.act_value(subscriber.buff_uid, act_id);
    let earned = before.saturating_add(delta) / threshold - before / threshold;
    let mut ops = vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::AccumulateActValue(BuffAccumulateActValue {
            origin,
            target_uid: subscriber.owner_uid,
            buff_uid: subscriber.buff_uid,
            act_id,
            delta,
        }),
    ))];
    if earned > 0 {
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin,
                source_uid: subscriber.owner_uid,
                target_uid: subscriber.owner_uid,
                buff_id: *buff_id,
                amount: Some(earned.saturating_mul(*layers)),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        ))));
    }
    Some(ops)
}

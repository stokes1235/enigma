use crate::engine::{
    event::payload::BattleEvent,
    manager::buff::{BuffCommand, BuffGrantChild},
    skill::{
        buff_act::registry::RuntimeContext,
        rule::output::{BattleCommand, RuleOp},
    },
};

pub fn supports(args: &[i32]) -> bool {
    matches!(args, [group, 1..=1000, cap, 202, 1] if *group > 0 && *cap > 0)
}

pub fn rule_ops(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let BattleEvent::AllyAction(action) = context.event? else {
        return Some(Vec::new());
    };
    let subscriber = context.subscriber;
    let [group, rate, cap, 202, 1] = subscriber.args.as_slice() else {
        return None;
    };
    if !subscriber.owner_alive
        || action.kill_count <= 0
        || context.pool.team_type(action.source_uid) != Some(subscriber.team_type)
    {
        return Some(Vec::new());
    }
    let origin = super::command_origin(subscriber)?;
    let enemies = context.pool.enemies(subscriber.owner_uid, true);
    let mut ops = Vec::new();
    let hp = &context.managers.hp;
    // The current target pool has already removed the defeated entities.
    // Read their identities from the action and the retained combat roster.
    for (index, &uid) in action.target_uids.iter().enumerate() {
        if hp.current(uid) > 0
            || action.target_uids[..index].contains(&uid)
            || context
                .managers
                .entity
                .team_type(uid)
                .is_none_or(|team| team == subscriber.team_type)
        {
            continue;
        }
        // Copy independent instances in application order. Preserve the
        // original poison source and duration on each surviving recipient.
        let snapshots = context.managers.buff.group_snapshots(uid, *group);
        let count = (snapshots.len() * (*rate as usize) / 1000).min(*cap as usize);
        for snapshot in snapshots.into_iter().take(count) {
            for enemy in enemies.iter().filter(|enemy| hp.current(enemy.uid) > 0) {
                ops.push(RuleOp::Command(BattleCommand::Buff(
                    BuffCommand::GrantTransferred {
                        grant: BuffGrantChild {
                            origin,
                            source_uid: snapshot.from_uid.unwrap_or(subscriber.owner_uid),
                            target_uid: enemy.uid,
                            buff_id: snapshot.buff_id?,
                            amount: snapshot
                                .layer
                                .filter(|n| *n > 0)
                                .or_else(|| snapshot.count.filter(|n| *n > 0)),
                            params: snapshot.act_common_params.clone(),
                            act_info: Some(snapshot.act_info.clone()),
                        },
                        remaining_duration: snapshot.duration,
                    },
                )));
            }
        }
    }
    Some(ops)
}

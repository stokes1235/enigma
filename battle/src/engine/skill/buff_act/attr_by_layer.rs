use crate::engine::{
    entity::attr::AttrId,
    event::payload::BattleEvent,
    manager::buff::{ActiveBuffFeature, BuffAmount, BuffCommand, BuffSetAmount},
    skill::rule::output::{BattleCommand, RuleOp},
};

pub fn supports(args: &[i32]) -> bool {
    matches!(args,[a,b,_,_,_,_,zero,one,two,three] if
        AttrId::from_raw(*a).is_some() && AttrId::from_raw(*b).is_some()
        && [zero,one,two,three].into_iter().all(|n| *n>0))
}

pub fn attribute_delta(feature: &ActiveBuffFeature, attr: AttrId) -> i32 {
    let [_, first, second, base1, base2, step1, step2, ..] = feature.values.as_slice() else {
        return 0;
    };
    let (base, step) = if *first == attr.id() {
        (*base1, *step1)
    } else if *second == attr.id() {
        (*base2, *step2)
    } else {
        return 0;
    };
    base.saturating_add(step.saturating_mul(feature.amount.max(0)))
}

pub fn rule_ops(context: &mut super::registry::RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let BattleEvent::Hit(hit) = context.event? else {
        return None;
    };
    let sub = context.subscriber;
    if hit.target_uid != sub.owner_uid
        || !sub.owner_alive
        || !context.catalog.is_attack(hit.skill_id)
    {
        return Some(Vec::new());
    }
    let rank = context.managers.catalog().skill_rank(hit.skill_id);
    let index = if (1..=3).contains(&rank) {
        rank as usize
    } else {
        0
    };
    let layers = sub
        .amount
        .saturating_add(*sub.args.get(6 + index)?)
        .min(context.managers.buff.stack_limit(sub.buff_id));
    if layers <= sub.amount {
        return Some(Vec::new());
    }
    // Increase the current stack without refreshing the remaining turns.
    Some(vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::SetAmount(BuffSetAmount {
            origin: super::command_origin(sub)?,
            target_uid: sub.owner_uid,
            buff_uid: sub.buff_uid,
            amount: BuffAmount::Layer(layers),
        }),
    ))])
}

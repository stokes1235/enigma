use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        buff::{BuffCommand, BuffConsume, BuffSelector, DepletedBuff},
        ex_point::{ExPointChange, ExPointCommand},
    },
    skill::rule::output::{BattleCommand, RuleOp},
};
use sonettobuf::effect_type_enum::EffectType;

pub fn rule_ops(context: &mut super::registry::RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let subscriber = context.subscriber;
    let [maximum] = subscriber.args.as_slice() else {
        return None;
    };
    let BattleEvent::SkillAction(action) = context.event? else {
        return None;
    };
    let uid = subscriber.owner_uid;
    let amount = subscriber.amount.min(*maximum);
    if action.source_uid != uid || !context.catalog.is_big_skill(action.skill_id) || amount <= 0 {
        return Some(Vec::new());
    }
    let origin = super::command_origin(subscriber)?;
    Some(vec![
        RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(BuffConsume {
            origin,
            target_uid: uid,
            selector: BuffSelector::Uid(subscriber.buff_uid),
            amount,
            depleted: DepletedBuff::Remove,
        }))),
        RuleOp::Command(BattleCommand::ExPoint(ExPointCommand::Change(
            ExPointChange {
                origin,
                source_uid: uid,
                target_uid: uid,
                delta: amount,
                config_effect: 0,
                effect_type: EffectType::Expointchange as i32,
            },
        ))),
    ])
}

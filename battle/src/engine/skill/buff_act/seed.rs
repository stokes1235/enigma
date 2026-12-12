use crate::engine::{
    damage::{DamageFormulaInput, calculate, modifiers::periodic_genesis_multiplier},
    entity::attr::AttrId,
    event::kind::EventKind,
    manager::{
        buff::{BuffCommand, BuffGrant, BuffRemove, BuffRemoveSelector},
        hp::{DamageEffectKind, HpCommand, HpDamage, HurtDamageFromType, HurtInfoData},
    },
    skill::{
        buff_act::registry::RuntimeContext,
        rule::output::{BattleCommand, RuleOp},
    },
};
use sonettobuf::effect_type_enum::EffectType;

pub fn rule_ops(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let subscriber = context.subscriber;
    let [rate, reward] = subscriber.args.as_slice() else {
        return None;
    };
    if context.event?.kind() != EventKind::RoundEnd
        || !subscriber.owner_alive
        || subscriber.amount <= 0
    {
        return Some(Vec::new());
    }
    let managers = context.managers;
    let source_uid = subscriber.source_uid;
    let target_uid = subscriber.owner_uid;
    let origin = super::command_origin(subscriber)?;
    let allies = context
        .pool
        .main_allies(source_uid)
        .iter()
        .map(|entity| entity.uid)
        .filter(|uid| managers.hp.current(*uid) > 0)
        .collect::<Vec<_>>();
    let mut ops = Vec::new();
    if *reward > 0 {
        // The reward's ModifyAttrByBuffLayer reads the grantor's seed layers
        // at grant time, so snapshot them before removing the seed.
        for &uid in &allies {
            ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
                BuffGrant {
                    origin,
                    source_uid: target_uid,
                    target_uid: uid,
                    buff_id: *reward,
                    amount: None,
                    occurrences: 1,
                    child_uid_reservations: 0,
                },
            ))));
        }
    }
    ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
        BuffRemove {
            origin,
            target_uid,
            selector: BuffRemoveSelector::Uid(subscriber.buff_uid),
        },
    ))));
    if allies.is_empty() {
        return Some(ops);
    }
    let total = allies
        .iter()
        .map(|uid| i64::from(managers.origin_attribute(*uid, AttrId::Attack)))
        .sum::<i64>();
    let average = (total / allies.len() as i64) as i32;
    let amount = calculate(DamageFormulaInput::genesis(
        average,
        rate.saturating_mul(subscriber.amount),
        periodic_genesis_multiplier(managers, source_uid, target_uid),
    ));
    if amount > 0 {
        ops.push(RuleOp::Command(BattleCommand::Hp(HpCommand::Damage(
            HpDamage {
                origin,
                source_uid,
                target_uid,
                amount,
                config_effect: 0,
                effect_kind: DamageEffectKind::Genesis,
                assassinate: false,
                ignore_riposte: false,
                hurt: HurtInfoData {
                    from_uid: source_uid,
                    is_crit: false,
                    career_restraint: false,
                    reduce_hp: 0,
                    effect_id: 0,
                    skill_id: 0,
                    damage_from: HurtDamageFromType::Buff,
                    buff_act_id: subscriber.key.definition.opcode,
                    buff_uid: subscriber.buff_uid,
                    hurt_effect_type: EffectType::Origindamage as i32,
                    display_amount: Some(amount),
                },
            },
        ))));
    }
    Some(ops)
}

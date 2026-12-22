use crate::engine::{
    damage::{DamageFormulaInput, attribute_scaled_damage, calculate_with_trace, modifiers},
    entity::attr::AttrId,
    manager::BattleManagers,
    skill::{effect::ParsedBehavior, target::TargetPool},
};

use super::critical_technique_bonus;

#[derive(Clone, Copy)]
pub(super) struct OriginRuntime<'a> {
    pub managers: &'a BattleManagers,
    pub pool: &'a TargetPool,
    pub skill_id: i32,
    pub performs_extra_action: bool,
}

pub(super) fn amount(
    source_uid: i64,
    target_uid: i64,
    runtime: OriginRuntime<'_>,
    attack_attributes: &[(AttrId, i32)],
    is_crit: bool,
    behavior: &ParsedBehavior,
) -> Option<i32> {
    let managers = runtime.managers;
    let pool = runtime.pool;
    let [mode, raw_attr, rate] = behavior.args.as_slice() else {
        return None;
    };
    let attr_id = AttrId::from_raw(*raw_attr)?;
    let basis_uid = if *mode == 0 { source_uid } else { target_uid };
    let crit_multiplier = if is_crit {
        let technique = pool
            .entity(source_uid)
            .zip(pool.entity(target_uid))
            .map(|(source, target)| {
                critical_technique_bonus(managers.catalog(), source, target.level, 12)
            })
            .unwrap_or_default();
        let transient_crit = attack_attributes
            .iter()
            .filter_map(|(attr_id, delta)| (*attr_id == AttrId::CriticalDmg).then_some(*delta))
            .sum::<i32>();
        let multiplier = managers.attribute.get(source_uid, AttrId::CriticalDmg)
            + managers
                .buff
                .fixed_attribute_delta(source_uid, AttrId::CriticalDmg)
            + technique
            + modifiers::dynamic_attribute_delta(
                &managers.buff,
                &managers.hp,
                source_uid,
                AttrId::CriticalDmg,
            )
            + pool.entity(source_uid).map_or(0, |_| {
                modifiers::damage_type_attribute_delta(
                    &managers.buff,
                    &managers.hp,
                    source_uid,
                    crate::engine::skill::buff_act::emitter_damage_type::source_type(
                        source_uid, pool, managers,
                    ),
                    AttrId::CriticalDmg,
                )
            })
            + transient_crit
            - managers.attribute.get(target_uid, AttrId::CriticalDef)
            - modifiers::dynamic_attribute_delta(
                &managers.buff,
                &managers.hp,
                target_uid,
                AttrId::CriticalDef,
            )
            - pool.entity(target_uid).map_or(0, |target| {
                modifiers::damage_type_attribute_delta(
                    &managers.buff,
                    &managers.hp,
                    target_uid,
                    target.damage_type,
                    AttrId::CriticalDef,
                )
            });
        multiplier.max(0)
    } else {
        1000
    };
    let action_bonus = attack_attributes
        .iter()
        .filter_map(|(attr, value)| (*attr == AttrId::GenesisDmgBonus).then_some(*value))
        .sum::<i32>();
    let mut formula = DamageFormulaInput::genesis(
        managers.origin_attribute(basis_uid, attr_id),
        *rate,
        genesis_multiplier(managers, source_uid, target_uid, runtime)
            .saturating_add(action_bonus)
            .max(0),
    );
    formula.crit_multiplier = crit_multiplier;
    formula.is_crit = is_crit;
    let trace = calculate_with_trace(formula);
    if crate::engine::damage::trace::enabled() {
        eprintln!(
            "genesis behavior={} source={source_uid} target={target_uid} basis_uid={basis_uid} attr={attr_id:?} trace={trace:?}",
            behavior.spec.key.opcode,
        );
    }
    Some(trace.amount)
}

pub(super) fn buff_group_amount(
    source_uid: i64,
    target_uid: i64,
    runtime: OriginRuntime<'_>,
    attack_attributes: &[(AttrId, i32)],
    is_crit: bool,
    behavior: &ParsedBehavior,
) -> Option<i32> {
    let managers = runtime.managers;
    let [source_mode, raw_attr, rate, buff_group] = behavior.args.as_slice() else {
        return None;
    };
    if *source_mode != 1 || *buff_group <= 0 {
        return None;
    }
    let mut base = behavior.clone();
    base.args = vec![0, *raw_attr, *rate];
    amount(
        source_uid,
        target_uid,
        runtime,
        attack_attributes,
        is_crit,
        &base,
    )
    .map(|amount| {
        attribute_scaled_damage(
            amount,
            1_000,
            managers.buff.buff_group_amount(target_uid, *buff_group),
        )
    })
}

pub(super) fn team_attribute_amount(
    source_uid: i64,
    target_uid: i64,
    runtime: OriginRuntime<'_>,
    behavior: &ParsedBehavior,
) -> Option<i32> {
    let managers = runtime.managers;
    let pool = runtime.pool;
    let [source_team, raw_attr, rate] = behavior.args.as_slice() else {
        return None;
    };
    if *source_team != 1 || *rate < 0 {
        return None;
    }
    let attr_id = AttrId::from_raw(*raw_attr)?;
    let basis = pool
        .main_allies(source_uid)
        .iter()
        .map(|entity| i128::from(managers.origin_attribute(entity.uid, attr_id)))
        .sum::<i128>()
        .clamp(0, i128::from(i32::MAX)) as i32;
    let trace = calculate_with_trace(DamageFormulaInput::genesis(
        basis,
        *rate,
        genesis_multiplier(managers, source_uid, target_uid, runtime),
    ));
    if crate::engine::damage::trace::enabled() {
        eprintln!(
            "genesis behavior={} source={source_uid} target={target_uid} team_attr={attr_id:?} basis={basis} trace={trace:?}",
            behavior.spec.key.opcode,
        );
    }
    Some(trace.amount)
}

pub(super) fn consume_hp_ops(
    context: &super::BehaviorOpContext<'_>,
    behavior: &ParsedBehavior,
    performs_extra_action: bool,
) -> Option<Vec<super::RuleOp>> {
    use super::{
        BattleCommand, EffectType, HpCommand, HpLoss, HurtDamageFromType, HurtInfoData, RuleOp,
    };
    use crate::engine::damage::scale_permille;

    if !super::supports_consume_hp_origin_damage(behavior) {
        return None;
    }
    let [threshold, cost, _, rate, _] = behavior.args.as_slice() else {
        return None;
    };
    let Some(action) = context.event.and_then(|event| event.skill_action_event()) else {
        return Some(Vec::new());
    };
    let origin = crate::engine::skill::behavior::command_origin(behavior)?;
    let source_uid = context.source_uid;
    let managers = context.managers;
    let loss = |target_uid, amount, genesis: bool| {
        RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(HpLoss {
            origin,
            source_uid,
            target_uid,
            amount,
            config_effect: behavior.config_effect,
            hurt: Some(HurtInfoData {
                from_uid: source_uid,
                is_crit: false,
                career_restraint: false,
                reduce_hp: 0,
                effect_id: context.active_skill_id,
                skill_id: action.skill_id,
                damage_from: HurtDamageFromType::SkillEffect,
                buff_act_id: 0,
                buff_uid: 0,
                hurt_effect_type: if genesis {
                    EffectType::Origindamage as i32
                } else {
                    0
                },
                display_amount: genesis.then_some(amount),
            }),
        })))
    };
    let mut ops = Vec::new();
    let mut basis = 0i32;
    // The HP threshold exempts allies from the cost only. Their maximum HP
    // still contributes to every enemy hit by the triggering attack.
    for ally in context.pool.main_allies(source_uid) {
        let hp = managers.hp.get(ally.uid);
        if hp.current <= 0 {
            continue;
        }
        basis = basis.saturating_add(hp.max);
        if i64::from(hp.current) * 1000 > i64::from(hp.max) * i64::from(*threshold) {
            let floor = scale_permille(hp.max, managers.buff.lost_life_floor_permille(ally.uid));
            let amount = scale_permille(hp.max, *cost).min(hp.current - floor);
            if amount > 0 {
                ops.push(loss(ally.uid, amount, false));
            }
        }
    }
    let runtime = OriginRuntime {
        managers,
        pool: context.pool,
        skill_id: action.skill_id,
        performs_extra_action,
    };
    let targets = if action.attacked_target_uids.is_empty() {
        &action.target_uids
    } else {
        &action.attacked_target_uids
    };
    for (index, &uid) in targets.iter().enumerate() {
        if managers.hp.current(uid) <= 0
            || targets[..index].contains(&uid)
            || !context
                .pool
                .enemies(source_uid, true)
                .iter()
                .any(|enemy| enemy.uid == uid)
        {
            continue;
        }
        let amount = calculate_with_trace(DamageFormulaInput::genesis(
            basis,
            *rate,
            genesis_multiplier(managers, source_uid, uid, runtime),
        ))
        .amount;
        if amount > 0 {
            ops.push(loss(uid, amount, true));
        }
    }
    Some(ops)
}

fn genesis_multiplier(
    managers: &BattleManagers,
    source_uid: i64,
    target_uid: i64,
    runtime: OriginRuntime<'_>,
) -> i32 {
    let local = if runtime.performs_extra_action {
        managers
            .buff
            .active_features(&managers.hp)
            .iter()
            .filter(|feature| feature.owner_uid == source_uid)
            .filter(|feature| {
                matches!(
                    crate::engine::skill::buff_act::feature_kind(feature),
                    Some(
                        crate::engine::skill::buff_act::registry::BuffActKind::MustCritAndFixTempAttr
                            | crate::engine::skill::buff_act::registry::BuffActKind::FixTempAttrByBuffLayer
                    )
                )
            })
            .map(|feature| {
                crate::engine::skill::buff_act::calculated_attack_attribute_delta_for_skill(
                    feature, AttrId::GenesisDmgBonus,
                    &managers.attribute,
                    &managers.buff,
                    &managers.hp,
                    runtime.pool.catalog().skill_is_big(runtime.skill_id),
                    false,
                    true,
                    true,
                )
            })
            .sum::<i32>()
    } else {
        0
    };
    modifiers::genesis_multiplier(managers, source_uid, target_uid)
        .saturating_add(local)
        .saturating_add(
            crate::engine::skill::buff_act::qte::incantation_genesis_bonus(
                managers,
                source_uid,
                runtime.skill_id,
            ),
        )
}

use super::registry::{BuffActKind, RuntimeContext};
use crate::engine::{
    event::payload::BattleEvent,
    manager::{
        BattleManagers,
        buff::{
            BuffCommand, BuffConsume, BuffGrant, BuffRemove, BuffRemoveSelector, BuffSelector,
            DepletedBuff,
        },
        qte::QteCommand,
    },
    skill::{
        action::SkillExecutionMode,
        rule::output::{BattleCommand, RuleOp},
    },
};

pub fn cost(managers: &BattleManagers, owner: i64, configured: i32) -> (i32, Vec<i64>) {
    let features = managers.buff.active_features_for_owner(&managers.hp, owner);
    let mut cost = configured;
    let mut carriers = Vec::new();
    for feature in features
        .iter()
        .filter(|f| super::is_kind(f, BuffActKind::QteCostModify))
    {
        if let [_, value] = feature.values.as_slice() {
            if *value >= 0 {
                cost = cost.min(*value);
                carriers.push(feature.buff_uid);
            }
        }
    }
    (cost, carriers)
}

pub fn origin_damage(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    use crate::engine::manager::hp::{
        DamageEffectKind, HpCommand, HpDamage, HurtDamageFromType, HurtInfoData,
    };
    let action = context.event?.skill_action_event()?;
    let sub = context.subscriber;
    if action.mode != SkillExecutionMode::Qte
        || !action.is_attack
        || !sub.owner_alive
        || context.pool.team_type(action.source_uid) != Some(sub.team_type)
    {
        return Some(Vec::new());
    }
    let [rate] = sub.args.as_slice() else {
        return None;
    };
    let origin = super::command_origin(sub)?;
    let mut ops = Vec::new();
    for (index, &target_uid) in action.attacked_target_uids.iter().enumerate() {
        if action.attacked_target_uids[..index].contains(&target_uid)
            || context.managers.hp.current(target_uid) <= 0
            || context.managers.hp.action_applied_damage(
                action.source_uid,
                action.skill_id,
                target_uid,
            ) <= 0
        {
            continue;
        }
        // Retained zero-HP targets still display direct QTE overkill, but do
        // not trigger another Paradox. A target killed by THIS cast received
        // real HP damage and still uses the full, unclipped hit for its bonus.
        // Stable Genesis does not scale again with damage modifiers.
        let dealt =
            context
                .managers
                .hp
                .action_damage(action.source_uid, action.skill_id, target_uid);
        let amount = crate::engine::damage::scale_permille(dealt, *rate);
        if amount <= 0 {
            continue;
        }
        ops.push(RuleOp::Command(BattleCommand::Hp(HpCommand::Damage(
            HpDamage {
                origin,
                source_uid: sub.owner_uid,
                target_uid,
                amount,
                config_effect: 0,
                effect_kind: DamageEffectKind::Genesis,
                assassinate: false,
                ignore_riposte: false,
                hurt: HurtInfoData {
                    from_uid: sub.owner_uid,
                    is_crit: false,
                    career_restraint: false,
                    reduce_hp: 0,
                    effect_id: 0,
                    skill_id: action.skill_id,
                    damage_from: HurtDamageFromType::Buff,
                    buff_act_id: 1177,
                    buff_uid: sub.buff_uid,
                    hurt_effect_type: sonettobuf::effect_type_enum::EffectType::Origindamage as i32,
                    display_amount: Some(amount),
                },
            },
        ))));
    }
    if !ops.is_empty() {
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(
            BuffRemove {
                origin,
                target_uid: sub.owner_uid,
                selector: BuffRemoveSelector::Uid(sub.buff_uid),
            },
        ))));
    }
    Some(ops)
}

pub fn ally_add_buff(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let action = context.event?.skill_action_event()?;
    let sub = context.subscriber;
    if action.mode != SkillExecutionMode::Qte
        || action.source_uid == sub.owner_uid
        || !sub.owner_alive
        || context.pool.team_type(action.source_uid) != Some(sub.team_type)
    {
        return Some(Vec::new());
    }
    let [base, increment, buff_id] = sub.args.as_slice() else {
        return None;
    };
    let failures = context.managers.qte.chance_failures(sub.buff_uid);
    let success = context.determinism.roll_permille(
        base.saturating_add(increment.saturating_mul(failures))
            .min(1000),
    );
    let mut ops = vec![RuleOp::Command(BattleCommand::Qte(
        QteCommand::SetChanceFailures {
            buff_uid: sub.buff_uid,
            count: if success {
                0
            } else {
                failures.saturating_add(1)
            },
        },
    ))];
    if success {
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin: super::command_origin(sub)?,
                source_uid: sub.owner_uid,
                target_uid: sub.owner_uid,
                buff_id: *buff_id,
                amount: Some(1),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        ))));
    }
    Some(ops)
}

pub fn consume_origin_bonus(context: &mut RuntimeContext<'_>) -> Option<Vec<RuleOp>> {
    let BattleEvent::SkillAction(action) = context.event? else {
        return Some(Vec::new());
    };
    let sub = context.subscriber;
    if action.source_uid != sub.owner_uid
        || action.mode != SkillExecutionMode::Active
        || !action.is_attack
        || context.catalog.is_big_skill(action.skill_id)
    {
        return Some(Vec::new());
    }
    Some(vec![RuleOp::Command(BattleCommand::Buff(
        BuffCommand::Consume(BuffConsume {
            origin: super::command_origin(sub)?,
            target_uid: sub.owner_uid,
            selector: BuffSelector::Uid(sub.buff_uid),
            amount: 1,
            depleted: DepletedBuff::Remove,
        }),
    ))])
}

pub fn incantation_genesis_bonus(managers: &BattleManagers, source: i64, skill: i32) -> i32 {
    let db = managers.catalog().game_data();
    if db
        .skill
        .get(skill)
        .and_then(|s| db.skill_effect.get(s.skill_effect))
        .is_none_or(|s| s.r#type == 3 || s.is_big_skill != 0)
    {
        return 0;
    }
    managers
        .buff
        .active_features_for_owner(&managers.hp, source)
        .iter()
        .filter(|f| super::is_kind(f, BuffActKind::RealHurtRateByOriginDmg))
        .filter_map(|f| f.values.get(1).copied())
        .sum()
}

use super::registry::BuffActKind;
use crate::engine::{
    damage::{DamageFormulaInput, calculate, handler as damage, modifiers},
    entity::attr::AttrId,
    event::{kind::EventKind, payload::BattleEvent},
    manager::{
        BattleManagers,
        buff::{
            BuffCommand, BuffConsume, BuffGrant, BuffRemove, BuffRemoveSelector, BuffSelector,
            DepletedBuff,
        },
        card::{CardAddTemporary, CardCommand, TemporaryCardKind},
        hp::{HpCommand, HpLoss, HurtDamageFromType, HurtInfoData},
    },
    runtime::determinism::RoundDeterminism,
    skill::{
        rule::output::{BattleCommand, RuleOp},
        subscriber::BuffActSubscriber,
        target::TargetPool,
    },
};
use sonettobuf::effect_type_enum::EffectType;

pub fn supports_hurt(args: &[i32]) -> bool {
    matches!(args, [base, per_layer, consumed, nest] if *base > 0 && *per_layer > 0 && *consumed > 0 && *nest > 0)
}
pub fn supports_pro(args: &[i32]) -> bool {
    matches!(args, [bonus, skill] if *bonus >= 0 && *skill > 0)
}

pub fn settle(
    managers: &BattleManagers,
    pool: &TargetPool,
    random: &mut RoundDeterminism,
    sub: &BuffActSubscriber,
    event: &BattleEvent,
) -> Option<Vec<RuleOp>> {
    if let BattleEvent::EntityDied(death) = event {
        if death.target_uid != sub.owner_uid || sub.amount <= 0 {
            return Some(Vec::new());
        }
        let target = pool
            .main_allies(sub.owner_uid)
            .iter()
            .enumerate()
            .filter(|(_, entity)| {
                entity.uid != sub.owner_uid && managers.hp.current(entity.uid) > 0
            })
            .max_by_key(|(index, entity)| {
                (
                    managers.origin_attribute(entity.uid, AttrId::Attack),
                    std::cmp::Reverse(*index),
                )
            })
            .map(|(_, entity)| entity.uid);
        let Some(target) = target else {
            return Some(Vec::new());
        };
        let origin = super::command_origin(sub)?;
        return Some(vec![
            RuleOp::Command(BattleCommand::Buff(BuffCommand::Remove(BuffRemove {
                origin,
                target_uid: sub.owner_uid,
                selector: BuffRemoveSelector::Uid(sub.buff_uid),
            }))),
            RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
                origin,
                source_uid: sub.source_uid,
                target_uid: target,
                buff_id: sub.buff_id,
                amount: Some(sub.amount),
                occurrences: 1,
                child_uid_reservations: 0,
            }))),
        ]);
    }
    if !matches!(event, BattleEvent::Kind(EventKind::RoundEnd))
        || !sub.owner_alive
        || !supports_hurt(&sub.args)
    {
        return None;
    }
    let [base, per_layer, consumed, nest] = sub.args.as_slice() else {
        return None;
    };
    let layers = sub.amount.max(0);
    if layers == 0 {
        return Some(Vec::new());
    }
    let source = pool.entity(sub.source_uid)?;
    let pro = managers
        .buff
        .active_features_for_owner(&managers.hp, sub.owner_uid)
        .into_iter()
        .filter(|f| {
            f.source_uid == sub.source_uid && super::is_kind(f, BuffActKind::ColdSaturdayPro)
        })
        .filter_map(|f| match f.values.as_slice() {
            [_, bonus, skill] => Some((*bonus, *skill)),
            _ => None,
        })
        .max_by_key(|(bonus, _)| *bonus);
    let rate = base.saturating_add((per_layer + pro.map_or(0, |p| p.0)).saturating_mul(layers));
    let critical = random.roll_hidden_crit(
        sub.buff_id,
        sub.source_uid,
        sub.owner_uid,
        damage::crit_chance(sub.source_uid, sub.owner_uid, pool, managers),
    );
    let mut formula = DamageFormulaInput::genesis(
        managers.origin_attribute(sub.source_uid, AttrId::Attack),
        rate,
        modifiers::periodic_genesis_multiplier(managers, sub.source_uid, sub.owner_uid),
    );
    let ultimate = managers.origin_attribute(sub.source_uid, AttrId::UltimateMight);
    let incantation = managers.origin_attribute(sub.source_uid, AttrId::IncantationMight);
    let cross =
        managers.origin_attribute(sub.source_uid, AttrId::UltimateIncantationMightMultiplier);
    formula.might = (1000 + ultimate + incantation.saturating_mul(cross) / 1000).max(0);
    formula.is_crit = critical;
    if critical {
        formula.crit_multiplier =
            damage::crit_damage_multiplier(sub.source_uid, sub.owner_uid, pool, managers);
    }
    let amount = calculate(formula);
    let origin = super::command_origin(sub)?;
    let mut ops = vec![RuleOp::BuffFeatureMarker {
        target_uid: sub.owner_uid,
        effect_type: EffectType::Coldsaturdayhurt as i32,
        effect_num: sub.buff_id,
        buff_act_id: 948,
    }];
    let returning = if pro.is_some() {
        layers
    } else {
        (*consumed).min(layers)
    };
    ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Consume(
        BuffConsume {
            origin,
            target_uid: sub.owner_uid,
            selector: BuffSelector::Uid(sub.buff_uid),
            amount: returning,
            depleted: DepletedBuff::Remove,
        },
    ))));
    if let Some((_, skill)) = pro {
        for _ in 0..returning {
            ops.push(RuleOp::Command(BattleCommand::Card(
                CardCommand::AddTemporary(CardAddTemporary {
                    origin,
                    target_uid: sub.source_uid,
                    skill_id: skill,
                    hero_id: Some(source.model_id),
                    reserve_id: 0,
                    team_type: pool.team_type(sub.source_uid)?,
                    kind: TemporaryCardKind::ConfiguredSkill3,
                }),
            )));
        }
    } else {
        ops.push(RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(
            BuffGrant {
                origin,
                source_uid: sub.source_uid,
                target_uid: sub.source_uid,
                buff_id: *nest,
                amount: Some(returning),
                occurrences: 1,
                child_uid_reservations: 0,
            },
        ))));
    }
    // Commit the layers being returned before publishing lethal HP loss. The
    // death reaction transfers only the scales that remain on the enemy.
    if amount > 0 {
        ops.push(RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(
            HpLoss {
                origin,
                source_uid: sub.source_uid,
                target_uid: sub.owner_uid,
                amount,
                config_effect: 0,
                hurt: Some(HurtInfoData {
                    from_uid: sub.source_uid,
                    is_crit: critical,
                    career_restraint: false,
                    reduce_hp: 0,
                    effect_id: 0,
                    skill_id: 0,
                    damage_from: HurtDamageFromType::Buff,
                    buff_act_id: 948,
                    buff_uid: sub.buff_uid,
                    hurt_effect_type: if critical {
                        EffectType::Origincrit as i32
                    } else {
                        EffectType::Origindamage as i32
                    },
                    display_amount: Some(amount),
                }),
            },
        ))));
    }
    Some(ops)
}

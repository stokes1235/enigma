//! Timeline projection regression groups.

#[test]
fn nautika_preview_and_critical_commit_animate_boss_hp_once() {
    let preview = |kind, amount| ActEffect {
        target_id: Some(-1),
        effect_type: Some(kind as i32),
        effect_num: Some(amount),
        effect_num1: Some(EffectType::Crit as i32),
        config_effect: Some(60209),
        ..Default::default()
    };
    let critical = |target, amount: i32| ActEffect {
        target_id: Some(target),
        effect_type: Some(EffectType::Crit as i32),
        config_effect: Some(60209),
        hurt_info: Some(sonettobuf::FightHurtInfo {
            damage: Some(amount),
            reduce_hp: Some(-amount),
            hurt_effect: Some(EffectType::Crit as i32),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut effects = vec![preview(EffectType::Nuodikarandomattack, 475456); 30];
    effects.push(preview(EffectType::Nuodikateamattack, 695502));
    effects.push(critical(-2, 1));
    effects.extend(vec![critical(-1, 475456); 30]);
    effects.push(critical(-1, 695502));
    effects.push(critical(-1, 2));
    pair_nautika_hits(&mut effects);
    let preview_total: i32 = effects[..31].iter().map(|e| e.effect_num.unwrap()).sum();
    assert_eq!(preview_total, 14_959_182);
    assert!(effects[..31].iter().all(|e| e.effect_num1 == Some(EffectType::Crit as i32)));
    let applied = &effects[32..63];
    assert!(applied.iter().all(|e| {
        e.effect_type == Some(EffectType::Damage as i32)
            && e.hurt_info.as_ref().unwrap().hurt_effect == Some(EffectType::Crit as i32)
    }));
    assert_eq!(
        applied.iter().map(|e| e.hurt_info.as_ref().unwrap().reduce_hp.unwrap()).sum::<i32>(),
        -preview_total
    );
    assert_eq!(effects[31], critical(-2, 1));
    assert_eq!(effects[63], critical(-1, 2));
}

use sonettobuf::{
    CardInfo, Fight, FightEntityInfo, FightTeam, HeroAttribute, effect_type_enum::EffectType,
};

use super::*;
use crate::engine::{
    manager::{
        BattleManagers,
        buff::{BuffCommand, BuffGrant, BuffMarkerResult},
        card::{CardAddTemporary, CardCommand, CardManager},
        entity::{EntityChanges, EntityOperation},
        ex_point::{ExPointApplyResult, ExPointChanges, ExPointKind},
        field::{FieldCommand, FieldDefinition, FieldManager, FieldOperation, FieldThreshold},
        gauge::{GaugeChange, GaugeChangeKind, GaugeKey},
        hp::{
            DamageEffectKind, DamageRecord, HpChange, HpChanges, HurtDamageFromType, HurtInfoData,
            MaxHpChange, ShieldChange,
        },
        injury::InjuryChange,
        shield::ShieldCommand,
        summon::{SummonCommand, SummonManager},
        upgrade::{UpgradeApplied, UpgradeCommand, UpgradeManager, UpgradeOperation},
    },
    skill::rule::{CommandOrigin, DefinitionKey, RuleDomain},
};

mod cards;
mod counters;
mod entities;
mod field_and_wave;
mod frames;
mod gauges;
mod progress;
mod shield;
mod temporary_cards;
mod upgrade;

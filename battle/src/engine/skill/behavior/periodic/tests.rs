use sonettobuf::{Fight, FightEntityInfo, FightTeam, HeroAttribute};

use super::*;
use crate::engine::{
    manager::{
        BattleManagers,
        buff::{BuffCommand, BuffGrant},
    },
    runtime::determinism::RoundDeterminism,
    skill::{
        action::SkillModifiers,
        behavior::classify::BehaviorSpec,
        rule::{CommandOrigin, DefinitionKey, RuleDomain},
        target::{TargetContext, TargetPool},
    },
};

#[test]
fn poison_batch_cache_preserves_each_hit_and_random_roll_for_multiple_sources() {
    crate::test_support::init_config();
    let hero = |uid, attack| FightEntityInfo {
        uid: Some(uid),
        team_type: Some(1),
        current_hp: Some(1000),
        attr: Some(HeroAttribute {
            hp: Some(1000),
            attack: Some(attack),
            technic: Some(1000),
            ..Default::default()
        }),
        buffs: if uid == 10 {
            vec![sonettobuf::BuffInfo {
                uid: Some(33),
                buff_id: Some(22100001),
                from_uid: Some(10),
                ..Default::default()
            }]
        } else {
            vec![]
        },
        ..Default::default()
    };
    let enemy = |uid| FightEntityInfo {
        uid: Some(uid),
        team_type: Some(2),
        current_hp: Some(10000),
        attr: Some(HeroAttribute {
            hp: Some(10000),
            ..Default::default()
        }),
        ..Default::default()
    };
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![hero(10, 1000), hero(11, 1700)],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![enemy(-1), enemy(-2)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut managers = BattleManagers::seeded(&fight);
    for uid in [10, 11] {
        managers.attribute.override_ex(
            uid,
            &sonettobuf::HeroExAttribute {
                cri: Some(500),
                cri_dmg: Some(1400),
                ..Default::default()
            },
        );
    }
    let origin = CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(1, "AddBuff"),
    };
    for (source, target, buff_id) in [
        (10, -1, 31420000),
        (11, -1, 31040005),
        (11, -2, 31420000),
        (10, -2, 31420003),
    ] {
        managers
            .execute_buff(BuffCommand::Grant(BuffGrant {
                origin,
                source_uid: source,
                target_uid: target,
                buff_id,
                amount: None,
                occurrences: 1,
                child_uid_reservations: 0,
            }))
            .unwrap();
    }
    let pool = TargetPool::from_fight(&fight);
    let dots: Vec<_> =
        subscriber::active_buffs_for_owners(&managers, EventKind::RoundEnd, &[-1, -2])
            .into_iter()
            .filter(|dot| {
                matches!(
                    buff_act::subscriber_kind(dot),
                    Some(BuffActKind::Poison | BuffActKind::PowerfulPoison)
                )
            })
            .collect();
    assert!(
        dots.iter()
            .any(|dot| buff_act::subscriber_kind(dot) == Some(BuffActKind::PowerfulPoison))
    );
    assert!(dots.len() >= 4);
    let mut original_random = RoundDeterminism::with_seed(27);
    let mut cached_random = RoundDeterminism::with_seed(27);
    for dot in &dots {
        let source = if dot.source_uid == 0 {
            dot.owner_uid
        } else {
            dot.source_uid
        };
        let rolls = [true, false, true, false, true, false, true, false];
        original_random.enqueue_hidden_crits(dot.buff_id, source, rolls);
        cached_random.enqueue_hidden_crits(dot.buff_id, source, rolls);
    }
    let mut cache = buff_act::damage_over_time::PoisonCalculationCache::default();
    let mut critical_outcomes = Vec::new();
    for _ in 0..8 {
        for dot in &dots {
            let (original, cached) =
                if buff_act::subscriber_kind(dot) == Some(BuffActKind::PowerfulPoison) {
                    (
                        buff_act::powerful_poison::settlement_ops(
                            &managers,
                            &pool,
                            &mut original_random,
                            dot,
                            false,
                        )
                        .unwrap(),
                        buff_act::powerful_poison::settlement_ops_cached(
                            &managers,
                            &pool,
                            &mut cached_random,
                            dot,
                            false,
                            Some(&mut cache),
                        )
                        .unwrap(),
                    )
                } else {
                    (
                        buff_act::damage_over_time::detonation_rule_op(
                            &managers,
                            &pool,
                            &mut original_random,
                            dot,
                            false,
                        )
                        .into_iter()
                        .collect::<Vec<_>>(),
                        buff_act::damage_over_time::detonation_rule_op_cached(
                            &managers,
                            &pool,
                            &mut cached_random,
                            dot,
                            false,
                            &mut cache,
                        )
                        .into_iter()
                        .collect::<Vec<_>>(),
                    )
                };
            for op in &cached {
                if let RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(loss))) = op {
                    critical_outcomes.push(loss.hurt.as_ref().unwrap().is_crit);
                }
            }
            assert_eq!(cached, original);
        }
    }
    assert!(critical_outcomes.contains(&true) && critical_outcomes.contains(&false));
    for _ in 0..8 {
        assert_eq!(
            original_random.roll_hidden_crit(7, 10, -1, 500),
            cached_random.roll_hidden_crit(7, 10, -1, 500)
        );
    }

    // The normal round-end registry route also shares one cache per immutable
    // output batch, while preserving each poison's marker and random draw.
    let catalog = crate::engine::skill::effect::SkillEffectCatalog::default();
    let event = crate::engine::event::payload::BattleEvent::Kind(EventKind::RoundEnd);
    let mut original_random = RoundDeterminism::with_seed(38);
    let mut cached_random = RoundDeterminism::with_seed(38);
    for dot in &dots {
        let source = if dot.source_uid == 0 {
            dot.owner_uid
        } else {
            dot.source_uid
        };
        original_random.enqueue_hidden_crits(dot.buff_id, source, [true, false, true, false]);
        cached_random.enqueue_hidden_crits(dot.buff_id, source, [true, false, true, false]);
    }
    let mut cache = buff_act::damage_over_time::PoisonCalculationCache::default();
    for _ in 0..4 {
        for dot in &dots {
            let original = buff_act::try_rule_ops(
                &managers,
                &pool,
                &catalog,
                &mut original_random,
                dot,
                Some(&event),
            )
            .unwrap();
            let cached = buff_act::try_rule_ops_with_poison_cache(
                &managers,
                &pool,
                &catalog,
                &mut cached_random,
                dot,
                Some(&event),
                Some(&mut cache),
            )
            .unwrap();
            assert_eq!(cached, original);
        }
    }
}

#[test]
fn poison_settlement_repeats_scaled_damage_without_consuming_duration() {
    crate::test_support::init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                current_hp: Some(1_000),
                attr: Some(HeroAttribute {
                    hp: Some(1_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                current_hp: Some(10_000),
                attr: Some(HeroAttribute {
                    hp: Some(10_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut managers = BattleManagers::seeded(&fight);
    let origin = CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(1, "AddBuff"),
    };
    let buff_uids = [31420000, 31040005].map(|buff_id| {
        managers
            .execute_buff(BuffCommand::Grant(BuffGrant {
                origin,
                source_uid: 10,
                target_uid: -1,
                buff_id,
                amount: None,
                occurrences: 1,
                child_uid_reservations: 0,
            }))
            .unwrap()
            .change
            .added
            .unwrap()
            .buff
            .uid
            .unwrap()
    });
    let pool = TargetPool::from_fight(&fight);
    let behavior = ParsedBehavior::from_spec(
        BehaviorSpec::new(60083, "SettleDotAndCostDotDuration"),
        vec![2, 1, 4000],
        vec!["2".into(), "1".into(), "4000".into()],
    );
    let mut determinism = RoundDeterminism::default();
    let mut modifiers = SkillModifiers::default();
    let mut target = TargetContext::default();

    let ops = Handler::emit_ops(
        BehaviorOpContext {
            source_uid: 10,
            source_team: 1,
            target_uid: -1,
            active_skill_id: 1,
            transfer_count: 1,
            event: None,
            managers: &managers,
            pool: &pool,
            determinism: &mut determinism,
            modifiers: &mut modifiers,
            target: &mut target,
        },
        &behavior,
    )
    .unwrap();

    assert_eq!(ops.len(), 4);
    assert_eq!(
        ops.iter()
            .map(|op| match op {
                RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(loss))) => loss.amount,
                _ => 0,
            })
            .collect::<Vec<_>>(),
        [1_600, 800, 1_600, 800]
    );
    assert!(ops.iter().all(|op| matches!(
        op,
        RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(loss)))
            if loss.config_effect == 60083
                && loss.hurt.as_ref().and_then(|hurt| hurt.display_amount) == Some(loss.amount)
    )));
    for buff_uid in buff_uids {
        assert_eq!(
            managers.buff.snapshot(-1, buff_uid).unwrap().duration,
            Some(2)
        );
    }
}

#[test]
fn tuesday_poison_settlement_respects_duration_lock() {
    crate::test_support::init_config();
    for locked in [false, true] {
        let fight = Fight {
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    team_type: Some(1),
                    current_hp: Some(1000),
                    attr: Some(sonettobuf::HeroAttribute {
                        hp: Some(1000),
                        attack: Some(1000),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    team_type: Some(2),
                    current_hp: Some(10000),
                    attr: Some(sonettobuf::HeroAttribute {
                        hp: Some(10000),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = BattleManagers::seeded(&fight);
        let pool = crate::engine::skill::target::TargetPool::from_fight(&fight);
        let mut events = crate::engine::event::bus::EventBus::default();
        let origin = crate::engine::skill::rule::CommandOrigin {
            domain: crate::engine::skill::rule::RuleDomain::Behavior,
            key: crate::engine::skill::rule::DefinitionKey::new(1, "AddBuff"),
        };
        for id in if locked {
            vec![31420000, 30980131]
        } else {
            vec![31420000]
        } {
            crate::engine::runtime::executor::execute_rule_op(
                &mut managers,
                &mut events,
                RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
                    origin,
                    source_uid: 10,
                    target_uid: -1,
                    buff_id: id,
                    amount: Some(1),
                    occurrences: 1,
                    child_uid_reservations: 0,
                }))),
            )
            .unwrap();
        }
        let buff_uid = managers.buff.buff_id_uid(-1, 31420000).unwrap();
        let before = managers
            .buff
            .snapshot(-1, buff_uid)
            .unwrap()
            .duration
            .unwrap();
        let mut determinism = RoundDeterminism::default();
        let mut modifiers = SkillModifiers::default();
        let mut target = TargetContext::default();
        let behavior = ParsedBehavior::new(60073, "SettleDotAndCostDotDuration", vec![1, 0, 1000]);
        let ops = Handler::emit_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: -1,
                active_skill_id: 30980151,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut determinism,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();
        for op in ops {
            crate::engine::runtime::executor::execute_rule_op(&mut managers, &mut events, op)
                .unwrap();
        }
        assert_eq!(managers.hp.current(-1), 9600);
        assert_eq!(
            managers.buff.snapshot(-1, buff_uid).unwrap().duration,
            Some(if locked { before } else { before - 1 })
        );
    }
}

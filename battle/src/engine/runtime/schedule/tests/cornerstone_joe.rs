use super::*;
use crate::engine::skill::action::{
    SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
};

#[test]
fn cornerstone_and_joe_share_ripostes_and_stack_their_effects() {
    init_config();
    for (primary, secondary, setup_skill, feedback_skill, iteration_buff, threshold, euphoria) in [
        (31400161, 31400162, 31400121, 31400131, 31400004, 10, false),
        (31400161, 31400162, 31400121, 31400131, 31400004, 10, true),
        (31401161, 31401162, 31401121, 31401131, 31400004, 8, true),
        (31405161, 31405162, 31405121, 31402131, 31405004, 8, true),
    ] {
        let joe_skill = if euphoria { 30941124 } else { 30940123 };
        let hero = |uid, model, position, attack| FightEntityInfo {
            uid: Some(uid),
            model_id: Some(model),
            position: Some(position),
            team_type: Some(1),
            current_hp: Some(1_000_000),
            attr: Some(HeroAttribute {
                hp: Some(1_000_000),
                attack: Some(attack),
                ..Default::default()
            }),
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        passive_skill: vec![primary, secondary],
                        skill_group1: vec![31400111],
                        skill_group2: vec![setup_skill],
                        ..hero(10, 3140, 1, 1_000)
                    },
                    FightEntityInfo {
                        passive_skill: vec![30940141, 30940151, 30940161],
                        skill_group2: vec![joe_skill],
                        buffs: vec![BuffInfo {
                            uid: Some(41),
                            buff_id: Some(4150001),
                            from_uid: Some(11),
                            layer: Some(10),
                            count: Some(1),
                            ..Default::default()
                        }]
                        .into_iter()
                        .chain(euphoria.then_some(BuffInfo {
                            uid: Some(40),
                            buff_id: Some(30940001),
                            from_uid: Some(11),
                            ..Default::default()
                        }))
                        .collect(),
                        ..hero(11, 3094, 2, 1_000)
                    },
                ],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![
                    FightEntityInfo {
                        uid: Some(-1),
                        model_id: Some(1001),
                        position: Some(1),
                        team_type: Some(2),
                        current_hp: Some(1_000_000),
                        attr: Some(HeroAttribute {
                            hp: Some(1_000_000),
                            attack: Some(2_000),
                            ..Default::default()
                        }),
                        skill_group1: vec![102611, 41900141, 102411170],
                        ..Default::default()
                    },
                    FightEntityInfo {
                        uid: Some(-2),
                        model_id: Some(1001),
                        position: Some(2),
                        team_type: Some(2),
                        current_hp: Some(1_000_000),
                        attr: Some(HeroAttribute {
                            hp: Some(1_000_000),
                            attack: Some(2_000),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        run_start(
            crate::catalog::BattleCatalog::new(config::configs::get()),
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            CardSetup {
                hand: vec![],
                draw_pile: vec![],
                deck_num: 0,
            },
            0,
        )
        .unwrap();
        managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: vec![
                    CardInfo {
                        uid: Some(10),
                        skill_id: Some(setup_skill),
                        ..Default::default()
                    },
                    CardInfo {
                        uid: Some(11),
                        skill_id: Some(joe_skill),
                        ..Default::default()
                    },
                ],
                draw_pile: vec![],
                deck_num: 0,
            }))
            .unwrap();
        let play = || CardPlay {
            origin: CARD_PLAY_ORIGIN,
            hand_index: 0,
            target_uid: None,
            chosen_skill_id: None,
            choice: None,
            recorded_skill: None,
        };
        run_player_action_queue(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [play(), play()],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        assert_eq!(
            managers.buff.buff_id_or_type_amount(10, iteration_buff),
            2,
            "inspection card grants two iterations"
        );
        assert!(
            managers.hp.shield(10) > 0 && managers.hp.shield(11) > 0,
            "J shields both allies"
        );
        if !euphoria {
            let mut attack: SkillInvocation = SkillRequest {
                source_uid: -1,
                skill_id: 102411170,
            }
            .into();
            attack.mode = SkillExecutionMode::Active;
            let result = drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                [],
                attack,
            )
            .unwrap();
            assert_eq!(result.events.iter().filter(|event| matches!(event, BattleEvent::AllyAction(action) if action.source_uid == 11 && action.skill_id == 30940171 && action.extra_skill_kind == 3)).count(), 2, "normal J counters twice despite full mitigation");
            assert_eq!(managers.buff.buff_id_or_type_amount(10, iteration_buff), 6);
            assert_eq!(managers.buff.buff_id_or_type_amount(11, 4150001), 18);
            for uid in [-1, -2] {
                assert_eq!(managers.buff.buff_id_or_type_amount(uid, 4150001), 4);
            }
            let result = run_after_ai_round_end(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
            )
            .unwrap();
            assert!(result.events.iter().any(|event| matches!(event, BattleEvent::AllyAction(action) if action.source_uid == 10 && action.skill_id == feedback_skill && action.extra_skill_kind == 3)));
            assert_eq!(managers.buff.buff_id_or_type_amount(10, iteration_buff), 8);
            assert_eq!(managers.buff.buff_id_or_type_amount(10, 31400005), 1);
            continue;
        }
        let joe_burn = managers.buff.buff_id_or_type_amount(11, 4150001);
        for (turn, target) in [10, 11, 10].into_iter().enumerate() {
            let record_before = foundation_record(&managers, 10);
            let mut attack: SkillInvocation = SkillRequest {
                source_uid: -1,
                skill_id: 102611,
            }
            .into();
            attack.mode = SkillExecutionMode::Active;
            attack.target = SkillTarget::Explicit(target);
            let result = drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                [],
                attack,
            )
            .unwrap();
            println!(
                "attack {}: iteration={}, design={}, joe_burn={}, enemy_burn={}/{}, record={}, shields={}/{}",
                turn + 1,
                managers.buff.buff_id_or_type_amount(10, iteration_buff),
                managers.buff.buff_id_or_type_amount(10, 31400005),
                managers.buff.buff_id_or_type_amount(11, 4150001),
                managers.buff.buff_id_or_type_amount(-1, 4150001),
                managers.buff.buff_id_or_type_amount(-2, 4150001),
                foundation_record(&managers, 10),
                managers.hp.shield(10),
                managers.hp.shield(11)
            );
            let counters = result.events.iter().filter(|event| matches!(event, BattleEvent::AllyAction(action) if action.source_uid == 11 && action.skill_id == 30941172 && action.extra_skill_kind == 3)).count();
            assert_eq!(
                counters, 1,
                "J counters exactly once when {target} is attacked"
            );
            assert!(result.events.iter().any(|event| matches!(event, BattleEvent::Hit(hit) if hit.source_uid == 10 && hit.target_uid == -1)), "J's riposte must include Cornerstone's credited extra damage");
            assert!(
                foundation_record(&managers, 10) > record_before,
                "enemy damage must add to the shared record"
            );
            assert_eq!(
                managers.buff.buff_id_or_type_amount(10, iteration_buff),
                2 + 2 * (turn as i32 + 1),
                "iteration after J counter {}",
                turn + 1
            );
            for uid in [-1, -2] {
                assert_eq!(
                    managers.buff.buff_id_or_type_amount(uid, 4150001),
                    2 * (turn as i32 + 1),
                    "enemy burn after J counter {}",
                    turn + 1
                );
            }
            assert_eq!(
                managers.buff.buff_id_or_type_amount(11, 4150001),
                joe_burn + 4 * (turn as i32 + 1),
                "J gains the burn applied to both enemies"
            );
            crate::engine::packet::timeline::project(&result.frames).unwrap();
        }
        assert_eq!(
            managers.buff.buff_id_or_type_amount(10, 31400005),
            if threshold == 8 { 1 } else { 0 }
        );
        let mut mass_attack: SkillInvocation = SkillRequest {
            source_uid: -1,
            skill_id: 41900141,
        }
        .into();
        mass_attack.mode = SkillExecutionMode::Active;
        let mass_result = drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [],
            mass_attack,
        )
        .unwrap();
        let mass_counters = mass_result.events.iter().filter(|event| matches!(event, BattleEvent::AllyAction(action) if action.source_uid == 11 && action.skill_id == 30941172 && action.extra_skill_kind == 3)).count();
        assert_eq!(
            mass_counters, 2,
            "both shielded allies were hit, so J counters twice"
        );
        assert_eq!(managers.buff.buff_id_or_type_amount(10, iteration_buff), 12);
        assert_eq!(managers.buff.buff_id_or_type_amount(10, 31400005), 1);
        for uid in [-1, -2] {
            assert_eq!(managers.buff.buff_id_or_type_amount(uid, 4150001), 10);
        }
        assert_eq!(managers.buff.buff_id_or_type_amount(11, 4150001), 30);
        crate::engine::packet::timeline::project(&mass_result.frames).unwrap();
        assert!(managers.hp.shield(10) > 0 && managers.hp.shield(11) > 0);
        let mut weak_attack: SkillInvocation = SkillRequest {
            source_uid: -1,
            skill_id: 102411170,
        }
        .into();
        weak_attack.mode = SkillExecutionMode::Active;
        let weak_result = drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [],
            weak_attack,
        )
        .unwrap();
        for uid in [10, 11] {
            assert!(weak_result.events.iter().any(|event| matches!(event, BattleEvent::Hit(hit) if hit.source_uid == -1 && hit.target_uid == uid && hit.shield_absorbed == 0 && hit.resolved_damage == 0)), "weak mass attack is fully mitigated on ally {uid}");
        }
        let weak_counters = weak_result.events.iter().filter(|event| matches!(event, BattleEvent::AllyAction(action) if action.source_uid == 11 && action.skill_id == 30941172 && action.extra_skill_kind == 3)).count();
        assert_eq!(
            weak_counters, 2,
            "J counters when a shielded ally is attacked even if the damage is fully mitigated"
        );
        assert_eq!(managers.buff.buff_id_or_type_amount(10, iteration_buff), 16);
        assert_eq!(
            managers.buff.buff_id_or_type_amount(10, 31400005),
            if threshold == 8 { 2 } else { 1 }
        );
        for uid in [-1, -2] {
            assert_eq!(managers.buff.buff_id_or_type_amount(uid, 4150001), 14);
        }
        assert_eq!(managers.buff.buff_id_or_type_amount(11, 4150001), 35);
        crate::engine::packet::timeline::project(&weak_result.frames).unwrap();
        let result = run_after_ai_round_end(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
        )
        .unwrap();
        assert_eq!(result.events.iter().filter(|event| matches!(event, BattleEvent::AllyAction(action) if action.source_uid == 10 && action.skill_id == feedback_skill && action.extra_skill_kind == 3)).count(), 1);
        assert_eq!(managers.buff.buff_id_or_type_amount(10, iteration_buff), 18);
        assert_eq!(
            managers.buff.buff_id_or_type_amount(10, 31400005),
            if primary == 31405161 {
                4
            } else if threshold == 8 {
                3
            } else {
                2
            },
            "feedback stacks plus the iteration thresholds"
        );
        assert_eq!(
            foundation_record(&managers, 10),
            0,
            "feedback consumes trial-and-error record"
        );
        crate::engine::packet::timeline::project(&result.frames).unwrap();
    }
}

fn foundation_record(managers: &BattleManagers, owner: i64) -> i32 {
    let feature = managers
        .buff
        .active_features_for_owner(&managers.hp, owner)
        .into_iter()
        .find(|feature| {
            buff_act::is_kind(feature, buff_act::registry::BuffActKind::FoundationCounter)
        })
        .unwrap();
    let act = feature.act_id().unwrap();
    managers
        .buff
        .snapshot(owner, feature.buff_uid)
        .unwrap()
        .act_info
        .iter()
        .find(|info| info.act_id == Some(act))
        .unwrap()
        .param[0]
}

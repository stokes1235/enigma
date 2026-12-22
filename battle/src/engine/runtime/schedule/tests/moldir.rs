use super::*;

fn fight(passive: i32, actor: i64, skill: i32, actor_moxie: i32) -> Fight {
    let hero = |uid, model_id, position| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        team_type: Some(1),
        position: Some(position),
        current_hp: Some(100_000),
        attr: Some(HeroAttribute {
            hp: Some(100_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut moldir = hero(10, 3121, 1);
    moldir.passive_skill = vec![passive];
    moldir.ex_skill = Some(31210131);
    let mut ally = hero(11, 3003, 2);
    ally.ex_skill = Some(30030131);
    if actor == 10 {
        moldir.ex_point = Some(actor_moxie);
    } else {
        ally.ex_point = Some(actor_moxie);
    }
    if actor == 10 && skill == 31210111 {
        moldir.skill_group1 = vec![skill];
    }
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![moldir, ally],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                model_id: Some(1001),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(1_000_000),
                attr: Some(HeroAttribute {
                    hp: Some(1_000_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn moldir_gains_one_preparation_per_moxie_spent_by_self_or_ally() {
    init_config();
    for passive in [
        31210141, 31210145, 312101411, 312101451, 312101412, 312101452,
    ] {
        for (actor, skill, expected) in [(10, 31210131, 5), (11, 30030131, 5), (10, 31210111, 0)] {
            let fight = fight(passive, actor, skill, 5);
            let pool = TargetPool::from_fight(&fight);
            let mut managers = BattleManagers::seeded(&fight);
            managers
                .execute_card(CardCommand::Setup(CardSetup {
                    hand: vec![CardInfo {
                        uid: Some(actor),
                        skill_id: Some(skill),
                        ..Default::default()
                    }],
                    draw_pile: vec![],
                    deck_num: 0,
                }))
                .unwrap();
            let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
            run_player_action_queue(
                &mut managers,
                &pool,
                &catalog,
                &mut RoundDeterminism::with_seed(42),
                TargetContext::default(),
                [CardPlay {
                    origin: CARD_PLAY_ORIGIN,
                    hand_index: 0,
                    target_uid: Some(-1),
                    chosen_skill_id: None,
                    choice: None,
                    recorded_skill: None,
                }],
                1,
                crate::engine::manager::emitter::UID,
            )
            .unwrap();
            assert_eq!(
                managers.buff.buff_id_or_type_amount(10, 31210125),
                expected,
                "passive {passive}, actor {actor}, skill {skill}"
            );
        }
    }
}

#[test]
fn moldir_insight_three_starts_with_ten_preparation_and_caps_at_fifty() {
    init_config();
    let mut opening = fight(31210143, 11, 30030131, 5);
    opening.attacker.as_mut().unwrap().entitys[0]
        .passive_skill
        .push(31210141);
    let pool = TargetPool::from_fight(&opening);
    let mut managers = BattleManagers::seeded(&opening);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &opening);
    let mut random = RoundDeterminism::with_seed(42);
    run_start(
        managers.catalog(),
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
    assert_eq!(managers.buff.buff_id_or_type_amount(10, 31210125), 10);

    let mut fight = fight(31210141, 11, 30030131, 5);
    fight.attacker.as_mut().unwrap().entitys[0].buffs = vec![BuffInfo {
        uid: Some(101),
        buff_id: Some(31210125),
        from_uid: Some(10),
        layer: Some(48),
        duration: Some(3),
        ..Default::default()
    }];
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: vec![CardInfo {
                uid: Some(11),
                skill_id: Some(30030131),
                ..Default::default()
            }],
            draw_pile: vec![],
            deck_num: 0,
        }))
        .unwrap();
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    run_player_action_queue(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        [CardPlay {
            origin: CARD_PLAY_ORIGIN,
            hand_index: 0,
            target_uid: Some(-1),
            chosen_skill_id: None,
            choice: None,
            recorded_skill: None,
        }],
        1,
        crate::engine::manager::emitter::UID,
    )
    .unwrap();
    assert_eq!(managers.buff.buff_id_or_type_amount(10, 31210125), 50);
}

#[test]
fn moldir_preparation_thresholds_apply_the_correct_rank_and_team_scope() {
    init_config();
    for (passive, layers, self_resolve, ally_resolve, team_bonus, team_crit) in [
        (31210141, 9, false, false, 0, 0),
        (31210141, 10, true, false, 0, 0),
        (31210141, 20, true, false, 31210141, 0),
        (31210141, 30, true, false, 31210141, 31210142),
        (312101411, 10, true, true, 0, 0),
        (312101412, 30, true, true, 312101412, 312101422),
        (312101452, 30, true, true, 312101442, 312101452),
    ] {
        let mut fight = fight(passive, 11, 30030131, 5);
        fight.attacker.as_mut().unwrap().entitys[0].buffs = vec![BuffInfo {
            uid: Some(101),
            buff_id: Some(31210125),
            from_uid: Some(10),
            layer: Some(layers),
            duration: Some(3),
            ..Default::default()
        }];
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        run_round_start_split(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            1,
        )
        .unwrap();
        assert_eq!(
            managers.buff.has_buff_id(10, 31210131),
            self_resolve,
            "{passive}/{layers}"
        );
        assert_eq!(
            managers.buff.has_buff_id(11, 31210131),
            ally_resolve,
            "{passive}/{layers}"
        );
        for uid in [10, 11] {
            if team_bonus > 0 {
                assert!(
                    managers.buff.has_buff_id(uid, team_bonus),
                    "{passive}/{layers}/{uid}"
                );
            }
            if team_crit > 0 {
                assert!(
                    managers.buff.has_buff_id(uid, team_crit),
                    "{passive}/{layers}/{uid}"
                );
            }
        }
    }
}

#[test]
fn moldir_preparation_deployment_increases_only_ultimate_damage() {
    use crate::engine::skill::action::{SkillInvocation, SkillRequest, SkillTarget};
    init_config();
    let damage = |skill_id, buff_id: Option<i32>| {
        let mut fight = fight(31210141, 11, skill_id, 5);
        let team = &mut fight.attacker.as_mut().unwrap().entitys;
        team[0].passive_skill.clear();
        team[0].buffs = vec![BuffInfo {
            uid: Some(101),
            buff_id: Some(31210125),
            from_uid: Some(10),
            layer: Some(20),
            duration: Some(3),
            ..Default::default()
        }];
        team[1].skill_group1 = vec![30030111];
        if let Some(buff_id) = buff_id {
            team[1].buffs.push(BuffInfo {
                uid: Some(102),
                buff_id: Some(buff_id),
                from_uid: Some(10),
                duration: Some(1),
                ..Default::default()
            });
        }
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut invocation = SkillInvocation::from(SkillRequest {
            source_uid: 11,
            skill_id,
        });
        invocation.target = SkillTarget::Explicit(-1);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            invocation,
        )
        .unwrap();
        1_000_000 - managers.hp.current(-1)
    };
    let ultimate = damage(30030131, None);
    let boosted = damage(30030131, Some(31210141));
    let exalted = damage(30030131, Some(312101412));
    assert_eq!(
        boosted,
        ultimate * 140 / 100,
        "20 layers give +40% ultimate damage"
    );
    assert_eq!(
        exalted,
        ultimate * 148 / 100,
        "rank-two bonus scales to 48%"
    );
    assert_eq!(
        damage(30030111, None),
        damage(30030111, Some(31210141)),
        "ordinary skills do not gain ultimate-only trauma"
    );
}

#[test]
fn moldir_basic_and_euphoria_four_counters_follow_real_enemy_attacks() {
    use crate::engine::skill::action::{
        SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
    };
    init_config();
    for (setup_skill, first_counter, refresh_buff) in [
        (31210121, 31219111, None),
        (312101214, 312191113, Some(312101216)),
    ] {
        let mut fight = fight(31210143, 10, setup_skill, 0);
        fight.attacker.as_mut().unwrap().entitys[0].skill_group2 = vec![setup_skill];
        fight.defender.as_mut().unwrap().entitys[0].skill_group1 = vec![102611];
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        let mut setup = SkillInvocation::from(SkillRequest {
            source_uid: 10,
            skill_id: setup_skill,
        });
        setup.target = SkillTarget::Explicit(10);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [],
            setup,
        )
        .unwrap();
        let attack = || {
            let mut action = SkillInvocation::from(SkillRequest {
                source_uid: -1,
                skill_id: 102611,
            });
            action.mode = SkillExecutionMode::Active;
            action.target = SkillTarget::Explicit(11);
            action
        };
        for (attempt, expected) in [(1, 1), (2, 0)] {
            let result = drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                [],
                attack(),
            )
            .unwrap();
            let count = result
                .events
                .iter()
                .filter(|event| {
                    matches!(event,
                BattleEvent::AllyAction(action) if action.source_uid == 10
                    && action.skill_id == first_counter && action.extra_skill_kind == 3)
                })
                .count();
            assert_eq!(count, expected, "setup {setup_skill}, attack {attempt}");
        }
        assert_eq!(
            managers.ex_point.get(10),
            1,
            "insight three rewards the counter once"
        );
        if let Some(hidden) = refresh_buff {
            run_round_start_split(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext {
                    current_round: 2,
                    ..Default::default()
                },
                1,
            )
            .unwrap();
            assert!(
                managers.buff.has_buff_id(10, hidden),
                "Flash reloads next round"
            );
            assert!(
                managers.buff.has_buff_id(10, 312101215),
                "Siege is added without Dogma"
            );
            let result = drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                [],
                attack(),
            )
            .unwrap();
            for skill in [312191113, 312101323] {
                assert!(
                    result.events.iter().any(|event| matches!(event,
                    BattleEvent::AllyAction(action) if action.source_uid == 10
                        && action.skill_id == skill && action.extra_skill_kind == 3)),
                    "missing counter {skill}"
                );
            }
            assert!(
                managers.buff.has_buff_id(10, 31210132),
                "ultimate counter grants Dogma"
            );
        }
    }
}

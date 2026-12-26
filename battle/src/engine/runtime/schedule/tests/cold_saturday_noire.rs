use super::*;
use crate::engine::skill::action::{
    SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
};

fn cold_fight(scales: i32, mark: bool) -> Fight {
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3116),
                team_type: Some(1),
                position: Some(1),
                current_hp: Some(100_000),
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                passive_skill: vec![31160141],
                skill_group1: vec![31160111],
                skill_group2: vec![31160121],
                buffs: vec![BuffInfo {
                    uid: Some(100),
                    buff_id: Some(31160141),
                    from_uid: Some(10),
                    layer: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(100_000),
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    ..Default::default()
                }),
                buffs: vec![BuffInfo {
                    uid: Some(200),
                    buff_id: Some(31160100),
                    from_uid: Some(10),
                    layer: Some(scales),
                    ..Default::default()
                }]
                .into_iter()
                .chain(mark.then_some(BuffInfo {
                    uid: Some(201),
                    buff_id: Some(31160131),
                    from_uid: Some(10),
                    duration: Some(1),
                    ..Default::default()
                }))
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn cold_saturday_round_start_conserves_nest_scale_and_merged_cards() {
    init_config();
    let fight = cold_fight(2, false);
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    managers.card = crate::engine::manager::card::CardManager::new(vec![CardInfo {
        uid: Some(10),
        skill_id: Some(31160102),
        ..Default::default()
    }]);
    managers.card.seed(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    assert!(
        catalog.get(31160101).is_some(),
        "the generated snake card must be playable"
    );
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
    assert_eq!(managers.buff.buff_id_amount(10, 31160099), 3);
    assert_eq!(
        managers
            .card
            .hand()
            .iter()
            .filter(|c| c.uid == Some(10) && c.skill_id == Some(31160101))
            .count(),
        1
    );
    assert_eq!(managers.buff.buff_id_amount(-1, 31160100), 2);
}

#[test]
fn cold_saturday_insufficient_nest_includes_one_layer() {
    init_config();
    let mut fight = cold_fight(0, false);
    let hero = &mut fight.attacker.as_mut().unwrap().entitys[0];
    hero.passive_skill.clear();
    hero.buffs = vec![BuffInfo {
        uid: Some(100),
        buff_id: Some(31160099),
        from_uid: Some(10),
        layer: Some(1),
        ..Default::default()
    }];
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut action = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 31160121,
    });
    action.target = SkillTarget::Explicit(10);
    drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        [],
        action,
    )
    .unwrap();
    assert_eq!(managers.buff.buff_id_amount(10, 31160099), 1);
    assert_eq!(managers.ex_point.get(10), 1);
}

#[test]
fn cold_saturday_double_opening_combines_without_a_card_operation() {
    use sonettobuf::effect_type_enum::EffectType;

    for (passive, nest, first, copies) in [
        (31160141, 31160099, 31160101, 1),
        (311601411, 31160099, 31160104, 2),
        (31160241, 31160099, 31160101, 1),
        (311602411, 31160099, 31160104, 2),
        (31160341, 311600993, 31160201, 1),
        (311603411, 311600993, 31160204, 2),
    ] {
        let game = crate::test_support::game_data();
        let mut fight = cold_fight(0, false);
        let caster = &mut fight.attacker.as_mut().unwrap().entitys[0];
        caster.passive_skill = vec![passive];
        caster.buffs.clear();
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(game, &fight);
        let (result, _) = run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            CardSetup {
                hand: vec![],
                draw_pile: vec![],
                deck_num: 0,
            },
            0,
        )
        .unwrap();
        let hand = managers.card.hand();
        assert_eq!(
            managers.buff.buff_id_amount(10, nest),
            8 - copies,
            "passive {passive}"
        );
        assert_eq!(hand.len(), 1, "passive {passive}");
        assert_eq!(hand[0].skill_id, Some(first + copies - 1));
        assert_eq!(hand[0].temp_card, Some(copies == 1));
        assert_eq!(
            hand[0].card_type,
            Some(sonettobuf::card_info::CardType::Skill3 as i32)
        );
        assert_eq!(
            crate::engine::mechanic::card::CardMechanic.refill_hand_len(&managers, &pool),
            0
        );
        let steps =
            crate::engine::packet::timeline::project_for_version(&result.frames, 7).unwrap();
        fn collect(step: &sonettobuf::FightStep, effects: &mut Vec<i32>) {
            for e in &step.act_effect {
                if e.effect_type == Some(EffectType::Addhandcard as i32) {
                    effects.push(e.card_info.as_ref().unwrap().skill_id.unwrap());
                } else if e.effect_type == Some(EffectType::Cardscompose as i32) {
                    effects.push(0);
                }
                if let Some(nested) = &e.fight_step {
                    collect(nested, effects);
                }
            }
        }
        let mut effects = Vec::new();
        for step in &steps {
            collect(step, &mut effects);
        }
        assert_eq!(
            effects,
            if copies == 2 {
                vec![first, first, 0]
            } else {
                vec![first]
            }
        );
        assert!(managers.card.compose_adjacent().is_empty());
    }
}

#[test]
fn cold_saturday_generated_hiss_chains_preserve_rank_and_only_unmerged_cards_expire() {
    use crate::engine::manager::card::{CardAddTemporary, TemporaryCardKind};

    init_config();
    let fight = cold_fight(0, false);
    let mut managers = BattleManagers::seeded(&fight);
    let mut add = || {
        managers
            .execute_card(CardCommand::AddTemporary(CardAddTemporary {
                origin: CARD_PLAY_ORIGIN,
                target_uid: 10,
                skill_id: 31160204,
                hero_id: Some(3116),
                reserve_id: 0,
                team_type: 1,
                kind: TemporaryCardKind::ConfiguredSkill3,
            }))
            .unwrap()
    };
    for merges in [0, 1, 0, 2, 0, 1, 0, 2, 0] {
        let changes = add();
        assert_eq!(changes.added.unwrap().skill_id, Some(31160204));
        assert_eq!(changes.composed_owners, vec![10; merges]);
    }
    let skills = |m: &BattleManagers| {
        m.card
            .hand()
            .iter()
            .map(|c| c.skill_id.unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(skills(&managers), vec![31160206, 31160206, 31160204]);
    managers
        .execute_card(CardCommand::ExpireTemporary {
            origin: CARD_PLAY_ORIGIN,
        })
        .unwrap();
    assert_eq!(skills(&managers), vec![31160206, 31160206]);
}

#[test]
fn cold_saturday_snake_cards_keep_their_composed_rank() {
    init_config();
    let fight = cold_fight(0, false);
    for (first, third) in [
        (31160101, 31160103),
        (31160104, 31160106),
        (31160201, 31160203),
        (31160204, 31160206),
    ] {
        let mut cards = crate::engine::manager::card::CardManager::new(
            (0..4)
                .map(|_| crate::engine::manager::card::precast_card(10, first))
                .collect(),
        );
        cards.seed(&fight);
        assert_eq!(cards.compose_adjacent(), vec![10, 10, 10]);
        assert_eq!(cards.hand().len(), 1);
        assert_eq!(cards.hand()[0].skill_id, Some(third));
        assert!(cards.compose_adjacent().is_empty());
        assert_eq!(cards.state_snapshot(1).hand[0].skill_id, Some(third));
    }
}

#[test]
fn cold_saturday_selected_ultimate_enters_the_action_queue() {
    init_config();
    for selected in [31160131, 31160132, 31160133, 31160134] {
        let mut fight = cold_fight(0, false);
        let hero = &mut fight.attacker.as_mut().unwrap().entitys[0];
        hero.ex_point = Some(5);
        hero.ex_point_max = Some(5);
        hero.ex_skill = Some(31160131);
        hero.passive_skill.clear();
        hero.buffs.clear();
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        managers.execute_card(crate::engine::manager::card::CardCommand::SetTeamCards(
            crate::engine::manager::card::CardSetTeamCards {
                origin: crate::engine::manager::card::CARD_PLAY_ORIGIN,
                cards: vec![CardInfo {
                    uid: Some(10),
                    skill_id: Some(31160131),
                    ..Default::default()
                }],
            },
        )).unwrap();
        let catalog = SkillEffectCatalog::from_roots(
            config::configs::get(),
            [31160131, selected],
            [],
        );
        let command = crate::engine::round::command::RoundCommand::from_oper(
            &sonettobuf::BeginRoundOper {
                oper_type: Some(2),
                param1: Some(1),
                param3: Some(selected),
                to_id: Some(-1),
                ..Default::default()
            },
        )
        .unwrap();
        let result = run_player_commands(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [command],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        let steps = crate::engine::packet::timeline::project(&result.frames).unwrap();
        assert!(
            steps.iter().any(|step| step.act_id == Some(selected)),
            "selected ultimate {selected} must reach settlement"
        );
        assert_eq!(managers.ex_point.get(10), 0);
        assert!(managers.hp.current(-1) < 100_000, "selected ultimate {selected} must deal damage");
    }
}

#[test]
fn noire_spotlight_triggers_on_attack_and_gets_skill_extra_trigger() {
    use crate::engine::entity::{builder::EntityBuilder, input::HeroBuildInput};
    init_config();
    for portrait in 0..=5 {
        for rank in 0..=4 {
            let hero = EntityBuilder::new(
                HeroBuildInput {
                    uid: 10,
                    user_id: 1,
                    hero_id: 3111,
                    skin: 311101,
                    level: 180,
                    rank: 4,
                    ex_skill_level: portrait,
                    destiny_stone: if rank > 0 { 311101 } else { 0 },
                    destiny_rank: rank,
                    ..Default::default()
                },
                1,
                1,
                false,
            )
            .build()
            .unwrap();
            let grade = (portrait + rank) % 3 + 1;
            let second = hero.skill_group2[(grade - 1) as usize];
            let first = hero.skill_group1[0];
            let inspiration = if rank == 0 {
                31110161
            } else {
                311101611 + portrait.min(3)
            };
            let enemy = |uid, position, hp| FightEntityInfo {
                uid: Some(uid),
                team_type: Some(2),
                position: Some(position),
                current_hp: Some(hp),
                attr: Some(HeroAttribute {
                    hp: Some(1_000_000),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let fight = Fight {
                version: Some(7),
                attacker: Some(FightTeam {
                    entitys: vec![hero],
                    ..Default::default()
                }),
                defender: Some(FightTeam {
                    entitys: vec![enemy(-1, 1, 1_000_000), enemy(-2, 2, 750_000)],
                    ..Default::default()
                }),
                ..Default::default()
            };
            let pool = TargetPool::from_fight(&fight);
            let mut managers = BattleManagers::seeded(&fight);
            let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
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
            assert_eq!(managers.buff.buff_id_amount(-1, 31110141), 1);
            assert_eq!(managers.ex_point.get(10), if rank >= 2 { 4 } else { 1 });
            assert_eq!(managers.buff.buff_id_amount(10, inspiration), 2);
            random.enqueue_random_buffs([4150001; 6]);
            let mut cast = |skill_id: i32, managers: &mut BattleManagers| {
                let mut action = SkillInvocation::from(SkillRequest {
                    source_uid: 10,
                    skill_id,
                });
                action.mode = SkillExecutionMode::Active;
                action.target = SkillTarget::Explicit(-2);
                drain::run_action(
                    managers,
                    &pool,
                    &catalog,
                    &mut random,
                    TargetContext::default(),
                    [],
                    action,
                )
                .unwrap();
            };
            // The selected enemy has no Spotlight. Only the other target should be burned.
            cast(second, &mut managers);
            assert_eq!(managers.buff.buff_id_amount(-1, 4150001), 5 * (grade + 1));
            assert_eq!(managers.buff.buff_id_amount(-2, 4150001), 0);
            assert_eq!(managers.buff.buff_id_amount(10, inspiration), 5 + grade);
            // Moving Spotlight triggers Insight III again before the hit procs it.
            cast(first, &mut managers);
            assert_eq!(managers.buff.buff_id_amount(-1, 31110141), 0);
            assert_eq!(managers.buff.buff_id_amount(-2, 31110141), 1);
            assert_eq!(managers.buff.buff_id_amount(-2, 4150001), 5 * (grade + 2));
            assert_eq!(managers.buff.buff_id_amount(10, inspiration), 7 + grade);
            cast(second, &mut managers);
            let cap = if portrait >= 3 { 12 } else { 10 };
            assert_eq!(
                managers.buff.buff_id_amount(10, inspiration),
                (10 + 2 * grade).min(cap),
                "portrait {portrait}, euphoria {rank}"
            );
        }
    }
}

#[test]
fn cold_saturday_scales_settle_and_return_as_nest_or_snake_cards() {
    init_config();
    for enhanced in [false, true] {
        let fight = cold_fight(3, enhanced);
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        random.enqueue_hidden_crits(31160100, 10, [false]);
        run_after_ai_round_end(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
        )
        .unwrap();
        assert_eq!(
            managers.hp.current(-1),
            if enhanced { 97_400 } else { 98_900 }
        );
        assert_eq!(
            managers.buff.buff_id_amount(-1, 31160100),
            if enhanced { 0 } else { 2 }
        );
        assert_eq!(
            managers.buff.buff_id_amount(10, 31160099),
            if enhanced { 0 } else { 1 }
        );
        let hand: Vec<_> = managers
            .card
            .hand()
            .iter()
            .filter(|card| card.uid == Some(10))
            .map(|card| (card.skill_id.unwrap(), card.temp_card.unwrap()))
            .collect();
        assert_eq!(
            hand,
            if enhanced {
                vec![(31160102, false), (31160101, true)]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn noire_euphoria_converts_inspiration_at_full_moxie() {
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3111),
                team_type: Some(1),
                position: Some(1),
                current_hp: Some(100_000),
                ex_point: Some(5),
                ex_skill_level: Some(0),
                passive_skill: vec![31110201],
                buffs: vec![BuffInfo {
                    uid: Some(100),
                    buff_id: Some(311101611),
                    from_uid: Some(10),
                    layer: Some(7),
                    duration: Some(5),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(100_000),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(42);
    random.enqueue_permille_rolls([999]);
    run_round_start_split(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext {
            current_round: 1,
            ..Default::default()
        },
        1,
    )
    .unwrap();
    assert_eq!(managers.buff.buff_id_amount(10, 311101611), 2);
    assert_eq!(managers.buff.buff_id_amount(10, 31110201), 1);
}

#[test]
fn noire_fountain_requires_payment_and_reserves_the_final_layer() {
    init_config();
    for (portrait, inspiration, layers, fountain, expected_inspiration, expected_fountain) in [
        (0, 311101611, 4, 0, 4, 0),
        (0, 311101611, 5, 0, 0, 2),
        (0, 311101611, 5, 3, 0, 4),
        (0, 311101611, 5, 4, 5, 4),
        (2, 311101613, 3, 0, 3, 0),
        (2, 311101613, 4, 0, 0, 2),
    ] {
        let mut buffs = vec![BuffInfo { uid: Some(100), buff_id: Some(inspiration),
            from_uid: Some(10), layer: Some(layers), duration: Some(5), ..Default::default() }];
        if fountain > 0 {
            buffs.push(BuffInfo { uid: Some(101), buff_id: Some(31110201), from_uid: Some(10),
                layer: Some(fountain), duration: Some(2), ..Default::default() });
        }
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(10), model_id: Some(3111), team_type: Some(1), position: Some(1),
                current_hp: Some(100_000), ex_point: Some(5), ex_skill_level: Some(portrait),
                passive_skill: vec![31110201], buffs, ..Default::default()
            }], ..Default::default() }),
            defender: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(-1), team_type: Some(2), position: Some(1), current_hp: Some(100_000),
                ..Default::default()
            }], ..Default::default() }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        random.enqueue_permille_rolls([0]);
        run_round_start_split(&mut managers, &pool, &catalog, &mut random,
            TargetContext { current_round: 1, ..Default::default() }, 1).unwrap();
        assert_eq!(managers.buff.buff_id_amount(10, inspiration), expected_inspiration,
            "portrait {portrait}, starting inspiration {layers}, fountain {fountain}");
        assert_eq!(managers.buff.buff_id_amount(10, 31110201), expected_fountain,
            "portrait {portrait}, starting inspiration {layers}, fountain {fountain}");
    }
}

#[test]
fn noire_direction_bonus_works_for_both_portrait_caps_and_repeated_rituals() {
    init_config();
    let run = |direction: Option<i32>| {
        let (skill_id, repeat_id) = if direction == Some(31110203) {
            (311101812, 311101822)
        } else {
            (311101312, 311101322)
        };
        let mut buffs = vec![BuffInfo { uid: Some(101), buff_id: Some(31110201),
            from_uid: Some(10), layer: Some(1), duration: Some(1), ..Default::default() }];
        if let Some(id) = direction {
            buffs.push(BuffInfo { uid: Some(102), buff_id: Some(id), from_uid: Some(10),
                layer: Some(2), ..Default::default() });
        }
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(10), model_id: Some(3111), team_type: Some(1), position: Some(1),
                current_hp: Some(100_000), ex_skill: Some(skill_id),
                attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
                buffs, ..Default::default()
            }], ..Default::default() }),
            defender: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(-1), model_id: Some(1001), team_type: Some(2), position: Some(1),
                current_hp: Some(1_000_000),
                attr: Some(HeroAttribute { hp: Some(1_000_000), ..Default::default() }),
                ..Default::default()
            }], ..Default::default() }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        managers.attribute.add(10, crate::engine::entity::attr::AttrId::UltimateMight, 500);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let result = drain::run_action(&mut managers, &pool, &catalog,
            &mut RoundDeterminism::with_seed(42), TargetContext::default(), [],
            SkillInvocation::from(SkillRequest { source_uid: 10, skill_id })).unwrap();
        let repeats = result.events.iter().filter(|event| matches!(event,
            BattleEvent::SkillAction(action) if action.skill_id == repeat_id
                && action.phase == crate::engine::skill::action::SkillPhase::AfterHit)).count();
        assert_eq!(repeats, 1);
        let damage = 1_000_000 - managers.hp.current(-1);
        let before_end = direction.map_or(0, |id| managers.buff.buff_id_amount(10, id));
        run_after_ai_round_end(&mut managers, &pool, &catalog, &mut RoundDeterminism::with_seed(42),
            TargetContext { current_round: 1, ..Default::default() }).unwrap();
        let after_end = direction.map_or(0, |id| managers.buff.buff_id_amount(10, id));
        (damage, before_end, after_end)
    };
    let without = run(None);
    let normal = run(Some(31110202));
    let high_portrait = run(Some(31110203));
    println!("damage and remaining direction: none={without:?} normal={normal:?} high={high_portrait:?}");
    assert!(normal.0 > without.0);
    assert_eq!(normal.0, high_portrait.0, "both Scene Direction variants must enhance the same ritual");
    assert_eq!((normal.1, high_portrait.1), (2, 2), "Scene Direction lasts until end of round");
    assert_eq!((normal.2, high_portrait.2), (0, 0), "used Scene Direction expires at round end");
}

#[test]
fn noire_euphoria_ritual_consumes_fountain_and_casts_for_each_layer() {
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3111),
                team_type: Some(1),
                position: Some(1),
                current_hp: Some(100_000),
                ex_skill: Some(311101311),
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                buffs: vec![BuffInfo {
                    uid: Some(100),
                    buff_id: Some(31110201),
                    from_uid: Some(10),
                    layer: Some(2),
                    duration: Some(2),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(100_000),
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let action = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 311101311,
    });
    let result = drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        [],
        action,
    )
    .unwrap();
    let repeats = result.events.iter().filter(|event| matches!(event,
        BattleEvent::SkillAction(action) if action.skill_id == 311101321 && action.phase == crate::engine::skill::action::SkillPhase::AfterHit)).count();
    assert_eq!(repeats, 2);
    assert_eq!(managers.buff.buff_id_amount(10, 31110201), 0);
}

#[test]
fn cold_saturday_hiss_grants_noire_direction_once_per_cast_at_every_rank() {
    let game = crate::test_support::game_data();
    for (passive, direction) in [(311101432, 31110202), (311101512, 31110203)] {
        let mut fight = cold_fight(0, false);
        let team = fight.attacker.as_mut().unwrap();
        let hissabeth = &mut team.entitys[0];
        hissabeth.passive_skill.clear();
        hissabeth.buffs.clear();
        hissabeth.ex_skill = Some(31160131);
        hissabeth.ex_point = Some(0);
        hissabeth.ex_point_max = Some(5);
        team.entitys.push(FightEntityInfo {
            uid: Some(11),
            model_id: Some(3111),
            team_type: Some(1),
            position: Some(2),
            current_hp: Some(100_000),
            passive_skill: vec![passive],
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                ..Default::default()
            }),
            ..Default::default()
        });
        let pool = TargetPool::from_fight(&fight);
        for first in [31160101, 31160104, 31160201, 31160204] {
            let catalog = SkillEffectCatalog::from_roots(
                game,
                [passive, first, first + 1, first + 2, 31160111, 31160131],
                [],
            );
            for rank in 1..=3 {
                let mut managers = BattleManagers::seeded(&fight);
                let mut random = RoundDeterminism::with_seed(42);
                let skill = first + rank - 1;
                let card = CardInfo {
                    uid: Some(10),
                    hero_id: Some(3116),
                    skill_id: Some(skill),
                    card_type: Some(sonettobuf::card_info::CardType::Skill3 as i32),
                    temp_card: Some(rank == 1),
                    ..Default::default()
                };
                run_start(
                    managers.catalog(),
                    &mut managers,
                    &pool,
                    &catalog,
                    &mut random,
                    TargetContext::default(),
                    CardSetup {
                        hand: vec![card],
                        draw_pile: vec![],
                        deck_num: 0,
                    },
                    1,
                )
                .unwrap();
                assert_eq!(managers.buff.buff_id_amount(11, direction), 0);
                let result = run_player_action_queue(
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
                let steps = crate::engine::packet::timeline::project_for_version(&result.frames, 7)
                    .unwrap();
                assert!(
                    steps.iter().any(|s| s.act_id == Some(skill)),
                    "Hiss {skill} must resolve"
                );
                assert_eq!(
                    managers.buff.buff_id_amount(11, direction),
                    1,
                    "passive {passive}, Hiss {skill}"
                );
                assert_eq!(managers.ex_point.get(10), rank - 1, "Hiss {skill}");
                assert!(has_effect(&steps, &|e| e
                    .buff
                    .as_ref()
                    .and_then(|b| b.buff_id)
                    == Some(direction)));
            }
        }
    }
}

#[test]
fn noire_euphoria_two_gets_direction_from_an_allied_ultimate() {
    init_config();
    for (passive, direction) in [(311101432, 31110202), (311101512, 31110203)] {
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam { entitys: vec![
                FightEntityInfo {
                    uid: Some(10), model_id: Some(3111), team_type: Some(1), position: Some(1),
                    current_hp: Some(100_000), passive_skill: vec![passive],
                    attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
                    ..Default::default()
                },
                FightEntityInfo {
                    uid: Some(11), model_id: Some(3003), team_type: Some(1), position: Some(2),
                    current_hp: Some(100_000), ex_point: Some(5), ex_skill: Some(30030131),
                    attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
                    ..Default::default()
                },
            ], ..Default::default() }),
            defender: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(-1), team_type: Some(2), position: Some(1), current_hp: Some(100_000),
                attr: Some(HeroAttribute { hp: Some(100_000), ..Default::default() }),
                ..Default::default()
            }], ..Default::default() }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        run_start(managers.catalog(), &mut managers, &pool, &catalog, &mut random,
            TargetContext::default(), CardSetup { hand: vec![], draw_pile: vec![], deck_num: 0 }, 0).unwrap();
        assert_eq!(managers.ex_point.get(10), 3, "passive {passive}");
        managers.execute_card(CardCommand::Setup(CardSetup {
            hand: vec![CardInfo { uid: Some(11), skill_id: Some(30030131), ..Default::default() }],
            draw_pile: vec![], deck_num: 0,
        })).unwrap();
        run_player_action_queue(&mut managers, &pool, &catalog, &mut random, TargetContext::default(),
            [CardPlay { origin: CARD_PLAY_ORIGIN, hand_index: 0, target_uid: Some(-1),
                chosen_skill_id: None, choice: None, recorded_skill: None }],
            1, crate::engine::manager::emitter::UID).unwrap();
        assert_eq!(managers.buff.buff_id_amount(10, direction), 1, "passive {passive}");
    }
}

#[test]
fn noire_euphoria_four_boosts_real_repeated_rituals() {
    init_config();
    let run = |skill_id, repeat_id| {
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(10), model_id: Some(3111), team_type: Some(1), position: Some(1),
                current_hp: Some(100_000), ex_skill: Some(skill_id),
                attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
                buffs: vec![BuffInfo { uid: Some(100), buff_id: Some(31110201), from_uid: Some(10),
                    layer: Some(3), duration: Some(2), ..Default::default() }],
                ..Default::default()
            }], ..Default::default() }),
            defender: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(-1), team_type: Some(2), position: Some(1), current_hp: Some(1_000_000),
                attr: Some(HeroAttribute { hp: Some(1_000_000), ..Default::default() }),
                buffs: vec![
                    BuffInfo { uid: Some(201), buff_id: Some(4150001), from_uid: Some(10), layer: Some(1), duration: Some(3), ..Default::default() },
                    BuffInfo { uid: Some(202), buff_id: Some(31110143), from_uid: Some(10), layer: Some(1), duration: Some(3), ..Default::default() },
                ], ..Default::default()
            }], ..Default::default() }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let result = drain::run_action(&mut managers, &pool, &catalog, &mut RoundDeterminism::with_seed(42),
            TargetContext::default(), [], SkillInvocation::from(SkillRequest { source_uid: 10, skill_id })).unwrap();
        let repeats = result.events.iter().filter(|event| matches!(event,
            BattleEvent::SkillAction(action) if action.skill_id == repeat_id
                && action.phase == crate::engine::skill::action::SkillPhase::AfterHit)).count();
        assert_eq!(repeats, 3, "skill {skill_id}");
        assert_eq!(managers.buff.buff_id_amount(10, 31110201), 0);
        let damage = 1_000_000 - managers.hp.current(-1);
        if skill_id == 311101314 {
            assert!(managers.buff.buff_id_amount(10, 31110204) >= 3);
            run_after_ai_round_end(
                &mut managers,
                &pool,
                &catalog,
                &mut RoundDeterminism::with_seed(42),
                TargetContext {
                    current_round: 1,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(managers.buff.buff_id_amount(10, 31110204), 0);
        }
        damage
    };
    let rank_three = run(311101313, 311101323);
    let rank_four = run(311101314, 311101324);
    assert!(rank_four > rank_three, "rank three {rank_three}, rank four {rank_four}");
}

#[test]
fn noire_passive_gets_moxie_and_inspiration_when_spotlight_is_given() {
    init_config();
    for dedicated in [false, true] {
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3111),
                    team_type: Some(1),
                    position: Some(1),
                    current_hp: Some(100_000),
                    attr: Some(HeroAttribute {
                        hp: Some(100_000),
                        ..Default::default()
                    }),
                    passive_skill: if dedicated {
                        vec![31110141, 31110143]
                    } else {
                        vec![31110141]
                    },
                    buffs: if dedicated {
                        vec![]
                    } else {
                        vec![BuffInfo {
                            uid: Some(100),
                            buff_id: Some(31110142),
                            from_uid: Some(10),
                            ..Default::default()
                        }]
                    },
                    ..Default::default()
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    team_type: Some(2),
                    position: Some(1),
                    current_hp: Some(100_000),
                    attr: Some(HeroAttribute {
                        hp: Some(100_000),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            CardSetup {
                hand: vec![],
                draw_pile: vec![],
                deck_num: 0,
            },
            0,
        )
        .unwrap();
        assert_eq!(managers.buff.buff_id_amount(-1, 31110141), 1);
        assert_eq!(managers.ex_point.get(10), 1);
        assert_eq!(managers.buff.buff_id_amount(10, 31110161), 2);
    }
}

#[test]
fn noire_original_ritual_repeat_consumes_five_inspiration() {
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3111),
                team_type: Some(1),
                position: Some(1),
                current_hp: Some(100_000),
                ex_skill: Some(31110131),
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                buffs: vec![BuffInfo {
                    uid: Some(100),
                    buff_id: Some(31110161),
                    from_uid: Some(10),
                    layer: Some(8),
                    duration: Some(2),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(100_000),
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(42);
    random.enqueue_permille_rolls([0, 999]);
    let action = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 31110131,
    });
    let result = drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
        [],
        action,
    )
    .unwrap();
    assert!(result.events.iter().any(|event| matches!(event, BattleEvent::SkillAction(action)
        if action.skill_id == 31110132 && action.phase == crate::engine::skill::action::SkillPhase::AfterHit)));
    assert_eq!(managers.buff.buff_id_amount(10, 31110161), 3);
}

#[test]
fn noire_focus_moves_poison_before_the_hit_and_preserves_duration_and_source() {
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3111),
                team_type: Some(1),
                position: Some(1),
                current_hp: Some(100_000),
                skill_group1: vec![31110111],
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    uid: Some(-1),
                    buffs: vec![BuffInfo {
                        uid: Some(199),
                        buff_id: Some(31110143),
                        from_uid: Some(10),
                        duration: Some(2),
                        ..Default::default()
                    }],
                    team_type: Some(2),
                    position: Some(1),
                    current_hp: Some(100_000),
                    attr: Some(HeroAttribute {
                        hp: Some(100_000),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                FightEntityInfo {
                    uid: Some(-2),
                    team_type: Some(2),
                    position: Some(2),
                    current_hp: Some(100_000),
                    attr: Some(HeroAttribute {
                        hp: Some(100_000),
                        ..Default::default()
                    }),
                    buffs: vec![BuffInfo {
                        uid: Some(200),
                        buff_id: Some(31110143),
                        from_uid: Some(11),
                        duration: Some(1),
                        ..Default::default()
                    }],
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
    let mut action = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 31110111,
    });
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(-1);
    drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        [],
        action,
    )
    .unwrap();
    assert!(!managers.buff.has_active_buff_id(-2, 31110143));
    let mut poisons = managers
        .buff
        .active_for(-1)
        .filter(|buff| buff.buff_id == Some(31110143))
        .map(|buff| (buff.from_uid, buff.duration))
        .collect::<Vec<_>>();
    poisons.sort_unstable();
    assert_eq!(poisons, [(Some(10), Some(2)), (Some(11), Some(1))]);
}

#[test]
fn cold_saturday_consumes_nest_now_and_deals_snakes_at_round_end() {
    init_config();
    let mut fight = cold_fight(0, false);
    let hero = &mut fight.attacker.as_mut().unwrap().entitys[0];
    hero.passive_skill.clear();
    hero.buffs = vec![BuffInfo {
        uid: Some(100),
        buff_id: Some(31160099),
        from_uid: Some(10),
        layer: Some(4),
        ..Default::default()
    }];
    let pool = TargetPool::from_fight(&fight);
    for casts in [1, 2] {
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        for _ in 0..casts {
            let mut action = SkillInvocation::from(SkillRequest {
                source_uid: 10,
                skill_id: 31160121,
            });
            action.target = SkillTarget::Explicit(10);
            drain::run_action(
                &mut managers,
                &pool,
                &catalog,
                &mut random,
                TargetContext::default(),
                [],
                action,
            )
            .unwrap();
        }
        assert_eq!(managers.buff.buff_id_amount(10, 31160099), 4 - 2 * casts);
        assert_eq!(
            managers
                .card
                .hand()
                .iter()
                .filter(|c| c.skill_id == Some(31160101))
                .count(),
            0
        );
        let end = run_attacker_round_end(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
        )
        .unwrap();
        assert_eq!(managers.card.hand().len(), 1);
        let merged = &managers.card.hand()[0];
        assert_eq!(
            (merged.uid, merged.skill_id, merged.temp_card),
            (Some(10), Some(31160101 + casts), Some(false))
        );
        let steps = crate::engine::packet::timeline::project_for_version(&end.frames, 7).unwrap();
        assert!(has_effect(&steps, &|effect| effect.effect_type
            == Some(
                sonettobuf::effect_type_enum::EffectType::Cardscompose as i32
            )));
    }
}

#[test]
fn noire_repeat_scales_each_enemy_by_its_own_statuses() {
    init_config();
    let mut fight = cold_fight(0, false);
    let hero = &mut fight.attacker.as_mut().unwrap().entitys[0];
    hero.model_id = Some(3111);
    hero.passive_skill.clear();
    hero.skill_group1.clear();
    hero.skill_group2.clear();
    hero.ex_skill = Some(311101314);
    hero.buffs = vec![BuffInfo {
        uid: Some(100),
        buff_id: Some(31110204),
        from_uid: Some(10),
        layer: Some(2),
        ..Default::default()
    }];
    let enemies = &mut fight.defender.as_mut().unwrap().entitys;
    enemies[0].buffs.clear();
    enemies[0].attr.as_mut().unwrap().mdefense = Some(500);
    enemies[0].attr.as_mut().unwrap().defense = Some(500);
    let mut poisoned = enemies[0].clone();
    poisoned.uid = Some(-2);
    poisoned.position = Some(2);
    poisoned.buffs = vec![BuffInfo {
        uid: Some(201),
        buff_id: Some(31110143),
        from_uid: Some(10),
        duration: Some(2),
        ..Default::default()
    }];
    enemies.push(poisoned);
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let run = |selected| {
        let mut managers = BattleManagers::seeded(&fight);
        let mut action = SkillInvocation::from(SkillRequest {
            source_uid: 10,
            skill_id: 311101314,
        });
        action.target = SkillTarget::Explicit(selected);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            action,
        )
        .unwrap();
        (
            100_000 - managers.hp.current(-1),
            100_000 - managers.hp.current(-2),
        )
    };
    // No status: (1000 - 500) * (900% + 450%). Poison adds 150% and 4.5% penetration.
    assert_eq!(run(-1), (6750, 7837));
    assert_eq!(run(-2), (6750, 7837));
}

#[test]
fn noire_last_euphoria_scales_by_distinct_status_types_at_second_repeat() {
    use crate::engine::{
        entity::attr::AttrId,
        skill::{
            action::SkillModifiers,
            behavior::{AttackModifierContext, BehaviorOpContext},
        },
    };
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3111),
                team_type: Some(1),
                current_hp: Some(100_000),
                buffs: vec![BuffInfo {
                    uid: Some(100),
                    buff_id: Some(31110204),
                    from_uid: Some(10),
                    layer: Some(2),
                    duration: Some(2),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                current_hp: Some(100_000),
                buffs: vec![
                    BuffInfo {
                        uid: Some(201),
                        buff_id: Some(31110143),
                        from_uid: Some(10),
                        duration: Some(2),
                        ..Default::default()
                    },
                    BuffInfo {
                        uid: Some(202),
                        buff_id: Some(4150001),
                        from_uid: Some(10),
                        layer: Some(5),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    let behavior = ParsedBehavior::new(
        60337,
        "SkillRateAttrByTargetBuffType",
        vec![31110204, 2, 6, 1, 10, 500, 213, 15],
    );
    let mut random = RoundDeterminism::with_seed(42);
    let mut modifiers = SkillModifiers::default();
    let mut target = TargetContext {
        runtime_target_uid: -1,
        ..Default::default()
    };
    let handler = crate::engine::skill::behavior::registry::find(&behavior)
        .unwrap()
        .collect_attack_modifier
        .unwrap();
    assert!(handler(
        AttackModifierContext {
            owner_skill_id: 311101314,
            conditions: &[],
            operation: BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: -1,
                active_skill_id: 311101314,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut random,
                modifiers: &mut modifiers,
                target: &mut target,
            }
        },
        &behavior
    ));
    assert_eq!(modifiers.rates.len(), 1);
    assert_eq!(modifiers.rates[0].fixed_value(), Some(1_000));
    assert!(
        modifiers
            .attack_attributes
            .contains(&(AttrId::Penetration, 30))
    );
}

#[test]
fn cold_saturday_scales_move_to_the_highest_attack_enemy_on_death() {
    init_config();
    let mut fight = cold_fight(3, false);
    fight.attacker.as_mut().unwrap().entitys[0].skill_group1 = vec![31110111];
    let foes = &mut fight.defender.as_mut().unwrap().entitys;
    foes[0].current_hp = Some(1);
    for (uid, position, attack) in [(-2, 2, 100), (-3, 3, 300)] {
        foes.push(FightEntityInfo {
            uid: Some(uid),
            team_type: Some(2),
            position: Some(position),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                attack: Some(attack),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut action = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 31110111,
    });
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(-1);
    drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        [],
        action,
    )
    .unwrap();
    assert_eq!(managers.hp.current(-1), 0);
    assert_eq!(managers.buff.buff_id_amount(-2, 31160100), 0);
    assert_eq!(managers.buff.buff_id_amount(-3, 31160100), 3);
}

#[test]
fn cold_saturday_lethal_settlement_does_not_transfer_returned_scales() {
    init_config();
    for enhanced in [false, true] {
        let mut fight = cold_fight(3, enhanced);
        let foes = &mut fight.defender.as_mut().unwrap().entitys;
        foes[0].current_hp = Some(1_000);
        foes.push(FightEntityInfo {
            uid: Some(-2),
            team_type: Some(2),
            position: Some(2),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                attack: Some(100),
                ..Default::default()
            }),
            ..Default::default()
        });
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        random.enqueue_hidden_crits(31160100, 10, [false]);
        run_after_ai_round_end(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
        )
        .unwrap();
        assert_eq!(managers.hp.current(-1), 0);
        assert_eq!(
            managers.buff.buff_id_amount(-2, 31160100),
            if enhanced { 0 } else { 2 }
        );
        assert_eq!(
            managers.buff.buff_id_amount(10, 31160099),
            if enhanced { 0 } else { 1 }
        );
    }
}

#[test]
fn cold_saturday_scale_damage_uses_ultimate_might() {
    init_config();
    let fight = cold_fight(3, false);
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    managers
        .attribute
        .add(10, crate::engine::entity::attr::AttrId::UltimateMight, 500);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(42);
    random.enqueue_hidden_crits(31160100, 10, [false]);
    run_after_ai_round_end(
        &mut managers,
        &pool,
        &catalog,
        &mut random,
        TargetContext::default(),
    )
    .unwrap();
    assert_eq!(managers.hp.current(-1), 98_350);
}

#[test]
fn cold_saturday_euphoria_debuff_pool_prefers_missing_types() {
    use crate::engine::skill::{action::SkillModifiers, behavior::BehaviorOpContext};
    init_config();
    for present in [5, 6] {
        let mut fight = cold_fight(1, false);
        let foe = &mut fight.defender.as_mut().unwrap().entitys[0];
        for index in 0..present {
            foe.buffs.push(BuffInfo {
                uid: Some(300 + i64::from(index)),
                buff_id: Some(311602431 + index),
                from_uid: Some(10),
                duration: Some(2),
                layer: Some(1),
                ..Default::default()
            });
        }
        let pool = TargetPool::from_fight(&fight);
        let managers = BattleManagers::seeded(&fight);
        let behavior = ParsedBehavior::new(20022, "AddBuffRanTypeId", vec![31160243, 2]);
        let mut random = RoundDeterminism::with_seed(42);
        random.enqueue_random_buffs([311602431, 311602432]);
        let mut modifiers = SkillModifiers::default();
        let mut target = TargetContext::default();
        let ops = crate::engine::skill::behavior::rule_ops(
            BehaviorOpContext {
                source_uid: 10,
                source_team: 1,
                target_uid: -1,
                active_skill_id: 31160243,
                transfer_count: 1,
                event: None,
                managers: &managers,
                pool: &pool,
                determinism: &mut random,
                modifiers: &mut modifiers,
                target: &mut target,
            },
            &behavior,
        )
        .unwrap();
        let ids: Vec<i32> = ops
            .iter()
            .filter_map(|op| match op {
                RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(grant))) => {
                    Some(grant.buff_id)
                }
                _ => None,
            })
            .collect();
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        assert_eq!(ids[0], if present == 5 { 311602436 } else { 311602431 });
    }
}

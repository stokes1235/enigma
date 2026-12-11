use super::*;
use crate::engine::skill::action::{
    SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
};

fn combatant(uid: i64, model_id: i32, team: i32, position: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        team_type: Some(team),
        position: Some(position),
        current_hp: Some(1_000_000),
        attr: Some(HeroAttribute {
            hp: Some(1_000_000),
            attack: Some(1_000),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn formation(buffs: Vec<BuffInfo>) -> Fight {
    init_config();
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    skill_group1: vec![31370111, 31370112, 31370113],
                    skill_group2: vec![31370121, 31370122, 31370123],
                    ex_skill: Some(31370131),
                    buffs,
                    ..combatant(10, 3137, 1, 1)
                },
                FightEntityInfo {
                    skill_group1: vec![30230111, 30230112, 30230113],
                    skill_group2: vec![30230121, 30230122, 30230123],
                    ex_skill: Some(30230131),
                    ..combatant(11, 3023, 1, 2)
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![combatant(-1, 1001, 2, 1), combatant(-2, 1001, 2, 2)],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn status(uid: i64, buff_id: i32, duration: i32) -> BuffInfo {
    BuffInfo {
        uid: Some(uid),
        buff_id: Some(buff_id),
        from_uid: Some(10),
        duration: Some(duration),
        layer: Some(1),
        ..Default::default()
    }
}

#[test]
fn cheng_heguang_teammate_followup_requires_work_as_one_and_resets_its_cap() {
    for (carrier, follow_up, limit) in [(31370191, 31370141, 3), (31370194, 31370143, 4)] {
        let fight = formation(vec![status(100, carrier, 0)]);
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let mut determinism = RoundDeterminism::with_seed(41);
        let mut attack = |managers: &mut BattleManagers, uid, skill_id| {
            let mut invocation = SkillInvocation::from(SkillRequest {
                source_uid: uid,
                skill_id,
            });
            invocation.mode = SkillExecutionMode::Active;
            invocation.target = SkillTarget::Explicit(-2);
            drain::run_action(
                managers,
                &pool,
                &catalog,
                &mut determinism,
                TargetContext::default(),
                [],
                invocation,
            )
            .unwrap()
            .events
            .into_iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit) if hit.source_uid == 10 && hit.skill_id == follow_up => {
                    Some(hit.target_uid)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        assert!(attack(&mut managers, 11, 30230111).is_empty());

        let mut grant = SkillInvocation::from(SkillRequest {
            source_uid: 10,
            skill_id: 31370121,
        });
        grant.mode = SkillExecutionMode::Active;
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
            [],
            grant,
        )
        .unwrap();
        assert!(attack(&mut managers, 10, 31370111).is_empty());
        for use_index in 0..=limit {
            assert_eq!(
                attack(&mut managers, 11, 30230111),
                if use_index < limit { vec![-2] } else { vec![] },
                "carrier {carrier} use {use_index}"
            );
        }
        managers.begin_reaction_round();
        assert_eq!(attack(&mut managers, 11, 30230111), [-2]);
    }
}

#[test]
fn cheng_heguang_lofty_ambitions_casts_before_expiring_and_empowers_piercing_strike() {
    for (buff_id, skill_id, base_rate) in [
        (31370131, 31370141, 3_000),
        (31370133, 31370142, 3_000),
        (31370134, 31370143, 3_500),
    ] {
        let fight = formation(vec![status(101, buff_id, 1)]);
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let mut determinism = RoundDeterminism::with_seed(41);
        determinism.enqueue_hidden_crits(skill_id, 10, [false]);
        let run = |managers: &mut BattleManagers, determinism: &mut RoundDeterminism| {
            run_round_start_after_ai_split(
                managers,
                &pool,
                &catalog,
                determinism,
                TargetContext::default(),
                &[],
                0,
            )
            .unwrap()
            .0
            .events
            .into_iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit) if hit.source_uid == 10 && hit.skill_id == skill_id => {
                    Some((hit.target_uid, hit.resolved_damage))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        let hits = run(&mut managers, &mut determinism);
        assert_eq!(hits.len(), 1, "{buff_id}");
        assert!(matches!(hits[0].0, -1 | -2));
        assert_eq!(hits[0].1, (base_rate + 1_500) * 11 / 10, "{buff_id}");
        assert!(!managers.buff.has_buff_id(10, buff_id));
        assert!(run(&mut managers, &mut determinism).is_empty());
    }
}

#[test]
fn cheng_heguang_work_as_one_boosts_teammates_extra_actions_by_each_active_stack() {
    use crate::engine::skill::condition::extra::ExtraSkillKind;

    let hit = |buffs, extra: bool| {
        let fight = formation(buffs);
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut managers = BattleManagers::seeded(&fight);
        let mut invocation = SkillInvocation::from(SkillRequest {
            source_uid: 11,
            skill_id: 30230111,
        });
        invocation.target = SkillTarget::Explicit(-1);
        invocation.extra_skill_kind = extra.then_some(ExtraSkillKind::FollowUp);
        let mut determinism = RoundDeterminism::with_seed(41);
        determinism.enqueue_hidden_crits(30230111, 11, [false]);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut determinism,
            TargetContext::default(),
            [],
            invocation,
        )
        .unwrap()
        .events
        .into_iter()
        .find_map(|event| match event {
            BattleEvent::Hit(hit) if hit.source_uid == 11 && hit.target_uid == -1 => {
                Some(hit.resolved_damage)
            }
            _ => None,
        })
        .expect("ally attacks")
    };
    let stacks = || vec![status(101, 31370121, 2), status(102, 31370122, 3)];
    assert_eq!(hit(stacks(), false), hit(vec![], false));
    let unbuffed = hit(vec![], true);
    assert_eq!(hit(stacks(), true), unbuffed * 150 / 100);
    assert_eq!(
        hit(
            vec![status(103, 31370125, 2), status(104, 31370126, 3)],
            true
        ),
        unbuffed * 170 / 100
    );
}

#[test]
fn cheng_heguang_draw_and_redeal_keep_ordinary_cards_off_the_channeled_owner() {
    let fight = formation(vec![status(101, 31370131, 2)]);
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut managers = BattleManagers::seeded(&fight);
    let card = |uid, skill_id, temp_card| CardInfo {
        uid: Some(uid),
        skill_id: Some(skill_id),
        temp_card: Some(temp_card),
        ..Default::default()
    };
    let cheng = card(10, 31370111, false);
    let ally = card(11, 30230121, false);
    managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: Vec::new(),
            draw_pile: vec![cheng.clone(), ally.clone()],
            deck_num: 2,
        }))
        .unwrap();
    let mut determinism = RoundDeterminism::with_seed(41);
    determinism.enqueue_card_draws(vec![cheng.clone()]);
    run_round_refill(
        &mut managers,
        &pool,
        &catalog,
        &mut determinism,
        TargetContext::default(),
        1,
        1,
    )
    .unwrap();
    assert_eq!(managers.card.hand()[0].uid, Some(11));
    assert_eq!(managers.card.draw_pile(), &[ally.clone()]);
    assert_eq!(managers.card.deck_num(), 1);

    let ritual = card(11, 30230131, false);
    let temporary = card(10, 31370121, true);
    managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: vec![card(10, 31370112, false), ritual.clone(), temporary.clone()],
            draw_pile: vec![cheng.clone(), ally],
            deck_num: 2,
        }))
        .unwrap();
    determinism.enqueue_card_draws(vec![cheng]);
    drain::run(
        &mut managers,
        &pool,
        &catalog,
        &mut determinism,
        TargetContext::default(),
        [RuleOp::Command(BattleCommand::Card(
            CardCommand::RedealKeepRanks {
                origin: CARD_PLAY_ORIGIN,
            },
        ))],
    )
    .unwrap();
    let hand = managers.card.hand();
    assert_eq!(hand[0].uid, Some(11));
    assert_eq!(hand[0].skill_id, Some(30230122));
    assert_eq!(hand[1..], [ritual, temporary]);
}

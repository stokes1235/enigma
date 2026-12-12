use super::{arena::Arena, *};
use crate::engine::entity::attr::AttrId;

#[test]
fn loggerhead_targets_selected_ally_then_following_positions_only() {
    init_config();
    let fight = Fight {
        attacker: Some(FightTeam {
            entitys: [3, 1, 4, 2]
                .map(|position| FightEntityInfo {
                    uid: Some(9 + i64::from(position)),
                    position: Some(position),
                    team_type: Some(1),
                    current_hp: Some(100),
                    attr: Some(HeroAttribute {
                        hp: Some(100),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let managers = BattleManagers::seeded(&fight);
    for (code, selected, expected) in [
        (237, 11, vec![11, 12]),
        (238, 11, vec![11, 12, 13]),
        (239, 10, vec![10, 11, 12, 13]),
        (239, 13, vec![13]),
    ] {
        let actual =
            crate::engine::skill::target::TargetResolver::resolve_with_managers_and_context(
                &TargetRequest { code, raw: vec![] },
                31120121,
                10,
                &pool,
                &mut RoundDeterminism::default(),
                Some(&managers),
                TargetContext {
                    runtime_target_uid: selected,
                    ..Default::default()
                },
            );
        assert_eq!(actual, expected);
    }
}

#[test]
fn loggerhead_replay_counters_and_heals_only_marked_allies_at_round_end() {
    for (portrait, base_heal) in [(0, 12_000), (5, 17_000)] {
        let mut arena = Arena::new(3112, portrait, 0);
        let skill = arena.hero.skill_group2[0];
        arena.cast(10, skill, 11);
        assert!(arena.managers.buff.has_active_buff_id_or_type(11, 31120001));
        assert!(!arena.managers.buff.has_active_buff_id_or_type(10, 31120001));
        arena.random.enqueue_random_buffs([4150001]);
        arena.cast(-1, 30700111, 11);
        assert_eq!(arena.managers.buff.buff_id_amount(-1, 4150001), 5);
        assert_eq!(arena.managers.buff.buff_id_amount(10, 31120002), 1);
        for uid in [10, 11] {
            arena.managers.hp.lose(uid, 100_000, 0);
        }
        let before = arena.managers.hp.current(11);
        run_entity_settlement(
            &mut arena.managers,
            &arena.pool,
            &arena.catalog,
            &mut arena.random,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            &[10, 11],
            SettlementSide::Attacker,
        )
        .unwrap();
        assert_eq!(arena.managers.hp.current(10), 900_000);
        assert_eq!(
            arena.managers.hp.current(11) - before,
            base_heal * 103 / 100,
            "portrait {portrait}"
        );
    }
}

#[test]
fn loggerhead_counts_each_ailment_once_and_keeps_configured_burn_layers() {
    let mut arena = Arena::configured(3112, 0, 311201, 0, |fight| {
        let ally = &mut fight.attacker.as_mut().unwrap().entitys[1];
        ally.model_id = Some(3154);
        ally.skill_group1 = vec![31540111];
    });
    arena.random.enqueue_random_buffs([4150001, 300704]);
    arena.cast(10, 31120111, -2);
    assert_eq!(arena.managers.buff.buff_id_amount(-2, 4150001), 5);
    assert_eq!(arena.managers.buff.buff_id_amount(-2, 300704), 1);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 31120002), 2);
    assert_eq!(arena.managers.buff.buff_id_amount(-2, 31120002), 0);
    arena.cast(11, 31540111, -1);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 31120002), 3);
    assert_eq!(arena.managers.buff.buff_id_amount(11, 31120002), 0);
}

#[test]
fn balloon_party_innocence_heals_after_damage_and_consumes_one_balloon() {
    // The enhanced row exists in the table but has no playable facet yet.
    // Exercise it via the test loadout without granting it to the base hero.
    for (ultimate, balloon, rate, rebound) in [
        (30240131, 721001, 200, 300),
        (302401311, 30240102, 300, 600),
    ] {
        let mut arena = Arena::configured(3024, 0, 0, 0, |fight| {
            fight.attacker.as_mut().unwrap().entitys[0].ex_skill = Some(ultimate);
        });
        arena.cast(10, ultimate, -1);
        assert!(
            arena.managers.buff.has_active_buff_id(11, balloon),
            "ultimate {ultimate}"
        );
        arena.managers.attribute.register(&FightEntityInfo {
            uid: Some(10),
            current_hp: Some(1_000_000),
            attr: Some(HeroAttribute {
                hp: Some(1_000_000),
                defense: Some(300),
                ..Default::default()
            }),
            ..Default::default()
        });
        let attacker_hp = arena.managers.hp.current(-1);
        arena.managers.hp.lose(11, 100_000, 0);
        let result = arena.cast(-1, 30700111, 11);
        let damage: i32 = result
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit) if hit.target_uid == 11 => Some(hit.amount),
                _ => None,
            })
            .sum();
        assert!(damage > 0);
        let missing = 100_000 + damage;
        // Insight II (effect 1011) increases Balloon Party's healing by 10%.
        let healed = (missing * rate / 1000) * 1100 / 1000;
        assert_eq!(
            arena.managers.hp.current(11),
            1_000_000 - missing + healed,
            "ultimate {ultimate}"
        );
        assert!(!arena.managers.buff.has_active_buff_id(11, balloon));
        assert_eq!(attacker_hp - arena.managers.hp.current(-1), rebound);
    }
}

#[test]
fn silverwing_eagle_active_attack_follows_once_and_stable_dot_ignores_genesis_bonus() {
    let mut arena = Arena::new(3154, 0, 0);
    arena.managers.ex_point.set(10, 10, 0, 0);
    let result = arena.cast(10, 31540111, -2);
    let hits: Vec<_> = result
        .events
        .iter()
        .filter_map(|event| match event {
            BattleEvent::Hit(hit) => Some((hit.skill_id, hit.target_uid)),
            _ => None,
        })
        .collect();
    assert_eq!(hits, [(31540111, -2), (31540151, -2)]);
    assert_eq!(arena.managers.ex_point.get(11), 0);
    assert_eq!(arena.managers.ex_point.get(10), 1);
    let before = arena.managers.hp.current(-2);
    arena
        .managers
        .attribute
        .add(10, AttrId::GenesisDmgBonus, 1_000);
    run_after_ai_round_end(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext {
            current_round: 1,
            ..Default::default()
        },
    )
    .unwrap();
    // Insight II grants +5% attack. The cap uses 1050 attack, while the
    // +100% genesis damage modifier must not affect this stable damage.
    assert_eq!(before - arena.managers.hp.current(-2), 73_500);
}

#[test]
fn silverwing_eagle_breaking_guard_adds_a_second_follow_up() {
    for (guard, expected) in [(100_000, 1), (10, 2)] {
        let mut arena = Arena::configured(3154, 0, 315401, 0, |fight| {
            let ally = &mut fight.attacker.as_mut().unwrap().entitys[1];
            ally.model_id = Some(3112);
            ally.career = Some(3);
        });
        arena.managers.toughness.register_with_game_data(
            config::configs::get(),
            &FightEntityInfo {
                uid: Some(-1),
                team_type: Some(2),
                toughness_value: Some(guard),
                toughness_point: Some(1),
                is_broken: Some(false),
                ..Default::default()
            },
        );
        let result = arena.cast(10, 31540131, -1);
        assert_eq!(
            arena.managers.ex_point.get(11),
            expected as i32,
            "guard {guard}"
        );
        assert_eq!(
            result
                .events
                .iter()
                .filter(|event| matches!(event, BattleEvent::Hit(hit) if hit.skill_id == 31540151))
                .count(),
            expected,
            "guard {guard}"
        );
    }
}

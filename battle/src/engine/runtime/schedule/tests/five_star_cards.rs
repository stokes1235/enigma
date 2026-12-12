use super::{arena::Arena, *};

fn damage(result: &DrainResult, uid: i64, target: i64) -> i32 {
    result
        .events
        .iter()
        .filter_map(|event| match event {
            BattleEvent::Hit(hit) if hit.source_uid == uid && hit.target_uid == target => {
                Some(hit.amount)
            }
            _ => None,
        })
        .sum()
}

fn add_cards(arena: &mut Arena, ids: &[i32]) {
    for &skill_id in ids {
        let temp = skill_id == 30700111;
        arena.managers.card.add_to_hand(CardInfo {
            uid: Some(if temp { 11 } else { 10 }),
            skill_id: Some(skill_id),
            temp_card: Some(temp),
            ..Default::default()
        });
    }
}

#[test]
fn click_invisibility_reduces_reality_damage_without_touching_mental_damage() {
    let mut arena = Arena::configured(3049, 5, 0, 0, |fight| {
        let first = &mut fight.defender.as_mut().unwrap().entitys[0];
        first.model_id = Some(3023);
        first.skill_group1 = vec![30230111];
    });
    let physical = damage(&arena.cast(-1, 30230111, 11), -1, 11);
    let mental = damage(&arena.cast(-2, 30700111, 11), -2, 11);
    arena.cast(10, arena.hero.ex_skill.unwrap(), -1);
    assert!(arena.managers.buff.has_active_buff_id(11, 722601));
    let protected = damage(&arena.cast(-1, 30230111, 11), -1, 11);
    assert!(physical > 0 && mental > 0);
    assert_eq!(protected * 2, physical);
    assert_eq!(damage(&arena.cast(-2, 30700111, 11), -2, 11), mental);
}

#[test]
fn click_even_round_invisibility_enables_his_penetration_passive() {
    let mut arena = Arena::configured(3049, 0, 0, 0, |fight| {
        let enemy = &mut fight.defender.as_mut().unwrap().entitys[0];
        enemy.attr.as_mut().unwrap().mdefense = Some(500);
        enemy.base_attr = enemy.attr;
    });
    let first = damage(&arena.cast(10, 30490111, -1), 10, -1);
    assert!(!arena.managers.buff.has_active_buff_id(10, 722601));
    drain::run_setup_stage(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext {
            current_round: 2,
            ..Default::default()
        },
        SetupStage::RoundTransitionStart,
        1,
    )
    .unwrap();
    assert!(arena.managers.buff.has_active_buff_id(10, 722601));
    assert!(damage(&arena.cast(10, 30490111, -1), 10, -1) > first);
}

#[test]
fn lorelei_counts_tied_groups_and_combines_physical_with_mental_cards() {
    for (portrait, ids, attack, buff, debuff) in [
        (0, vec![], None, None, false),
        (
            0,
            vec![30700111, 30230111, 30910121],
            Some(30910131),
            None,
            false,
        ),
        (
            0,
            vec![30910131, 30910121, 30910111],
            Some(30910131),
            Some(30910141),
            true,
        ),
        (
            5,
            vec![30700111, 30910121],
            Some(30910132),
            Some(30910142),
            false,
        ),
        (5, vec![30910111, 30910111, 30700111], None, None, true),
    ] {
        let mut arena = Arena::new(3091, portrait, 0);
        add_cards(&mut arena, &ids);
        drain::run_setup_stage(
            &mut arena.managers,
            &arena.pool,
            &arena.catalog,
            &mut arena.random,
            TargetContext::default(),
            SetupStage::CardSetup,
            0,
        )
        .unwrap();
        for uid in [10, 11] {
            for id in [30910131, 30910132] {
                assert_eq!(
                    arena.managers.buff.has_active_buff_id(uid, id),
                    attack == Some(id),
                    "hand {ids:?}, target {uid}, buff {id}"
                );
            }
            for id in [30910141, 30910142] {
                assert_eq!(
                    arena.managers.buff.has_active_buff_id(uid, id),
                    buff == Some(id),
                    "hand {ids:?}, target {uid}, buff {id}"
                );
            }
        }
        for uid in [-1, -2] {
            assert_eq!(
                arena.managers.buff.has_active_buff_id(uid, 30910151),
                debuff,
                "hand {ids:?}"
            );
        }
    }
}

#[test]
fn lorelei_ultimate_stacks_damage_penetration_and_crit_from_the_current_hand() {
    let cast = |portrait, hand: &[i32], force_noncrit| {
        let mut arena = Arena::configured(3091, portrait, 0, 0, |fight| {
            for target in &mut fight.defender.as_mut().unwrap().entitys {
                target.attr.as_mut().unwrap().mdefense = Some(500);
                target.base_attr = target.attr;
            }
        });
        add_cards(&mut arena, hand);
        arena.managers.ex_point.set(10, 10, 0, 0);
        let ult = arena.hero.ex_skill.unwrap();
        if force_noncrit {
            arena.random.enqueue_hidden_crits(ult, 10, [false, false]);
        }
        let result = arena.cast(10, ult, -1);
        (damage(&result, 10, -1), arena.managers.ex_point.get(10))
    };
    let plain = cast(0, &[], true).0;
    let one = cast(0, &[30700111], true).0;
    let two = cast(0, &[30700111, 30230111], true).0;
    assert!(plain > 0 && one > plain);
    assert_eq!(two - one, one - plain);
    assert!(cast(0, &[30910111], true).0 > plain);
    assert!(cast(5, &[30700111, 30230111], true).0 > two);
    let ordinary = cast(5, &[], true).0;
    let (critical, moxie) = cast(5, &[30910121; 5], false);
    assert!(critical > ordinary);
    assert_eq!(moxie, 1);
}

#[test]
fn brimley_rider_uses_the_first_spell_on_ultimate_without_spending_riding() {
    for (portrait, buff_id, bonus) in [(0, 31060002, 50), (5, 31060005, 80)] {
        let mut arena = Arena::new(3106, portrait, 0);
        let buff = arena.hero.skill_group2[0];
        arena.cast(10, buff, 11);
        assert!(arena.managers.buff.has_active_buff_id(11, buff_id));
        let ordinary = damage(&arena.cast(11, 30700111, -1), 11, -1);
        let result = arena.cast(10, arena.hero.ex_skill.unwrap(), -1);
        assert!(result.events.iter().any(|event| matches!(event, BattleEvent::Hit(hit) if hit.source_uid == 11 && hit.skill_id == 30700111)));
        assert_eq!(damage(&result, 11, -1), ordinary * (1000 + bonus) / 1000);
        assert_eq!(arena.managers.buff.buff_id_amount(10, 31060001), 1);
        arena.cast(10, buff, 10);
        assert!(arena.managers.buff.has_active_buff_id(10, buff_id));
        assert!(!arena.managers.buff.has_active_buff_id(11, buff_id));
    }
}

#[test]
fn brimley_third_stack_triggers_one_second_spell_and_counts_only_rider_actions() {
    let mut arena = Arena::new(3106, 0, 0);
    arena.managers.ex_point.set(10, 10, 0, 0);
    arena.cast(10, 31060121, 11);
    for index in 1..=3 {
        let result = arena.cast(10, 31060111, -1);
        let rider_hits = result
            .events
            .iter()
            .filter(|event| {
                matches!(event,
            BattleEvent::Hit(hit) if hit.source_uid == 11 && hit.skill_id == 30700121)
            })
            .count();
        assert_eq!(rider_hits, if index == 3 { 2 } else { 0 }, "attack {index}");
    }
    assert_eq!(arena.managers.buff.buff_id_amount(10, 31060001), 1);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 31060004), 1);
    let before = arena.managers.ex_point.get(10);
    arena.cast(11, 30700111, -1);
    assert_eq!(arena.managers.ex_point.get(10), before);
    arena.cast(11, 30700111, -1);
    assert_eq!(arena.managers.ex_point.get(10), before + 1);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 31060004), 0);
    arena.cast(10, 31060111, -1);
    let repeated = arena.cast(10, 31060111, -1);
    assert!(
        !repeated
            .events
            .iter()
            .any(|event| matches!(event, BattleEvent::Hit(hit) if hit.source_uid == 11))
    );
    let other_rank = arena.cast(10, 31060112, -1);
    assert!(
        !other_rank
            .events
            .iter()
            .any(|event| matches!(event, BattleEvent::Hit(hit) if hit.source_uid == 11))
    );
    assert_eq!(arena.managers.buff.buff_id_amount(10, 31060001), 3);
}

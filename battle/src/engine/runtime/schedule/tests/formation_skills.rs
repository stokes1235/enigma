use super::{arena::Arena, *};

fn formation(hero_id: i32, portrait: i32, position: i32) -> Arena {
    Arena::configured(hero_id, portrait, 0, 0, |fight| {
        let entities = &mut fight.attacker.as_mut().unwrap().entitys;
        for slot in 3..=4 {
            let mut ally = entities[1].clone();
            ally.uid = Some(9 + i64::from(slot));
            ally.position = Some(slot);
            entities.push(ally);
        }
        entities[0].position = Some(position);
        entities[(position - 1) as usize].position = Some(1);
        entities.swap(0, (position - 1) as usize);
    })
}

fn play(arena: &mut Arena, skill_id: i32, target: i64) -> DrainResult {
    let card_index = arena.managers.card.hand().len();
    arena.managers.card.add_to_hand(CardInfo {
        uid: Some(10),
        skill_id: Some(skill_id),
        ..Default::default()
    });
    let result = run_player_commands(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext {
            current_round: 1,
            ..Default::default()
        },
        [RoundCommand::PlayCard {
            card_index,
            target_uid: Some(target),
            chosen_skill_id: None,
            recorded_skill: None,
        }],
        1,
        crate::engine::manager::emitter::UID,
    )
    .unwrap();
    crate::engine::packet::timeline::project(&result.frames).unwrap();
    result
}

fn positions(arena: &Arena) -> Vec<(i64, i32)> {
    arena
        .pool
        .runtime_view(&arena.managers)
        .main_allies(10)
        .iter()
        .map(|unit| (unit.uid, unit.position))
        .collect()
}

#[test]
fn pioneer_cards_rotate_the_front_line_and_apply_the_new_position_buffs() {
    let mut arena = formation(3096, 0, 2);
    assert!(arena.managers.buff.has_active_buff_id(10, 30960131));
    let step = play(&mut arena, 30960111, -1);
    assert_eq!(positions(&arena), [(10, 1), (11, 2), (12, 3), (13, 4)]);
    assert!(step.events.iter().any(|event| matches!(
        event,
        BattleEvent::EntityMoved {
            target_uid: 10,
            from: 2,
            to: 1,
            ..
        }
    )));
    assert!(arena.managers.buff.has_active_buff_id(10, 30960121));
    play(&mut arena, 30960121, 10);
    assert_eq!(positions(&arena), [(11, 1), (10, 2), (12, 3), (13, 4)]);
    assert!(arena.managers.buff.has_active_buff_id(10, 5042));
}

#[test]
fn pioneer_ultimate_swaps_with_the_target_then_uses_the_new_slot_and_shield_rate() {
    for (portrait, shield, reward) in [(0, 500_000, 30960123), (5, 700_000, 30960124)] {
        let mut arena = formation(3096, portrait, 1);
        let ultimate = arena.hero.ex_skill.unwrap();
        play(&mut arena, ultimate, 13);
        assert_eq!(positions(&arena), [(13, 1), (11, 2), (12, 3), (10, 4)]);
        assert_eq!(arena.managers.hp.shield(13), shield);
        assert!(arena.managers.buff.has_active_buff_id(13, reward));
        assert!(arena.managers.buff.has_active_buff_id(10, 30960151));
        let hp = arena.managers.hp.current(-1);
        let result = arena.cast(-1, 30700111, 10);
        let damage = result
            .events
            .iter()
            .find_map(|event| match event {
                BattleEvent::Hit(hit) if hit.target_uid == 10 => Some(hit.amount),
                _ => None,
            })
            .unwrap();
        assert_eq!(hp - arena.managers.hp.current(-1), damage * 3 / 10);
    }
}

#[test]
fn white_rum_channel_gates_the_ultimate_and_fires_at_round_start() {
    let mut arena = formation(3101, 0, 1);
    let ultimate = arena.hero.ex_skill.unwrap();
    assert!(card_skill_is_blocked(
        &arena.managers,
        &arena.catalog,
        10,
        ultimate
    ));
    play(&mut arena, 31010121, 10);
    assert!(!card_skill_is_blocked(
        &arena.managers,
        &arena.catalog,
        10,
        ultimate
    ));
    arena.managers.ex_point.set(10, 10, 0, 0);
    let result = drain::run_event(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext {
            current_round: 2,
            ..Default::default()
        },
        BattleEvent::RoundStart,
    )
    .unwrap();
    assert_eq!(
        result
            .events
            .iter()
            .filter(|e| matches!(e, BattleEvent::Hit(hit) if hit.skill_id == 31010111))
            .count(),
        2
    );
    assert_eq!(arena.managers.entity.combat_position(10), Some(2));
    assert_eq!(arena.managers.buff.buff_id_amount(10, 301), 1);
    assert_eq!(arena.managers.ex_point.get(10), 1);
}

#[test]
fn white_rum_ultimate_uses_actual_distance_and_the_portrait_resistance_override() {
    let cast = |position| {
        let mut arena = formation(3101, 5, position);
        arena
            .managers
            .buff
            .add(&arena.managers.hp, -2, -2, 7253539, 1)
            .unwrap();
        let ult = arena.hero.ex_skill.unwrap();
        arena.cast(10, arena.hero.skill_group2[2], 10);
        assert!(!card_skill_is_blocked(
            &arena.managers,
            &arena.catalog,
            10,
            ult
        ));
        let result = play(&mut arena, ult, -1);
        assert_eq!(arena.managers.entity.combat_position(10), Some(1));
        assert_eq!(
            arena.managers.buff.buff_id_amount(10, 302),
            2 * (position - 1)
        );
        assert!(arena.managers.buff.has_active_buff_id(-1, 4010));
        assert_eq!(
            arena.managers.buff.has_active_buff_id(-2, 4010),
            position == 4
        );
        assert!(card_skill_is_blocked(
            &arena.managers,
            &arena.catalog,
            10,
            ult
        ));
        result
            .events
            .iter()
            .find_map(|event| match event {
                BattleEvent::Hit(hit) if hit.target_uid == -1 && hit.skill_id == 310101341 => {
                    Some(hit.amount)
                }
                _ => None,
            })
            .unwrap()
    };
    let front = cast(1);
    let last = cast(4);
    assert_eq!(last * 4, front * 7);
}

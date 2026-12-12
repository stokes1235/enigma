use super::{arena::Arena, *};

fn start(arena: &mut Arena, round: i32) {
    run_round_start_split(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext {
            current_round: round,
            ..Default::default()
        },
        1,
    )
    .unwrap();
}

fn expire(arena: &mut Arena, round: i32) {
    let output = run_temporary_card_expiration(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext {
            current_round: round,
            ..Default::default()
        },
    )
    .unwrap();
    crate::engine::packet::timeline::project(&output.frames).unwrap();
}

fn preserved(arena: &Arena) -> Vec<(i64, i32, i32)> {
    arena
        .managers
        .card
        .hand()
        .iter()
        .filter_map(|card| {
            let enchant = card.enchants.iter().find(|e| e.enchant_id == Some(10013))?;
            assert_eq!(card.temp_card, Some(false));
            Some((card.uid?, card.skill_id?, enchant.duration?))
        })
        .collect()
}

#[test]
fn nora_stores_a_real_preparation_and_returns_it_after_three_round_starts() {
    let mut arena = Arena::new(3151, 0, 0);
    assert!(arena.managers.buff.has_active_buff_id(10, 31510141));
    arena.cast(10, 31510121, 10);
    start(&mut arena, 2);
    assert!(
        arena
            .managers
            .card
            .hand()
            .iter()
            .any(|card| card.skill_id == Some(31510111) && card.temp_card == Some(true))
    );
    arena.managers.ex_point.set(10, 10, 0, 0);
    expire(&mut arena, 2);
    assert_eq!(arena.managers.ex_point.get(10), 1);
    for round in [3, 4] {
        start(&mut arena, round);
        assert!(preserved(&arena).is_empty());
    }
    start(&mut arena, 5);
    assert_eq!(preserved(&arena), [(10, 31510112, 3)]);
    let returned = arena
        .managers
        .card
        .hand()
        .iter()
        .find(|card| !card.enchants.is_empty())
        .unwrap();
    assert!(
        !crate::engine::mechanic::card::CardMechanic.counts_toward_hand_limit(
            returned,
            &arena.managers,
            &arena.pool
        )
    );
    for round in [5, 6, 7] {
        expire(&mut arena, round);
    }
    assert!(preserved(&arena).is_empty());
    assert!(
        arena
            .managers
            .card
            .hand()
            .iter()
            .any(|card| card.skill_id == Some(31510112) && card.temp_card == Some(false))
    );
}

#[test]
fn nora_ultimate_releases_all_saved_allied_cards_once_with_portrait_capacity() {
    for (portrait, capacity) in [(0, 4), (4, 6)] {
        let mut arena = Arena::new(3151, portrait, 0);
        let carrier = if portrait == 4 { 31510143 } else { 31510141 };
        assert!(arena.managers.buff.has_active_buff_id(10, carrier));
        let ultimate = arena.hero.ex_skill.unwrap();
        arena.managers.ex_point.set(10, 10, 0, 0);
        for round in 1..=3 {
            arena.managers.begin_round();
            for skill in [30700111, 30700113, 30700121] {
                arena
                    .managers
                    .card
                    .add_temp_card_for(11, skill, Some(3070), 3070, 1);
            }
            expire(&mut arena, round);
        }
        assert_eq!(arena.managers.ex_point.get(10), capacity.min(5));
        let hand = arena.managers.card.normal_hand_len();
        arena.cast(10, ultimate, -1);
        let cards = preserved(&arena);
        assert_eq!(cards.len(), capacity as usize);
        assert_eq!(arena.managers.card.normal_hand_len(), hand);
        for pair in cards.chunks_exact(2) {
            assert_eq!(pair, [(11, 30700112, 3), (11, 30700113, 3)]);
        }
        arena.cast(10, ultimate, -1);
        assert_eq!(preserved(&arena), cards);
    }
}

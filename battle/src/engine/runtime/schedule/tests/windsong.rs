use super::{arena::Arena, *};
use crate::engine::manager::eureka::EUREKA_RESOURCE_ID;

#[test]
fn windsong_ultimate_converts_only_owned_incantations_and_preserves_ranks() {
    for (portrait, rank) in [(0, 0), (5, 4)] {
        let mut arena = Arena::new(3077, portrait, rank);
        let ultimate = arena.hero.ex_skill.unwrap();
        let first = arena.hero.skill_group1[0];
        let third = arena.hero.skill_group1[2];
        let other = arena.hero.skill_group2[2];
        for (uid, skill_id, temp) in [
            (10, other, false),
            (11, 30700111, false),
            (10, first, true),
            (10, ultimate, false),
        ] {
            arena.managers.card.add_to_hand(CardInfo {
                uid: Some(uid),
                skill_id: Some(skill_id),
                temp_card: Some(temp),
                ..Default::default()
            });
        }
        arena.managers.eureka.set(10, EUREKA_RESOURCE_ID, 5);
        arena.random.enqueue_hidden_crits(first, 10, [false]);
        arena.random.enqueue_hidden_crits(third, 10, [false]);
        let result = arena.cast(10, ultimate, -2);
        let hits = result
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit) => Some((hit.skill_id, hit.target_uid)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            hits,
            [(third, -2), (first, -2)],
            "portrait {portrait}, rank {rank}"
        );
        let remaining = arena
            .managers
            .card
            .hand()
            .iter()
            .filter_map(|card| card.skill_id)
            .collect::<Vec<_>>();
        assert_eq!(remaining, [30700111, ultimate]);
        assert_eq!(arena.managers.eureka.get(10, EUREKA_RESOURCE_ID).current, 5);
        assert!(arena.managers.buff.has_active_buff_id(-2, 7111));
        if rank == 4 {
            let last_hit = result
                .events
                .iter()
                .rposition(|event| matches!(event, BattleEvent::Hit(_)))
                .unwrap();
            let cleared = result
                .events
                .iter()
                .position(|event| {
                    matches!(
                        event,
                        BattleEvent::BuffRemoved(change) if change.buff_id == 307701411
                    )
                })
                .unwrap();
            assert!(
                cleared > last_hit,
                "scales must persist through converted spells"
            );
            assert_eq!(arena.managers.buff.buff_id_amount(10, 307701411), 0);
        } else {
            // One from Confusion, two from the ultimate and one per converted spell.
            assert_eq!(arena.managers.buff.buff_id_amount(10, 30770141), 5);
        }
    }
}

#[test]
fn windsong_scales_count_per_allied_critical_cast_and_per_overflow_point() {
    let mut arena = Arena::new(3077, 5, 4);
    let scale = 307701411;
    arena
        .random
        .enqueue_hidden_crits(30700121, 11, [true, true]);
    arena.cast(11, 30700121, -1);
    assert_eq!(arena.managers.buff.buff_id_amount(10, scale), 1);
    arena.random.enqueue_hidden_crits(30700111, -1, [true]);
    arena.cast(-1, 30700111, 10);
    assert_eq!(arena.managers.buff.buff_id_amount(10, scale), 1);
    arena.managers.eureka.set(10, EUREKA_RESOURCE_ID, 5);
    let attack = arena.hero.skill_group2[0];
    arena
        .random
        .enqueue_hidden_crits(attack, 10, [false, false]);
    arena.cast(10, attack, -1);
    assert_eq!(arena.managers.buff.buff_id_amount(10, scale), 3);
}

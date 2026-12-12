use super::{arena::Arena, *};

const POISON: i32 = 30560206;
const SPORE: i32 = 30560205;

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
        2,
    )
    .unwrap();
}

fn end(arena: &mut Arena, round: i32) {
    run_after_ai_round_end(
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
}

#[test]
fn jessica_mycelium_settles_poison_without_spending_its_duration() {
    for (rank, mark, expected) in [(1, 30560202, 300), (4, 30560204, 330)] {
        let mut arena = Arena::with_destiny_stone(3056, 0, 305602, rank);
        assert!(
            arena.managers.buff.has_active_buff_id(-1, mark),
            "rank {rank}"
        );
        // Insight applies one poison to each enemy on entry.
        let before = arena.managers.hp.current(-1);
        assert_eq!(arena.managers.buff.buff_id_amount(-1, 30560101), 1);
        start(&mut arena, 2);
        assert_eq!(
            before - arena.managers.hp.current(-1),
            expected,
            "rank {rank}"
        );
        for (uid, _) in arena.managers.buff.effective_buff_instances(-1, 30560101) {
            assert_eq!(
                arena.managers.buff.snapshot(-1, uid).unwrap().duration,
                Some(2)
            );
        }
        assert_eq!(arena.managers.buff.buff_id_amount(-1, SPORE), 0);
        end(&mut arena, 2);
        assert_eq!(before - arena.managers.hp.current(-1), 2 * expected);
        assert_eq!(
            arena.managers.buff.buff_id_amount(-1, SPORE),
            if rank == 4 { 2 } else { 0 }
        );
        assert_eq!(
            arena.managers.buff.buff_id_amount(-2, SPORE),
            if rank == 4 { 2 } else { 0 }
        );
    }
}

#[test]
fn jessica_mycelium_counts_ultimate_detonations_and_caps_spores_per_enemy() {
    let mut arena = Arena::with_destiny_stone(3056, 0, 305602, 4);
    for _ in 0..2 {
        arena.cast(10, 30560211, -1);
    }
    arena.cast(10, 30560231, -2);
    assert_eq!(arena.managers.buff.buff_id_amount(-1, SPORE), 0);
    end(&mut arena, 1);
    assert_eq!(arena.managers.buff.buff_id_amount(-1, SPORE), 4);
    assert_eq!(arena.managers.buff.buff_id_amount(-2, SPORE), 2);
    assert_eq!(
        arena
            .managers
            .buff
            .buff_id_amount_from_source(-1, SPORE, 10),
        4
    );
    end(&mut arena, 2);
    assert_eq!(
        arena.managers.buff.buff_id_amount(-2, SPORE),
        2,
        "settlements must not be counted twice"
    );
}

#[test]
fn jessica_mycelium_converts_spores_to_independent_poison_on_refresh() {
    let mut arena = Arena::with_destiny_stone(3056, 0, 305602, 4);
    arena.cast(10, 30560211, -1);
    end(&mut arena, 1);
    // Both enemies start with one poison from Insight. The selected enemy
    // receives two additional, independently settled poisons from the spell.
    assert_eq!(arena.managers.buff.buff_id_amount(-1, SPORE), 3);
    assert_eq!(arena.managers.buff.buff_id_amount(-2, SPORE), 1);
    start(&mut arena, 3);
    for (enemy, expected) in [(-1, 5), (-2, 1)] {
        assert_eq!(arena.managers.buff.buff_id_amount(enemy, SPORE), 0);
        assert_eq!(
            arena
                .managers
                .buff
                .effective_buff_instances(enemy, POISON)
                .count(),
            expected,
        );
    }
}

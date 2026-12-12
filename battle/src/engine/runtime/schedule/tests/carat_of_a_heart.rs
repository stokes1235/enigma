use super::{arena::Arena, *};
use crate::engine::entity::{
    builder::EntityBuilder,
    input::{EquipmentBuildInput, HeroBuildInput},
};

const HOLDER: i64 = 10;
const ALLY: i64 = 11;
const ULTIMATE: i32 = 30490131;

fn equipped(refinement: i32) -> Arena {
    let mut arena = Arena::configured(3049, 0, 0, 0, |fight| {
        let wearer = &mut fight.attacker.as_mut().unwrap().entitys[0];
        let equipped = EntityBuilder::new(
            HeroBuildInput {
                uid: HOLDER,
                user_id: 1,
                hero_id: 3049,
                skin: 304901,
                level: 180,
                rank: 4,
                ..Default::default()
            },
            1,
            1,
            false,
        )
        .with_equips(vec![EquipmentBuildInput {
            uid: 100,
            equip_id: 1512,
            level: 60,
            refine_level: refinement,
            ..Default::default()
        }])
        .build()
        .unwrap();
        // Keep the fixture's identical base stats at all refinements.
        wearer.equips = equipped.equips;
        wearer.passive_skill = equipped.passive_skill;
        assert!(wearer.passive_skill.contains(&(431210 + refinement)));
    });
    arena.managers.ex_point.resync_current(HOLDER, 0);
    arena.managers.begin_round();
    arena
}

fn moxie(arena: &mut Arena, target_uid: i64, delta: i32) {
    let command = ExPointCommand::Change(ExPointChange {
        origin: CommandOrigin {
            domain: RuleDomain::Behavior,
            key: DefinitionKey::new(20002, "AddExPoint"),
        },
        source_uid: ALLY,
        target_uid,
        delta,
        config_effect: 20002,
        effect_type: sonettobuf::effect_type_enum::EffectType::Expointchange as i32,
    });
    drain::run(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext::default(),
        [RuleOp::Command(BattleCommand::ExPoint(command))],
    )
    .unwrap();
}

fn finish(arena: &mut Arena) {
    let result = run_round_end_final_settlement(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext {
            current_round: 1,
            ..Default::default()
        },
        Vec::new(),
    )
    .unwrap();
    crate::engine::packet::timeline::project(&result.frames).unwrap();
    arena.managers.begin_round();
}

fn bonuses(arena: &Arena) -> [bool; 2] {
    [431231, 431241].map(|buff| arena.managers.buff.has_active_buff_id(HOLDER, buff))
}

fn ultimate(arena: &mut Arena) -> Vec<i32> {
    arena.managers.ex_point.resync_current(HOLDER, 5);
    arena
        .random
        .enqueue_hidden_crits(ULTIMATE, HOLDER, [false, false]);
    arena
        .cast(HOLDER, ULTIMATE, -1)
        .events
        .iter()
        .filter_map(|event| match event {
            BattleEvent::Hit(hit) if hit.source_uid == HOLDER && hit.skill_id == ULTIMATE => {
                Some(hit.amount)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn carat_of_a_heart_uses_the_next_ultimate_only_at_all_five_refinements() {
    for (level, first, second) in [
        (1, 8, 12),
        (2, 10, 15),
        (3, 12, 18),
        (4, 14, 21),
        (5, 16, 24),
    ] {
        let mut arena = equipped(level);
        let plain = ultimate(&mut arena);
        assert_eq!(plain.len(), 2);
        assert!(plain.iter().all(|&damage| damage > 0));
        for (gain, percent) in [(2, 0), (3, first), (4, second), (5, second)] {
            arena.managers.ex_point.resync_current(HOLDER, 0);
            arena.managers.begin_round();
            moxie(&mut arena, HOLDER, gain);
            assert_eq!(bonuses(&arena), [false, false]);
            finish(&mut arena);
            let pending = [gain >= 3, gain >= 4];
            assert_eq!(bonuses(&arena), pending, "level {level}, gain {gain}");
            arena.cast(HOLDER, 30490111, -1);
            assert_eq!(bonuses(&arena), pending);
            let expected = plain
                .iter()
                .map(|amount| amount * (100 + percent) / 100)
                .collect::<Vec<_>>();
            assert_eq!(ultimate(&mut arena), expected, "level {level}, gain {gain}");
            assert_eq!(bonuses(&arena), [false, false]);
            assert_eq!(ultimate(&mut arena), plain);
        }
    }
}

#[test]
fn carat_of_a_heart_counts_actual_gains_per_holder_per_round() {
    let mut arena = equipped(5);
    // Full or overflowing moxie and a teammate's gains do not qualify.
    arena.managers.ex_point.resync_current(HOLDER, 4);
    moxie(&mut arena, HOLDER, 4);
    moxie(&mut arena, ALLY, 4);
    assert_eq!(arena.managers.ex_point.moxie_gained_this_round(HOLDER), 1);
    finish(&mut arena);
    assert_eq!(bonuses(&arena), [false, false]);
    arena.managers.ex_point.resync_current(HOLDER, 0);
    moxie(&mut arena, HOLDER, 2);
    finish(&mut arena);
    assert_eq!(bonuses(&arena), [false, false]);
    // Count two separate increases despite an intervening loss.
    moxie(&mut arena, HOLDER, 2);
    moxie(&mut arena, HOLDER, -3);
    moxie(&mut arena, HOLDER, 2);
    assert_eq!(arena.managers.ex_point.get(HOLDER), 3);
    assert_eq!(arena.managers.ex_point.moxie_gained_this_round(HOLDER), 4);
    finish(&mut arena);
    assert_eq!(bonuses(&arena), [true, true]);
    finish(&mut arena);
    assert_eq!(bonuses(&arena), [true, true]);
}

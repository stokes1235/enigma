use super::{arena::Arena, *};
use crate::engine::entity::attr::AttrId;

fn hits(result: &DrainResult) -> Vec<(i32, i64)> {
    result
        .events
        .iter()
        .filter_map(|event| match event {
            BattleEvent::Hit(hit) => Some((hit.skill_id, hit.target_uid)),
            _ => None,
        })
        .collect()
}

fn settle(arena: &mut Arena) -> DrainResult {
    let result = run_attacker_round_end(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext::default(),
    )
    .unwrap();
    crate::engine::packet::timeline::project(&result.frames).unwrap();
    result
}

#[test]
fn corvus_weld_rewards_mental_hits_and_continues_channel_at_field_level() {
    for (portrait, weld, arc, fracture, channel, attack, defence) in [
        (0, 31320113, 31320111, 31320112, 31320114, 31320151, -10),
        (1, 31320129, 31320111, 31320112, 31320114, 31320151, -20),
        (3, 31320124, 31320111, 31320126, 31320118, 31320155, -20),
        (4, 31320125, 31320111, 31320127, 31320119, 31320162, -20),
        (5, 31320123, 31320120, 31320128, 31320122, 31320166, -20),
    ] {
        let mut arena = Arena::new(3132, portrait, 0);
        arena.cast(10, arena.hero.skill_group2[0], -2);
        assert!(arena.managers.buff.has_active_buff_id(-2, weld));
        assert!(arena.managers.buff.has_active_buff_id(10, channel));
        let before = arena.managers.buff.buff_id_amount(10, arc);
        arena.cast(11, 30700111, -2);
        assert_eq!(arena.managers.buff.buff_id_amount(10, arc), before + 2);
        assert_eq!(
            arena.managers.buff.attribute_delta(-2, AttrId::MentalDef),
            defence
        );
        arena.cast(10, arena.hero.skill_group1[0], -2);
        assert_eq!(arena.managers.buff.buff_id_amount(-2, fracture), 1);
        let before = arena.managers.buff.buff_id_amount(10, arc);
        assert_eq!(
            hits(&settle(&mut arena)),
            [(attack, -2)],
            "portrait {portrait}"
        );
        assert_eq!(arena.managers.buff.buff_id_amount(-2, fracture), 0);
        assert_eq!(arena.managers.buff.buff_id_amount(10, arc), before + 5);
    }
}

#[test]
fn corvus_channel_changes_with_the_field_and_consumes_only_one_fracture() {
    for (level, skill) in [(0, 31320150), (2, 31320152), (3, 31320153)] {
        let mut arena = Arena::new(3132, 0, 0);
        let origin = arena.managers.field.get(1).unwrap().origin;
        arena.managers.field = Default::default();
        if level > 0 {
            arena
                .managers
                .field
                .execute_command(FieldCommand {
                    origin,
                    team: 1,
                    operation: FieldOperation::DeployReplacement {
                        definition: FieldDefinition {
                            field_id: 30000 + level,
                            duration: 3,
                        },
                        owner_uid: 10,
                        create_uid: 10,
                        level,
                    },
                })
                .unwrap();
        }
        arena.cast(10, 31320121, -1);
        arena.cast(10, 31320111, -1);
        arena.cast(10, 31320111, -1);
        assert_eq!(hits(&settle(&mut arena)), [(skill, -1)]);
        assert_eq!(
            arena.managers.buff.buff_id_amount(-1, 31320112),
            if level == 0 { 2 } else { 1 }
        );
    }
}

#[test]
fn corvus_enhancement_uses_arc_layers_only_when_a_fracture_is_available() {
    for (portrait, skill, arc, fracture) in [
        (0, 31320152, 31320111, 31320112),
        (4, 31320163, 31320111, 31320127),
        (5, 31320168, 31320120, 31320128),
    ] {
        let damage = |with_fracture| {
            let mut arena = Arena::new(3132, portrait, 0);
            arena.cast(10, arena.hero.skill_group2[0], -2);
            let managers = &mut arena.managers;
            managers.buff.add(&managers.hp, 10, 10, arc, 30).unwrap();
            if with_fracture {
                managers
                    .buff
                    .add(&managers.hp, 10, -2, fracture, 1)
                    .unwrap();
            }
            arena.random.enqueue_hidden_crits(skill, 10, [false]);
            let result = arena.cast(10, skill, -2);
            assert_eq!(arena.managers.buff.buff_id_amount(-2, fracture), 0);
            result
                .events
                .iter()
                .find_map(|event| match event {
                    BattleEvent::Hit(hit) if hit.skill_id == skill => Some(hit.amount),
                    _ => None,
                })
                .unwrap()
        };
        let ordinary = damage(false);
        let enhanced = damage(true);
        assert!(
            enhanced > ordinary,
            "portrait {portrait}, damage {ordinary} -> {enhanced}"
        );
    }
}

#[test]
fn corvus_portrait_ultimate_repeats_and_weld_moves_on_death() {
    let mut arena = Arena::new(3132, 2, 0);
    arena.cast(10, arena.hero.skill_group2[0], -2);
    arena.cast(10, arena.hero.skill_group2[0], -1);
    assert!(!arena.managers.buff.has_active_buff_id(-2, 31320129));
    let ultimate = arena.hero.ex_skill.unwrap();
    assert_eq!(
        hits(&arena.cast(10, ultimate, -1)),
        [(ultimate, -1), (31320151, -1), (31320151, -1)]
    );
    arena.cast(10, arena.hero.skill_group1[0], -1);
    let fractures = arena.managers.buff.buff_id_amount(-1, 31320112);
    assert!(fractures > 0);
    let remaining = arena.managers.hp.current(-1);
    arena.managers.hp.lose(-1, remaining - 1, 0);
    arena.cast(11, 30700111, -1);
    assert_eq!(arena.managers.hp.current(-1), 0);
    assert!(arena.managers.buff.has_active_buff_id(-2, 31320129));
    assert_eq!(arena.managers.buff.buff_id_amount(-2, 31320112), fractures);
}

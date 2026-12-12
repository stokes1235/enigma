use super::{arena::Arena, *};
use crate::engine::entity::{
    attr::AttrId,
    builder::EntityBuilder,
    input::{EquipmentBuildInput, HeroBuildInput},
};

const WEARER: i64 = 10;
const ALLY: i64 = 11;
const STRESS: i32 = 3;

fn equipped(refine: i32, stress_enabled: bool) -> Arena {
    let mut arena = Arena::configured(3151, 0, 0, 0, |fight| {
        let equipped = EntityBuilder::new(
            HeroBuildInput {
                uid: WEARER,
                user_id: 1,
                hero_id: 3151,
                skin: 315101,
                level: 120,
                rank: 3,
                ..Default::default()
            },
            1,
            1,
            false,
        )
        .with_equips(vec![EquipmentBuildInput {
            uid: 100,
            equip_id: 1535,
            level: 60,
            refine_level: refine,
            ..Default::default()
        }])
        .build()
        .unwrap();
        let team = &mut fight.attacker.as_mut().unwrap().entitys;
        let wearer = &mut team[0];
        wearer.equips = equipped.equips;
        wearer.passive_skill = equipped.passive_skill;
        assert!(wearer.passive_skill.contains(&(433510 + refine)));
        // 38200521 applies +5 stress to its caster via 60077.
        team[1].skill_group2.push(38200521);
        if stress_enabled {
            for member in team
                .iter_mut()
                .chain(fight.defender.as_mut().unwrap().entitys.iter_mut())
            {
                member.power_infos.push(PowerInfo {
                    power_id: Some(STRESS),
                    num: Some(if member.uid == Some(ALLY) { 20 } else { 0 }),
                    max: Some(50),
                });
            }
        }
    });
    for uid in [WEARER, ALLY, -1] {
        arena
            .managers
            .attribute
            .add(uid, AttrId::CriticalResistRate, 2_000);
    }
    arena
}

fn change(arena: &mut Arena, owner: i64, power_id: i32, delta: i32) -> DrainResult {
    let command = EurekaCommand::Change(EurekaChange {
        origin: CommandOrigin {
            domain: RuleDomain::Behavior,
            key: DefinitionKey::new(60077, "ChangePowerStress"),
        },
        source_uid: -1,
        target_uid: owner,
        power_id,
        delta,
        effect_type: sonettobuf::effect_type_enum::EffectType::Powerchange as i32,
    });
    let result = drain::run(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext::default(),
        [RuleOp::Command(BattleCommand::Eureka(command))],
    )
    .unwrap();
    crate::engine::packet::timeline::project(&result.frames).unwrap();
    result
}

fn stress(arena: &Arena, owner: i64) -> i32 {
    arena.managers.eureka.get(owner, STRESS).current
}

#[test]
fn tiny_wish_first_focus_transfers_stress_and_changes_damage_at_all_refinements() {
    for refine in 1..=5 {
        let mut arena = equipped(refine, true);
        let carrier = 433510 + refine;
        let reward = 433520 + refine;
        assert!(arena.managers.buff.has_active_buff_id(WEARER, carrier));
        arena.cast(ALLY, 38200521, ALLY);
        assert_eq!((stress(&arena, WEARER), stress(&arena, ALLY)), (5, 20));
        change(&mut arena, ALLY, STRESS, 44);
        assert_eq!(stress(&arena, WEARER), 49);
        assert!(!arena.managers.buff.has_buff_id(ALLY, reward));
        let target = if refine % 2 == 0 { WEARER } else { ALLY };
        arena.random.enqueue_permille_rolls([999]);
        let resolved = change(&mut arena, target, STRESS, 1);
        assert_eq!(
            resolved
                .events
                .iter()
                .filter(|event| matches!(
                    event,
                    BattleEvent::StressResolved {
                        target_uid: WEARER,
                        outcome: 4
                    }
                ))
                .count(),
            1
        );
        assert!(!arena.managers.buff.has_buff_id(WEARER, carrier));
        assert_eq!(
            (stress(&arena, WEARER), stress(&arena, ALLY)),
            (0, 10),
            "base focus 38100131"
        );
        let attack = 100 + 25 * (refine - 1);
        let mitigation = 60 + 15 * (refine - 1);
        for uid in [WEARER, ALLY] {
            assert_eq!(arena.managers.buff.added_count_for_owner(uid, &[reward]), 1);
            assert_eq!(
                arena.managers.buff.attribute_delta(uid, AttrId::Attack),
                attack
            );
            assert_eq!(
                arena
                    .managers
                    .buff
                    .attribute_delta(uid, AttrId::DmgTakenReduction),
                mitigation
            );
        }
        assert!(!arena.managers.buff.has_buff_id(-1, reward));
        let before = arena.managers.hp.current(-1);
        arena.cast(ALLY, 30700111, -1);
        assert_eq!(
            before - arena.managers.hp.current(-1),
            1800 * (1000 + attack) / 1000
        );
        let before = arena.managers.hp.current(ALLY);
        arena.cast(-1, 30700111, ALLY);
        assert_eq!(
            before - arena.managers.hp.current(ALLY),
            1800 * (1000 - mitigation) / 1000
        );
        change(&mut arena, ALLY, STRESS, 5);
        assert_eq!((stress(&arena, WEARER), stress(&arena, ALLY)), (0, 15));
        arena.random.enqueue_permille_rolls([0]);
        change(&mut arena, WEARER, STRESS, 50);
        assert_eq!(
            arena.managers.buff.added_count_for_owner(ALLY, &[reward]),
            1
        );
    }
}

#[test]
fn tiny_wish_ignores_other_resources_decreases_enemy_focus_and_absent_stress() {
    let mut arena = equipped(1, true);
    change(&mut arena, ALLY, STRESS, -5);
    change(&mut arena, ALLY, 1, 50);
    arena.random.enqueue_permille_rolls([0]);
    let result = change(&mut arena, -1, STRESS, 50);
    assert!(result.events.iter().any(|event| matches!(
        event,
        BattleEvent::StressResolved {
            target_uid: -1,
            outcome: 4
        }
    )));
    assert_eq!((stress(&arena, WEARER), stress(&arena, ALLY)), (0, 15));
    assert!(arena.managers.buff.has_active_buff_id(WEARER, 433511));
    assert!(!arena.managers.buff.has_buff_id(WEARER, 433521));

    let mut ordinary = equipped(5, false);
    ordinary.cast(ALLY, 30700111, -1);
    assert_eq!(stress(&ordinary, WEARER), 0);
    assert!(!ordinary.managers.buff.has_buff_id(ALLY, 433525));
}

#[test]
fn tiny_wish_starts_with_an_explicit_stress_skill_without_a_preseeded_bar() {
    let mut arena = equipped(1, false);
    for _ in 0..9 {
        arena.cast(ALLY, 38200521, ALLY);
    }
    assert_eq!((stress(&arena, WEARER), stress(&arena, ALLY)), (45, 0));
    arena.cast(ALLY, 38200521, ALLY);
    assert_eq!(stress(&arena, WEARER), 0);
    assert_eq!(
        arena.managers.buff.added_count_for_owner(ALLY, &[433521]),
        1
    );
    arena.cast(ALLY, 38200521, ALLY);
    assert_eq!((stress(&arena, WEARER), stress(&arena, ALLY)), (0, 5));
}

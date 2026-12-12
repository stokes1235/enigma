use super::{arena::Arena, *};
use crate::engine::entity::{
    attr::AttrId,
    builder::EntityBuilder,
    input::{EquipmentBuildInput, HeroBuildInput},
};

fn wearer(model: i32, equip_id: i32, refinement: i32, career: i32, enemies: usize) -> Arena {
    Arena::configured(model, 0, 0, 0, |fight| {
        let equipped = EntityBuilder::new(
            HeroBuildInput {
                uid: 10,
                user_id: 1,
                hero_id: model,
                skin: model * 100 + 1,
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
            equip_id,
            level: 60,
            refine_level: refinement,
            ..Default::default()
        }])
        .build()
        .unwrap();
        let actor = &mut fight.attacker.as_mut().unwrap().entitys[0];
        actor.equips = equipped.equips;
        actor.passive_skill = equipped.passive_skill;
        actor.career = Some(career);
        actor.attr.as_mut().unwrap().defense = Some(1000);
        actor.base_attr = actor.attr;
        fight.defender.as_mut().unwrap().entitys.truncate(enemies);
    })
}

#[test]
fn painted_reality_requires_a_mass_ultimate_and_every_target_to_crit() {
    for level in 1..=5 {
        let mut arena = wearer(3010, 1432, level, 2, 2);
        let m = &arena.managers;
        assert!(m.buff.has_buff_id(10, 423210 + level));
        assert_eq!(
            m.buff.attribute_delta(10, AttrId::from_raw(211).unwrap()),
            50
        );
        let bonus = 423220 + level;
        arena
            .random
            .enqueue_hidden_crits(30100131, 10, [true, false, false, true, false, false]);
        for _ in 0..3 {
            arena.cast(10, 30100131, -1);
            assert_eq!(arena.managers.buff.buff_id_amount(10, bonus), 0);
        }
        let initial = arena.managers.buff.attribute_delta(10, AttrId::DmgBonus);
        for stacks in [1, 2, 3, 3] {
            arena
                .random
                .enqueue_hidden_crits(30100131, 10, [true, true]);
            arena.cast(10, 30100131, -1);
            assert_eq!(arena.managers.buff.buff_id_amount(10, bonus), stacks);
            assert_eq!(
                arena.managers.buff.attribute_delta(10, AttrId::DmgBonus),
                initial + (20 + 20 * level) * stacks
            );
        }
        let mut single = wearer(3004, 1432, level, 3, 1);
        assert!(!single.managers.buff.has_buff_id(10, 423210 + level));
        single.random.enqueue_hidden_crits(30040131, 10, [true]);
        single.cast(10, 30040131, -1);
        assert!(!single.managers.buff.has_buff_id(10, bonus));
    }
}

#[test]
fn painted_reality_uses_actual_targets_and_rejects_ordinary_mass_cards() {
    let mut arena = wearer(3010, 1432, 1, 3, 1);
    // An enemy party with one survivor doesn't change the spell's mass tag.
    arena.random.enqueue_hidden_crits(30100131, 10, [true]);
    arena.cast(10, 30100131, -1);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 423221), 1);
    let mut ordinary = wearer(3077, 1432, 1, 2, 2);
    ordinary
        .random
        .enqueue_hidden_crits(30770121, 10, [true, true]);
    ordinary.cast(10, 30770121, -1);
    assert!(!ordinary.managers.buff.has_buff_id(10, 423221));
}

#[test]
fn approaching_rain_checks_counter_tag_and_recovers_health_for_two_rounds() {
    use crate::engine::{
        damage::heal_settlement::take_settlement_rule_ops,
        manager::hp::HpCommand,
        skill::rule::output::{BattleCommand, RuleOp},
    };

    for (level, rate) in [(1, 100), (2, 100), (3, 200), (4, 200), (5, 200)] {
        let mut arena = wearer(3052, 1529, level, 3, 2);
        let id = if level <= 2 { 432911 } else { 432912 };
        let before = arena.managers.origin_attribute(10, AttrId::DmgHeal);
        arena.cast(10, 30520131, 10);
        assert_eq!(
            arena.managers.origin_attribute(10, AttrId::DmgHeal),
            before + rate
        );
        assert_eq!(
            arena
                .managers
                .buff
                .active_for(10)
                .find(|b| b.buff_id == Some(id))
                .unwrap()
                .duration,
            Some(2)
        );
        for round in 1..=2 {
            assert!(arena.managers.buff.has_buff_id(10, id));
            arena.managers.hp.lose(10, 1000, 0).unwrap();
            let ops = take_settlement_rule_ops(&mut arena.managers);
            assert!(
                matches!(
                    ops.as_slice(),
                    [RuleOp::Command(BattleCommand::Hp(HpCommand::Heal(heal)))]
                        if heal.target_uid == 10 && heal.amount == before + rate
                ),
                "level {level}, round {round}"
            );
            assert!(take_settlement_rule_ops(&mut arena.managers).is_empty());
            arena.managers.buff.advance_durations(103);
        }
        assert_eq!(arena.managers.origin_attribute(10, AttrId::DmgHeal), before);
        let mut other = wearer(3015, 1529, level, 3, 1);
        other.cast(10, 30150131, -1);
        assert!(!other.managers.buff.has_buff_id(10, id));
    }
}

#[test]
fn approaching_rain_boosts_genesis_only_during_the_counterattack() {
    for (level, rate) in [(1, 300), (2, 400), (3, 400), (4, 500), (5, 600)] {
        let mut arena = wearer(3052, 1529, level, 3, 2);
        arena.cast(10, 30520131, 10);
        let result = arena.cast(-1, 30700111, 10);
        let amounts = result
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit)
                    if hit.source_uid == 10
                        && hit.skill_id == 30520151
                        && hit.origin.key.opcode == 30014 =>
                {
                    Some(hit.resolved_damage)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let defense = arena.managers.origin_attribute(10, AttrId::RealityDef);
        assert_eq!(amounts, [defense * (1000 + rate) / 1000], "level {level}");
        assert_eq!(
            arena
                .managers
                .buff
                .attribute_delta(10, AttrId::GenesisDmgBonus),
            0
        );
    }
}

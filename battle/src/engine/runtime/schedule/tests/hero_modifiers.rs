use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn cast(hero: i32, skill: i32, power: i32, debuffs: &[i32]) -> (i32, i32, i32) {
    let managers = cast_sequence(hero, &[skill], power, debuffs, &[], &[]);
    (
        100_000 - managers.hp.current(-1),
        managers.eureka.get(10, 1).current,
        managers.hp.shield(10),
    )
}

fn cast_sequence(
    hero: i32,
    skills: &[i32],
    power: i32,
    debuffs: &[i32],
    buffs: &[(i32, i32)],
    passives: &[i32],
) -> BattleManagers {
    init_config();
    let attrs = HeroAttribute {
        hp: Some(100_000),
        attack: Some(1_000),
        defense: Some(500),
        ..Default::default()
    };
    let caster = FightEntityInfo {
        uid: Some(10),
        position: Some(1),
        team_type: Some(1),
        model_id: Some(hero),
        attr: Some(attrs),
        base_attr: Some(attrs),
        current_hp: attrs.hp,
        passive_skill: passives.to_vec(),
        buffs: buffs
            .iter()
            .enumerate()
            .map(|(index, (id, layers))| BuffInfo {
                uid: Some(index as i64 + 100),
                buff_id: Some(*id),
                from_uid: Some(10),
                duration: Some(-1),
                count: Some(1),
                layer: Some(*layers),
                ..Default::default()
            })
            .collect(),
        power_infos: vec![PowerInfo {
            power_id: Some(1),
            num: Some(power),
            max: Some(10),
        }],
        ..Default::default()
    };
    let enemy = FightEntityInfo {
        uid: Some(-1),
        model_id: Some(3010),
        entity_type: Some(1),
        position: Some(1),
        team_type: Some(2),
        current_hp: attrs.hp,
        attr: Some(HeroAttribute {
            hp: attrs.hp,
            ..Default::default()
        }),
        buffs: debuffs
            .iter()
            .enumerate()
            .map(|(index, id)| BuffInfo {
                uid: Some(index as i64 + 1),
                buff_id: Some(*id),
                from_uid: Some(10),
                duration: Some(2),
                count: Some(1),
                layer: Some(1),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![caster],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![enemy],
            ..Default::default()
        }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    managers
        .attribute
        .add(-1, AttrId::CriticalResistRate, 2_000);
    let mut rng = RoundDeterminism::with_seed(42);
    for &skill in skills {
        let mut action = SkillInvocation::from(SkillRequest {
            source_uid: 10,
            skill_id: skill,
        });
        action.mode = SkillExecutionMode::Active;
        action.target =
            SkillTarget::Explicit(if matches!(hero, 3052 | 3074 | 3087 | 3115 | 3076) {
                10
            } else {
                -1
            });
        drain::run_action(
            &mut managers,
            &pool,
            crate::engine::skill::effect::catalog::global(),
            &mut rng,
            TargetContext::default(),
            [],
            action,
        )
        .unwrap();
    }
    managers
}

#[test]
fn jessica_counts_independent_poison_instances_up_to_the_card_cap() {
    for (count, damage) in [(0, 1_800), (1, 2_200), (2, 2_400), (3, 2_600), (4, 2_600)] {
        assert_eq!(
            cast(3056, 30560111, 0, &vec![30560101; count]).0,
            damage,
            "{count}"
        );
    }
}

#[test]
fn six_counts_distinct_debuff_types_only_after_the_eureka_threshold() {
    let poison = [30560101, 30560101];
    assert_eq!(cast(3079, 30790131, 5, &poison), (7_000, 5, 0));
    assert_eq!(cast(3079, 30790131, 6, &poison), (7_750, 0, 0));
    assert_eq!(cast(3079, 30790134, 4, &poison), (8_250, 0, 0));
}

#[test]
fn windsong_gains_eureka_before_paying_for_the_extra_damage() {
    assert_eq!(cast(3077, 30770111, 0, &[]), (1_800, 1, 0));
    assert_eq!(cast(3077, 30770111, 1, &[]), (2_400, 0, 0));
}

#[test]
fn newbabel_shield_scales_with_reality_defense_at_each_portrait() {
    assert_eq!(cast(3052, 303052019, 0, &[]).2, 750);
    assert_eq!(cast(3052, 303052022, 0, &[]).2, 850);
}

#[test]
fn vila_ultimate_converts_the_configured_song_at_each_portrait() {
    for (ultimate, before, after) in [
        (30870131, 30870111, 30870121),
        (30870132, 30870114, 30870124),
        (30870133, 30870114, 30870127),
        (30870134, 30870117, 30870141),
        (30870135, 30870117, 30870142),
        (30870136, 30870117, 30870142),
    ] {
        let end = cast_sequence(3087, &[ultimate], 0, &[], &[(before, 1)], &[]);
        assert!(!end.buff.has_buff_id(10, before), "{ultimate}");
        assert!(end.buff.has_buff_id(10, after), "{ultimate}");
    }
}

#[test]
fn pickles_bonus_expires_after_two_turns() {
    for bonus in [30630116, 30630117] {
        let mut end = cast_sequence(3063, &[], 0, &[bonus], &[], &[]);
        end.buff.advance_durations(103);
        assert_eq!(end.buff.snapshot(-1, 1).unwrap().duration, Some(1));
        end.buff.advance_durations(103);
        assert!(!end.buff.has_buff_id(-1, bonus));
    }
}

#[test]
fn lucy_charge_is_spent_once_before_an_attack_but_not_on_a_support_skill() {
    for (ammo, energy) in [(30860121, 5), (30860122, 10)] {
        let support = cast_sequence(3086, &[30220121], 0, &[], &[(ammo, 1)], &[]);
        assert_eq!(support.buff.buff_id_amount(10, 90071), 0);
        assert!(support.buff.has_buff_id(10, ammo));
        let attacks = cast_sequence(3086, &[30220111, 30220111], 0, &[], &[(ammo, 1)], &[]);
        assert_eq!(attacks.buff.buff_id_amount(10, 90071), energy);
        assert!(!attacks.buff.has_buff_id(10, ammo));
    }
}

#[test]
fn lilya_counts_sharp_rounds_only_after_the_facet_unlock() {
    for (buffs, count) in [
        (vec![(303004022, 1), (303004026, 1)], 0),
        (vec![(303004022, 1)], 1),
    ] {
        let end = cast_sequence(3004, &[303004024], 0, &[], &buffs, &[]);
        assert_eq!(end.buff.buff_id_amount(10, 303004024), count);
    }
}

#[test]
fn argus_exposed_target_gains_layers_without_refreshing_duration() {
    for (skill, layers) in [(30970111, 3), (30970112, 4), (30970113, 5)] {
        let end = cast_sequence(3097, &[skill], 0, &[30970111], &[], &[]);
        let buff = end.buff.snapshot(-1, 1).unwrap();
        assert_eq!(buff.layer, Some(layers));
        assert_eq!(buff.duration, Some(2));
    }
}

#[test]
fn newbabel_uses_original_shield_for_top_up_limit() {
    let shield = |a, b| {
        cast_sequence(3052, &[a, b, b], 0, &[], &[], &[])
            .hp
            .shield(10)
    };
    assert_eq!(shield(303052019, 303052020), 1500);
    assert_eq!(shield(303052020, 303052019), 2250);
}

#[test]
fn windsong_mapping_stops_eureka_loss_without_blocking_gains() {
    for mapping in [30770131, 307701311] {
        let end = cast_sequence(3077, &[30770111], 1, &[], &[(mapping, 1)], &[]);
        assert_eq!(end.eureka.get(10, 1).current, 2);
        assert_eq!(end.hp.current(-1), 97_600);
    }
}

#[test]
fn ezra_matures_only_planted_mushroom_varieties() {
    for (skill, variety) in [
        (30740131, 15001),
        (30740132, 15003),
        (30740133, 15003),
        (30740134, 15003),
        (307401314, 150013),
        (307401334, 150033),
    ] {
        let end = cast_sequence(3074, &[skill], 0, &[], &[], &[]);
        assert_eq!(end.summon.get(10, variety), None);
        assert_eq!(
            end.buff.buff_id_amount(-1, 30740171),
            if matches!(variety, 15001 | 150013) {
                4
            } else {
                6
            }
        );
        assert_eq!(end.summon.get(10, 15002), None);
        assert_eq!(end.summon.get(10, 15004), None);
    }
}

#[test]
fn shamane_spends_only_five_stacks_on_ultimate() {
    for (layers, remaining) in [(2, 0), (7, 2)] {
        let end = cast_sequence(3072, &[30720131], 0, &[], &[(30720101, layers)], &[]);
        assert_eq!(end.buff.buff_id_amount(10, 30720101), remaining);
        assert_eq!(end.ex_point.get(10), layers - remaining);
    }
}

#[test]
fn jessica_gains_moss_for_active_attacks_against_poisoned_primary_target() {
    for (debuffs, expected) in [(vec![], 0), (vec![30560101], 1)] {
        let end = cast_sequence(3056, &[30560111], 0, &debuffs, &[], &[30560151]);
        assert_eq!(end.buff.buff_id_amount(10, 30560111), expected);
    }
}

#[test]
fn five_star_badge_refund_uses_the_pre_grant_count() {
    for (skill, before, refund) in [(31150121, 5, 0), (31150121, 6, 1), (31150123, 1, 1)] {
        let end = cast_sequence(3115, &[skill], 0, &[], &[(31150111, before)], &[]);
        assert_eq!(end.ex_point.get(10), refund, "{before}");
    }
}

#[test]
fn five_star_diggers_uses_longer_nightmare_for_an_afflicted_enemy() {
    for (debuffs, expected) in [(vec![], 4031), (vec![30560101], 4032)] {
        let end = cast_sequence(3064, &[30640131], 0, &debuffs, &[], &[]);
        assert!(end.buff.has_buff_id(-1, expected), "{expected}");
    }
}

#[test]
fn five_star_x_silences_only_on_a_successful_dispel() {
    for debuffs in [vec![], vec![712311]] {
        let end = cast_sequence(3010, &[30100112], 0, &debuffs, &[], &[30100141]);
        assert!(!end.buff.has_buff_id(-1, 712311));
        assert_eq!(end.buff.has_buff_id(-1, 4061), !debuffs.is_empty());
    }
}

#[test]
fn five_star_afflatus_counts_allies_in_front_and_behind_on_entry() {
    let arena = super::arena::Arena::new(3078, 0, 0);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 30780114), 0);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 30780115), 1);
}

#[test]
fn five_star_ulu_counts_burn_across_enemies() {
    for layers in [14, 15] {
        let mut arena = super::arena::Arena::new(3076, 0, 0);
        let m = &mut arena.managers;
        // Ulu already burned both enemies on entry.
        let opening = m.buff.buff_type_amount(-1, 4150001) + m.buff.buff_type_amount(-2, 4150001);
        assert_eq!(opening, 6);
        m.buff.add(&m.hp, 10, -1, 4150001, 7 - opening / 2).unwrap();
        m.buff
            .add(&m.hp, 10, -2, 4150001, layers - 7 - opening / 2)
            .unwrap();
        assert_eq!(
            m.buff.buff_type_amount(-1, 4150001) + m.buff.buff_type_amount(-2, 4150001),
            layers
        );
        arena.cast(10, 30760131, 10);
        for uid in [10, 11] {
            assert!(
                arena
                    .managers
                    .buff
                    .has_buff_id(uid, if layers == 14 { 4150012 } else { 4150014 }),
                "{uid} {layers}"
            );
        }
    }
}

#[test]
fn five_star_themis_healing_comparison_is_per_recipient() {
    let mut arena = super::arena::Arena::new(3022, 0, 0);
    arena.managers.hp.lose(10, 600_000, 0);
    arena.managers.hp.lose(11, 400_000, 0);
    arena.cast(10, 30220121, 10);
    // Insight II gives a 5% bonus on top of the fixture's 1,000 attack.
    assert_eq!(arena.managers.hp.current(10), 400_945);
    assert_eq!(arena.managers.hp.current(11), 600_630);
}

#[test]
fn five_star_marilyn_applies_the_second_layer_against_a_male_target() {
    let end = cast_sequence(3011, &[30110111], 0, &[], &[], &[30110143]);
    assert_eq!(end.buff.buff_id_or_type_amount(-1, 8109), 2);
}

#[test]
fn five_star_themis_compares_health_before_dealing_damage() {
    let mut high = super::arena::Arena::new(3022, 0, 0);
    high.managers.hp.lose(-1, 300_000, 0);
    high.cast(10, 30220111, -1);
    let mut low = super::arena::Arena::new(3022, 0, 0);
    low.managers.hp.lose(10, 300_000, 0);
    low.cast(10, 30220111, -1);
    assert!(700_000 - high.managers.hp.current(-1) > 1_000_000 - low.managers.hp.current(-1));
    assert!(low.managers.hp.current(10) > 700_000);
}

#[test]
fn inscription_adds_a_round_to_the_casters_outgoing_debuff() {
    for (buffs, delta) in [(vec![], 0), (vec![(5011, 1)], 1)] {
        let m = cast_sequence(3040, &[30400112], 0, &[], &buffs, &[]);
        let buff = m
            .buff
            .active_for(-1)
            .find(|b| b.buff_id == Some(301101))
            .unwrap();
        assert_eq!(buff.duration, Some(2 + delta));
    }
}

#[test]
fn lower_rarity_ex_point_gains_use_the_status_holder_after_the_caster_dies() {
    for (model, buff) in [(3059, 740125), (3005, 730201)] {
        let mut a = super::arena::Arena::new(model, 0, 0);
        a.managers
            .buff
            .add(&a.managers.hp, 10, 11, buff, 1)
            .unwrap();
        a.managers.hp.lose(10, 1_000_000, 0);
        let before = a.managers.ex_point.get(11);
        run_round_start_split(
            &mut a.managers,
            &a.pool,
            &a.catalog,
            &mut a.random,
            TargetContext {
                current_round: 2,
                ..Default::default()
            },
            2,
        )
        .unwrap();
        assert_eq!(a.managers.ex_point.get(11), before + 1, "{model}");
    }
}

#[test]
fn mesmer_applies_calm_to_the_most_injured_ally_every_second_round() {
    let mut a = super::arena::Arena::new(3057, 0, 0);
    a.managers.hp.lose(11, 500_000, 0);
    for turn in 1..=2 {
        run_attacker_round_end(
            &mut a.managers,
            &a.pool,
            &a.catalog,
            &mut a.random,
            TargetContext {
                current_round: turn,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(a.managers.buff.has_buff_id(11, 3061), turn == 2, "{turn}");
        assert!(!a.managers.buff.has_buff_id(10, 3061));
    }
}

#[test]
fn pavia_does_not_gain_a_death_bonus_on_a_full_team() {
    let a = super::arena::Arena::new(3015, 0, 0);
    assert_eq!(a.managers.buff.buff_id_amount(10, 30151), 0);
}

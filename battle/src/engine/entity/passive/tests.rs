use super::*;
use crate::test_support::init_config;

#[test]
fn all_playable_insights_unlock_at_their_configured_rank() {
    let game = crate::test_support::game_data();
    for hero in game.character.iter().filter(|hero| hero.is_online == "1") {
        for row in game
            .character_rank
            .iter()
            .filter(|row| row.hero_id == hero.id)
        {
            let passives = Passive::ranked(game, hero.id, row.rank, 0, None, None);
            let unlocked = game
                .character_rank_passive_level(hero.id, row.rank)
                .unwrap_or(0);
            for insight in game
                .skill_passive_level
                .iter()
                .filter(|p| p.hero_id == hero.id)
            {
                for id in std::iter::once(insight.skill_passive)
                    .chain(super::super::skill::split_ids(&insight.ui_filter_skill))
                {
                    assert_eq!(
                        passives.iter().filter(|p| p.skill_id == id).count(),
                        usize::from(insight.skill_level <= unlocked),
                        "hero {} rank {} passive {id}: {passives:?}",
                        hero.id,
                        row.rank,
                    );
                }
            }
            assert!(
                passives
                    .iter()
                    .all(|p| p.source.kind != PassiveSourceKind::Extra
                        || game
                            .character_qte_group(hero.id, 0, 0, 0)
                            .and_then(|id| game
                                .fight_qte_skillgroup
                                .iter()
                                .find(|g| g.qte_goup_id == id))
                            .is_some_and(|g| [g.passive_id1, g.passive_id2].contains(&p.skill_id))),
                "activity passive leaked into hero {} rank {}",
                hero.id,
                row.rank
            );
        }
    }
}

#[test]
fn starting_rank_passives_do_not_require_an_insight_or_duplicate_level_zero() {
    let game = crate::test_support::game_data();
    for (hero, id) in [(3108, 2240002), (3126, 31260191), (3149, 31490161)] {
        let passives = Passive::ranked(game, hero, 1, 0, None, None);
        assert_eq!(
            passives.iter().map(|p| p.skill_id).collect::<Vec<_>>(),
            [id]
        );
    }
}

#[test]
fn every_playable_facet_and_portrait_resolves_unique_passives() {
    let game = crate::test_support::game_data();
    for hero in game.character.iter().filter(|hero| hero.is_online == "1") {
        let mut builds = vec![None];
        for stone in Destiny::stones(game, hero.id) {
            builds.extend((1..=Destiny::rank_limit(game, stone)).map(|rank| Some((stone, rank))));
        }
        for build in builds {
            for portrait in 0..=5 {
                let passives = Passive::loadout(game, hero.id, portrait, None, build);
                let mut seen = std::collections::HashSet::new();
                for passive in passives {
                    let id = passive.skill_id;
                    assert!(
                        seen.insert(id),
                        "duplicate {id}: {} {portrait} {build:?}",
                        hero.id
                    );
                    assert!(
                        game.skill.get(id).is_some(),
                        "missing {id}: {} {portrait} {build:?}",
                        hero.id
                    );
                }
            }
        }
    }
}

#[test]
fn ordinary_portraits_upgrade_insights_including_their_hidden_skills() {
    let game = crate::test_support::game_data();
    for (hero, rank, portrait, expected) in [
        (3056, 2, 2, 30560144),
        (3080, 4, 2, 30800162),
        (3066, 2, 4, 30660193),
        (3070, 4, 3, 30700172),
        (3074, 2, 1, 30740144),
    ] {
        let passives = Passive::ranked(game, hero, rank, portrait, None, None);
        assert!(
            passives.iter().any(|p| p.skill_id == expected),
            "{hero}: {passives:?}"
        );
        let locked = Passive::ranked(game, hero, rank - 1, portrait, None, None);
        assert!(
            locked.iter().all(|p| p.skill_id != expected),
            "{hero}: {locked:?}"
        );
    }
}

#[test]
fn euphoria_replaces_standalone_effects_without_duplicating_card_triggers() {
    let game = crate::test_support::game_data();
    for rank in 1..=4 {
        let has = |stone, id| {
            Passive::ranked(game, stone / 100, 4, 0, None, Some((stone, rank)))
                .iter()
                .any(|p| p.skill_id == id)
        };
        assert_eq!(has(307201, 303072011), rank == 2);
        assert_eq!(has(307201, 303072012), rank >= 3);
        assert_eq!(has(305602, 30560202), rank < 4);
        assert_eq!(has(305602, 30560204), rank == 4);
        assert!(!has(305602, 30560151));
        assert!(has(305601, 30560151));
        assert!(!has(300401, 303004012));
        assert!(!has(300402, 303004022));
        assert!(!has(306501, 30650201));
    }
}

#[test]
fn final_facet_portraits_apply_to_owned_and_trial_passives_in_order() {
    let game = crate::test_support::game_data();
    for (hero_id, stone, portrait, expected) in [
        (3053, 305301, 2, &[30530152, 30530151][..]),
        (3053, 305301, 3, &[30530154, 30530151]),
        (3053, 305301, 4, &[30530156, 30530157]),
        (3053, 305301, 5, &[30530158, 30530157]),
        (3081, 308101, 0, &[30810311, 30810321, 30810251, 30810301]),
        (3081, 308101, 1, &[30810352, 30810362, 30810371, 30810301]),
        (3081, 308101, 4, &[30810355, 30810365, 30810371, 30810391]),
        (3081, 308101, 5, &[30810356, 30810366, 30810371, 30810391]),
        (3007, 300701, 5, &[30075441, 30070541]),
        (3025, 302502, 5, &[302541432]),
    ] {
        let hero = HeroBuildInput {
            hero_id,
            rank: 4,
            destiny_stone: stone,
            destiny_rank: 4,
            ex_skill_level: portrait,
            ..Default::default()
        };
        let exchanges = Destiny::exchanges(game, stone, 4);
        let build = Passive::for_build(game, &hero, &[], exchanges.as_ref());
        let trial = Passive::ranked(game, hero_id, 4, portrait, None, Some((stone, 4)));
        assert_eq!(build, trial);
        for &id in expected {
            assert_eq!(
                build.iter().filter(|p| p.skill_id == id).count(),
                1,
                "hero {hero_id} portrait {portrait} passive {id}: {build:?}"
            );
        }
    }
    let before = Passive::ranked(game, 3053, 4, 4, None, Some((305301, 3)));
    assert!(before.iter().any(|p| p.skill_id == 30530190));
    assert!(before.iter().all(|p| p.skill_id != 30530156));
}

#[test]
fn euphoria_adds_the_omitted_harmony_and_afterglow_passives() {
    init_config();
    let game = crate::test_support::game_data();
    for rank in 0..=4 {
        let angel = Passive::ranked(game, 3100, 4, 0, None, Some((310001, rank)));
        let has = |id| angel.iter().any(|p| p.skill_id == id);
        assert_eq!(has(31000301), (1..=3).contains(&rank), "rank {rank}");
        assert_eq!(has(31000321), rank >= 2, "rank {rank}");
        assert_eq!(has(31000421), rank >= 4, "rank {rank}");
        for (hero, stone, extra) in [(3073, 307301, 30730201), (3081, 308101, 30810201)] {
            let passives = Passive::ranked(game, hero, 4, 0, None, Some((stone, rank)));
            assert_eq!(
                passives.iter().filter(|p| p.skill_id == extra).count(),
                usize::from(rank > 0),
                "hero {hero} rank {rank}"
            );
        }
        let kaalaa = Passive::ranked(game, 3070, 4, 0, None, Some((307001, rank)));
        assert_eq!(kaalaa.iter().any(|p| p.skill_id == 307001742), rank >= 2);
        assert_eq!(kaalaa.iter().any(|p| p.skill_id == 307001743), rank >= 3);
        let noire = Passive::ranked(game, 3111, 4, 0, None, Some((311101, rank)));
        assert_eq!(noire.iter().any(|p| p.skill_id == 31110201), rank >= 1);
        assert_eq!(noire.iter().any(|p| p.skill_id == 31110203), rank >= 3);
    }
}

#[test]
fn five_and_six_star_psychubes_register_every_configured_refinement() {
    let game = crate::test_support::game_data();
    let mut checked = 0;
    for equip in game
        .equip
        .iter()
        .filter(|equip| matches!(equip.rare, 4 | 5) && equip.id < 10000)
    {
        for row in game
            .equip_skill
            .iter()
            .filter(|row| row.id == equip.skill_type && (row.skill != 0 || row.skill2 != 0))
        {
            let passives = Passive::psychube_from(game, equip.id, Some(row.skill_lv));
            for skill_id in [row.skill, row.skill2].into_iter().filter(|id| *id != 0) {
                assert!(
                    passives.iter().any(|p| p.skill_id == skill_id),
                    "equip {} level {} skill {}",
                    equip.id,
                    row.skill_lv,
                    skill_id
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 570);
}

#[test]
fn selected_build_uses_requested_psychube_and_destiny_levels() {
    init_config();
    let passives = Passive::for_config(3086, Some((1527, 4)), Some((308601, 3)));
    assert_eq!(
        passives,
        Passive::configured(
            crate::test_support::game_data(),
            3086,
            Some((1527, 4)),
            Some((308601, 3)),
        )
    );

    assert!(passives.iter().any(|passive| {
        passive.skill_id == 432714
            && passive.source.kind == PassiveSourceKind::Psychube
            && passive.source.rank == 4
    }));
}

#[test]
fn owned_sentinel_upgrades_the_separate_insight_passive_at_portrait_two() {
    let game = crate::test_support::game_data();
    for portrait in 0..=5 {
        let passives = Passive::for_build(
            game,
            &HeroBuildInput {
                hero_id: 3126,
                rank: 4,
                level: 180,
                ex_skill_level: portrait,
                ..Default::default()
            },
            &[],
            None,
        );
        let monitor = if portrait < 2 { 31260191 } else { 31260192 };
        let blessing = match portrait {
            0 => 31260141,
            5 => 31260142,
            _ => 31260143,
        };
        assert_eq!(
            passives
                .iter()
                .filter_map(|passive| {
                    matches!(passive.skill_id, 31260191 | 31260192).then_some(passive.skill_id)
                })
                .collect::<Vec<_>>(),
            [monitor]
        );
        assert!(passives.iter().any(|passive| passive.skill_id == blessing));
    }
}

#[test]
fn owned_insight_roots_are_filtered_before_portrait_upgrades() {
    let game = crate::test_support::game_data();
    for (rank, level, portrait, insight_three) in [
        (3, 71, 5, None),
        (4, 121, 0, Some(31490191)),
        (4, 121, 5, Some(31492191)),
    ] {
        let passives = Passive::for_build(
            game,
            &HeroBuildInput {
                hero_id: 3149,
                rank,
                level,
                ex_skill_level: portrait,
                ..Default::default()
            },
            &[],
            None,
        );
        assert_eq!(
            passives
                .iter()
                .find(|passive| passive.source.kind == PassiveSourceKind::Insight
                    && passive.source.rank == 3)
                .map(|passive| passive.skill_id),
            insight_three
        );
        for skill_id in [
            if portrait == 0 { 31490171 } else { 31495171 },
            31490181,
            31490161,
        ] {
            assert!(passives.iter().any(|passive| passive.skill_id == skill_id));
        }
    }
}

#[test]
fn joe_destiny_keeps_portrait_upgrades() {
    init_config();
    for (portrait, expected_attack, expected_burn_limit) in [
        (0, 30941141, 30941161),
        (2, 30941142, 30941161),
        (3, 30941142, 30941162),
        (5, 30941143, 30941162),
    ] {
        let passives = Passive::ranked(
            crate::test_support::game_data(),
            3094,
            4,
            portrait,
            None,
            Some((309401, 4)),
        );
        assert!(
            passives.iter().any(|p| p.skill_id == expected_attack),
            "portrait {portrait}: {passives:?}"
        );
        assert!(
            passives.iter().any(|p| p.skill_id == expected_burn_limit),
            "portrait {portrait}: {passives:?}"
        );
    }
}

#[test]
fn semmelweis_destiny_loads_hp_and_bloodtithe_passives_at_the_configured_rank() {
    init_config();
    let game = crate::test_support::game_data();
    for rank in 0..=4 {
        let selected = (308801, rank);
        let hero = HeroBuildInput {
            hero_id: 3088,
            rank: 4,
            destiny_stone: selected.0,
            destiny_rank: rank,
            ex_skill_level: 5,
            ..Default::default()
        };
        let exchanges = Destiny::exchanges(game, selected.0, rank);
        for skills in [
            Passive::for_build(game, &hero, &[], exchanges.as_ref()),
            Passive::ranked(game, 3088, 4, 5, None, Some(selected)),
        ] {
            for (unlock, skill) in [(1, 308801911), (1, 308801921), (3, 308802111)] {
                assert_eq!(
                    skills
                        .iter()
                        .filter(|passive| passive.skill_id == skill)
                        .count(),
                    usize::from(rank >= unlock),
                    "rank {rank}, passive {skill}"
                );
            }
        }
    }
}

#[test]
fn melania_destiny_adds_passives_at_the_correct_levels() {
    init_config();
    let game = crate::test_support::game_data();
    for (rank, extra, bank) in [
        (0, false, false),
        (1, true, false),
        (2, true, false),
        (3, true, false),
        (4, true, true),
    ] {
        let hero = HeroBuildInput {
            hero_id: 3062,
            rank: 4,
            level: 180,
            ex_skill_level: 5,
            destiny_stone: 306201,
            destiny_rank: rank,
            ..Default::default()
        };
        let destiny = Destiny::exchanges(game, hero.destiny_stone, hero.destiny_rank);
        let build = Passive::for_build(game, &hero, &[], destiny.as_ref());
        let trial = Passive::ranked(game, 3062, 4, 5, None, Some((306201, rank)));
        for passives in [&build, &trial] {
            assert_eq!(
                passives.iter().any(|p| p.skill_id == 30620144),
                extra,
                "rank {rank}: {passives:?}"
            );
            assert_eq!(
                passives.iter().any(|p| p.skill_id == 30620147),
                bank,
                "rank {rank}: {passives:?}"
            );
            if rank >= 2 {
                assert!(passives.iter().any(|p| p.skill_id == 30620145));
                assert!(passives.iter().any(|p| p.skill_id == 30620146));
            }
        }
    }
}

#[test]
fn liang_destiny_registers_nuo_dance_and_matching_counter_for_each_rank_and_portrait() {
    init_config();
    let game = crate::test_support::game_data();
    for (portrait, suffix) in [(0, 1), (1, 2), (2, 3), (3, 3), (4, 4), (5, 5)] {
        for rank in 0..=4 {
            let passives = Passive::ranked(game, 3110, 4, portrait, None, Some((311001, rank)));
            let has = |id| passives.iter().any(|passive| passive.skill_id == id);
            assert_eq!(
                has(31100201),
                (1..=3).contains(&rank),
                "rank {rank} portrait {portrait}"
            );
            assert_eq!(has(31100511), rank == 4, "rank {rank} portrait {portrait}");
            if rank == 3 {
                assert!(
                    has(31100500 + suffix),
                    "rank {rank} portrait {portrait}: {passives:?}"
                );
                assert!(!has(31100260 + suffix));
            }
            if rank == 4 {
                assert!(
                    has(31100550 + suffix),
                    "rank {rank} portrait {portrait}: {passives:?}"
                );
            }
        }
    }
}

#[test]
fn bkornblume_destiny_adds_each_passive_at_its_facet_level() {
    init_config();
    for rank in 0..=4 {
        let passives = Passive::ranked(
            crate::test_support::game_data(),
            3020,
            4,
            5,
            None,
            Some((302001, rank)),
        );
        for (required, skill) in [(1, 303020010), (2, 303020011), (3, 303020012)] {
            assert_eq!(
                passives.iter().any(|p| p.skill_id == skill),
                rank >= required,
                "rank {rank} skill {skill}: {passives:?}"
            );
        }
    }
}

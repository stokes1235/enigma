//! Controlled 4.0 hands. Only the inputs are fixed; the real runtime computes
//! all resource changes, follow-ups and damage.
use super::*;
use sonettobuf::{BuffInfo, PowerInfo};
fn arena(party: &[i32], hand: &[i32]) -> Battle {
    scenario(party, hand, false)
}

fn scenario(party: &[i32], hand: &[i32], enemy_attacks: bool) -> Battle {
    crate::test_support::init_config();
    let mut units = vec![];
    for (i, &id) in party.iter().enumerate() {
        let base = id * 10000;
        let uid = 10 + i as i64;
        let mut hero = FightEntityInfo {
            uid: Some(uid),
            model_id: Some(id),
            team_type: Some(1),
            position: Some(i as i32 + 1),
            current_hp: Some(30000),
            level: Some(180),
            career: Some(2),
            attr: Some(HeroAttribute {
                hp: Some(30000),
                attack: Some(2100),
                ..Default::default()
            }),
            ex_point: Some(0),
            ex_point_max: Some(5),
            ex_skill: Some(base + 131),
            skill_group1: vec![base + 111, base + 112, base + 113],
            skill_group2: vec![base + 121, base + 122, base + 123],
            ..Default::default()
        };
        let buff = |bid, x| BuffInfo {
            uid: Some(1000 + 10 * uid + x),
            buff_id: Some(bid),
            from_uid: Some(uid),
            duration: Some(3),
            ..Default::default()
        };
        match id {
            3094 => {
                hero.passive_skill = vec![30940141, 30940151, 30940161];
                hero.buffs.push(BuffInfo {
                    layer: Some(5),
                    count: Some(1),
                    ..buff(4150001, 1)
                });
            }
            3140 => {
                hero.passive_skill = vec![31400161, 31400162];
                hero.ex_skill = Some(31400141);
            }
            3115 => hero.ex_point = Some(3),
            3110 => {
                hero.buffs = vec![
                    buff(31100561, 1),
                    BuffInfo {
                        act_common_params: Some("897#2#1#2".into()),
                        ..buff(31100551, 2)
                    },
                ];
            }
            3108 | 3113 | 3117 | 3141 => {
                hero.passive_skill = vec![base + 141];
                hero.power_infos = vec![PowerInfo {
                    power_id: Some(1),
                    num: Some(4),
                    max: Some(6),
                    ..Default::default()
                }];
            }
            3125 | 3126 | 3107 | 3143 => {
                hero.passive_skill = vec![base + 141];
            }
            3149 => {
                hero.skill_group2 = vec![31490131, 31490132, 31490133];
                hero.ex_skill = Some(31490151);
            }
            _ => {}
        };
        if party.first() == Some(&3125) {
            hero.buffs.push(BuffInfo {
                from_uid: Some(10),
                ..buff(31250151, 3)
            });
        }
        if hand.contains(&hero.ex_skill.unwrap()) {
            hero.ex_point = Some(5)
        }
        units.push(hero);
    }
    let foe = FightEntityInfo {
        uid: Some(-1),
        model_id: Some(1001),
        position: Some(1),
        team_type: Some(2),
        current_hp: Some(30000000),
        attr: Some(HeroAttribute {
            hp: Some(30000000),
            attack: Some(120),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut foes = vec![foe];
    if enemy_attacks {
        foes[0].skill_group1 = vec![102611];
        foes[0].attr.as_mut().unwrap().attack = Some(1800);
        let mut second = foes[0].clone();
        second.uid = Some(-2);
        second.position = Some(2);
        foes.push(second);
    }
    let fight = Fight {
        version: Some(7),
        battle_id: Some(77),
        cur_round: Some(1),
        cur_wave: Some(1),
        max_round: Some(10),
        attacker: Some(FightTeam {
            entitys: units,
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: foes,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut r = runtime(fight);
    r.start_round_with_determinism(determinism::RoundDeterminism::with_seed(407))
        .unwrap();
    let cards = hand
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let actor = id / 10000;
            let uid = party.iter().position(|&x| x == actor).unwrap() as i64 + 10;
            CardInfo {
                uid: Some(uid),
                hero_id: Some(actor),
                skill_id: Some(id),
                temp_card: Some(false),
                energy: Some(if party.contains(&3108) {
                    [0, 3, 2, 1, 0, 1, 0, 0][i]
                } else {
                    0
                }),
                ..Default::default()
            }
        })
        .collect();
    r.managers.card.resync_hand(cards);
    Battle::from_runtime(r)
}

#[test]
fn liang_tracks_actual_regions_followups_and_existing_points() {
    let b = arena(
        &[3110, 3023, 3004, 3066],
        &[
            31100111, 30040111, 30230111, 30660111, 30230121, 30660121, 30040121, 31100121,
        ],
    );
    let plans = b.advise_round();
    assert!(plans.len() >= 2);
    for p in &plans {
        let l = p.metrics.liang.as_ref().unwrap();
        assert_eq!(l.initial, [4, 2]);
        assert_eq!(l.threshold, 6);
        assert_eq!(l.claws.len(), 1);
        assert!(l.claw_damage > 0 && l.claw_damage <= p.damage, "{l:?}");
        let trigger = l
            .colors
            .iter()
            .enumerate()
            .filter(|(_, c)| **c > 0)
            .nth(2)
            .unwrap()
            .0
            + 1;
        assert_eq!(l.triggers, [trigger]);
        let mut red = 4;
        let mut green = 2;
        for c in l.colors.iter().filter(|v| **v > 0).take(3) {
            red += match c {
                2 => 2,
                3 => 1,
                _ => 0,
            };
            green += match c {
                1 => 2,
                3 => 1,
                _ => 0,
            };
        }
        let expected = match red.cmp(&green) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => 2,
        };
        assert_eq!(l.claws[0], expected);
    }
}

#[test]
fn inspiration_compares_resolved_attack_count_and_full_coefficient() {
    let b = arena(
        &[3108, 3113, 3117, 3141],
        &[
            31080111, 31130121, 31410121, 31170121, 31080121, 31130111, 31170111, 31410111,
        ],
    );
    let original = b.reconnect_state();
    let plans = b.advise_round();
    let a = plans[0].metrics.impromptu.unwrap();
    assert_eq!((a.points, a.hits, a.rate, a.total), (3, 5, 2450, 12250));
    assert!(plans.iter().any(|p| {
        p.metrics
            .impromptu
            .is_some_and(|v| v.points == 7 && v.hits == 4 && v.total == 12200)
    }));
    assert_eq!(original, b.reconnect_state());
}

#[test]
fn blood_after_cards_is_distinct_from_income_on_the_enemy_turn() {
    let b = arena(
        &[3125, 3126, 3088, 3023],
        &[
            31250111, 31260121, 30880111, 30230121, 31260111, 31250121, 30880121, 30230111,
        ],
    );
    let plans = b.advise_round();
    assert!(plans.iter().any(|p| {
        p.metrics
            .blood
            .is_some_and(|[a, b, c]| a == 4 && b > a && c > b)
    }));
}

#[test]
fn electric_field_progress_is_measured_after_turn_settlement() {
    let b = arena(
        &[3143, 3107, 3086, 3023],
        &[
            31070111, 31430111, 30860111, 30230121, 31070121, 31430121, 30860121, 30230111,
        ],
    );
    let p = b.advise_round();
    let [before, _, next] = p[0].metrics.electric.unwrap();
    assert_eq!(before.level, 1);
    assert_eq!(before.threshold, 50);
    assert!(next.progress > before.progress || next.level > before.level);
    assert!(
        p.iter()
            .all(|p| !p.link.is_some_and(|(_, _, why)| why == "electric"))
    );
}

#[test]
fn device_costs_are_observed_not_multiplied_by_free_casts() {
    let b = arena(
        &[3144, 3145, 3149, 3156],
        &[
            31440111, 31450111, 31490111, 31560111, 31440121, 31450121, 31490131, 31560121,
        ],
    );
    let plans = b.advise_round();
    assert!(!plans.is_empty());
    for p in &plans {
        let d = p.metrics.device.as_ref().unwrap();
        assert_eq!(d.casts as usize, d.costs.len());
        assert_eq!(d.paid as usize, d.costs.iter().filter(|&&v| v > 0).count());
        assert_eq!(d.spent, d.costs.iter().sum::<i32>());
    }
    assert!(plans.iter().any(|p| {
        p.metrics
            .device
            .as_ref()
            .is_some_and(|d| d.exact && d.damage > 0 && d.left == 0 && d.spent == 4)
    }));
}

#[test]
fn poison_setups_use_the_same_target_and_precede_conversion() {
    let b = arena(
        &[3142, 3098, 3104, 3127],
        &[
            31040121, 30980121, 31420111, 31270111, 31040111, 30980111, 31420121, 31270124,
        ],
    );
    let plans = b.advise_round();
    assert!(
        plans
            .iter()
            .any(|p| p.link.is_some_and(|(a, b, k)| k == "poison_convert"
                && a < b
                && p.steps[a - 1].target == p.steps[b - 1].target))
    );
    assert!(plans.iter().all(|p| p.steps.iter().all(|s| s.uid != 0)));
}

#[test]
fn mixed_pair_works_without_shared_role_tags() {
    let b = arena(
        &[3023, 3004, 3066, 3052],
        &[
            30040111, 30660111, 30230111, 30520111, 30040121, 30660121, 30230121, 30520121,
        ],
    );
    assert!(
        b.advise_round()
            .iter()
            .any(|p| p.link.is_some_and(|(a, b, k)| k == "extra"
                && p.steps[a - 1].uid == 10
                && p.steps[b - 1].uid == 11))
    );
}

#[test]
fn rituals_compare_the_buffed_volley_and_holding_a_ready_ultimate() {
    let b = arena(
        &[3118, 3114, 3072, 3115],
        &[
            31140131, 31180131, 30720131, 31150121, 30720121, 31180121, 31140121, 31150111,
        ],
    );
    let before = b.reconnect_state();
    let plans = b.advise_round();
    let volley = plans
        .iter()
        .find(|p| p.metrics.ritual.is_some_and(|r| r.casts == 3))
        .expect("three actual rituals");
    let burst = volley.metrics.ritual.unwrap();
    assert_eq!(burst.spent, 15);
    assert!(burst.damage > 0 && burst.damage <= volley.damage);
    let pos = |id| {
        volley
            .steps
            .iter()
            .position(|s| s.skill_id == id && s.move_to.is_none())
            .unwrap()
    };
    assert!(pos(31180131) < pos(31140131));
    for p in &plans {
        let r = p.metrics.ritual.unwrap();
        assert_eq!(r.ready, p.next_ultimates.len());
        assert_eq!(r.spent, r.casts * 5);
    }
    assert!(
        plans.iter().any(|p| p
            .metrics
            .ritual
            .is_some_and(|r| r.casts < burst.casts && r.ready >= 1)),
        "{plans:?}"
    );
    assert_eq!(before, b.reconnect_state());
}

#[test]
fn counter_damage_is_an_observed_reaction_not_an_enemy_forecast() {
    let b = scenario(
        &[3052, 3094, 3140, 3023],
        &[
            30520111, 30940111, 31400111, 30230121, 30520121, 30940123, 31400121, 30230111,
        ],
        true,
    );
    let before = b.reconnect_state();
    let plans = b.advise_round();
    assert!(plans.len() >= 2);
    for p in &plans {
        let c = p.metrics.counter.unwrap();
        assert_eq!((c.forecast, c.attacks), (2, 2));
        assert!(c.damage <= p.damage && c.absorbed + c.lost <= p.incoming);
        assert_eq!(c.damage > 0, c.triggered > 0);
    }
    assert!(
        plans.iter().any(|p| p
            .metrics
            .counter
            .is_some_and(|c| c.during >= 2 && c.damage > 0 && c.absorbed == 0 && c.lost == 0)),
        "{plans:?}"
    );
    assert_eq!(before, b.reconnect_state());
}

#[test]
fn settlement_ripostes_are_separate_from_reactions_during_enemy_actions() {
    let b = arena(
        &[3052, 3094, 3140, 3023],
        &[
            30520111, 30940111, 31400111, 30230121, 30520121, 30940121, 31400121, 30230111,
        ],
    );
    let plans = b.advise_round();
    assert!(plans.iter().any(|p| {
        p.metrics
            .counter
            .is_some_and(|c| c.triggered > 0 && c.damage > 0)
    }));
    for p in &plans {
        let c = p.metrics.counter.unwrap();
        assert_eq!(
            (c.forecast, c.attacks, c.during, c.absorbed, c.lost),
            (0, 0, 0, 0, 0)
        );
    }
}

#[test]
fn shields_do_not_invent_an_attack_when_the_enemy_is_idle() {
    let b = arena(
        &[3052, 3094, 3023, 3004],
        &[
            30520111, 30940111, 30230111, 30040111, 30520121, 30940123, 30230121, 30040121,
        ],
    );
    let plans = b.advise_round();
    assert!(!plans.is_empty());
    for p in &plans {
        let c = p.metrics.counter.unwrap();
        assert_eq!(
            (c.attacks, c.triggered, c.damage, c.absorbed, c.lost),
            (0, 0, 0, 0, 0)
        );
    }
}

#[test]
fn ritual_counter_hybrid_keeps_both_statistics_through_the_forecast() {
    let b = scenario(
        &[3052, 3094, 3118, 3072],
        &[
            30520131, 30940123, 31180131, 30720131, 30520121, 30940111, 31180121, 30720121,
        ],
        true,
    );
    let plans = b.advise_round();
    assert!(plans.iter().any(|p| {
        p.metrics.ritual.is_some_and(|r| r.casts > 0)
            && p.metrics
                .counter
                .is_some_and(|c| c.triggered > 0 && c.absorbed > 0 && c.lost == 0)
    }));
    assert!(
        plans
            .iter()
            .flat_map(|p| &p.cycle)
            .any(|p| p.metrics.counter.is_some() && p.metrics.ritual.is_some())
    );
}

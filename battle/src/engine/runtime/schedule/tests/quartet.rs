use super::*;
use crate::engine::{
    entity::{attr::AttrId, builder::EntityBuilder, input::HeroBuildInput},
    event::payload::BattleEvent,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

const HEROES: [i32; 4] = [3092, 3121, 3102, 3157];
const IGOR: i64 = 10;
const MOLDIR: i64 = 11;
const LOPERA: i64 = 12;
const NARCISSUS: i64 = 13;

fn hero(id: i32, position: i32, rank: i32, portrait: i32, destiny: i32) -> FightEntityInfo {
    let mut e = EntityBuilder::new(
        HeroBuildInput {
            uid: i64::from(position + 9),
            user_id: 1,
            hero_id: id,
            skin: id * 100 + 1,
            level: [0, 30, 70, 120, 180][rank as usize],
            rank,
            ex_skill_level: portrait,
            destiny_rank: destiny,
            destiny_stone: if destiny > 0 { id * 100 + 1 } else { 0 },
            ..Default::default()
        },
        position,
        1,
        false,
    )
    .build()
    .unwrap();
    let attr = HeroAttribute {
        hp: Some(1_000_000),
        attack: Some(1_000),
        ..Default::default()
    };
    e.attr = Some(attr);
    e.base_attr = Some(attr);
    e.current_hp = Some(900_000);
    e
}

// Keep stats, hand and initial HP fixed. Cards and Insight skills come
// from the production loadout, including each portrait and facet exchange.
struct Team {
    members: Vec<FightEntityInfo>,
    m: BattleManagers,
    pool: TargetPool,
    cat: SkillEffectCatalog,
    rng: RoundDeterminism,
}

impl Team {
    fn new(p: i32, d: i32) -> Self {
        init_config();
        let members = HEROES
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                hero(
                    id,
                    i as i32 + 1,
                    4,
                    p,
                    if matches!(id, 3121 | 3102) { d } else { 0 },
                )
            })
            .collect();
        Self::start(members)
    }
    fn start(members: Vec<FightEntityInfo>) -> Self {
        let foe = |uid, position| {
            let attr = HeroAttribute {
                hp: Some(2_000_000),
                attack: Some(1_000),
                ..Default::default()
            };
            FightEntityInfo {
                uid: Some(uid),
                model_id: Some(3070),
                team_type: Some(2),
                position: Some(position),
                current_hp: attr.hp,
                attr: Some(attr),
                base_attr: Some(attr),
                skill_group1: vec![30700111, 30700112, 30700113],
                ..Default::default()
            }
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: members.clone(),
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![foe(-1, 1), foe(-2, 2)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut m = BattleManagers::seeded(&fight);
        let cat = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut rng = RoundDeterminism::with_seed(42);
        run_start(
            m.catalog(),
            &mut m,
            &pool,
            &cat,
            &mut rng,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            CardSetup {
                hand: vec![],
                draw_pile: vec![],
                deck_num: 0,
            },
            0,
        )
        .unwrap();
        Self {
            members,
            m,
            pool,
            cat,
            rng,
        }
    }
    fn points(&self) -> [i32; 4] {
        [IGOR, MOLDIR, LOPERA, NARCISSUS].map(|u| self.m.ex_point.get(u))
    }
    fn buff(&self, u: i64, id: i32) -> i32 {
        self.m.buff.buff_id_amount(u, id)
    }
    fn play(&mut self, u: i64, group: i32, index: usize, target: i64) -> DrainResult {
        let e = &self.members[(u - 10) as usize];
        let skill = match group {
            1 => e.skill_group1[index],
            2 => e.skill_group2[index],
            _ => e.ex_skill.unwrap(),
        };
        // Give the actor the cost so each cast can be exercised independently.
        // Igor's ultimate is never queued here. His end-of-round rule pays for it.
        if group == 3 {
            self.m.ex_point.set(u, u, 5, 0);
        }
        self.m
            .execute_card(CardCommand::Setup(CardSetup {
                hand: vec![CardInfo {
                    uid: Some(u),
                    skill_id: Some(skill),
                    ..Default::default()
                }],
                draw_pile: vec![],
                deck_num: 0,
            }))
            .unwrap();
        let result = run_player_action_queue(
            &mut self.m,
            &self.pool,
            &self.cat,
            &mut self.rng,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            [CardPlay {
                origin: CARD_PLAY_ORIGIN,
                hand_index: 0,
                target_uid: Some(target),
                chosen_skill_id: None,
                choice: None,
                recorded_skill: None,
            }],
            1,
            crate::engine::manager::emitter::UID,
        )
        .unwrap();
        crate::engine::packet::timeline::project_for_version(&result.frames, 7).unwrap();
        result
    }
    fn our_end(&mut self) -> DrainResult {
        run_attacker_round_end(
            &mut self.m,
            &self.pool,
            &self.cat,
            &mut self.rng,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
        )
        .unwrap()
    }
    fn end(&mut self) -> DrainResult {
        run_after_ai_round_end(
            &mut self.m,
            &self.pool,
            &self.cat,
            &mut self.rng,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
        )
        .unwrap()
    }
}

fn actions(r: &DrainResult, skill: i32) -> Vec<(i64, i32)> {
    r.events
        .iter()
        .filter_map(|e| match e {
            BattleEvent::AllyAction(a) if a.skill_id == skill => {
                Some((a.target_uid, a.moxie_spent))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn moldir_ceremonious_grants_one_per_four_readiness_and_expires_on_attack() {
    for (p, d, base, extra) in [(0, 0, 6, 0), (4, 2, 8, 0), (0, 3, 6, 3), (5, 4, 8, 3)] {
        let mut t = Team::new(p, d);
        t.play(MOLDIR, 3, 0, -1);
        assert_eq!(t.buff(MOLDIR, 31210125), 15);
        for u in 10..=13 {
            assert_eq!(t.buff(u, 31210133), base + extra, "P{p} D{d} uid={u}");
        }
        t.play(NARCISSUS, 3, 0, NARCISSUS);
        assert_eq!(t.buff(NARCISSUS, 31210133), base + extra);
        t.play(IGOR, 1, 0, -1);
        assert_eq!(t.buff(IGOR, 31210133), base + extra);
        t.m.ex_point.set(IGOR, IGOR, 8, 0);
        t.our_end();
        assert_eq!(
            t.buff(IGOR, 31210133),
            0,
            "the completed attack spends all stacks"
        );
        assert_eq!(t.buff(LOPERA, 31210133), base + extra);
    }
}

#[test]
fn moldir_readiness_current_turn_spend_and_shared_bonuses() {
    let mut t = Team::new(5, 4);
    t.play(NARCISSUS, 3, 0, NARCISSUS);
    t.play(LOPERA, 3, 0, LOPERA);
    t.play(MOLDIR, 3, 0, -1);
    assert_eq!(t.points(), [12, 1, 1, 0]);
    assert_eq!(t.buff(MOLDIR, 31210125), 25);
    assert_eq!(t.buff(IGOR, 31210133), 14);
    for enemy in [-1, -2] {
        assert_eq!(t.buff(enemy, 30920112), 27);
    }
    let r = t.our_end();
    assert_eq!(actions(&r, 30920156).len(), 2);
    assert_eq!(t.m.ex_point.round_ultimate_spend(1), 27);
    assert_eq!(t.buff(MOLDIR, 31210125), 37);
    assert_eq!(t.buff(IGOR, 31210133), 0);
    t.end();
    run_round_start_split(
        &mut t.m,
        &t.pool,
        &t.cat,
        &mut t.rng,
        TargetContext {
            current_round: 2,
            ..Default::default()
        },
        1,
    )
    .unwrap();
    assert_eq!(t.m.ex_point.round_ultimate_spend(1), 0);
    for u in 10..=13 {
        assert!(t.m.buff.has_buff_id(u, 312101442));
        assert!(t.m.buff.has_buff_id(u, 312101452));
    }
}

#[test]
fn igor_and_narcissus_store_overflow_only_once() {
    let mut t = Team::new(5, 4);
    t.m.ex_point.set(IGOR, IGOR, 12, 0);
    t.play(IGOR, 1, 0, -2);
    let stored = |t: &Team| {
        t.m.buff
            .active_for(IGOR)
            .filter_map(|b| {
                b.act_common_params
                    .as_ref()?
                    .strip_prefix("806#")?
                    .parse::<i32>()
                    .ok()
            })
            .sum::<i32>()
    };
    assert_eq!(stored(&t), 2);
    let r = t.our_end();
    assert_eq!(actions(&r, 30920156), vec![(-2, 6), (-2, 6)]);
    assert_eq!(t.points()[0], 4);
    run_post_action_refill_settlement(
        &mut t.m,
        &t.pool,
        &t.cat,
        &mut t.rng,
        TargetContext::default(),
    )
    .unwrap();
    assert_eq!(t.points()[0], 6);
    assert_eq!(stored(&t), 0);
}

#[test]
fn lopera_second_euphoria_enhances_bulls_eye_at_every_portrait() {
    for (p, shot) in [
        (0, 310201411),
        (2, 310201421),
        (4, 310201431),
        (5, 310201431),
    ] {
        let mut t = Team::new(p, 2);
        t.play(LOPERA, 2, 0, LOPERA);
        assert_eq!(t.buff(LOPERA, 31020111), if p < 2 { 5 } else { 6 });
        let r = t.our_end();
        let hits = r
            .events
            .iter()
            .filter_map(|e| match e {
                BattleEvent::Hit(h) if h.skill_id == shot => Some(h.amount),
                _ => None,
            })
            .collect::<Vec<_>>();
        // 15% Insight + 50% Igor alongside Lopera's base 130% critical multiplier.
        assert_eq!(
            hits,
            vec![if p < 4 { 3510 } else { 5850 }],
            "P{p} should use {shot}"
        );
    }
}

#[test]
fn igor_arsenal_lock_on_and_last_target_work_from_the_live_kit() {
    for p in 0..=5 {
        let mut t = Team::new(p, 0);
        let shrapnel = [30920102, 30920110, 30920111, 30920111, 30920112, 30920112][p as usize];
        let war = if p < 2 { 30920101 } else { 30920121 };
        let types = if p < 3 { 2 } else { 3 };
        t.play(IGOR, 1, 0, -1);
        t.play(IGOR, 1, 0, -2);
        assert_eq!(t.buff(-1, shrapnel), if p < 4 { 10 } else { 13 });
        assert_eq!(t.buff(-2, shrapnel), if p < 4 { 10 } else { 13 });
        assert_eq!(t.buff(-1, 30920103), 0, "Lock On must move");
        assert_eq!(t.buff(-2, 30920103), 1);
        t.play(IGOR, 2, 1, IGOR);
        assert_eq!(t.buff(IGOR, war), types);
        assert_eq!(
            (30920151..=30920156)
                .filter(|id| t.buff(IGOR, *id) == 5)
                .count(),
            types as usize
        );
        t.m.ex_point.set(IGOR, IGOR, 12, 0);
        let r = t.our_end();
        let cost = if p == 5 { 6 } else { 8 };
        assert_eq!(
            actions(&r, 30920151 + p),
            vec![(-2, cost); 12 / cost as usize]
        );
        assert_eq!(t.buff(IGOR, war), 0);
        assert_eq!(t.buff(-1, shrapnel) + t.buff(-2, shrapnel), 0);
    }
}

#[test]
fn lopera_grants_igor_ritual_bullets_and_burns_before_attacking() {
    for p in [0, 5] {
        let mut t = Team::new(p, 4);
        let (spell, ritual) = if p == 5 {
            (31020118, 31020119)
        } else {
            (31020112, 31020113)
        };
        t.play(LOPERA, 3, 0, LOPERA);
        assert_eq!(t.buff(IGOR, ritual), 1);
        assert_eq!(t.buff(MOLDIR, ritual), 1);
        assert_eq!(t.buff(NARCISSUS, spell), 1);
        t.play(LOPERA, 2, 0, LOPERA);
        let result = t.play(LOPERA, 1, 0, -1);
        assert_eq!(t.buff(IGOR, spell), 1);
        assert_eq!(t.buff(NARCISSUS, ritual), 1);
        assert_eq!(t.buff(-1, 4150001), 9);
        assert!(result.events.iter().any(
            |e| matches!(e,BattleEvent::HealResolved(h) if h.source_uid==LOPERA && h.amount>0)
        ));
    }
}

#[test]
fn narcissus_ripple_heal_force_field_and_oracle_follow_actual_payment() {
    for p in 0..=5 {
        let mut t = Team::new(p, 0);
        let base = if p == 0 {
            300
        } else if p < 5 {
            400
        } else {
            500
        };
        let unit = if p == 0 {
            15
        } else if p < 5 {
            20
        } else {
            25
        };
        let heal = if p < 2 { 1100 } else { 1650 };
        let rate = if p < 3 { 20 } else { 30 };
        let ripple = [31570001, 31570001, 31572001, 31573001, 31573001, 31575001][p as usize];
        let balance = |t: &Team| {
            t.m.buff
                .active_for(IGOR)
                .find(|b| b.buff_id == Some(ripple))
                .unwrap()
                .act_info[0]
                .param[0]
        };
        let team_heals = |r: &DrainResult| {
            r.events
                .iter()
                .filter_map(|e| match e {
                    BattleEvent::HealResolved(h)
                        if h.source_uid == NARCISSUS && h.target_uid == IGOR =>
                    {
                        Some(h.amount)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(t.points(), [4, 0, 3, if p == 0 { 4 } else { 5 }]);
        let cast = t.play(NARCISSUS, 3, 0, NARCISSUS);
        assert_eq!(team_heals(&cast), [heal]);
        assert_eq!(balance(&t), heal * rate / 100);
        assert_eq!(t.m.origin_attribute(IGOR, AttrId::UltimateMight), base);
        let ally = t.play(MOLDIR, 3, 0, -1);
        assert_eq!(team_heals(&ally), [heal]);
        assert_eq!(balance(&t), 2 * heal * rate / 100);
        t.play(IGOR, 1, 0, -2);
        assert_eq!(
            t.m.origin_attribute(IGOR, AttrId::UltimateMight),
            base + 5 * unit
        );
        t.m.ex_point.set(IGOR, IGOR, 0, 0);
        t.our_end();
        assert_eq!(t.buff(NARCISSUS, 31570003), 2);
        let end = t.end();
        let extra = if p >= 4 { 31574114 } else { 31570114 };
        assert_eq!(actions(&end, extra).len(), 1);
        assert_eq!(
            team_heals(&end),
            [heal / 5],
            "a free ultimate heals for one point"
        );
        assert_eq!(t.m.ex_point.round_ultimate_spend(1), 10);
        assert_eq!(t.buff(NARCISSUS, 31570003), 1);
        let stacks = if p >= 4 { 31574010 } else { 31570010 };
        assert_eq!(t.buff(-1, stacks) + t.buff(-2, stacks), 6);
    }
}

#[test]
fn narcissus_direct_heal_gets_bonus_ripple_and_tidal_tempo_counts_spent_moxie() {
    for (p, heal, ripple, rate) in [
        (0, 1760, 31570001, 40),
        (3, 1760, 31573001, 50),
        (5, 2200, 31575001, 50),
    ] {
        let mut t = Team::new(p, 0);
        t.play(NARCISSUS, 2, 0, IGOR);
        let b =
            t.m.buff
                .active_for(IGOR)
                .find(|b| b.buff_id == Some(ripple))
                .unwrap();
        assert_eq!(b.act_info[0].param[0], heal * rate / 100);
        t.play(NARCISSUS, 1, 0, -1);
        t.play(MOLDIR, 3, 0, -2);
        t.m.ex_point.set(IGOR, IGOR, 0, 0);
        t.our_end();
        let before = [-1, -2].map(|u| t.m.hp.current(u));
        t.end();
        assert_eq!(
            before[0] - t.m.hp.current(-1),
            if p == 5 { 2250 } else { 1500 }
        );
        assert_eq!(before[1], t.m.hp.current(-2));
    }
}

#[test]
fn real_team_under_attack_consumes_one_oracle_and_ripostes_once() {
    let mut t = Team::new(5, 4);
    t.play(NARCISSUS, 3, 0, NARCISSUS);
    t.play(MOLDIR, 2, 0, MOLDIR);
    t.m.ex_point.set(IGOR, IGOR, 0, 0);
    t.our_end();
    let attack = |t: &mut Team| {
        let mut a = SkillInvocation::from(SkillRequest {
            source_uid: -1,
            skill_id: 30700111,
        });
        a.mode = SkillExecutionMode::Active;
        a.target = SkillTarget::Explicit(IGOR);
        drain::run_action(
            &mut t.m,
            &t.pool,
            &t.cat,
            &mut t.rng,
            TargetContext::default(),
            [],
            a,
        )
        .unwrap()
    };
    for n in 0..2 {
        let r = attack(&mut t);
        assert_eq!(actions(&r, 312191143).len(), 1 - n);
        assert_eq!(actions(&r, 31574124).len(), 1);
        assert_eq!(t.buff(NARCISSUS, 31570003), 1 - n as i32);
        assert_eq!(t.points()[1], 3);
    }
}

#[test]
fn igor_requires_beast_teammates_for_shrapnel_and_links() {
    init_config();
    for (count, layers) in [(0, 5), (1, 8), (2, 10), (3, 10)] {
        let mut t = Team::start(
            HEROES
                .into_iter()
                .take(count + 1)
                .enumerate()
                .map(|(i, h)| hero(h, i as i32 + 1, 4, 0, 0))
                .collect(),
        );
        assert_eq!(t.m.ex_point.maximum(IGOR), Some(12));
        assert_eq!(t.points()[0], 2 + count.min(2) as i32);
        assert_eq!(t.m.buff.has_buff_id(LOPERA, 30920212), count >= 2);
        assert_eq!(t.m.buff.has_buff_id(IGOR, 30920222), count >= 1);
        t.play(IGOR, 1, 0, -1);
        assert_eq!(t.buff(-1, 30920102), layers, "{count} other Beast allies");
    }
}

#[test]
fn lopera_arsenal_scales_by_distinct_bullets_for_igor() {
    let damage = |d| {
        let mut t = Team::new(5, d);
        t.play(LOPERA, 3, 0, LOPERA);
        // One Ritual Bullet and three different types from Igor's Arsenal.
        t.play(IGOR, 2, 0, IGOR);
        assert_eq!(t.buff(IGOR, 30920121), 4);
        let hits = t.play(IGOR, 1, 0, -1);
        hits.events
            .iter()
            .find_map(|e| match e {
                BattleEvent::Hit(h) if h.target_uid == -1 && h.skill_id == 30920161 => {
                    Some(h.amount)
                }
                _ => None,
            })
            .unwrap()
    };
    let plain = damage(3);
    let boosted = damage(4);
    // Four types add 20% to both the damage and incantation multipliers.
    assert!(
        (boosted * 100 - plain * 144).abs() <= 200,
        "{plain} -> {boosted}"
    );
}

#[test]
fn portrait_and_destiny_matrix() {
    init_config();
    let mut checked = 0;
    for rank in 1..=4 {
        for p in 0..=5 {
            for h in HEROES {
                let max = if h == 3121 || h == 3102 { 4 } else { 0 };
                for d in 0..=max {
                    let e = hero(h, 1, rank, p, d);
                    let j = p as usize;
                    let (first, second, ult, mut passives) = match h {
                        3092 => (
                            [30920131, 30920134, 30920137, 30920137, 30920161, 30920161][j],
                            [30920141, 30920141, 30920144, 30920147, 30920147, 30920147][j],
                            30920151 + p,
                            vec![
                                [30920101, 30920102, 30920103, 30920103, 30920104, 30920104][j],
                                30920111,
                                30920121,
                                30920001 + p,
                            ],
                        ),
                        3121 => {
                            let a = if p > 0 { 31210114 } else { 31210111 };
                            let b = [31210121, 31210124, 31210124, 31210124, 31210151, 31210154][j];
                            let c = [31210131, 31210131, 31210131, 31210131, 31210134, 31210136][j];
                            let one = if p >= 2 { 31210145 } else { 31210141 };
                            (
                                if d >= 3 { a * 10 + 3 } else { a },
                                if d >= 3 { b * 10 + d } else { b },
                                if d >= 3 { c * 10 + 3 } else { c },
                                vec![
                                    if d > 0 { one * 10 + d.min(2) } else { one },
                                    31210142,
                                    if p >= 3 { 31210146 } else { 31210143 },
                                ],
                            )
                        }
                        3102 => {
                            let a = if p >= 5 { 31020114 } else { 31020111 };
                            let b = if p >= 4 {
                                31020127
                            } else if p >= 2 {
                                31020124
                            } else {
                                31020121
                            };
                            let c = if p >= 3 {
                                31020133
                            } else if p >= 1 {
                                31020132
                            } else {
                                31020131
                            };
                            (
                                if d >= 2 { a * 10 + 1 } else { a },
                                if d >= 2 { b * 10 + 1 } else { b },
                                if d == 0 {
                                    c
                                } else {
                                    c * 10 + [0, 1, 1, 61, 31][d as usize]
                                },
                                vec![31020151, 31020152, 31020153],
                            )
                        }
                        _ => (
                            if p >= 4 { 31574111 } else { 31570111 },
                            [31570121, 31571121, 31571121, 31573121, 31574121, 31575121][j],
                            [31570131, 31571131, 31571131, 31571131, 31571131, 31575131][j],
                            vec![
                                [31570141, 31571141, 31572141, 31572141, 31574141, 31575141][j],
                                31570142,
                                [31570143, 31571143, 31571143, 31571143, 31571143, 31575143][j],
                                [31570140, 31570140, 31572140, 31573140, 31574140, 31575140][j],
                            ],
                        ),
                    };
                    // Exchanged cards put the rank in the tens digit.
                    let group = |id: i32| {
                        let step = if id >= 100_000_000 { 10 } else { 1 };
                        [id, id + step, id + 2 * step]
                    };
                    assert_eq!(e.skill_group1, group(first), "{h} P{p} rank{rank} d{d}");
                    assert_eq!(e.skill_group2, group(second), "{h} P{p} rank{rank} d{d}");
                    assert_eq!(e.ex_skill, Some(ult), "{h} P{p} rank{rank} d{d}");
                    if rank < 4 {
                        passives.drain(rank as usize - 1..3);
                    }
                    assert_eq!(
                        e.passive_skill, passives,
                        "passives {h} P{p} rank{rank} d{d}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 288);
}

#[test]
fn play_each_card_rank_in_the_same_team_at_each_portrait_and_facet() {
    let mut count = 0;
    for p in 0..=5 {
        for d in 0..=4 {
            for rank in 0..=2 {
                let mut t = Team::new(p, d);
                for (u, g, target) in [
                    (13, 1, -1),
                    (13, 2, 10),
                    (13, 3, 13),
                    (12, 2, 12),
                    (12, 1, -1),
                    (12, 3, 12),
                    (11, 1, -2),
                    (11, 2, 11),
                    (11, 3, -2),
                    (10, 2, 10),
                    (10, 1, -1),
                ] {
                    let r = t.play(u, g, rank, target);
                    let e = &t.members[(u - 10) as usize];
                    let id = match g {
                        1 => e.skill_group1[rank],
                        2 => e.skill_group2[rank],
                        _ => e.ex_skill.unwrap(),
                    };
                    assert_eq!(actions(&r, id).len(), 1, "P{p} D{d} skill={id}");
                    count += 1;
                }
                t.m.ex_point.set(10, 10, 12, 0);
                let r = t.our_end();
                assert_eq!(actions(&r, 30920151 + p).len(), if p == 5 { 2 } else { 1 });
                count += 1;
                t.end();
            }
        }
    }
    assert_eq!(count, 1080);
}

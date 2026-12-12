use super::*;
use crate::engine::{
    entity::{attr::AttrId, builder::EntityBuilder, input::HeroBuildInput},
    mechanic::card::CardMechanic,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

struct Arena {
    hero: FightEntityInfo,
    managers: BattleManagers,
    pool: TargetPool,
    catalog: SkillEffectCatalog,
    rng: RoundDeterminism,
}

impl Arena {
    fn new(rank: i32, moxie: i32, insight: bool) -> Self {
        init_config();
        let mut hero = EntityBuilder::new(
            HeroBuildInput {
                uid: 10,
                user_id: 1,
                hero_id: 3032,
                skin: 303201,
                level: 180,
                rank: 4,
                ex_skill_level: 5,
                destiny_stone: 303201,
                destiny_rank: rank,
                ..Default::default()
            },
            1,
            1,
            false,
        )
        .build()
        .unwrap();
        let attrs = HeroAttribute {
            hp: Some(1_000_000),
            attack: Some(1_000),
            ..Default::default()
        };
        hero.attr = Some(attrs);
        hero.base_attr = Some(attrs);
        hero.current_hp = attrs.hp;
        if !insight {
            hero.passive_skill.retain(|id| *id != 30320141);
        }
        let enemies = (1..=2)
            .map(|i| FightEntityInfo {
                uid: Some(-i),
                position: Some(i as i32),
                team_type: Some(2),
                current_hp: attrs.hp,
                attr: Some(attrs),
                base_attr: Some(attrs),
                ..Default::default()
            })
            .collect();
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![hero.clone()],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: enemies,
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        for enemy in [-1, -2] {
            managers
                .attribute
                .add(enemy, AttrId::CriticalResistRate, 2_000);
        }
        let catalog = SkillEffectCatalog::from_fight(config::get(), &fight);
        let mut rng = RoundDeterminism::with_seed(42);
        run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext::default(),
            CardSetup {
                hand: vec![],
                draw_pile: vec![],
                deck_num: 0,
            },
            0,
        )
        .unwrap();
        assert_eq!(
            managers.ex_point.maximum(10),
            Some(if rank > 0 { 10 } else { 5 })
        );
        managers.ex_point.set(10, 10, moxie, 0);
        Self {
            hero,
            managers,
            catalog,
            pool,
            rng,
        }
    }

    fn attack(&mut self, skill: i32) -> [i32; 2] {
        let before = [-1, -2].map(|uid| self.managers.hp.current(uid));
        let mut action: SkillInvocation = SkillRequest {
            source_uid: 10,
            skill_id: skill,
        }
        .into();
        action.mode = SkillExecutionMode::Active;
        action.target = SkillTarget::Explicit(-1);
        drain::run_action(
            &mut self.managers,
            &self.pool,
            &self.catalog,
            &mut self.rng,
            TargetContext::default(),
            [],
            action,
        )
        .unwrap();
        [
            before[0] - self.managers.hp.current(-1),
            before[1] - self.managers.hp.current(-2),
        ]
    }
}

#[test]
fn centurion_euphoria_scales_both_spells_and_spends_once_per_cast() {
    for (rank, group, stars, points, expected_rate, after) in [
        (0, 1, 3, 4, 4500 + 4 * 450, 4),
        (1, 1, 3, 6, 4500 + 6 * 1800, 6),
        (1, 2, 1, 7, 1650 + 7 * 410, 7),
        (2, 1, 1, 6, 1800 + 6 * 720, 7),
        (2, 1, 2, 7, 2700 + 7 * 1080 + 3600, 5),
        (2, 1, 3, 10, 4500 + 10 * 1800 + 6000, 8),
        (2, 2, 1, 7, 1650 + 7 * 410, 7),
        (3, 2, 1, 6, 1650 + 6 * 410, 7),
        (3, 2, 2, 7, 1700 + 7 * 610 + 2700, 6),
        (4, 2, 3, 10, 2500 + 10 * 1010 + 4500, 10),
    ] {
        let mut arena = Arena::new(rank, points, false);
        let skill = if group == 1 {
            &arena.hero.skill_group1
        } else {
            &arena.hero.skill_group2
        }[stars - 1];
        let damage = arena.attack(skill);
        assert_eq!(
            arena.managers.ex_point.get(10),
            after,
            "skill {skill} at {points}"
        );
        assert!(
            (damage[0] - expected_rate).abs() <= 1,
            "skill {skill}: {damage:?}, expected {expected_rate}"
        );
        assert_eq!(damage[1], if group == 2 { damage[0] } else { 0 });
    }
}

#[test]
fn centurion_insight_and_ultimate_might_modify_damage_without_granting_moxie() {
    let damage = |rank, insight, might| {
        let mut arena = Arena::new(rank, 5, insight);
        arena
            .managers
            .attribute
            .add(10, AttrId::UltimateMight, might);
        let damage = arena.attack(arena.hero.skill_group1[0])[0];
        assert_eq!(arena.managers.ex_point.get(10), 5);
        damage
    };
    assert_eq!(damage(0, false, 500), damage(0, false, 0));
    let base = damage(1, false, 0);
    assert!((damage(1, false, 500) * 2 - base * 3).abs() <= 2);
    assert!((damage(1, true, 0) * 10 - base * 13).abs() <= 10);
}

#[test]
fn centurion_feast_keeps_moxie_blocks_ultimates_and_clears_on_expiry() {
    let mut arena = Arena::new(4, 8, true);
    let skill = arena.hero.ex_skill.unwrap();
    let ultimate_ready =
        |a: &Arena| CardMechanic.ultimate_ready(&a.managers, a.pool.entity(10).unwrap());
    assert!(ultimate_ready(&arena));
    let crit_before = [AttrId::CriticalRate, AttrId::CriticalDmg]
        .map(|attr| arena.managers.buff.attribute_delta(10, attr));
    arena
        .managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: vec![CardInfo {
                uid: Some(10),
                skill_id: Some(skill),
                ..Default::default()
            }],
            draw_pile: vec![],
            deck_num: 0,
        }))
        .unwrap();
    run_player_action_queue(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.rng,
        TargetContext::default(),
        [CardPlay {
            origin: CARD_PLAY_ORIGIN,
            hand_index: 0,
            target_uid: Some(-1),
            chosen_skill_id: None,
            choice: None,
            recorded_skill: None,
        }],
        1,
        crate::engine::manager::emitter::UID,
    )
    .unwrap();
    assert!(arena.managers.buff.has_buff_id(10, 30320201));
    let crit_during = [AttrId::CriticalRate, AttrId::CriticalDmg]
        .map(|attr| arena.managers.buff.attribute_delta(10, attr));
    assert_eq!(crit_during, [crit_before[0] + 300, crit_before[1] + 600]);
    for uid in [-1, -2] {
        assert!(arena.managers.buff.has_buff_id(uid, 304));
    }
    assert_eq!(arena.managers.ex_point.get(10), 8);
    assert!(!ultimate_ready(&arena));
    let damage = arena.attack(arena.hero.skill_group2[0]);
    // With eight points the full-portrait spell uses 165% + 8 * 41% + 180%.
    // Insight adds 48% damage and Feast waives only the cost.
    assert!(damage.iter().all(|d| (*d - 9_960).abs() <= 1), "{damage:?}");
    assert_eq!(arena.managers.ex_point.get(10), 8);
    for round in 1..=3 {
        let context = TargetContext {
            current_round: round,
            ..Default::default()
        };
        run_attacker_round_end(
            &mut arena.managers,
            &arena.pool,
            &arena.catalog,
            &mut arena.rng,
            context,
        )
        .unwrap();
        run_after_ai_round_end(
            &mut arena.managers,
            &arena.pool,
            &arena.catalog,
            &mut arena.rng,
            context,
        )
        .unwrap();
        assert_eq!(arena.managers.buff.has_buff_id(10, 30320201), round < 3);
        assert_eq!(
            arena.managers.ex_point.get(10),
            if round < 3 { 8 } else { 0 }
        );
    }
}

use super::*;
use crate::engine::{
    entity::{builder::EntityBuilder, input::HeroBuildInput},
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
    fn new(portrait: i32, destiny_rank: i32) -> Self {
        init_config();
        let mut hero = EntityBuilder::new(
            HeroBuildInput {
                uid: 10,
                user_id: 1,
                hero_id: 3070,
                skin: 307001,
                level: 180,
                rank: 4,
                ex_skill_level: portrait,
                destiny_stone: 307001,
                destiny_rank,
                ..Default::default()
            },
            1,
            1,
            false,
        )
        .build()
        .unwrap();
        let attrs = HeroAttribute {
            attack: Some(1_000),
            hp: Some(1_000_000),
            ..Default::default()
        };
        hero.attr = Some(attrs);
        hero.base_attr = Some(attrs);
        hero.current_hp = attrs.hp;
        let enemy = |uid, position| FightEntityInfo {
            uid: Some(uid),
            position: Some(position),
            team_type: Some(2),
            current_hp: attrs.hp,
            attr: Some(attrs),
            base_attr: Some(attrs),
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![hero.clone()],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![enemy(-1, 1), enemy(-2, 2)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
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
        managers.ex_point.set(10, 10, 5, 0);
        Self {
            hero,
            managers,
            pool,
            catalog,
            rng,
        }
    }

    fn cast(&mut self, skill_id: i32) -> Vec<(i32, i64)> {
        let mut invocation = SkillInvocation::from(SkillRequest {
            source_uid: 10,
            skill_id,
        });
        invocation.mode = SkillExecutionMode::Active;
        invocation.target = SkillTarget::Explicit(-2);
        let result = drain::run_action(
            &mut self.managers,
            &self.pool,
            &self.catalog,
            &mut self.rng,
            TargetContext::default(),
            [],
            invocation,
        )
        .unwrap();
        crate::engine::packet::timeline::project(&result.frames).unwrap();
        result
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit) if hit.source_uid == 10 => {
                    Some((hit.skill_id, hit.target_uid))
                }
                _ => None,
            })
            .collect()
    }
}

#[test]
fn kaalaa_euphoria_counts_evicted_saturn_once_per_cast() {
    for (portrait, rank, expected, planet) in [
        (0, 2, None, 307002111),
        (0, 3, Some(307001822), 307002111),
        (1, 3, Some(307001822), 307002112),
        (3, 3, Some(307001862), 307002113),
        (5, 4, Some(307001862), 307002113),
    ] {
        let mut arena = Arena::new(portrait, rank);
        let attack = arena.hero.skill_group1[1];
        let hits = arena.cast(attack);
        let mut expected_hits = vec![(attack, -2)];
        if let Some(skill_id) = expected {
            expected_hits.push((skill_id, -2));
        }
        assert_eq!(hits, expected_hits, "portrait {portrait}, rank {rank}");
        assert_eq!(
            arena.managers.buff.buff_id_amount(10, planet),
            if portrait == 0 { 3 } else { 4 }
        );
    }
}

#[test]
fn kaalaa_euphoria_ultimate_counts_planets_by_family_and_spends_each_once() {
    let mut arena = Arena::new(5, 4);
    let mars = arena.hero.skill_group2[0];
    arena.cast(mars);
    let hits = arena.cast(arena.hero.ex_skill.unwrap());
    assert_eq!(
        hits.iter().filter(|&&(id, _)| id == 307001872).count(),
        1,
        "{hits:?}"
    );
    assert_eq!(
        hits.iter().filter(|&&(id, _)| id == 307001952).count(),
        2,
        "{hits:?}"
    );
    assert_eq!(arena.managers.buff.buff_id_amount(10, 307001313), 4);
    assert_eq!(
        arena.managers.buff.buff_id_amount(10, 307002613),
        1,
        "{hits:?}"
    );
    let saturn = arena.hero.skill_group1[1];
    assert_eq!(arena.cast(saturn), vec![(saturn, -2)]);
    assert_eq!(arena.managers.buff.buff_id_amount(10, 307001901), 2);
}

#[test]
fn kaalaa_insight_uses_only_the_dominant_planet_for_the_ultimate_follow_up() {
    for (portrait, destiny_rank, follow_up) in [
        (0, 0, 30700182),
        (1, 0, 30700182),
        (3, 0, 30700185),
        (0, 1, 307001821),
        (0, 2, 307001821),
    ] {
        let mut arena = Arena::new(portrait, destiny_rank);
        let saturn = arena.hero.skill_group1[1];
        let mars = arena.hero.skill_group2[0];
        arena.cast(saturn);
        arena.cast(mars);
        let ultimate = arena.hero.ex_skill.unwrap();
        let hits = arena.cast(ultimate);
        assert_eq!(
            hits,
            vec![(ultimate, -2), (follow_up, -2)],
            "portrait {portrait}, rank {destiny_rank}, passives {:?}",
            arena.hero.passive_skill
        );
    }
}

#[test]
fn kaalaa_insight_scales_mars_and_moon_follow_ups_with_portrait() {
    for (portrait, mars_follow_up, moons, enhancement) in [
        (0, 30700193, 2, 5025),
        (2, 30700193, 3, 5026),
        (4, 30700196, 3, 5026),
        (5, 30700196, 4, 5026),
    ] {
        let mut arena = Arena::new(portrait, 0);
        let ultimate = arena.hero.ex_skill.unwrap();
        let mars = arena.hero.skill_group2[2];
        assert_eq!(arena.cast(mars), [(mars, -2), (mars, -1)]);
        assert_eq!(
            arena.cast(ultimate),
            [(ultimate, -2), (mars_follow_up, -2), (mars_follow_up, -1)],
            "portrait {portrait}"
        );
        let moon_id = match portrait {
            0 => 307001311,
            5 => 307001313,
            _ => 307001312,
        };
        assert_eq!(arena.managers.buff.buff_id_amount(10, moon_id), moons);
        arena.managers.ex_point.set(10, 10, 5, 0);
        assert_eq!(arena.cast(ultimate), [(ultimate, -2)]);
        assert!(arena.managers.buff.has_active_buff_id(10, enhancement));
        assert_eq!(arena.managers.buff.buff_id_amount(10, moon_id), moons);
    }
}

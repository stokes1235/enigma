use super::*;
use crate::engine::{
    entity::{builder::EntityBuilder, input::HeroBuildInput},
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

pub(super) struct Arena {
    pub(super) hero: FightEntityInfo,
    pub(super) managers: BattleManagers,
    pub(super) pool: TargetPool,
    pub(super) catalog: SkillEffectCatalog,
    pub(super) random: RoundDeterminism,
}

impl Arena {
    pub(super) fn new(hero_id: i32, portrait: i32, destiny_rank: i32) -> Self {
        Self::with_destiny_stone(hero_id, portrait, hero_id * 100 + 1, destiny_rank)
    }

    pub(super) fn with_destiny_stone(
        hero_id: i32,
        portrait: i32,
        destiny_stone: i32,
        destiny_rank: i32,
    ) -> Self {
        Self::configured(hero_id, portrait, destiny_stone, destiny_rank, |_| {})
    }

    pub(super) fn configured(
        hero_id: i32,
        portrait: i32,
        destiny_stone: i32,
        destiny_rank: i32,
        customize: impl FnOnce(&mut Fight),
    ) -> Self {
        init_config();
        // Lower-rarity heroes have no fourth rank. Asking for a missing row
        // would omit their Insight passives from the test entity.
        let db = config::configs::get();
        let rank = db.character_rank.iter()
            .filter(|row| row.hero_id == hero_id)
            .map(|row| row.rank)
            .max()
            .unwrap_or(4);
        let level = db.character_rank_level_limit(hero_id, rank).unwrap_or(180);
        let mut hero = EntityBuilder::new(
            HeroBuildInput {
                uid: 10,
                user_id: 1,
                hero_id,
                skin: hero_id * 100 + 1,
                level,
                rank,
                ex_skill_level: portrait,
                destiny_stone,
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
            hp: Some(1_000_000),
            attack: Some(1_000),
            ..Default::default()
        };
        hero.attr = Some(attrs);
        hero.base_attr = Some(attrs);
        hero.current_hp = attrs.hp;
        let entity = |uid, team, position| FightEntityInfo {
            uid: Some(uid),
            model_id: Some(3070),
            entity_type: Some(1),
            team_type: Some(team),
            position: Some(position),
            attr: Some(attrs),
            base_attr: Some(attrs),
            current_hp: attrs.hp,
            skill_group1: vec![30700111, 30700112, 30700113],
            skill_group2: vec![30700121, 30700122, 30700123],
            ..Default::default()
        };
        let mut fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![hero.clone(), entity(11, 1, 2)],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![entity(-1, 2, 1), entity(-2, 2, 2)],
                ..Default::default()
            }),
            ..Default::default()
        };
        customize(&mut fight);
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut random,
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
            catalog,
            pool,
            random,
        }
    }

    pub(super) fn cast(&mut self, source_uid: i64, skill_id: i32, target: i64) -> DrainResult {
        let mut skill = SkillInvocation::from(SkillRequest {
            source_uid,
            skill_id,
        });
        skill.mode = SkillExecutionMode::Active;
        skill.target = SkillTarget::Explicit(target);
        let result = drain::run_action(
            &mut self.managers,
            &self.pool,
            &self.catalog,
            &mut self.random,
            TargetContext::default(),
            [],
            skill,
        )
        .unwrap();
        crate::engine::packet::timeline::project(&result.frames).unwrap();
        result
    }
}

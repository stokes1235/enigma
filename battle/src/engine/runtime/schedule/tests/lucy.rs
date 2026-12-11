use super::*;
use crate::engine::{
    entity::{attr::AttrId, builder::EntityBuilder, input::HeroBuildInput},
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn fight_with_lucy(ex_skill_level: i32, destiny_rank: i32) -> Fight {
    let input = HeroBuildInput {
        uid: 10,
        user_id: 1,
        hero_id: 3086,
        skin: 308601,
        level: 180,
        rank: 4,
        ex_skill_level,
        destiny_stone: if destiny_rank > 0 { 308601 } else { 0 },
        destiny_rank,
        ..Default::default()
    };
    let mut lucy = EntityBuilder::new(input, 1, 1, false).build().unwrap();
    let attr = HeroAttribute {
        hp: Some(1_000_000),
        attack: Some(1_000),
        ..Default::default()
    };
    lucy.attr = Some(attr);
    lucy.base_attr = Some(attr);
    lucy.current_hp = Some(1_000_000);
    lucy.ex_point = Some(5);
    lucy.ex_point_max = Some(5);
    Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                lucy,
                FightEntityInfo {
                    uid: Some(20),
                    model_id: Some(1002),
                    position: Some(2),
                    team_type: Some(1),
                    current_hp: Some(1_000_000),
                    attr: Some(attr),
                    skill_group1: vec![102611],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: [-1, -2]
                .into_iter()
                .enumerate()
                .map(|(position, uid)| FightEntityInfo {
                    uid: Some(uid),
                    model_id: Some(1001),
                    position: Some(position as i32 + 1),
                    team_type: Some(2),
                    current_hp: Some(1_000_000),
                    attr: Some(attr),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn lucy_gains_the_configured_iteration_from_ultimate_and_enemy_exit() {
    init_config();
    for (level, destiny, passive, ex_skill, buff, per_layer, exit_layers) in [
        (0, 0, 30860171, 30860131, 30860111, 40, 1),
        (3, 0, 30860174, 30860133, 30860112, 60, 2),
        (5, 0, 30860176, 30860134, 30860113, 80, 2),
        (0, 4, 30865181, 30865231, 30860111, 40, 1),
        (3, 4, 30865184, 30865233, 30860112, 60, 2),
        (5, 4, 30865186, 30865234, 30860113, 80, 2),
    ] {
        let fight = fight_with_lucy(level, destiny);
        let lucy = &fight.attacker.as_ref().unwrap().entitys[0];
        assert!(lucy.passive_skill.contains(&passive), "{lucy:?}");
        assert_eq!(lucy.ex_skill, Some(ex_skill));
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        let mut random = RoundDeterminism::with_seed(42);
        run_start(
            crate::catalog::BattleCatalog::new(config::configs::get()),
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
        let initial_attack = managers.persistent_attribute_delta(10, AttrId::Attack);

        let mut ultimate: SkillInvocation = SkillRequest {
            source_uid: 10,
            skill_id: ex_skill,
        }
        .into();
        ultimate.mode = SkillExecutionMode::Active;
        ultimate.target = SkillTarget::Explicit(-2);
        drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [],
            ultimate,
        )
        .unwrap();
        assert_eq!(
            managers.buff.buff_id_or_type_amount(10, buff),
            1,
            "level {level} ultimate grants one layer"
        );
        assert_eq!(
            managers.persistent_attribute_delta(10, AttrId::Attack) - initial_attack,
            per_layer,
            "level {level} ultimate attack bonus"
        );

        let first_enemy_hp = managers.hp.current(-1);
        assert!(first_enemy_hp > 100);
        managers.hp.lose(-1, first_enemy_hp - 100, 20);
        let mut attack: SkillInvocation = SkillRequest {
            source_uid: 20,
            skill_id: 102611,
        }
        .into();
        attack.mode = SkillExecutionMode::Active;
        attack.target = SkillTarget::Explicit(-1);
        let result = drain::run_action(
            &mut managers,
            &pool,
            &catalog,
            &mut random,
            TargetContext::default(),
            [],
            attack,
        )
        .unwrap();
        assert_eq!(managers.hp.current(-1), 0);
        assert_eq!(
            managers.buff.buff_id_or_type_amount(10, buff),
            1 + exit_layers,
            "level {level} enemy exit grants {exit_layers} layers"
        );
        assert_eq!(
            managers.persistent_attribute_delta(10, AttrId::Attack) - initial_attack,
            per_layer * (1 + exit_layers),
            "level {level} attack bonus"
        );
        crate::engine::packet::timeline::project(&result.frames).unwrap();
    }
}

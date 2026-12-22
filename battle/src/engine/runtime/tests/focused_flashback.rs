use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::{
        action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
        target::{TargetContext, TargetPool},
    },
};

fn focused_runtime(rules: &str) -> BattleRuntime {
    let catalog = crate::catalog::BattleCatalog::new(crate::test_support::game_data());
    let entity = |uid, team, position, attack| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(0),
        team_type: Some(team),
        position: Some(position),
        career: Some(2),
        level: Some(60),
        current_hp: Some(10_000_000),
        attr: Some(sonettobuf::HeroAttribute {
            hp: Some(10_000_000),
            attack: Some(attack),
            defense: Some(0),
            mdefense: Some(0),
            technic: Some(0),
            ..Default::default()
        }),
        skill_group1: vec![30020111, 30020112, 30020113],
        skill_group2: vec![30020121, 30020122, 30020123],
        ..Default::default()
    };
    let mut hero = entity(10, 1, 1, 1000);
    hero.qte_skill_group = Some(315500);
    let mut target = entity(-1, 2, 1, 0);
    target.toughness_value = Some(1);
    target.toughness_point = Some(1);
    let fight = Fight {
        version: Some(7),
        cur_round: Some(1),
        max_round: Some(20),
        attacker: Some(FightTeam {
            entitys: vec![hero, entity(20, 1, 2, 2000)],
            player_entity: Some(crate::engine::entity::builder::EntityBuilder::player(1, 1)),
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![target, entity(-2, 2, 2, 0)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut built = crate::dungeon::BuiltFight::from_rouge_snapshot(fight, 1, vec![], vec![], None);
    built
        .apply_attacker_skill_rules(catalog.game_data(), rules)
        .unwrap();
    let mut runtime = BattleRuntime::new(catalog, built.fight).unwrap();
    runtime.extend_battle_rule_skills(built.battle_rule_skills);
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(42))
        .unwrap();
    runtime
}

fn cast(runtime: &mut BattleRuntime, source: i64, skill_id: i32) {
    let mut invocation: SkillInvocation = SkillRequest {
        source_uid: source,
        skill_id,
    }
    .into();
    invocation.mode = SkillExecutionMode::Active;
    invocation.target = SkillTarget::Explicit(-1);
    let pool = TargetPool::from_fight_with_catalog(runtime.catalog_data.unwrap(), &runtime.fight)
        .runtime_view(&runtime.managers);
    let current_round = runtime.current_round();
    super::super::drain::run_action(
        &mut runtime.managers,
        &pool,
        &runtime.catalog,
        &mut runtime.determinism,
        TargetContext {
            current_round,
            runtime_target_uid: -1,
            ..Default::default()
        },
        [],
        invocation,
    )
    .unwrap();
}

#[test]
fn focus_selected_skills_have_executable_rules() {
    let tables = crate::test_support::game_data();
    let catalog = crate::engine::skill::effect::SkillEffectCatalog::from_roots(
        tables,
        [116400001, 116390009, 116400004, 1163852102],
        [],
    );
    for skill in [116400001, 116390009, 116400004, 1163852102] {
        assert!(
            catalog.issues(skill).is_empty(),
            "{skill}: {:?}",
            catalog.issues(skill)
        );
    }
}

#[test]
fn focus_insight_regeneration_fills_two_points_on_even_rounds_once_per_team() {
    let mut runtime = focused_runtime("6#116400001");
    assert_eq!(runtime.managers.qte.info(1).unwrap().r#type.len(), 0);
    for expected in [2, 2, 4, 4, 6] {
        runtime
            .build_begin_round_from_schedule(&BeginRoundRequest::default())
            .unwrap();
        assert_eq!(
            runtime.managers.qte.info(1).unwrap().r#type,
            vec![2; expected]
        );
    }
}

#[test]
fn focus_sharpness_rewards_highest_attack_twice_for_skill_one_and_converts_at_ten() {
    let mut runtime = focused_runtime("1#116390009|6#1163852102");
    assert!(runtime.managers.buff.has_buff_id(20, 1163852102));
    for layers in [2, 4, 6, 8] {
        cast(&mut runtime, 10, 30020111);
        assert_eq!(runtime.managers.buff.buff_id_amount(20, 1163852101), layers);
        assert_eq!(runtime.managers.buff.buff_id_amount(10, 1163852101), 0);
    }
    cast(&mut runtime, 10, 30020111);
    assert!(runtime.managers.buff.has_buff_id(20, 1163852100));
    assert!(!runtime.managers.buff.has_buff_id(20, 1163852101));
    assert_eq!(
        runtime
            .managers
            .buff
            .attribute_delta(20, AttrId::IncantationMight),
        600
    );
    assert_eq!(
        runtime
            .managers
            .buff
            .attribute_delta(20, AttrId::Penetration),
        200
    );
    cast(&mut runtime, 10, 30020111);
    assert!(!runtime.managers.buff.has_buff_id(20, 1163852101));
}

#[test]
fn focus_break_amplification_only_rewards_the_attacker_that_breaks_toughness() {
    let mut runtime = focused_runtime("1#116400004");
    cast(&mut runtime, 10, 30020111);
    assert_eq!(runtime.managers.toughness.get(-1).unwrap().point, 0);
    assert!(runtime.managers.buff.has_buff_id(10, 116400020));
    assert_eq!(
        runtime.managers.buff.attribute_delta(10, AttrId::DmgBonus),
        300
    );
    assert!(!runtime.managers.buff.has_buff_id(20, 116400020));
    cast(&mut runtime, 20, 30020111);
    assert!(!runtime.managers.buff.has_buff_id(20, 116400020));
}

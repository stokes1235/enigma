use super::*;
use crate::engine::{
    entity::{builder::EntityBuilder, input::HeroBuildInput},
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

fn fight(destiny_rank: i32) -> Fight {
    let attrs = HeroAttribute { hp: Some(1_000_000), attack: Some(1_000), ..Default::default() };
    let mut hero = EntityBuilder::new(HeroBuildInput {
        uid: 10, user_id: 1, hero_id: 3020, skin: 302001, level: 180,
        rank: 4, ex_skill_level: 5, destiny_stone: 302001, destiny_rank,
        ..Default::default()
    }, 1, 1, false).build().unwrap();
    hero.attr = Some(attrs);
    hero.base_attr = Some(attrs);
    hero.current_hp = Some(1_000_000);
    hero.ex_point = Some(0);
    hero.ex_point_max = Some(5);
    let entity = |uid, position, team| FightEntityInfo {
        uid: Some(uid), model_id: Some(3003), position: Some(position), team_type: Some(team),
        current_hp: Some(1_000_000), attr: Some(attrs), base_attr: Some(attrs),
        skill_group1: vec![30030111], ..Default::default()
    };
    Fight {
        version: Some(7),
        attacker: Some(FightTeam { entitys: vec![hero, entity(20, 2, 1)], ..Default::default() }),
        defender: Some(FightTeam { entitys: vec![entity(-1, 1, 2), entity(-2, 2, 2)], ..Default::default() }),
        ..Default::default()
    }
}

#[test]
fn bkornblume_euphoria_round_end_tracks_which_enemy_attacked_her() {
    init_config();
    for enemy_attacks_her in [false, true] {
        let fight = fight(4);
        let hero = &fight.attacker.as_ref().unwrap().entitys[0];
        assert_eq!(hero.ex_skill, Some(303020017));
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        for id in [30200141, 30200143, 303020010, 303020011, 303020012, 303020017] {
            assert!(catalog.issues(id).iter().all(|issue| !issue.reason.is_blocking()),
                "skill {id}: {:?}", catalog.issues(id));
        }
        let mut random = RoundDeterminism::with_seed(42);
        run_start(crate::catalog::BattleCatalog::new(config::configs::get()), &mut managers,
            &pool, &catalog, &mut random, TargetContext::default(),
            CardSetup { hand: vec![], draw_pile: vec![], deck_num: 0 }, 0).unwrap();
        assert_eq!(managers.buff.buff_id_or_type_amount(10, 303020010), 1);
        if enemy_attacks_her {
            let mut action: SkillInvocation = SkillRequest { source_uid: -1, skill_id: 30030111 }.into();
            action.mode = SkillExecutionMode::Active;
            action.target = SkillTarget::Explicit(10);
            drain::run_action(&mut managers, &pool, &catalog, &mut random,
                TargetContext::default(), [], action).unwrap();
        }
        run_attacker_round_end(&mut managers, &pool, &catalog, &mut random, TargetContext::default()).unwrap();
        run_after_ai_round_end(&mut managers, &pool, &catalog, &mut random, TargetContext::default()).unwrap();
        assert_eq!(managers.ex_point.get(10), if enemy_attacks_her { 0 } else { 1 });
        assert_eq!(managers.buff.buff_id_or_type_amount(-1, 304), if enemy_attacks_her { 0 } else { 1 });
        assert_eq!(managers.buff.buff_id_or_type_amount(-2, 304), 1);
    }
}

fn attack_damage(destiny_rank: i32, debuffed: bool) -> i32 {
    let mut fight = fight(destiny_rank);
    if debuffed {
        fight.defender.as_mut().unwrap().entitys[0].buffs.push(BuffInfo {
            uid: Some(91), buff_id: Some(300401), from_uid: Some(10), duration: Some(2),
            ..Default::default()
        });
    }
    let skill_id = fight.attacker.as_ref().unwrap().entitys[0].skill_group1[0];
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(41);
    run_start(crate::catalog::BattleCatalog::new(config::configs::get()), &mut managers,
        &pool, &catalog, &mut random, TargetContext::default(),
        CardSetup { hand: vec![], draw_pile: vec![], deck_num: 0 }, 0).unwrap();
    let mut action: SkillInvocation = SkillRequest { source_uid: 10, skill_id }.into();
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(-1);
    drain::run_action(&mut managers, &pool, &catalog, &mut random, TargetContext::default(), [], action).unwrap();
    1_000_000 - managers.hp.current(-1)
}

#[test]
fn bkornblume_destiny_three_adds_damage_only_against_negative_status() {
    init_config();
    let normal = attack_damage(2, false);
    let no_status_euphoria = attack_damage(3, false);
    let negative = attack_damage(2, true);
    let negative_euphoria = attack_damage(3, true);
    assert!(normal > 0);
    assert_eq!(normal, no_status_euphoria);
    assert!(negative > normal, "ordinary insight and incantation bonus: {normal}/{negative}");
    assert!(negative_euphoria > negative, "euphoria three adds 10%: {negative}/{negative_euphoria}");
}

#[test]
fn bkornblume_debuff_and_destiny_ultimate_apply_their_real_buff_rows() {
    init_config();
    let mut fight = fight(4);
    fight.attacker.as_mut().unwrap().entitys[0].ex_point = Some(5);
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(41);
    run_start(crate::catalog::BattleCatalog::new(config::configs::get()), &mut managers,
        &pool, &catalog, &mut random, TargetContext::default(),
        CardSetup { hand: vec![], draw_pile: vec![], deck_num: 0 }, 0).unwrap();
    let skill = fight.attacker.as_ref().unwrap().entitys[0].skill_group2[0];
    let mut debuff: SkillInvocation = SkillRequest { source_uid: 10, skill_id: skill }.into();
    debuff.mode = SkillExecutionMode::Active;
    debuff.target = SkillTarget::Explicit(-1);
    drain::run_action(&mut managers, &pool, &catalog, &mut random, TargetContext::default(), [], debuff).unwrap();
    for target in [-1, -2] {
        assert!(managers.buff.has_buff_id_or_type(target, 300401));
        assert!(managers.buff.has_buff_id_or_type(target, 300407));
    }
    let mut ultimate: SkillInvocation = SkillRequest { source_uid: 10, skill_id: 303020017 }.into();
    ultimate.mode = SkillExecutionMode::Active;
    ultimate.target = SkillTarget::Explicit(-1);
    drain::run_action(&mut managers, &pool, &catalog, &mut random, TargetContext::default(), [], ultimate).unwrap();
    assert!(managers.hp.current(-1) < 1_000_000);
    assert!(managers.buff.has_buff_id_or_type(-1, 720202));
    assert!(managers.buff.has_buff_id_or_type(-1, 301901));
}

fn incoming_damage(insight_three: bool, enemy_debuffed: bool) -> i32 {
    let mut fight = fight(0);
    let hero = &mut fight.attacker.as_mut().unwrap().entitys[0];
    assert!(hero.passive_skill.contains(&30200143));
    if !insight_three { hero.passive_skill.retain(|skill| *skill != 30200143); }
    if enemy_debuffed {
        fight.defender.as_mut().unwrap().entitys[0].buffs.push(BuffInfo {
            uid: Some(91), buff_id: Some(300401), from_uid: Some(10), duration: Some(2),
            ..Default::default()
        });
    }
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(41);
    run_start(crate::catalog::BattleCatalog::new(config::configs::get()), &mut managers,
        &pool, &catalog, &mut random, TargetContext::default(),
        CardSetup { hand: vec![], draw_pile: vec![], deck_num: 0 }, 0).unwrap();
    let mut action: SkillInvocation = SkillRequest { source_uid: -1, skill_id: 30030111 }.into();
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(10);
    drain::run_action(&mut managers, &pool, &catalog, &mut random, TargetContext::default(), [], action).unwrap();
    1_000_000 - managers.hp.current(10)
}

#[test]
fn bkornblume_insight_three_reduces_damage_from_debuffed_attackers() {
    init_config();
    assert_eq!(incoming_damage(false, false), incoming_damage(true, false));
    let baseline = incoming_damage(false, true);
    let protected = incoming_damage(true, true);
    assert!(baseline > 0 && protected < baseline, "expected insight damage reduction: {baseline}/{protected}");
}

fn ultimate_damage(destiny_rank: i32) -> i32 {
    let mut fight = fight(destiny_rank);
    let hero = &mut fight.attacker.as_mut().unwrap().entitys[0];
    hero.ex_point = Some(5);
    // Isolate penetration from insight/euphoria damage versus debuffed foes.
    hero.passive_skill.retain(|id| !matches!(*id, 30200141 | 303020012));
    let skill_id = hero.ex_skill.unwrap();
    let target = &mut fight.defender.as_mut().unwrap().entitys[0];
    target.attr.as_mut().unwrap().defense = Some(1_000);
    target.base_attr.as_mut().unwrap().defense = Some(1_000);
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(41);
    run_start(crate::catalog::BattleCatalog::new(config::configs::get()), &mut managers,
        &pool, &catalog, &mut random, TargetContext::default(),
        CardSetup { hand: vec![], draw_pile: vec![], deck_num: 0 }, 0).unwrap();
    let mut action: SkillInvocation = SkillRequest { source_uid: 10, skill_id }.into();
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(-1);
    drain::run_action(&mut managers, &pool, &catalog, &mut random, TargetContext::default(), [], action).unwrap();
    1_000_000 - managers.hp.current(-1)
}

#[test]
fn bkornblume_destiny_four_ultimate_penetrates_defense() {
    init_config();
    let regular = ultimate_damage(0);
    let enhanced = ultimate_damage(4);
    assert!(regular > 0 && enhanced > regular, "euphoria ultimate should penetrate defense: {regular}/{enhanced}");
}

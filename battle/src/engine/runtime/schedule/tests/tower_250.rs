use super::*;
use crate::engine::manager::hp::{HpCommand, HpLoss};
use crate::engine::skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget};

#[test]
fn tower_250_mother_consumes_one_revival_per_lethal_hit() {
    init_config();
    let fight = Fight {
        version: Some(7), battle_id: Some(9000303), episode_id: Some(90002501),
        attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(10), team_type: Some(1), position: Some(1), current_hp: Some(100_000),
            attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
            ..Default::default()
        }], ..Default::default() }),
        defender: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(-1), model_id: Some(900030303), team_type: Some(2), position: Some(1),
            current_hp: Some(1_000), attr: Some(HeroAttribute { hp: Some(1_000), ..Default::default() }),
            buffs: vec![BuffInfo { uid: Some(200), buff_id: Some(22301843), from_uid: Some(-1),
                count: Some(2), layer: Some(0), ..Default::default() }],
            ..Default::default()
        }], ..Default::default() }),
        ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(42);
    assert_eq!(managers.buff.buff_id_amount(-1, 22301843), 2);
    for remaining in [1, 0] {
        let result = drain::run(&mut managers, &pool, &catalog, &mut random, TargetContext::default(),
            [RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(HpLoss {
                origin: CARD_PLAY_ORIGIN, source_uid: 10, target_uid: -1,
                amount: 1_000, config_effect: 0, hurt: None,
            }))) ]).unwrap();
        assert_eq!(managers.hp.current(-1), 300, "remaining {remaining}");
        assert_eq!(managers.buff.buff_id_amount(-1, 22301843), remaining);
        fn has_buff_effect(steps: &[sonettobuf::FightStep], effect_type: i32, count: i32) -> bool {
            steps.iter().any(|step| step.act_effect.iter().any(|effect| {
                (effect.effect_type == Some(effect_type)
                    && effect.buff.as_ref().is_some_and(|buff| buff.buff_id == Some(22301843) && buff.count == Some(count)))
                    || effect.fight_step.as_ref().is_some_and(|step| has_buff_effect(std::slice::from_ref(step), effect_type, count))
            }))
        }
        let steps = crate::engine::packet::timeline::project(&result.frames).unwrap();
        let effect_type = if remaining == 0 {
            sonettobuf::effect_type_enum::EffectType::Buffdel
        } else {
            sonettobuf::effect_type_enum::EffectType::Buffupdate
        };
        assert!(has_buff_effect(&steps, effect_type as i32, remaining), "the client receives the updated count");
    }
    drain::run(&mut managers, &pool, &catalog, &mut random, TargetContext::default(),
        [RuleOp::Command(BattleCommand::Hp(HpCommand::Lose(HpLoss {
            origin: CARD_PLAY_ORIGIN, source_uid: 10, target_uid: -1,
            amount: 1_000, config_effect: 0, hurt: None,
        }))) ]).unwrap();
    assert_eq!(managers.hp.current(-1), 0);
}

#[test]
fn tower_250_mother_regains_lingering_at_round_end() {
    init_config();
    for (initial, expected) in [(0, 2), (1, 2), (2, 3)] {
        let fight = Fight {
            version: Some(7), battle_id: Some(9000303),
            attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(10), team_type: Some(1), current_hp: Some(100_000),
                attr: Some(HeroAttribute { hp: Some(100_000), ..Default::default() }), ..Default::default()
            }], ..Default::default() }),
            defender: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(-1), model_id: Some(900030303), team_type: Some(2), position: Some(1),
                current_hp: Some(1_000), passive_skill: vec![22301841],
                attr: Some(HeroAttribute { hp: Some(1_000), ..Default::default() }),
                buffs: if initial > 0 { vec![BuffInfo { uid: Some(200), buff_id: Some(22301843),
                    from_uid: Some(-1), count: Some(initial), ..Default::default() }] } else { vec![] },
                ..Default::default()
            }], ..Default::default() }), ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        run_after_ai_round_end(&mut managers, &pool, &catalog, &mut RoundDeterminism::with_seed(42),
            TargetContext { current_round: 1, ..Default::default() }).unwrap();
        assert_eq!(managers.buff.buff_id_amount(-1, 22301843), expected, "initial {initial}");
    }
}

#[test]
fn tower_250_mother_consumes_revivals_from_real_attacks() {
    init_config();
    let fight = Fight {
        version: Some(7), battle_id: Some(9000303),
        attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(10), model_id: Some(3023), team_type: Some(1), position: Some(1),
            current_hp: Some(100_000), skill_group1: vec![30230111],
            attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(10_000), ..Default::default() }), ..Default::default()
        }], ..Default::default() }),
        defender: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(-1), model_id: Some(900030303), team_type: Some(2), position: Some(1),
            current_hp: Some(1_000), passive_skill: vec![22301841],
            attr: Some(HeroAttribute { hp: Some(1_000), ..Default::default() }),
            buffs: vec![BuffInfo { uid: Some(200), buff_id: Some(22301843), from_uid: Some(-1),
                count: Some(2), ..Default::default() }], ..Default::default()
        }], ..Default::default() }), ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut random = RoundDeterminism::with_seed(42);
    for remaining in [1, 0, -1] {
        let mut attack: SkillInvocation = SkillRequest { source_uid: 10, skill_id: 30230111 }.into();
        attack.mode = SkillExecutionMode::Active;
        attack.target = SkillTarget::Explicit(-1);
        drain::run_action(&mut managers, &pool, &catalog, &mut random, TargetContext::default(), [], attack).unwrap();
        assert_eq!(managers.hp.current(-1), if remaining < 0 { 0 } else { 300 });
        assert_eq!(managers.buff.buff_id_amount(-1, 22301843), remaining.max(0));
    }
}

#[test]
fn tower_250_supporter_ultimate_dispels_and_blocks_boss_revival() {
    use crate::engine::manager::buff::{BuffCommand, BuffGrant};
    init_config();
    let fight = Fight {
        version: Some(7), battle_id: Some(9000303),
        attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(10), team_type: Some(1), position: Some(1), current_hp: Some(100_000),
            attr: Some(HeroAttribute { hp: Some(100_000), ..Default::default() }), ..Default::default()
        }], sp_entitys: vec![FightEntityInfo {
            uid: Some(-6), model_id: Some(900030304), team_type: Some(1), position: Some(5),
            current_hp: Some(100_000), ex_skill: Some(22301931),
            attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }), ..Default::default()
        }], ..Default::default() }),
        defender: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(-1), model_id: Some(900030303), team_type: Some(2), position: Some(1),
            current_hp: Some(100_000), attr: Some(HeroAttribute { hp: Some(100_000), ..Default::default() }),
            buffs: vec![BuffInfo { uid: Some(200), buff_id: Some(22301843), from_uid: Some(-1),
                count: Some(2), ..Default::default() }], ..Default::default()
        }], ..Default::default() }), ..Default::default()
    };
    let pool = TargetPool::from_fight(&fight);
    let mut managers = BattleManagers::seeded(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut action: SkillInvocation = SkillRequest { source_uid: -6, skill_id: 22301931 }.into();
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(-1);
    let mut random = RoundDeterminism::with_seed(42);
    drain::run_action(&mut managers, &pool, &catalog, &mut random, TargetContext::default(), [], action).unwrap();
    assert!(managers.hp.current(-1) < 100_000);
    assert!(managers.buff.has_buff_id(-1, 22301642), "Silver Bullet Corrosion is applied");
    assert_eq!(managers.buff.buff_id_amount(-1, 22301843), 0, "existing Lingering is dispelled");
    drain::run(&mut managers, &pool, &catalog, &mut random, TargetContext::default(),
        [RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
            origin: CARD_PLAY_ORIGIN, source_uid: -1, target_uid: -1, buff_id: 22301843,
            amount: None, occurrences: 1, child_uid_reservations: 0,
        }))) ]).unwrap();
    assert_eq!(managers.buff.buff_id_amount(-1, 22301843), 0, "Lingering cannot reapply while blocked");
}

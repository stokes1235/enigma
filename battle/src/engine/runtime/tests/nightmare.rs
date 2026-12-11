use super::*;
use crate::engine::manager::card::CardCommand;
use sonettobuf::{CardInfo, HeroAttribute};

#[test]
fn three_nightmare_armours_revive_and_all_die_at_end_of_first_turn() {
    crate::test_support::init_config();
    let heroes = (10..13)
        .map(|uid| FightEntityInfo {
            uid: Some(uid),
            model_id: Some(3023),
            team_type: Some(1),
            position: Some(uid as i32 - 9),
            current_hp: Some(1_000),
            attr: Some(HeroAttribute {
                hp: Some(1_000),
                attack: Some(10_000),
                ..Default::default()
            }),
            skill_group1: vec![30230111],
            ..Default::default()
        })
        .collect();
    let armours = (100..103)
        .map(|uid| FightEntityInfo {
            uid: Some(uid),
            team_type: Some(2),
            position: Some(uid as i32 - 99),
            current_hp: Some(100),
            attr: Some(HeroAttribute {
                hp: Some(100),
                ..Default::default()
            }),
            passive_skill: vec![901401041],
            ..Default::default()
        })
        .collect();
    let fight = Fight {
        version: Some(7),
        battle_id: Some(0),
        cur_round: Some(1),
        attacker: Some(FightTeam {
            entitys: heroes,
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: armours,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut battle = runtime(fight);
    battle
        .managers
        .execute_card(CardCommand::Setup(CardSetup {
            hand: (10..13)
                .map(|uid| CardInfo {
                    uid: Some(uid),
                    hero_id: Some(3023),
                    skill_id: Some(30230111),
                    temp_card: Some(false),
                    card_type: Some(0),
                    ..Default::default()
                })
                .collect(),
            draw_pile: Vec::new(),
            deck_num: 0,
        }))
        .unwrap();
    let result = battle
        .build_begin_round_from_schedule(&BeginRoundRequest {
            opers: (100..103)
                .map(|target| BeginRoundOper {
                    oper_type: Some(2),
                    param1: Some(1),
                    to_id: Some(target),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .unwrap();

    fn collect_effects(step: &sonettobuf::FightStep, effects: &mut Vec<(i64, i32, i32)>) {
        for effect in &step.act_effect {
            let buff = effect
                .buff
                .as_ref()
                .and_then(|value| value.buff_id)
                .unwrap_or_default();
            effects.push((
                effect.target_id.unwrap_or_default(),
                effect.effect_type.unwrap_or_default(),
                buff,
            ));
            if let Some(child) = &effect.fight_step {
                collect_effects(child, effects);
            }
        }
    }
    let mut effects = Vec::new();
    for step in &result.fight_step {
        collect_effects(step, &mut effects);
    }
    for uid in 100..103 {
        assert!(
            effects
                .iter()
                .any(|(target, kind, buff)| *target == uid && *kind == 5 && *buff == 901401041),
            "armour {uid} did not revive into nightmare state: {effects:?}"
        );
        assert_eq!(
            battle.managers.hp.current(uid),
            0,
            "armour {uid} must be dead at round end"
        );
        assert!(
            effects.iter().any(|(target, kind, _)| *target == uid
                && (*kind == sonettobuf::effect_type_enum::EffectType::Dead as i32
                    || *kind == sonettobuf::effect_type_enum::EffectType::Kill as i32)),
            "armour {uid} is missing its final death effect: {effects:?}"
        );
    }
    assert_eq!(result.is_finish, Some(true));
}

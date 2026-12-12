use super::*;
use crate::engine::{fight::defender::Defender, manager::card::CardCommand};
use sonettobuf::{CardInfo, HeroAttribute};

#[test]
fn old_answers_sacrifices_the_other_diviner_and_transforms_the_selected_one() {
    crate::test_support::init_config();
    let catalog = crate::catalog::BattleCatalog::new(config::configs::get());
    for (target, expected_model) in [(-1, 801630301), (-2, 801630302)] {
        let defenders = Defender::configured(catalog, 8016303, 0).unwrap();
        assert_eq!(defenders.team.entitys.iter().map(|e| e.model_id.unwrap()).collect::<Vec<_>>(),
            vec![801630303, 801630304]);
        let fight = Fight {
            battle_id: Some(8016303), version: Some(7), cur_round: Some(1),
            attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
                uid: Some(10), model_id: Some(3023), position: Some(1), team_type: Some(1),
                current_hp: Some(10_000),
                attr: Some(HeroAttribute { hp: Some(10_000), attack: Some(1_000_000), ..Default::default() }),
                skill_group1: vec![30230111], ..Default::default()
            }], ..Default::default() }),
            defender: Some(defenders.team), ..Default::default()
        };
        let mut battle = runtime(fight);
        battle.managers.execute_card(CardCommand::Setup(CardSetup {
            hand: vec![CardInfo { uid: Some(10), skill_id: Some(30230111), ..Default::default() }],
            draw_pile: Vec::new(), deck_num: 0,
        })).unwrap();
        let round = battle.build_begin_round_from_schedule(&BeginRoundRequest {
            opers: vec![BeginRoundOper { oper_type: Some(2), param1: Some(1),
                to_id: Some(target), ..Default::default() }],
            ..Default::default()
        }).unwrap_or_else(|error| panic!("branch {target} failed: {error}"));
        assert_eq!(battle.managers.entity.model_id(target), Some(expected_model),
            "the chosen diviner must become the corresponding boss");
        assert!(battle.managers.hp.current(target) > 0, "transformed boss must be alive");
        let other = if target == -1 { -2 } else { -1 };
        assert_eq!(battle.managers.hp.current(other), 0, "other diviner is sacrificed");
        assert!(!matches!(battle.managers.entity.model_id(other), Some(801630301 | 801630302)),
            "sacrificing the other diviner must not summon a second boss");
        assert_eq!(round.is_finish, Some(false), "the boss fight must continue");
    }
}

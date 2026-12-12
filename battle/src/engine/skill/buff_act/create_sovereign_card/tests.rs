use sonettobuf::{BuffInfo, Fight, FightEntityInfo, FightTeam};

use super::*;
use crate::engine::{
    manager::BattleManagers,
    runtime::{
        determinism::RoundDeterminism,
        drain::{self, ReactionLane},
    },
    skill::{
        effect::SkillEffectCatalog,
        target::{TargetContext, TargetPool},
    },
};

#[test]
fn generation_spends_at_most_four_and_charges_the_lowest_levels() {
    crate::test_support::init_config();
    for layer in [0, 1, 2, 3, 4, 7] {
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3147),
                    team_type: Some(1),
                    current_hp: Some(1000),
                    buffs: vec![
                        BuffInfo {
                            uid: Some(20),
                            buff_id: Some(31472006),
                            from_uid: Some(10),
                            ..Default::default()
                        },
                        BuffInfo {
                            uid: Some(21),
                            buff_id: Some(31470001),
                            from_uid: Some(10),
                            count: Some(0),
                            layer: Some(layer),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_roots(config::configs::get(), [], [31472006]);
        let hand = (0..10)
            .map(|i| sonettobuf::CardInfo {
                uid: Some(10),
                skill_id: Some(31470111 + i),
                ..Default::default()
            })
            .collect();
        managers
            .execute_card(CardCommand::Setup(
                crate::engine::manager::card::CardSetup {
                    hand,
                    draw_pile: vec![],
                    deck_num: 0,
                },
            ))
            .unwrap();
        let generate = |managers: &mut BattleManagers| {
            drain::run_group_event(
                managers,
                &pool,
                &catalog,
                &mut RoundDeterminism::default(),
                TargetContext::default(),
                BattleEvent::Kind(EventKind::RoundStartCard),
                ReactionLane::BuffActs,
                Some(&[10]),
            )
            .unwrap()
        };
        generate(&mut managers);
        let spent = layer.min(4);
        let card = &managers.card.hand()[8 - spent as usize];
        assert_eq!(card.skill_id, Some(31472131));
        assert!(!managers.card.can_use_card(card));
        let state: serde_json::Value =
            serde_json::from_str(card.card_dataes[0].value.as_ref().unwrap()).unwrap();
        let levels = state
            .as_object()
            .unwrap()
            .values()
            .find_map(|v| v.as_object())
            .unwrap()
            .values()
            .map(|v| v.as_i64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(levels.iter().sum::<i64>(), i64::from(spent * 2));
        assert!(levels.iter().max().unwrap() - levels.iter().min().unwrap() <= 1);
        let held_cards = managers.card.clone();
        generate(&mut managers);
        assert_eq!(managers.card, held_cards);
        assert_eq!(managers.buff.buff_id_amount(10, 31470001), layer - spent);
    }
}

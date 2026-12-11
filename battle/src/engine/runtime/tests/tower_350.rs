use super::*;
use crate::engine::{
    fight::defender::Defender,
    manager::card::{CardCommand, CardOpType},
    round::outcome::BattleOutcome,
};
use sonettobuf::{CardInfo, FightStep, HeroAttribute, effect_type_enum::EffectType};

fn transformed(steps: &[FightStep], boss: i64) -> bool {
    steps
        .iter()
        .flat_map(|step| &step.act_effect)
        .any(|effect| {
            effect.effect_type == Some(EffectType::Monsterchange as i32)
                && effect
                    .entity
                    .as_ref()
                    .is_some_and(|e| e.uid == Some(boss) && e.model_id == Some(900035102))
                || effect
                    .fight_step
                    .as_ref()
                    .is_some_and(|step| transformed(std::slice::from_ref(step), boss))
        })
}

#[test]
fn tower_350_first_encounter_transforms_and_finishes_on_the_second_form() {
    crate::test_support::init_config();
    let stage = Defender::get(9000351, 1).unwrap();
    let boss = stage.team.entitys[0].uid.unwrap();
    assert_eq!(stage.team.entitys[0].model_id, Some(900035101));
    let hero = FightEntityInfo {
        uid: Some(10),
        model_id: Some(3023),
        team_type: Some(1),
        entity_type: Some(1),
        position: Some(1),
        current_hp: Some(5_000_000),
        skill_group1: vec![30230111],
        skill_group2: vec![30230121],
        ex_skill: Some(30230131),
        attr: Some(HeroAttribute {
            hp: Some(5_000_000),
            attack: Some(1_000_000),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runtime = runtime(Fight {
        version: Some(7),
        cur_wave: Some(1),
        cur_round: Some(1),
        battle_id: Some(9000351),
        episode_id: Some(90003501),
        attacker: Some(FightTeam {
            entitys: vec![hero],
            ..Default::default()
        }),
        defender: Some(stage.team),
        ..Default::default()
    });
    runtime
        .start_round_with_determinism(RoundDeterminism::with_seed(42))
        .unwrap();
    let mut phase_change = false;
    for _ in 0..20 {
        runtime
            .managers
            .execute_card(CardCommand::Setup(CardSetup {
                hand: vec![CardInfo {
                    uid: Some(10),
                    skill_id: Some(30230111),
                    ..Default::default()
                }],
                draw_pile: vec![],
                deck_num: 1,
            }))
            .unwrap();
        let reply = runtime
            .advance_round(BeginRoundRequest {
                opers: vec![BeginRoundOper {
                    oper_type: Some(CardOpType::PlayCard.id()),
                    param1: Some(1),
                    to_id: Some(boss),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .unwrap();
        if transformed(&reply.fight_step, boss) || transformed(&reply.next_round_begin_step, boss) {
            assert!(!phase_change);
            phase_change = true;
            assert!(!runtime.is_finished());
            assert_eq!(runtime.managers.entity.model_id(boss), Some(900035102));
            assert!(runtime.managers.buff.has_buff_id(boss, 7253501));
            assert!(runtime.managers.buff.has_buff_id(10, 7253521));
            assert!(!runtime.managers.buff.has_buff_id(boss, 251300402));
            assert!(!runtime.managers.buff.has_buff_id(boss, 7253500));
        }
        if runtime.is_finished() {
            assert_eq!(reply.is_finish, Some(true));
            break;
        }
    }
    assert!(
        phase_change,
        "the first form must switch before the stage can be won"
    );
    assert!(runtime.is_finished());
    assert_eq!(runtime.outcome(), BattleOutcome::Victory);
    let (fight, _) = runtime.reconnect_state();
    let second = &fight.defender.unwrap().entitys[0];
    assert_eq!(
        (second.model_id, second.current_hp),
        (Some(900035102), Some(0))
    );
    assert_eq!(fight.is_finish, Some(true));
}

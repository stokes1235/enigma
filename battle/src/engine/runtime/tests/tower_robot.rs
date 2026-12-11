use super::*;
use sonettobuf::{BuffInfo, HeroAttribute};

#[test]
fn tower_robot_ultimate_completes_the_real_round_without_reconnect() {
    crate::test_support::init_config();
    let hero = |uid, moxie| FightEntityInfo {
        uid: Some(uid), model_id: Some(3003), team_type: Some(1), position: Some((uid - 9) as i32),
        current_hp: Some(100_000), ex_point: Some(moxie), ex_skill: Some(30030131),
        skill_group1: vec![30030111], skill_group2: vec![30030121],
        attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
        ..Default::default()
    };
    let fight = Fight {
        version: Some(7), cur_round: Some(5), battle_id: Some(9010221), episode_id: Some(90300102),
        attacker: Some(FightTeam { entitys: vec![hero(10, 1), hero(11, 5), hero(12, 4)], ..Default::default() }),
        defender: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(-1), model_id: Some(901022101), team_type: Some(2), position: Some(1),
            current_hp: Some(100_000), ex_point: Some(5), ex_skill: Some(41240131),
            attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
            buffs: vec![BuffInfo { uid: Some(100), buff_id: Some(400901), from_uid: Some(-1),
                duration: Some(3), ..Default::default() }], ..Default::default()
        }], ..Default::default() }), ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime.start_round().expect("opening must succeed");
    assert!(runtime.managers.card.ai_queue().iter().any(|card| card.skill_id == Some(41240131)));
    let result = runtime.advance_round(BeginRoundRequest::default())
        .expect("the enemy ultimate must not reject the whole round");
    assert!(result.fight_step.iter().any(|step| step.from_id == Some(-1) && step.act_id == Some(41240131)));
    assert_eq!(runtime.managers.ex_point.get(10), 1);
    assert_eq!(runtime.managers.ex_point.get(11), 2);
    assert_eq!(runtime.managers.ex_point.get(12), 4);
}

use super::*;
use crate::engine::{
    fight::defender::Defender,
    manager::card::{CardCommand, CardSetup},
    mechanic::card::CardMechanic,
    runtime::{determinism::RoundDeterminism, schedule},
    skill::target::{TargetContext, TargetPool},
};
use sonettobuf::HeroAttribute;

#[test]
fn tower_250_supporter_draws_and_can_generate_her_ultimate() {
    crate::test_support::init_config();
    let setup = Defender::get(9000303, 1).unwrap();
    let red = &setup.attacker_sp_entitys[0];
    let uid = red.uid.unwrap();
    assert_eq!(red.model_id, Some(900030304));
    assert_eq!(red.skill_group1[0], 22301911);
    assert_eq!(red.skill_group2[0], 22301921);
    assert_eq!(red.ex_skill, Some(22301931));
    let heroes = (0..4).map(|i| FightEntityInfo {
        uid: Some(10 + i), model_id: Some(3003), team_type: Some(1), position: Some(i as i32 + 1),
        current_hp: Some(100_000), skill_group1: vec![30030111, 30030112, 30030113],
        skill_group2: vec![30030121, 30030122, 30030123], ex_skill: Some(30030131),
        attr: Some(HeroAttribute { hp: Some(100_000), attack: Some(1_000), ..Default::default() }),
        ..Default::default()
    }).collect();
    let fight = Fight {
        version: Some(7), cur_round: Some(1), battle_id: Some(9000303), episode_id: Some(90002501),
        attacker: Some(FightTeam { entitys: heroes, sp_entitys: setup.attacker_sp_entitys, ..Default::default() }),
        defender: Some(setup.team), ..Default::default()
    };
    let mut runtime = runtime(fight);
    runtime.start_round_with_determinism(RoundDeterminism::with_seed(42)).unwrap();
    assert!(runtime.card_hand().iter().any(|card| card.uid == Some(uid)), "supporter appears in the opening hand");
    let pile = runtime.card_deck(0).unwrap().to_vec();
    for skill in [22301911, 22301921] {
        assert!(pile.iter().any(|card| card.uid == Some(uid) && card.skill_id == Some(skill)), "skill {skill}");
    }
    runtime.managers.ex_point.set(uid, uid, 5, 0);
    let pool = TargetPool::from_fight(&runtime.fight);
    assert!(CardMechanic.normal_ultimate_cards(&pool, &runtime.managers).iter()
        .any(|card| card.uid == Some(uid) && card.skill_id == Some(22301931)));
    runtime.managers.execute_card(CardCommand::Setup(CardSetup { hand: vec![], draw_pile: pile, deck_num: 80 })).unwrap();
    schedule::run_round_start_split(&mut runtime.managers, &pool, &runtime.catalog,
        &mut RoundDeterminism::with_seed(42), TargetContext { current_round: 2, ..Default::default() }, 1).unwrap();
    assert!(runtime.card_hand().iter().any(|card| card.uid == Some(uid) && card.skill_id == Some(22301931)),
        "the supporter ultimate is dealt when ready");
}

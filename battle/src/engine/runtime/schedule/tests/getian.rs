use super::*;
use crate::engine::manager::eureka::EUREKA_RESOURCE_ID;

#[test]
fn getian_channels_admonition_with_partial_eureka_or_without_cost_after_euphoria() {
    let game = crate::test_support::game_data();
    for (channel, skill_id, available, remaining, retained) in [
        (30840121, 30840151, 3, 1, true),
        (30840121, 30840151, 2, 0, false),
        (30840121, 30840151, 1, 0, false),
        (230002, 30841511, 0, 0, true),
    ] {
        let hero = FightEntityInfo {
            uid: Some(10),
            team_type: Some(1),
            position: Some(1),
            model_id: Some(3084),
            current_hp: Some(10_000),
            attr: Some(HeroAttribute {
                hp: Some(10_000),
                attack: Some(1_500),
                ..Default::default()
            }),
            buffs: vec![BuffInfo {
                uid: Some(101),
                from_uid: Some(10),
                buff_id: Some(channel),
                duration: Some(if channel == 230002 { 5 } else { 0 }),
                ..Default::default()
            }],
            power_infos: vec![PowerInfo {
                power_id: Some(EUREKA_RESOURCE_ID),
                num: Some(available),
                max: Some(10),
            }],
            ..Default::default()
        };
        let enemy = |position: i32| FightEntityInfo {
            uid: Some(-i64::from(position)),
            team_type: Some(2),
            position: Some(position),
            current_hp: Some(100_000),
            attr: Some(HeroAttribute {
                hp: Some(100_000),
                ..Default::default()
            }),
            buffs: if position == 1 {
                vec![BuffInfo {
                    uid: Some(102),
                    buff_id: Some(30840111),
                    from_uid: Some(10),
                    duration: Some(3),
                    ..Default::default()
                }]
            } else {
                vec![]
            },
            ..Default::default()
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![hero],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![enemy(1), enemy(2)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(game, &fight);
        let result = run_attacker_round_end(
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
            TargetContext::default(),
        )
        .unwrap();
        assert_eq!(
            managers.eureka.get(10, EUREKA_RESOURCE_ID).current,
            remaining
        );
        assert_eq!(managers.buff.has_buff_id(10, channel), retained);
        assert!(result.events.iter().any(|event| matches!(
            event, BattleEvent::Hit(hit) if hit.skill_id == skill_id && hit.target_uid == -1 && hit.resolved_damage > 0
        )), "channel {channel}, starting Eureka {available}");
        assert_eq!(managers.hp.current(-2), 100_000);
    }
}

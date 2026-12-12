use super::{arena::Arena, *};
use crate::engine::{
    entity::attr::AttrId,
    manager::buff::{BuffRemove, BuffRemoveSelector},
};

#[test]
fn anjo_nala_charm_blocks_actions_and_transfers_the_victims_lost_attack() {
    for (portrait, casts, charm, rate) in [
        (0, 3, 31000121, 100),
        (2, 3, 31000122, 150),
        (4, 2, 31000122, 150),
    ] {
        let mut arena = Arena::new(3100, portrait, 0);
        arena.managers.attribute.add(-2, AttrId::Attack, 500);
        let source = arena.managers.origin_attribute(10, AttrId::Attack);
        let victim = arena.managers.origin_attribute(-2, AttrId::Attack);
        let stolen = victim * rate / 1000;
        assert_ne!(source, victim);
        for _ in 0..casts {
            assert!(!card_skill_is_blocked(
                &arena.managers,
                &arena.catalog,
                -2,
                30700111
            ));
            arena.cast(10, arena.hero.skill_group1[0], -2);
        }
        assert!(arena.managers.buff.has_active_buff_id(-2, charm));
        assert!(card_skill_is_blocked(
            &arena.managers,
            &arena.catalog,
            -2,
            30700111
        ));
        assert_eq!(
            arena.managers.origin_attribute(10, AttrId::Attack),
            source + stolen
        );
        assert_eq!(
            arena.managers.origin_attribute(-2, AttrId::Attack),
            victim - stolen
        );
        arena
            .managers
            .execute_buff(BuffCommand::Remove(BuffRemove {
                origin: CommandOrigin {
                    domain: RuleDomain::Behavior,
                    key: DefinitionKey::new(60010, "DisperseForce2"),
                },
                target_uid: -2,
                selector: BuffRemoveSelector::ExactId(charm),
            }))
            .unwrap();
        assert!(!card_skill_is_blocked(
            &arena.managers,
            &arena.catalog,
            -2,
            30700111
        ));
        assert_eq!(arena.managers.origin_attribute(10, AttrId::Attack), source);
        assert_eq!(arena.managers.origin_attribute(-2, AttrId::Attack), victim);
    }
}

#[test]
fn anjo_nala_restores_only_a_matching_pair_without_reoffering_the_contract() {
    init_config();
    let entity = |uid, model_id, buff_id, source_uid| FightEntityInfo {
        uid: Some(uid),
        model_id: Some(model_id),
        team_type: Some(1),
        position: Some(if uid == 10 { 1 } else { 2 }),
        current_hp: Some(1000),
        attr: Some(HeroAttribute {
            hp: Some(1000),
            ..Default::default()
        }),
        buffs: vec![BuffInfo {
            uid: Some(uid + 100),
            buff_id: Some(buff_id),
            from_uid: Some(source_uid),
            ..Default::default()
        }],
        passive_skill: if uid == 10 {
            vec![31000141]
        } else {
            Vec::new()
        },
        ..Default::default()
    };
    for (source_uid, expected) in [(10, Some(11)), (99, None)] {
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![
                    entity(10, 3100, 31000221, 10),
                    entity(11, 3070, 31000191, source_uid),
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = BattleManagers::seeded(&fight);
        assert_eq!(managers.contract.bound_uid(10), expected);
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::default(),
            TargetContext::default(),
            CardSetup {
                hand: vec![],
                draw_pile: vec![],
                deck_num: 0,
            },
            0,
        )
        .unwrap();
        assert_eq!(
            managers.contract.selection_origin(10, 11).is_some(),
            expected.is_none()
        );
    }
}

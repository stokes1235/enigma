use super::*;
use crate::engine::{
    entity::{attr::AttrId, passive::Passive},
    manager::gauge::{GaugeCommand, GaugeOperation},
    mechanic::bloodtithe,
};

fn combatant(uid: i64, team: i32, position: i32, max_hp: i32) -> FightEntityInfo {
    FightEntityInfo {
        uid: Some(uid),
        team_type: Some(team),
        position: Some(position),
        // Keep the round-start losses below the next bloodtithe threshold.
        current_hp: Some(if team == 1 { 100 } else { max_hp }),
        attr: Some(HeroAttribute {
            hp: Some(max_hp),
            attack: Some(1_500),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn eternity_pays_team_hp_once_and_hits_each_attacked_enemy() {
    use crate::engine::skill::action::{
        SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
    };
    let game = crate::test_support::game_data();
    let hero = FightEntityInfo {
        model_id: Some(3051),
        current_hp: Some(10_000),
        destiny_stone: Some(305101),
        destiny_rank: Some(1),
        passive_skill: Passive::ranked(game, 3051, 4, 0, None, Some((305101, 1)))
            .into_iter()
            .map(|passive| passive.skill_id)
            .collect(),
        ..combatant(10, 1, 1, 10_000)
    };
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                hero,
                FightEntityInfo {
                    current_hp: Some(10_000),
                    ..combatant(11, 1, 2, 20_000)
                },
                FightEntityInfo {
                    current_hp: Some(7_000),
                    ..combatant(12, 1, 3, 10_000)
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![combatant(-1, 2, 1, 100_000), combatant(-2, 2, 2, 100_000)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut managers = BattleManagers::seeded(&fight);
    let pool = TargetPool::from_fight(&fight);
    let mut catalog = SkillEffectCatalog::from_fight(game, &fight);
    catalog.extend_roots(game, [30510121], []);
    let mut rng = RoundDeterminism::with_seed(42);
    let mut action = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 30510121,
    });
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(-1);
    let result = drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut rng,
        TargetContext::default(),
        [],
        action,
    )
    .unwrap();
    assert_eq!(managers.hp.current(11), 10_000);
    assert_eq!(managers.hp.current(12), 6_000);
    let mut hits = result
        .outcomes
        .iter()
        .filter_map(|outcome| match outcome {
            crate::engine::runtime::executor::RuleOutcome::Hp(execution)
                if execution.changes.origin.key.opcode == 60119
                    && execution.changes.target_uid < 0 =>
            {
                Some((execution.changes.target_uid, -execution.changes.hp?.delta))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    hits.sort_unstable();
    assert_eq!(hits, [(-2, 2_800), (-1, 2_800)]);
}

#[test]
fn eternity_advances_blood_tiers_and_casts_only_at_full_euphoria() {
    let game = crate::test_support::game_data();
    let key = bloodtithe::rule::key(1);
    for (rank, portrait, automatic) in
        [(3, 5, None), (4, 0, Some(30510235)), (4, 5, Some(30510238))]
    {
        let hero = FightEntityInfo {
            model_id: Some(3051),
            ex_skill_level: Some(portrait),
            destiny_stone: Some(305102),
            destiny_rank: Some(rank),
            passive_skill: Passive::ranked(game, 3051, 4, portrait, None, Some((305102, rank)))
                .into_iter()
                .map(|passive| passive.skill_id)
                .collect(),
            ..combatant(10, 1, 1, 10_000)
        };
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![hero, combatant(11, 1, 2, 30_000)],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![combatant(-1, 2, 1, 100_000)],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut managers = BattleManagers::seeded(&fight);
        let pool = TargetPool::from_fight(&fight);
        let catalog = SkillEffectCatalog::from_fight(game, &fight);
        let mut rng = RoundDeterminism::with_seed(42);
        run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut rng,
            TargetContext {
                current_round: 1,
                ..Default::default()
            },
            CardSetup {
                hand: vec![],
                draw_pile: vec![],
                deck_num: 0,
            },
            0,
        )
        .unwrap();
        assert!(managers.buff.has_buff_id(10, 30510201));
        assert!(managers.buff.has_buff_id(10, 30510250 + portrait));
        let base_attack = managers.origin_attribute(10, AttrId::Attack);
        for (round, available, tier, max_hp, attack) in [
            (2, 9, 0, 10_000, 0),
            (3, 10, 1, 11_000, 550),
            (4, 20, 2, 13_000, 910),
            (5, 30, 3, 16_000, 1_920),
            (6, 10, 3, 16_000, 1_920),
        ] {
            let delta = available - managers.gauge.get(key).unwrap().current;
            managers
                .execute_gauge(GaugeCommand::new(
                    CommandOrigin {
                        domain: RuleDomain::Behavior,
                        key: DefinitionKey::new(60191, "BloodPoolValueChange"),
                    },
                    key,
                    GaugeOperation::ChangeValue { delta },
                ))
                .unwrap();
            let ally_before = managers.hp.current(11);
            let (before, after) = run_round_start_split(
                &mut managers,
                &pool,
                &catalog,
                &mut rng,
                TargetContext {
                    current_round: round,
                    ..Default::default()
                },
                0,
            )
            .unwrap();
            assert!(managers.hp.current(11) < ally_before, "round {round}");
            let remaining = match round {
                2 => 9,
                6 if rank < 4 => 10,
                _ => 0,
            };
            assert_eq!(
                managers.gauge.get(key).unwrap().current,
                remaining,
                "round {round}, rank {rank}, P{portrait}"
            );
            for index in 0..=3 {
                assert_eq!(
                    managers.buff.has_buff_id(10, 30510201 + index),
                    index == tier
                );
                if index > 0 {
                    assert_eq!(
                        managers.buff.has_buff_id(10, 30510211 + index),
                        index == tier,
                        "round {round}, conversion {index}"
                    );
                }
            }
            assert_eq!(managers.hp.max(10), max_hp);
            assert_eq!(
                managers.origin_attribute(10, AttrId::Attack),
                base_attack + attack
            );
            let cast = before
                .events
                .iter()
                .chain(&after.events)
                .find_map(|event| match event {
                    BattleEvent::Hit(hit) if hit.target_uid == -1 => Some(hit.skill_id),
                    _ => None,
                });
            assert_eq!(cast, if round == 6 { automatic } else { None });
        }
    }
}

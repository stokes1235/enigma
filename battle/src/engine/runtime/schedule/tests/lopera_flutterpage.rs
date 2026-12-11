use super::*;

#[test]
fn lopera_final_euphoria_ritual_consumes_own_cards_and_deploys_arsenal() {
    use crate::engine::skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest};
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![
                FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3102),
                    team_type: Some(1),
                    position: Some(1),
                    current_hp: Some(100_000),
                    ex_skill: Some(310201341),
                    skill_group1: vec![310201111, 310201121, 310201131],
                    ..Default::default()
                },
                FightEntityInfo {
                    uid: Some(11),
                    model_id: Some(3023),
                    team_type: Some(1),
                    position: Some(2),
                    current_hp: Some(100_000),
                    skill_group1: vec![30230111],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
                model_id: Some(1001),
                team_type: Some(2),
                position: Some(1),
                current_hp: Some(100_000),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut managers = BattleManagers::seeded(&fight);
    managers.card = crate::engine::manager::card::CardManager::new(
        [
            (10, 310201111, 1),
            (10, 310201121, 2),
            (10, 310201131, 3),
            (11, 30230111, 1),
        ]
        .into_iter()
        .map(|(uid, skill_id, rank)| sonettobuf::CardInfo {
            uid: Some(uid),
            skill_id: Some(skill_id),
            card_effect: Some(rank),
            ..Default::default()
        })
        .collect(),
    );
    managers.card.seed(&fight);
    let pool = TargetPool::from_fight(&fight);
    let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
    let mut skill = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 310201341,
    });
    skill.mode = SkillExecutionMode::Active;
    drain::run_action(
        &mut managers,
        &pool,
        &catalog,
        &mut RoundDeterminism::with_seed(42),
        TargetContext::default(),
        [],
        skill,
    )
    .unwrap();
    assert_eq!(managers.buff.buff_id_amount(10, 31020111), 20);
    assert_eq!(managers.buff.buff_id_amount(10, 31020117), 1);
    assert_eq!(managers.buff.buff_id_amount(11, 31020117), 1);
    assert_eq!(managers.field.get(1).unwrap().definition.field_id, 100061);
    assert_eq!(managers.ex_point.get(10), 1);
    assert_eq!(
        managers
            .card
            .hand()
            .iter()
            .filter_map(|card| card.uid)
            .collect::<Vec<_>>(),
        vec![11]
    );
}

#[test]
fn lopera_bullets_are_consumed_but_arsenal_preserves_one_per_type() {
    use crate::engine::skill::action::{
        SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
    };
    init_config();
    for bullet in [31020111, 31020112] {
        for locked in [false, true] {
            let fight = Fight {
                version: Some(7),
                attacker: Some(FightTeam {
                    entitys: vec![FightEntityInfo {
                        uid: Some(10),
                        model_id: Some(3023),
                        team_type: Some(1),
                        position: Some(1),
                        current_hp: Some(100_000),
                        attr: Some(HeroAttribute {
                            hp: Some(100_000),
                            attack: Some(1000),
                            ..Default::default()
                        }),
                        skill_group1: vec![30230111],
                        buffs: vec![BuffInfo {
                            uid: Some(100),
                            buff_id: Some(bullet),
                            from_uid: Some(10),
                            count: Some(2),
                            ..Default::default()
                        }]
                        .into_iter()
                        .chain(locked.then_some(BuffInfo {
                            uid: Some(101),
                            buff_id: Some(31020117),
                            from_uid: Some(10),
                            ..Default::default()
                        }))
                        .collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                defender: Some(FightTeam {
                    entitys: vec![FightEntityInfo {
                        uid: Some(-1),
                        model_id: Some(1001),
                        team_type: Some(2),
                        position: Some(1),
                        current_hp: Some(100_000),
                        attr: Some(HeroAttribute {
                            hp: Some(100_000),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            };
            let pool = TargetPool::from_fight(&fight);
            let mut managers = BattleManagers::seeded(&fight);
            let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
            let mut rng = RoundDeterminism::with_seed(42);
            for turn in 0..2 {
                let mut skill = SkillInvocation::from(SkillRequest {
                    source_uid: 10,
                    skill_id: 30230111,
                });
                skill.mode = SkillExecutionMode::Active;
                skill.target = SkillTarget::Explicit(-1);
                let result = drain::run_action(
                    &mut managers,
                    &pool,
                    &catalog,
                    &mut rng,
                    TargetContext::default(),
                    [],
                    skill,
                )
                .unwrap();
                assert!(
                    result.events.iter().any(|event| matches!(event,
                        BattleEvent::BuffFeatureTriggered(trigger)
                            if trigger.owner_uid == 10 && trigger.buff_id == bullet && trigger.act_id == 827
                    )),
                    "bullet {bullet}, lock {locked}, attack {turn} must still publish its trigger"
                );
                if bullet == 31020111 {
                    assert_eq!(
                        managers.buff.buff_id_amount(-1, 4150001),
                        3 * (turn + 1),
                        "burn must be applied before the bullet is consumed; lock {locked}, attack {turn}"
                    );
                }
                let remaining = managers
                    .buff
                    .snapshot(10, 100)
                    .map_or(0, |buff| buff.count.unwrap_or_default());
                assert_eq!(
                    remaining,
                    if turn == 0 || locked { 1 } else { 0 },
                    "bullet {bullet}, lock {locked}, attack {turn}"
                );
            }
        }
    }
}

#[test]
fn lopera_flutterpage_configured_skill_and_buff_coverage_audit() {
    init_config();
    let game = config::configs::get();
    let catalog = SkillEffectCatalog::from_game_db(game);
    let mut unsupported = Vec::new();
    for hero_id in [3102, 3105] {
        let mut count = 0;
        for row in game.skill.iter().filter(|row| row.hero_id == hero_id) {
            if catalog.get(row.id).is_some() {
                count += 1;
                if !catalog.issues(row.id).is_empty() {
                    unsupported.push(format!(
                        "HERO {hero_id} SKILL {}: {:?}",
                        row.id,
                        catalog.issues(row.id)
                    ));
                }
            }
        }
        assert!(count > 10);
        for row in game
            .skill_buff
            .iter()
            .filter(|row| row.id.to_string().starts_with(&hero_id.to_string()))
        {
            for raw in row.features.split('|').filter(|raw| !raw.is_empty()) {
                let parsed =
                    crate::engine::skill::buff_act::registry::resolve_feature(Some(game), raw);
                if parsed
                    .as_ref()
                    .is_none_or(|f| !f.arguments_supported || f.kind.is_none())
                {
                    unsupported.push(format!(
                        "HERO {hero_id} BUFF {}: {raw} parsed={parsed:?}",
                        row.id
                    ));
                }
            }
        }
    }
    assert!(
        unsupported.is_empty(),
        "unsupported configured effects: {unsupported:#?}"
    );
}

use super::*;
use crate::engine::entity::passive::Passive;
use crate::engine::skill::condition::ParsedConditionKind;

#[test]
fn dream_psychube_gains_stacks_after_a_real_incantation_applies_burn() {
    use crate::engine::skill::action::{
        SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget,
    };
    init_config();
    let fight = Fight {
        version: Some(7),
        attacker: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(10),
                model_id: Some(3094),
                team_type: Some(1),
                position: Some(1),
                current_hp: Some(100_000),
                skill_group1: vec![30940111],
                attr: Some(HeroAttribute {
                    hp: Some(100_000),
                    attack: Some(1_000),
                    ..Default::default()
                }),
                buffs: vec![BuffInfo {
                    uid: Some(11),
                    buff_id: Some(434311),
                    from_uid: Some(10),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        defender: Some(FightTeam {
            entitys: vec![FightEntityInfo {
                uid: Some(-1),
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
    let mut skill = SkillInvocation::from(SkillRequest {
        source_uid: 10,
        skill_id: 30940111,
    });
    skill.mode = SkillExecutionMode::Active;
    skill.target = SkillTarget::Explicit(-1);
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
    assert_eq!(managers.buff.buff_id_amount(-1, 4150001), 2);
    assert_eq!(managers.buff.buff_id_amount(10, 434321), 2);
}

#[test]
fn kaalaa_euphoria_enters_with_saturn_matching_portrait() {
    init_config();
    for (portrait, expected_id, expected_amount) in
        [(0, 307002111, 3), (1, 307002112, 4), (3, 307002113, 4)]
    {
        let fight = Fight {
            version: Some(7),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(10),
                    model_id: Some(3070),
                    team_type: Some(1),
                    position: Some(1),
                    current_hp: Some(100),
                    ex_skill_level: Some(portrait),
                    passive_skill: vec![307001742],
                    attr: Some(HeroAttribute {
                        hp: Some(100),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(-1),
                    team_type: Some(2),
                    current_hp: Some(100),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let pool = TargetPool::from_fight(&fight);
        let mut managers = BattleManagers::seeded(&fight);
        let catalog = SkillEffectCatalog::from_fight(config::configs::get(), &fight);
        run_start(
            managers.catalog(),
            &mut managers,
            &pool,
            &catalog,
            &mut RoundDeterminism::with_seed(42),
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
            managers.buff.buff_id_amount(10, expected_id),
            expected_amount,
            "portrait {portrait}"
        );
    }
}

fn unsupported(kind: &ParsedConditionKind) -> bool {
    match kind {
        ParsedConditionKind::Unsupported(_) => true,
        ParsedConditionKind::Not(inner) => unsupported(inner),
        ParsedConditionKind::Any(groups) => groups.iter().flatten().any(|c| unsupported(&c.kind)),
        _ => false,
    }
}

fn inspect(label: &str, skill_id: i32, catalog: &SkillEffectCatalog) {
    if catalog.get(skill_id).is_none() {
        println!("MISSING|{label}|{skill_id}");
        return;
    }
    for issue in catalog.issues(skill_id) {
        println!("ISSUE|{label}|{skill_id}|{issue:?}");
    }
    for (i, slot) in catalog.get(skill_id).unwrap().slots.iter().enumerate() {
        if let Err(error) = &slot.compiled_route {
            println!("ROUTE|{label}|{skill_id}|{}|{error:?}", i + 1);
        }
        for condition in &slot.conditions {
            if unsupported(&condition.kind) {
                println!("CONDITION|{label}|{skill_id}|{}|{condition:?}", i + 1);
            }
        }
    }
}

#[test]
#[ignore = "diagnostic audit over the 3.9 character and psychube tables"]
fn audit_requested_heroes_and_psychubes() {
    init_config();
    let game = config::configs::get();
    let catalog = SkillEffectCatalog::from_game_db(game);
    for hero in [
        3070, 3116, 3111, 3121, 3132, 3135, 3114, 3100, 3134, 3139, 3081, 3127, 3073,
    ] {
        let prefix = hero.to_string();
        let skills = game
            .skill
            .iter()
            .filter(|row| row.id.to_string().starts_with(&prefix))
            .collect::<Vec<_>>();
        let buffs = game
            .skill_buff
            .iter()
            .filter(|row| row.id.to_string().starts_with(&prefix))
            .collect::<Vec<_>>();
        println!("HERO|{hero}|skills={}|buffs={}", skills.len(), buffs.len());
        for skill in skills {
            if skill.skill_effect != 0 {
                inspect(&format!("hero:{hero}"), skill.id, &catalog);
            }
        }
        for buff in buffs {
            for raw in buff.features.split('|').filter(|raw| !raw.is_empty()) {
                let parsed =
                    crate::engine::skill::buff_act::registry::resolve_feature(Some(game), raw);
                if parsed
                    .as_ref()
                    .is_none_or(|f| !f.arguments_supported || f.kind.is_none())
                {
                    println!("BUFF|{hero}|{}|{raw}|{parsed:?}", buff.id);
                }
            }
        }
    }
    for equip in game
        .equip
        .iter()
        .filter(|r| matches!(r.rare, 4 | 5) && r.id < 10000)
    {
        let rows = game
            .equip_skill
            .iter()
            .filter(|row| row.id == equip.skill_type && (row.skill != 0 || row.skill2 != 0))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        println!(
            "EQUIP|{}|rare={}|levels={}",
            equip.id,
            equip.rare,
            rows.len()
        );
        let roots = rows
            .iter()
            .flat_map(|row| [row.skill, row.skill2])
            .filter(|id| *id > 0)
            .collect::<Vec<_>>();
        let scoped = SkillEffectCatalog::from_roots(game, roots, []);
        let (reachable_skills, reachable_buffs) = scoped.audit_reachable_ids();
        for skill in reachable_skills {
            inspect(&format!("equip:{}:closure", equip.id), skill, &scoped);
        }
        for buff in reachable_buffs
            .into_iter()
            .filter_map(|id| game.skill_buff.get(id))
        {
            for raw in buff.features.split('|').filter(|raw| !raw.is_empty()) {
                let parsed =
                    crate::engine::skill::buff_act::registry::resolve_feature(Some(game), raw);
                if parsed
                    .as_ref()
                    .is_none_or(|f| !f.arguments_supported || f.kind.is_none())
                {
                    println!("EQUIPBUFF|{}|{}|{raw}|{parsed:?}", equip.id, buff.id);
                }
            }
        }
        for row in rows {
            let passives = Passive::psychube_from(game, equip.id, Some(row.skill_lv));
            for skill in [row.skill, row.skill2]
                .into_iter()
                .filter(|skill| *skill != 0)
            {
                if !passives.iter().any(|p| p.skill_id == skill) {
                    println!("UNREGISTERED|{}|{}|{skill}", equip.id, row.skill_lv);
                }
                inspect(
                    &format!("equip:{}:{}", equip.id, row.skill_lv),
                    skill,
                    &catalog,
                );
            }
        }
    }
}

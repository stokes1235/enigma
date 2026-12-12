use anyhow::{Result, ensure};
use battle::dungeon::{
    BattleFighter, BattleRoster, BattleRosterPlan, BuiltFight, EquipmentBuildInput, FightOptions,
    HeroBuildInput,
};
use database::models::game::{
    equipment::{Equipment, EquipmentModel, UserEquipmentModel},
    heros::{HeroData, HeroModel, UserHeroModel, get_hero_by_uid},
};
use sonettobuf::FightGroup;
use sqlx::SqlitePool;

/// Number of physical placed artefacts in a source's rotated effect area.
/// Inlaid disks grant tags to their holder but are not separate placed items.
fn physical_artefacts_in_range(
    source: &crate::rouge::bag::BagItem,
    bag: &crate::rouge::bag::RunBag,
) -> i32 {
    bag.items
        .iter()
        .filter(|other| crate::rouge::artifact_rules::within_range(source, other))
        .count() as i32
}

pub async fn build_fight(
    db: &SqlitePool,
    player_id: i64,
    episode_id: i32,
    battle_id: i32,
    fight_group: &FightGroup,
    options: FightOptions,
    params: Option<&str>,
) -> Result<BuiltFight> {
    build_fight_with_rouge_run(
        db,
        player_id,
        episode_id,
        battle_id,
        fight_group,
        options,
        params,
        None,
    )
    .await
}

/// A prepared Rouge entry supplies the projected run so its combat snapshot
/// already includes the entry artefact changes that will be atomically saved.
#[allow(clippy::too_many_arguments)]
pub async fn build_fight_with_rouge_run(
    db: &SqlitePool,
    player_id: i64,
    episode_id: i32,
    battle_id: i32,
    fight_group: &FightGroup,
    options: FightOptions,
    params: Option<&str>,
    rouge_run: Option<&database::models::game::rouge::RougeRun>,
) -> Result<BuiltFight> {
    let catalog = battle::catalog::BattleCatalog::new(config::configs::get());
    let is_rouge = config::configs::get().episode.get(episode_id)
        .is_some_and(|episode| episode.chapter_id == 2901);
    let current_rouge_run = if is_rouge {
        Some(match rouge_run {
            Some(run) if run.user_id == player_id && run.season == 1 => run.clone(),
            Some(_) => anyhow::bail!("Rouge entry snapshot belongs to another run"),
            None => database::db::game::rouge::get_run(db, player_id, 1)
                .await?
                .ok_or_else(|| anyhow::anyhow!("missing Rouge run"))?,
        })
    } else {
        None
    };
    let rouge_team: Option<sonettobuf::RougeTeamInfo> = current_rouge_run
        .as_ref().map(|run| serde_json::from_str(&run.team)).transpose()?;
    let plan = BattleRosterPlan::configured(
        catalog,
        episode_id,
        battle_id,
        options.is_balance,
        fight_group,
        params,
    )?;
    let roster = load_roster(db, player_id, &plan, fight_group, rouge_team.as_ref()).await?;
    let mut built = battle::dungeon::build_fight(
        catalog,
        &roster,
        episode_id,
        battle_id,
        fight_group,
        options,
        params,
    )?;
    let bond_skills = crate::activity::battle_bond_skills(db, player_id, episode_id, battle_id).await?;
    built.apply_attacker_rules(config::get(), &bond_skills)?;
    if episode_id == crate::exploration::weekwalk_v2::EPISODE_ID {
        crate::exploration::weekwalk_v2::configure_fight(&mut built, params, battle_id)?;
    }
    if let Some(run) = current_rouge_run {
        let team = rouge_team.as_ref().expect("Rouge team was parsed with its run");
        let start = database::db::game::rouge::get_or_create_start(db, player_id, 1).await?;
        let difficulty = crate::rouge::difficulty::for_run(config::configs::get(), &start, &run)?;
        crate::rouge::difficulty::apply_to_defenders(
            config::configs::get(),
            &mut built.fight,
            &mut built.ex_attributes,
            &mut built.sp_attributes,
            &difficulty,
        );
        let mut rates = crate::rouge::flow::attribute_rates(&start, &run);
        let bag: crate::rouge::bag::RunBag = serde_json::from_str(&run.bag)?;
        let effects = crate::rouge::artifact_rules::evaluate_battle_with_state(
            config::configs::get(),
            &bag,
            run.coin,
            &crate::rouge::flow::details(&run).artifact_state,
        );
        for (id, value) in &effects.attribute_rates {
            *rates.entry(*id).or_default() += value;
        }
        let mut protocol_rates = rates.clone();
        let genesis = protocol_rates.remove(&217).unwrap_or_default();
        let unsupported = crate::rouge::combat::apply(
            &mut built.fight,
            &mut built.ex_attributes,
            &mut built.sp_attributes,
            &protocol_rates,
            &effects.slot_attribute_rates,
            &team,
        );
        let mut context = battle::rouge::RougeContext::default();
        context.final_battle = run.map_type == 2;
        // Only the two named exploration battle types, not the final boss.
        context.present_danger = if run.map_type == 2 {
            false
        } else {
            serde_json::from_str::<crate::rouge::map::LayerMap>(&run.graph)
                .ok()
                .and_then(|graph| graph.node(run.node_id).map(|node| node.node_type == 2))
                .unwrap_or(false)
        };
        context.danger_or_crisis = if run.map_type == 2 {
            false
        } else {
            serde_json::from_str::<crate::rouge::map::LayerMap>(&run.graph)
                .ok()
                .and_then(|graph| {
                    graph
                        .node(run.node_id)
                        .map(|node| matches!(node.node_type, 2 | 3 | 4))
                })
                .unwrap_or(false)
        };
        context.difficulty = crate::rouge::difficulty::runtime_context(&difficulty, &built.fight);
        context.entry = Some(crate::rouge::artifact_rules::entry_context(
            config::configs::get(),
            &bag,
            run.coin,
            0,
        ));
        let layout = crate::rouge::artifact_rules::layout_counts(&bag);
        let slots = built
            .fight
            .attacker
            .as_ref()
            .map(|attacker| {
                team.battle_hero_list
                    .iter()
                    .filter_map(|slot| {
                        let owner = attacker
                            .entitys
                            .iter()
                            .find(|entity| entity.model_id == slot.hero_id)?;
                        Some((slot.index?, owner.uid?))
                    })
                    .collect()
            })
            .unwrap_or_default();
        context.catalyst = Some(battle::rouge::Catalyst {
            style_id: start.style,
            coin: run.coin,
            power: run.power,
            power_limit: run.power_limit,
            slots,
            disk_count: layout.disk_count,
            epic_count: layout.epic_count,
        });
        if let Some(attacker) = &built.fight.attacker {
            let actors: Vec<i64> = attacker
                .entitys
                .iter()
                .chain(&attacker.sub_entitys)
                .filter_map(|entity| entity.uid)
                .filter(|uid| *uid > 0)
                .collect();
            context.permanent_growth = crate::rouge::artifact_growth::initial_growth(
                &bag,
                &crate::rouge::flow::details(&run).artifact_state,
            );
            context.growth_sources = crate::rouge::artifact_growth::frozen_sources(&bag, &actors)
                .into_iter()
                .map(|source| battle::rouge::GrowthSource {
                    uid: source.uid,
                    item_id: source.item_id,
                    syntony_artefact_count: source.syntony_artefact_count,
                    rare_artefact_count: source.rare_artefact_count,
                    actor_uids: source.actor_uids,
                })
                .collect();
            let mut party = std::collections::BTreeSet::new();
            for slot in &team.battle_hero_list {
                if attacker
                    .entitys
                    .iter()
                    .chain(&attacker.sub_entitys)
                    .any(|entity| entity.model_id == slot.hero_id)
                {
                    if let Some(id) = slot.hero_id.filter(|id| *id > 0) {
                        party.insert(id);
                    }
                    if let Some(id) = slot.support_hero_id.filter(|id| *id > 0) {
                        party.insert(id);
                    }
                }
            }
            context.party_hero_ids = party.into_iter().collect();
        }
        let growth = crate::rouge::flow::details(&run)
            .outside_genius
            .unwrap_or_default();
        // Old or still-running explorations may have been saved before the
        // player unlocked this combat mechanic. Read the current paid nodes
        // as well, but keep the exploration snapshot unchanged: map choices,
        // drop pools and the rest of the run remain tied to its opening state.
        // The resulting rules are frozen into the fight for checkpoint replay.
        let current_growth = database::db::game::rouge::list_genius(db, player_id, run.season).await?;
        let unlocked = |id| growth.contains(&id) || current_growth.contains(&id);
        // Legacy builds allowed an already-selected catalyst to survive without
        // its associated outside-growth row. A catalyst whose own config
        // explicitly requires core 401 must still have its defining combat
        // mechanic; this does not unlock the node or alter the exploration.
        let catalyst_requires_core = config::configs::get()
            .rouge_style(run.season, start.style)
            .is_some_and(|style| style.unlock_type == 9 && style.unlock_param.trim() == "401");
        if unlocked(401) || catalyst_requires_core {
            context.incantation_rules = Some(battle::rouge::IncantationRules {
                syntony_level_limit: 5 + i32::from(unlocked(411)),
                resonance_level_limit: 5 + i32::from(unlocked(416)),
            });
        }
        tracing::info!(
            episode_id,
            style = start.style,
            core_in_run = growth.contains(&401),
            core_in_outside = current_growth.contains(&401),
            catalyst_requires_core,
            syntony_limit = context.incantation_rules.as_ref().map_or(0, |rules| rules.syntony_level_limit),
            resonance_limit = context.incantation_rules.as_ref().map_or(0, |rules| rules.resonance_level_limit),
            "Rouge incantation rules frozen for battle"
        );
        if let Some(attacker) = &built.fight.attacker {
            for entity in attacker.entitys.iter().chain(&attacker.sub_entitys) {
                if let Some(uid) = entity.uid {
                    let slot = team
                        .battle_hero_list
                        .iter()
                        .find(|hero| hero.hero_id == entity.model_id)
                        .and_then(|hero| hero.index);
                    let amount = genesis
                        + slot
                            .and_then(|slot| effects.slot_attribute_rates.get(&slot))
                            .and_then(|rates| rates.get(&217))
                            .copied()
                            .unwrap_or_default();
                    if amount != 0 {
                        context.extra_attributes.push((uid, 217, amount));
                    }
                    if slot == Some(1) {
                        context.first_slot_uid = Some(uid);
                    }
                    if let Some(assignment) = team
                        .battle_hero_list
                        .iter()
                        .find(|hero| hero.hero_id == entity.model_id)
                    {
                        let support = assignment.support_hero_id.unwrap_or_default();
                        let group = assignment.support_hero_skill.unwrap_or_default();
                        let alive = team.hero_life_list.iter().any(|life| {
                            life.hero_id == Some(support) && life.life.unwrap_or_default() > 0
                        });
                        if support > 0 && matches!(group, 1 | 2) && alive {
                            let (rank, ex_level): (i32, i32) = sqlx::query_as(
                                "SELECT rank, ex_skill_level FROM heroes WHERE user_id = ? AND hero_id = ?",
                            ).bind(player_id).bind(support).fetch_one(db).await?;
                            let (first, second, ultimate) = battle::hero::active_skills(
                                config::configs::get(),
                                support,
                                rank,
                                ex_level,
                            );
                            let skill_ids = if group == 1 { first } else { second };
                            if !skill_ids.is_empty() {
                                context.support_skills.push(battle::rouge::SupportSkill {
                                    owner_uid: uid,
                                    hero_id: support,
                                    skill_ids,
                                });
                            }
                            if ultimate > 0 {
                                context
                                    .support_ultimates
                                    .push(battle::rouge::SupportUltimate {
                                        owner_uid: uid,
                                        hero_id: support,
                                        skill_id: ultimate,
                                    });
                            }
                        }
                    }
                }
            }
        }
        for item in bag
            .items
            .iter()
            .filter(|item| crate::rouge::artifact_rules::is_effect_enabled(item, &bag))
        {
            let count2 = crate::rouge::artifact_rules::inlay_counters(config::configs::get(), item)
                .get("count2")
                .copied()
                .unwrap_or_default();
            let only_support_below = crate::rouge::artifact_rules::only_support_below(item, &bag);
            context.artefacts.push(battle::rouge::Artefact {
                uid: item.uid,
                item_id: item.item_id,
                count2,
                count4: crate::rouge::artifact_rules::inlay_counters(config::configs::get(), item)
                    .get("count4")
                    .copied()
                    .unwrap_or_default(),
                extra_action_chance_doublers:
                    crate::rouge::artifact_rules::telescope_count_covering(item, &bag),
                only_support_below,
                support_below_count: if item.item_id == 8330111 {
                    crate::rouge::artifact_rules::support_below_count(item, &bag)
                } else {
                    0
                },
                non_resonance_in_range: bag.items.iter().any(|other| {
                    crate::rouge::artifact_rules::within_range(item, other)
                        && crate::rouge::artifact_rules::effective_tags(other)
                            .iter()
                            .any(|tag| *tag < 100 && *tag != 5)
                }),
                non_support_in_range: item.item_id == 8210105
                    && bag.items.iter().any(|other| {
                        crate::rouge::artifact_rules::within_range(item, other)
                            && crate::rouge::artifact_rules::effective_tags(other)
                                .iter()
                                .any(|tag| *tag < 100 && *tag != 1)
                    }),
                medication_in_range: if item.item_id == 8130018 {
                    crate::rouge::artifact_rules::count_tag_in_range(item, &bag, 104)
                } else {
                    0
                },
                syntony_in_range: item.item_id == 8210411
                    && crate::rouge::artifact_rules::count_tag_in_range(item, &bag, 4) > 0,
                syntony_in_range_count: if matches!(item.item_id, 8220409 | 8220415 | 8320408) {
                    crate::rouge::artifact_rules::count_tag_in_range(item, &bag, 4)
                } else {
                    0
                },
                support_in_range_count: if item.item_id == 8310407 {
                    crate::rouge::artifact_rules::count_tag_in_range(item, &bag, 1)
                } else {
                    0
                },
                ritual_in_range_count: if matches!(item.item_id, 8320207 | 8320210) {
                    crate::rouge::artifact_rules::count_tag_in_range(item, &bag, 2)
                } else {
                    0
                },
                artefacts_in_range_count: if matches!(item.item_id, 8230004 | 8330005) {
                    physical_artefacts_in_range(item, &bag)
                } else {
                    0
                },
                resonance_artefact_count: if item.item_id == 8320511 {
                    crate::rouge::artifact_rules::layout_counts(&bag)
                        .tag_counts
                        .get(&5)
                        .copied()
                        .unwrap_or_default()
                } else {
                    0
                },
                electric_artefact_count: if matches!(item.item_id, 8330816 | 8320811) {
                    crate::rouge::artifact_rules::layout_counts(&bag)
                        .tag_counts
                        .get(&8)
                        .copied()
                        .unwrap_or_default()
                } else {
                    0
                },
            });
        }
        fn predicate(
            value: crate::rouge::artifact_rules::AttackPredicate,
        ) -> battle::rouge::AttackPredicate {
            use crate::rouge::artifact_rules::AttackPredicate as P;
            use battle::rouge::AttackPredicate as B;
            match value {
                P::RankAtLeast(rank) => B::RankAtLeast(rank),
                P::Support => B::Support,
                P::ExtraAction => B::ExtraAction,
                P::NonExtraAction => B::NonExtraAction,
                P::HasBullet => B::HasBullet,
                P::NonUltimate => B::NonUltimate,
                P::Ultimate => B::Ultimate,
                P::All(values) => B::All(values.into_iter().map(predicate).collect()),
            }
        }
        context.conditional_modifiers =
            crate::rouge::artifact_rules::attack_modifiers(config::configs::get(), &bag)
                .into_iter()
                .map(|rule| battle::rouge::ConditionalModifier {
                    source_uid: rule.source_uid,
                    item_id: rule.item_id,
                    predicate: predicate(rule.predicate),
                    attr_id: rule.attr_id,
                    value: rule.value,
                })
                .collect();
        if let Some(attacker) = &mut built.fight.attacker {
            // Original Rouge uses the catalyst's active skills (type 1) on
            // this panel. The capture lists them in reverse config order.
            if let Some(style) = config::configs::get().rouge_style.get(start.style) {
                attacker.skill_infos = style
                    .active_skills
                    .split('#')
                    .rev()
                    .filter_map(|id| id.parse::<i32>().ok())
                    .filter_map(|id| config::configs::get().rouge_active_skill.get(id))
                    .map(|skill| sonettobuf::PlayerSkillInfo {
                        skill_id: Some(skill.id),
                        cd: Some(0),
                        need_power: Some(skill.power_cost),
                        r#type: Some(1),
                    })
                    .collect();
            }
            // FightHelper uses the fourth '#' segment for support-card rank
            // transitions. Keys are the deployed owners; expose their selected
            // support group's actual replacement-aware skill sequence.
            let mut skills = serde_json::Map::new();
            for support in &context.support_skills {
                let group = team
                    .battle_hero_list
                    .iter()
                    .find(|slot| slot.support_hero_id == Some(support.hero_id))
                    .and_then(|slot| slot.support_hero_skill)
                    .unwrap_or(1);
                skills.insert(
                    support.owner_uid.to_string(),
                    if group == 2 {
                        serde_json::json!({"skill2": support.skill_ids})
                    } else {
                        serde_json::json!({"skill1": support.skill_ids})
                    },
                );
            }
            attacker.ex_team_str = Some(format!(
                "{}#{}#{}#{}",
                run.coin,
                run.power,
                run.power_limit,
                serde_json::Value::Object(skills)
            ));
        }
        built.rouge = Some(context);
        if !unsupported.is_empty() {
            tracing::debug!(?unsupported, "unsupported Rouge numeric attribute fields");
        }
        crate::rouge::flow::apply_team_life(&mut built.fight, &team)?;
    }
    Ok(built)
}

async fn load_roster(
    db: &SqlitePool,
    player_id: i64,
    plan: &BattleRosterPlan,
    fight_group: &FightGroup,
    rouge_team: Option<&sonettobuf::RougeTeamInfo>,
) -> Result<BattleRoster> {
    let (_, player_level, _) =
        database::db::game::player_infos::get_user_basic_info(db, player_id).await?;
    let heroes = UserHeroModel::new(player_id, db.clone());
    let mut fighters = Vec::new();
    for uid in plan.hero_uids().iter().copied() {
        let hero = heroes.get_uid(uid).await?;
        let equips = load_equips(db, &hero, fight_group, rouge_team).await?;
        fighters.push(BattleFighter {
            hero: hero_build_input(&hero),
            equips: equips.iter().map(equipment_build_input).collect(),
        });
    }

    Ok(BattleRoster {
        user_id: player_id,
        player_level,
        fighters,
        compose_support: load_compose_support(db, &heroes, plan).await?,
    })
}

async fn load_equips(
    db: &SqlitePool,
    hero: &HeroData,
    fight_group: &FightGroup,
    rouge_team: Option<&sonettobuf::RougeTeamInfo>,
) -> Result<Vec<Equipment>> {
    let requested = fight_group
        .equips
        .iter()
        .find(|equip| equip.hero_uid == Some(hero.record.uid))
        .map(|equip| equip.equip_uid.as_slice())
        .unwrap_or_default();
    let mut requested = requested.iter().copied().filter(|uid| *uid != 0);
    let saved_rouge_uid = rouge_team.and_then(|team| team.battle_hero_list.iter()
        .find(|slot| slot.hero_id == Some(hero.record.hero_id))
        .and_then(|slot| slot.equip_uid));
    let selected_uid = requested.next().or(saved_rouge_uid).unwrap_or(hero.record.default_equip_uid);
    ensure!(
        requested.all(|uid| uid == selected_uid),
        "multiple primary psychubes selected for hero {}",
        hero.record.uid
    );

    let model = UserEquipmentModel::new(hero.record.user_id, db.clone());
    let mut equips = Vec::new();
    if selected_uid != 0 {
        equips.push(model.get_equip(selected_uid).await?);
    }
    let companions = equips
        .iter()
        .filter_map(|equip| {
            config::configs::get().linked_psychube_id(hero.record.hero_id, equip.equip_id)
        })
        .collect::<Vec<_>>();
    if !companions.is_empty() {
        let owned = EquipmentModel::get_all(&model).await?;
        for equip_id in companions {
            if !equips.iter().any(|equip| equip.equip_id == equip_id)
                && let Some(equip) = owned.iter().find(|equip| equip.equip_id == equip_id)
            {
                equips.push(equip.clone());
            }
        }
    }
    Ok(equips)
}

async fn load_compose_support(
    db: &SqlitePool,
    heroes: &UserHeroModel,
    plan: &BattleRosterPlan,
) -> Result<Option<HeroBuildInput>> {
    let Some(selection) = plan.compose_support() else {
        return Ok(None);
    };
    let hero = if let Some(uid) = selection.hero_uid {
        get_hero_by_uid(db, uid).await?
    } else {
        heroes.get_hero(selection.hero_id).await?
    };
    Ok(Some(hero_build_input(&hero)))
}

fn hero_build_input(hero: &HeroData) -> HeroBuildInput {
    let record = &hero.record;
    let template = hero
        .talent_templates
        .iter()
        .find(|(template, _)| template.template_id == record.use_talent_template_id)
        .or_else(|| hero.talent_templates.first());
    let cubes = template
        .filter(|(_, cubes)| !cubes.is_empty())
        .map(|(_, cubes)| cubes.as_slice())
        .unwrap_or(&hero.talent_cubes);
    HeroBuildInput {
        uid: record.uid,
        user_id: record.user_id,
        hero_id: record.hero_id,
        skin: record.skin,
        level: record.level,
        rank: record.rank,
        ex_skill_level: record.ex_skill_level,
        talent: record.talent,
        talent_style: template
            .map(|(template, _)| template.style)
            .unwrap_or_default(),
        talent_placements: cubes.iter().map(|cube| cube.cube_id).collect(),
        destiny_rank: record.destiny_rank,
        destiny_stone: record.destiny_stone,
        extra_str: record.extra_str.clone(),
    }
}

fn equipment_build_input(equip: &Equipment) -> EquipmentBuildInput {
    EquipmentBuildInput {
        uid: equip.uid,
        equip_id: equip.equip_id,
        level: equip.level,
        break_level: equip.break_lv,
        refine_level: equip.refine_lv,
    }
}

#[cfg(test)]
mod tests;

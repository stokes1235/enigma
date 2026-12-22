use super::closure::{apply_destiny, configured_skill_ids, enqueue, enqueue_monster_skills};
use super::*;

#[derive(Debug)]
pub(crate) struct Pending {
    pub(crate) id: i32,
    pub(crate) path: String,
}

pub(crate) fn collect_hero_roots(
    options: &Options,
    hero_id: i32,
    db: &config::GameDB,
    skills: &mut VecDeque<Pending>,
    report: &mut Report,
) -> Result<()> {
    if !options.json
        && let Some((stone, rank)) = options.destiny_stone.zip(options.destiny_rank)
    {
        println!("destiny_stone={stone} rank={rank}");
    }
    if !options.json
        && let Some((psychube_id, level)) = options.psychube_id.zip(options.psychube_level)
    {
        println!("psychube={psychube_id} skill_rank={level}");
    }
    collect_hero_build_roots(
        hero_id,
        options.psychube_id.zip(options.psychube_level),
        options.destiny_stone.zip(options.destiny_rank),
        db,
        skills,
        report,
    )
}

pub(crate) fn collect_hero_build_roots(
    hero_id: i32,
    psychube: Option<(i32, i32)>,
    destiny_selection: Option<(i32, i32)>,
    db: &config::GameDB,
    skills: &mut VecDeque<Pending>,
    report: &mut Report,
) -> Result<()> {
    db.character
        .get(hero_id)
        .with_context(|| format!("hero {hero_id} is missing from character config"))?;

    let destiny = if let Some((stone, rank)) = destiny_selection {
        let choices = Destiny::stones(db, hero_id);
        if !choices.contains(&stone) {
            bail!("destiny stone {stone} is not available to hero {hero_id}; choices={choices:?}");
        }
        let max_rank = Destiny::rank_limit(db, stone);
        if rank <= 0 || rank > max_rank {
            bail!("destiny rank {rank} is invalid for stone {stone}; valid=1..={max_rank}");
        }
        Destiny::exchanges(db, stone, rank)
    } else {
        None
    };

    if let Some((psychube_id, level)) = psychube {
        if db.equip.get(psychube_id).is_none() {
            bail!("psychube {psychube_id} is missing from equip config");
        }
        if !db
            .equip_skill
            .iter()
            .any(|row| row.id == psychube_id && row.skill_lv == level)
        {
            let levels = db
                .equip_skill
                .iter()
                .filter(|row| row.id == psychube_id)
                .map(|row| row.skill_lv)
                .collect::<Vec<_>>();
            bail!("psychube level {level} is invalid for {psychube_id}; choices={levels:?}");
        }
    }

    let destiny_stone = destiny_selection
        .map(|(stone, _)| stone)
        .unwrap_or_default();
    let destiny_rank = destiny_selection.map(|(_, rank)| rank).unwrap_or_default();
    let ranks = db
        .character_rank
        .iter()
        .filter(|row| row.hero_id == hero_id)
        .map(|row| row.rank)
        .collect::<BTreeSet<_>>();
    let mut levels = BTreeSet::from([0]);
    levels.extend(
        db.skill_ex_level
            .iter()
            .filter(|row| row.hero_id == hero_id)
            .map(|row| row.skill_level),
    );
    levels.extend(
        Destiny::portrait_rows(db, destiny_stone, destiny_rank, i32::MAX)
            .map(|row| row.skill_level),
    );
    let mut character_kit_reachable = false;
    let mut seen = BTreeSet::new();
    for level in levels {
        let device = battle::tooling::configured_conduit_skill_ids_for_rank(
            db,
            hero_id,
            level,
            destiny_stone,
            destiny_rank,
        )
        .map_err(|error| anyhow::anyhow!("resolve configured device skills: {error}"))?;
        if let Some(ids) = &device {
            for &id in ids {
                enqueue(
                    skills,
                    id,
                    format!("hero {hero_id} > device Portrait {level}"),
                );
            }
        }
        if let Some(group) = db
            .character_qte_group(hero_id, level, destiny_stone, destiny_rank)
            .and_then(|id| {
                db.fight_qte_skillgroup
                    .iter()
                    .find(|row| row.qte_goup_id == id)
            })
        {
            for id in [
                group.active_id,
                group.passive_id1,
                group.passive_id2,
                group.end_id,
            ] {
                if id > 0 && seen.insert(id) {
                    enqueue(skills, id, format!("hero {hero_id} > QTE Portrait {level}"));
                }
            }
        }
        for &rank in &ranks {
            let build = battle::tooling::entity::HeroBuildInput {
                hero_id,
                rank,
                ex_skill_level: level,
                destiny_stone,
                destiny_rank,
                ..Default::default()
            };
            let (first, second, ultimate, passives) =
                battle::tooling::configured_hero_skills(db, &build, psychube);
            let path = format!("hero {hero_id} > rank {rank} Portrait {level}");
            if device.is_none() {
                character_kit_reachable = true;
                for (label, group) in [
                    ("skill group 1", first),
                    ("skill group 2", second),
                    ("ultimate", vec![ultimate]),
                ] {
                    for id in group {
                        if seen.insert(id) {
                            enqueue(skills, id, format!("{path} {label}"));
                        }
                    }
                }
            }
            for passive in passives {
                if seen.insert(passive.skill_id) {
                    enqueue(
                        skills,
                        passive.skill_id,
                        format!(
                            "{path} > {:?} {} rank {}",
                            passive.source.kind, passive.source.source_id, passive.source.rank
                        ),
                    );
                }
            }
        }
    }
    if character_kit_reachable {
        for gear in db.gear_rows(hero_id) {
            let path = format!(
                "hero {hero_id} > gear {}#{} Portrait {}",
                gear.first_id, gear.second_id, gear.skill_level
            );
            enqueue_kit_tier(
                skills,
                &path,
                [
                    configured_skill_ids(&gear.skill_group1, db),
                    configured_skill_ids(&gear.skill_group2, db),
                ],
                gear.skill_ex,
                destiny.as_ref(),
            );
            for skill_id in configured_skill_ids(&gear.passive_skill, db) {
                enqueue(skills, skill_id, format!("{path} passive"));
            }
            if !gear.exchange_skills.trim().is_empty() {
                report.warning(format!(
                    "GearExchangeSkillsUnsupported path={path} raw={:?}",
                    gear.exchange_skills
                ));
            }
        }
        for talent in db.talent_tree_rows(hero_id) {
            for level in 0..=5 {
                let (added, exchanges) = config::GameDB::talent_skills_at(talent, level);
                let path = format!(
                    "hero {hero_id} > talent {} Portrait {level}",
                    talent.talent_id
                );
                let targets = exchanges
                    .split('|')
                    .filter_map(|pair| pair.split_once('#').map(|(_, to)| to));
                for skill_id in configured_skill_ids(added, db)
                    .into_iter()
                    .chain(targets.flat_map(|to| configured_skill_ids(to, db)))
                {
                    enqueue(skills, skill_id, path.clone());
                }
            }
        }
    }
    if destiny_selection.is_none() && !Destiny::stones(db, hero_id).is_empty() {
        report.warning(format!(
            "DestinyStoneNotSelected path=hero {hero_id} choices={:?}",
            Destiny::stones(db, hero_id)
        ));
    }
    Ok(())
}

fn enqueue_kit_tier(
    skills: &mut VecDeque<Pending>,
    path: &str,
    groups: [Vec<i32>; 2],
    ex_skill: i32,
    destiny: Option<&std::collections::HashMap<i32, i32>>,
) {
    for (index, mut group) in groups.into_iter().enumerate() {
        apply_destiny(&mut group, destiny);
        for skill_id in group {
            enqueue(
                skills,
                skill_id,
                format!("{path} skill group {}", index + 1),
            );
        }
    }
    let ex_skill = destiny
        .and_then(|map| map.get(&ex_skill).copied())
        .unwrap_or(ex_skill);
    if ex_skill > 0 {
        enqueue(skills, ex_skill, format!("{path} ultimate"));
    }
}

pub(crate) fn collect_episode_roots(
    episode_id: i32,
    db: &config::GameDB,
    skills: &mut VecDeque<Pending>,
    report: &mut Report,
) -> Result<()> {
    let episode = db
        .episode
        .get(episode_id)
        .with_context(|| format!("episode {episode_id} is missing"))?;
    collect_battle_roots(episode_id, episode.battle_id, db, skills, report)
}

pub(crate) fn collect_battle_roots(
    episode_id: i32,
    battle_id: i32,
    db: &config::GameDB,
    skills: &mut VecDeque<Pending>,
    report: &mut Report,
) -> Result<()> {
    let battle = db
        .battle
        .get(battle_id)
        .with_context(|| format!("battle {battle_id} is missing"))?;
    for entry in battle
        .trial_heros
        .split('|')
        .filter(|entry| !entry.is_empty())
    {
        let Some(trial_id) = entry
            .split('#')
            .next()
            .and_then(|value| value.parse::<i32>().ok())
        else {
            report.error(format!(
                "InvalidTrialHero path=episode {episode_id} > battle {battle_id} raw={entry:?}"
            ));
            continue;
        };
        let path = format!("episode {episode_id} > battle {battle_id} > trial {trial_id}");
        for skill_id in battle::tooling::configured_trial_skill_ids(trial_id)
            .map_err(|error| anyhow::anyhow!("{path}: {error}"))?
        {
            enqueue(skills, skill_id, path.clone());
        }
    }
    for group_id in split_ids(&battle.monster_group_ids) {
        let Some(group) = db.monster_group.get(group_id) else {
            report.error(format!(
                "MissingMonsterGroup path=episode {episode_id} > battle {} group={group_id}",
                battle.id
            ));
            continue;
        };
        for monster_id in split_ids(&group.monster) {
            let path = format!(
                "episode {episode_id} > battle {battle_id} > group {group_id} > monster {monster_id}"
            );
            enqueue_monster_skills(db, monster_id, &path, skills, report);
        }
    }
    for rule_id in split_ids(&battle.addition_rule)
        .into_iter()
        .chain(split_ids(&battle.hidden_rule))
        .filter(|rule_id| db.rule.get(*rule_id).is_some())
    {
        let rule = db.rule.get(rule_id).unwrap();
        for skill_id in configured_skill_ids(&rule.effect, db) {
            enqueue(
                skills,
                skill_id,
                format!("episode {episode_id} > battle {battle_id} > rule {rule_id}"),
            );
        }
    }
    Ok(())
}

pub(crate) fn collect_tower_assist_boss_roots(
    tower_id: i32,
    db: &config::GameDB,
    skills: &mut VecDeque<Pending>,
) -> Result<()> {
    let boss = db
        .tower_assist_boss
        .iter()
        .find(|boss| boss.tower_id == tower_id)
        .with_context(|| format!("tower {tower_id} is missing its assist boss config"))?;
    let path = format!("tower {tower_id} > assist boss {}", boss.boss_id);
    for skill_id in configured_skill_ids(&boss.active_skills, db)
        .into_iter()
        .chain(configured_skill_ids(&boss.passive_skills, db))
        .chain(configured_skill_ids(&boss.teach_skills, db))
    {
        enqueue(skills, skill_id, path.clone());
    }
    for form in db
        .tower_assist_boss_change
        .iter()
        .filter(|form| form.boss_id == boss.boss_id)
    {
        let form_path = format!("{path} > form {}", form.form);
        for skill_id in configured_skill_ids(&form.active_skills, db)
            .into_iter()
            .chain(configured_skill_ids(&form.passive_skills, db))
            .chain(configured_skill_ids(&form.replace_passive_skills, db))
        {
            enqueue(skills, skill_id, form_path.clone());
        }
    }
    Ok(())
}

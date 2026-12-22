use super::attacker::{Attacker, BattleRoster};
use crate::engine::fight::{defender::Defender, versions};
use anyhow::Result;
use sonettobuf::{Fight, FightGroup, fight::FightActType};

pub struct BuiltFight {
    pub fight: Fight,
    pub player_level: i32,
    pub ex_attributes: Vec<(i64, sonettobuf::HeroExAttribute)>,
    pub sp_attributes: Vec<(i64, sonettobuf::HeroSpAttribute)>,
    pub rouge: Option<crate::rouge::RougeContext>,
    pub(crate) battle_rule_skills: Vec<crate::engine::fight::rules::OwnedBattleSkill>,
}

impl BuiltFight {
    /// Activity loadouts encode `rule type#skill`, unlike battle rules' `side#rule`.
    pub fn apply_attacker_skill_rules(
        &mut self,
        tables: &config::GameDB,
        rules: &str,
    ) -> Result<()> {
        use crate::engine::fight::rules::{ATTACKER_SIDE_UID, OwnedBattleSkill};
        let entries = rules
            .split('|')
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                let (kind, skill) = entry
                    .split_once('#')
                    .ok_or_else(|| anyhow::anyhow!("invalid activity skill rule {entry}"))?;
                let kind: i32 = kind.parse()?;
                let skill: i32 = skill.parse()?;
                anyhow::ensure!(
                    matches!(kind, 1 | 6) && tables.skill.get(skill).is_some(),
                    "unsupported activity skill rule {entry}"
                );
                Ok((kind, skill))
            })
            .collect::<Result<Vec<_>>>()?;
        for (kind, skill_id) in entries {
            if kind == 6 {
                let skill = OwnedBattleSkill {
                    owner_uid: ATTACKER_SIDE_UID,
                    skill_id,
                };
                if !self.battle_rule_skills.contains(&skill) {
                    self.battle_rule_skills.push(skill);
                }
            } else if let Some(team) = self.fight.attacker.as_mut() {
                for hero in team.entitys.iter_mut().chain(&mut team.sub_entitys) {
                    if !hero.passive_skill.contains(&skill_id) {
                        hero.passive_skill.push(skill_id);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn apply_attacker_rules(&mut self, tables: &config::GameDB, rules: &[i32]) -> Result<()> {
        use crate::engine::fight::rules::{ATTACKER_SIDE_UID, AdditionRuleType, OwnedBattleSkill};
        for id in rules {
            let row = tables
                .rule
                .get(*id)
                .ok_or_else(|| anyhow::anyhow!("missing attacker rule {id}"))?;
            let skill_id = row.effect.parse::<i32>()?;
            match AdditionRuleType::from_id(row.r#type) {
                Some(AdditionRuleType::FightSkill) => {
                    self.battle_rule_skills.push(OwnedBattleSkill {
                        owner_uid: ATTACKER_SIDE_UID,
                        skill_id,
                    })
                }
                Some(AdditionRuleType::Skill) => {
                    if let Some(team) = self.fight.attacker.as_mut() {
                        for hero in team.entitys.iter_mut().chain(&mut team.sub_entitys) {
                            hero.passive_skill.push(skill_id);
                        }
                    }
                }
                _ => anyhow::bail!("unsupported attacker rule type {} for {id}", row.r#type),
            }
        }
        Ok(())
    }

    /// Restore the frozen inputs for a Rouge dungeon without loading a live roster.
    pub fn from_rouge_snapshot(
        fight: Fight,
        player_level: i32,
        ex_attributes: Vec<(i64, sonettobuf::HeroExAttribute)>,
        sp_attributes: Vec<(i64, sonettobuf::HeroSpAttribute)>,
        rouge: Option<crate::rouge::RougeContext>,
    ) -> Self {
        Self {
            fight,
            player_level,
            ex_attributes,
            sp_attributes,
            rouge,
            battle_rule_skills: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct FightOptions {
    pub is_balance: bool,
    pub use_record: bool,
}

pub fn build_fight(
    catalog: crate::catalog::BattleCatalog,
    roster: &BattleRoster,
    episode_id: i32,
    battle_id: i32,
    fight_group: &FightGroup,
    options: FightOptions,
    params: Option<&str>,
) -> Result<BuiltFight> {
    let mut attacker = Attacker::get(
        catalog,
        roster,
        episode_id,
        battle_id,
        options.is_balance,
        fight_group,
        params,
    )?;
    let defender_uid_offset = attacker.reserved_uid_offset;
    let mut defender = Defender::configured(catalog, battle_id, defender_uid_offset)?;
    attacker.team.sp_entitys = defender.attacker_sp_entitys;
    attacker.team.sp_fight_entities = defender.attacker_sp_fight_entities;
    apply_battle_rules(
        catalog,
        episode_id,
        battle_id,
        &mut attacker.team,
        &mut defender.team,
    )?;

    Ok(BuiltFight {
        player_level: roster.player_level,
        fight: Fight {
            attacker: Some(attacker.team),
            defender: Some(defender.team),
            cur_round: Some(1),
            max_round: Some(defender.max_round),
            is_finish: Some(false),
            cur_wave: Some(1),
            battle_id: Some(battle_id),
            version: Some(versions::current(catalog)?),
            is_record: Some(options.use_record),
            episode_id: Some(episode_id),
            fight_act_type: Some(FightActType::Normal.into()),
            last_change_hero_uid: Some(0),
            progress: Some(0),
            progress_max: Some(0),
            fight_task_box: Some(crate::engine::manager::fight_task::configured_box(
                catalog, episode_id,
            )?),
            ..Default::default()
        },
        ex_attributes: attacker.ex_attributes,
        sp_attributes: attacker.sp_attributes,
        rouge: None,
        battle_rule_skills: Vec::new(),
    })
}

fn apply_battle_rules(
    catalog: crate::catalog::BattleCatalog,
    episode_id: i32,
    battle_id: i32,
    attacker: &mut sonettobuf::FightTeam,
    defender: &mut sonettobuf::FightTeam,
) -> Result<()> {
    let fight = sonettobuf::Fight {
        episode_id: Some(episode_id),
        battle_id: Some(battle_id),
        ..Default::default()
    };
    let mut attacker_rules = Vec::new();
    let mut defender_rules = Vec::new();
    for rule in catalog.battle_rules(&fight) {
        if rule.rule_type == crate::engine::fight::rules::AdditionRuleType::FightSkill {
            continue;
        }
        match rule.side {
            crate::engine::fight::rules::BattleRuleSide::Attacker => {
                attacker_rules.push(rule.skill_id)
            }
            crate::engine::fight::rules::BattleRuleSide::Defender => {
                defender_rules.push(rule.skill_id)
            }
            crate::engine::fight::rules::BattleRuleSide::Both => {
                attacker_rules.push(rule.skill_id);
                defender_rules.push(rule.skill_id);
            }
        }
    }

    for entity in attacker
        .entitys
        .iter_mut()
        .chain(&mut attacker.sub_entitys)
        .chain(&mut attacker.sp_entitys)
        .chain(&mut attacker.sp_fight_entities)
    {
        entity.passive_skill.extend(attacker_rules.iter().copied());
    }
    for entity in defender
        .entitys
        .iter_mut()
        .chain(&mut defender.sub_entitys)
        .chain(&mut defender.sp_entitys)
        .chain(&mut defender.sp_fight_entities)
    {
        entity
            .passive_skill
            .splice(0..0, defender_rules.iter().copied());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::apply_battle_rules;

    #[test]
    fn tower_battle_rules_keep_their_configured_side_and_order() {
        crate::test_support::init_config();
        let entity = || sonettobuf::FightEntityInfo {
            passive_skill: vec![99],
            ..Default::default()
        };
        let mut attacker = sonettobuf::FightTeam {
            entitys: vec![entity()],
            ..Default::default()
        };
        let mut defender = sonettobuf::FightTeam {
            entitys: vec![entity()],
            ..Default::default()
        };

        apply_battle_rules(
            crate::catalog::BattleCatalog::new(crate::test_support::game_data()),
            90002501,
            9000303,
            &mut attacker,
            &mut defender,
        )
        .unwrap();

        assert_eq!(
            attacker.entitys[0].passive_skill,
            vec![99, 22_301_961, 90_120_002]
        );
        assert_eq!(
            defender.entitys[0].passive_skill,
            vec![370_003_003, 22_301_962, 370_003_013, 99]
        );
    }
}

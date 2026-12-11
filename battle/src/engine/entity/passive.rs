use std::collections::HashMap;

use super::{
    destiny::Destiny,
    input::{EquipmentBuildInput, HeroBuildInput},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PassiveSourceKind {
    #[default]
    Unknown,
    Insight,
    Psychube,
    Destiny,
    BattleRule,
    Extra,
    Rank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PassiveSource {
    pub kind: PassiveSourceKind,
    /// Insight/skill level for `Insight`, destiny rank for `Destiny`.
    pub rank: i32,
    /// Destiny stone id for `Destiny`, equip id for `Psychube`.
    pub source_id: i32,
}

impl PassiveSource {
    pub fn new(kind: PassiveSourceKind) -> Self {
        Self {
            kind,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassiveSkill {
    pub skill_id: i32,
    pub source: PassiveSource,
}

pub struct Passive;

impl Passive {
    pub fn get(
        hero: &HeroBuildInput,
        equips: &[EquipmentBuildInput],
        destiny: Option<&HashMap<i32, i32>>,
    ) -> Vec<PassiveSkill> {
        Self::for_build(
            crate::catalog::BattleCatalog::global().game_data(),
            hero,
            equips,
            destiny,
        )
    }

    pub(crate) fn for_build(
        game: &config::GameDB,
        hero: &HeroBuildInput,
        equips: &[EquipmentBuildInput],
        destiny: Option<&HashMap<i32, i32>>,
    ) -> Vec<PassiveSkill> {
        let mut passives = Self::at_rank(game, hero.hero_id, hero.rank);
        Self::apply_upgrades(
            game,
            &mut passives,
            hero.hero_id,
            hero.ex_skill_level,
            destiny,
            hero.destiny_rank,
            hero.destiny_stone,
        );
        Self::append_destiny_passives(
            &mut passives,
            hero.hero_id,
            hero.destiny_stone,
            hero.destiny_rank,
        );
        if let Some(gear) = game.equipped_gear(hero.hero_id, &hero.extra_str, hero.ex_skill_level) {
            if !gear.exchange_skills.trim().is_empty() {
                tracing::warn!(
                    hero_id = hero.hero_id,
                    exchange_skills = %gear.exchange_skills,
                    "gear exchangeSkills are not supported"
                );
            }
            passives.extend(
                gear.passive_skill
                    .split('|')
                    .filter_map(|id| id.trim().parse().ok())
                    .map(|skill_id| PassiveSkill {
                        skill_id,
                        source: PassiveSource::new(PassiveSourceKind::Extra),
                    }),
            );
        }
        // Added skills go in first: a later talent can exchange one an earlier talent added.
        passives.extend(
            game.talent_new_skills(hero.hero_id, &hero.extra_str, hero.ex_skill_level)
                .into_iter()
                .map(|skill_id| PassiveSkill {
                    skill_id,
                    source: PassiveSource::new(PassiveSourceKind::Extra),
                }),
        );
        let talents = game.talent_exchanges(hero.hero_id, &hero.extra_str, hero.ex_skill_level);
        for passive in &mut passives {
            passive.skill_id = super::skill::talent_exchange(passive.skill_id, &talents);
        }
        for equip in equips {
            passives.extend(Self::psychube_from(
                game,
                equip.equip_id,
                Some(equip.refine_level),
            ));
        }
        passives
    }

    pub fn for_config(
        hero_id: i32,
        psychube: Option<(i32, i32)>,
        destiny: Option<(i32, i32)>,
    ) -> Vec<PassiveSkill> {
        Self::configured(
            crate::catalog::BattleCatalog::global().game_data(),
            hero_id,
            psychube,
            destiny,
        )
    }

    pub fn configured(
        game: &config::GameDB,
        hero_id: i32,
        psychube: Option<(i32, i32)>,
        destiny: Option<(i32, i32)>,
    ) -> Vec<PassiveSkill> {
        let ex_level = game
            .skill_ex_level
            .iter()
            .filter(|row| row.hero_id == hero_id)
            .map(|row| row.skill_level)
            .max()
            .unwrap_or_default();
        Self::loadout(game, hero_id, ex_level, psychube, destiny)
    }

    pub fn for_loadout(
        hero_id: i32,
        ex_level: i32,
        psychube: Option<(i32, i32)>,
        destiny: Option<(i32, i32)>,
    ) -> Vec<PassiveSkill> {
        Self::loadout(
            crate::catalog::BattleCatalog::global().game_data(),
            hero_id,
            ex_level,
            psychube,
            destiny,
        )
    }

    fn loadout(
        game: &config::GameDB,
        hero_id: i32,
        ex_level: i32,
        psychube: Option<(i32, i32)>,
        destiny: Option<(i32, i32)>,
    ) -> Vec<PassiveSkill> {
        let (destiny_stone, destiny_rank) = destiny.unwrap_or_default();
        let destiny = Destiny::exchanges(game, destiny_stone, destiny_rank);
        let mut passives = Self::base(game, hero_id);
        Self::apply_upgrades(
            game,
            &mut passives,
            hero_id,
            ex_level,
            destiny.as_ref(),
            destiny_rank,
            destiny_stone,
        );
        Self::append_destiny_passives(&mut passives, hero_id, destiny_stone, destiny_rank);
        if let Some((psychube_id, psychube_level)) = psychube {
            passives.extend(Self::psychube_from(game, psychube_id, Some(psychube_level)));
        }
        passives
    }

    pub fn for_ranked_loadout(
        hero_id: i32,
        rank: i32,
        ex_level: i32,
        psychube: Option<(i32, i32)>,
        destiny: Option<(i32, i32)>,
    ) -> Vec<PassiveSkill> {
        Self::ranked(
            crate::catalog::BattleCatalog::global().game_data(),
            hero_id,
            rank,
            ex_level,
            psychube,
            destiny,
        )
    }

    pub(crate) fn ranked(
        game: &config::GameDB,
        hero_id: i32,
        rank: i32,
        ex_level: i32,
        psychube: Option<(i32, i32)>,
        destiny: Option<(i32, i32)>,
    ) -> Vec<PassiveSkill> {
        let mut passives = Self::at_rank(game, hero_id, rank);

        let (destiny_stone, destiny_rank) = destiny.unwrap_or_default();
        let destiny = Destiny::exchanges(game, destiny_stone, destiny_rank);
        Self::apply_upgrades(
            game,
            &mut passives,
            hero_id,
            ex_level,
            destiny.as_ref(),
            destiny_rank,
            destiny_stone,
        );
        Self::append_destiny_passives(&mut passives, hero_id, destiny_stone, destiny_rank);
        if let Some((psychube_id, psychube_level)) = psychube {
            passives.extend(Self::psychube_from(game, psychube_id, Some(psychube_level)));
        }
        passives
    }

    fn at_rank(game: &config::GameDB, hero_id: i32, rank: i32) -> Vec<PassiveSkill> {
        let insight_level = game
            .character_rank_passive_level(hero_id, rank)
            .unwrap_or_default();
        let mut passives = Self::base(game, hero_id)
            .into_iter()
            .filter(|passive| {
                passive.source.kind != PassiveSourceKind::Insight
                    || passive.source.rank <= insight_level
            })
            .collect::<Vec<_>>();
        let grants = game.character_rank
            .iter()
            .filter(|row| row.hero_id == hero_id && row.rank < rank)
            .flat_map(|row| row.effect.split('|'))
            .filter_map(|effect| effect.strip_prefix("5#")?.parse::<i32>().ok());
        for skill_id in grants {
            if passives.iter().all(|passive| passive.skill_id != skill_id) {
                passives.push(PassiveSkill {
                    skill_id,
                    source: PassiveSource::new(PassiveSourceKind::Rank),
                });
            }
        }
        passives
    }

    fn base(game: &config::GameDB, hero_id: i32) -> Vec<PassiveSkill> {
        if let Some(base_ids) = Self::activity_base(game, hero_id) {
            return base_ids
                .into_iter()
                .map(|skill_id| PassiveSkill {
                    skill_id,
                    source: PassiveSource::new(PassiveSourceKind::Extra),
                })
                .collect();
        }
        let mut rows = game
            .skill_passive_level
            .iter()
            .filter(|row| row.hero_id == hero_id && row.skill_passive != 0)
            .map(|row| (row.skill_level, row.skill_passive))
            .collect::<Vec<_>>();
        rows.sort_by_key(|(level, _)| if *level == 0 { i32::MAX } else { *level });
        rows.into_iter()
            .map(|(level, skill_id)| PassiveSkill {
                skill_id,
                source: PassiveSource {
                    kind: if level == 0 {
                        PassiveSourceKind::Rank
                    } else {
                        PassiveSourceKind::Insight
                    },
                    rank: level,
                    source_id: 0,
                },
            })
            .collect()
    }

    fn apply_upgrades(
        game: &config::GameDB,
        passives: &mut [PassiveSkill],
        hero_id: i32,
        ex_level: i32,
        destiny: Option<&HashMap<i32, i32>>,
        destiny_rank: i32,
        destiny_stone: i32,
    ) {
        let ex_map = Self::build_ex_map(game, hero_id, ex_level);
        for passive in passives {
            let base_id = passive.skill_id;
            let portrait_id = ex_map.get(&base_id).copied().unwrap_or(base_id);
            if let Some(&overridden) =
                destiny.and_then(|map| map.get(&portrait_id).or_else(|| map.get(&base_id)))
            {
                passive.skill_id = overridden;
                passive.source = PassiveSource {
                    kind: PassiveSourceKind::Destiny,
                    rank: destiny_rank,
                    source_id: destiny_stone,
                };
            } else {
                passive.skill_id = portrait_id;
            }
        }
    }

    fn append_destiny_passives(
        passives: &mut Vec<PassiveSkill>,
        hero_id: i32,
        stone: i32,
        rank: i32,
    ) {
        if hero_id == 3100 && stone == 310001 && rank > 0 {
            // The available facet exchange rows omit the separate harmony
            // passives; rank four replaces its rank-one harmony skill.
            let harmony = if rank >= 4 { 31000421 } else { 31000301 };
            for skill_id in [Some(harmony), (rank >= 2).then_some(31000321)]
                .into_iter()
                .flatten()
            {
                if !passives.iter().any(|passive| passive.skill_id == skill_id) {
                    passives.push(PassiveSkill {
                        skill_id,
                        source: PassiveSource {
                            kind: PassiveSourceKind::Destiny,
                            rank,
                            source_id: stone,
                        },
                    });
                }
            }
            return;
        }
        if hero_id == 3110 && stone == 311001 && rank > 0 {
            // The facet tables omit the separate Nuo Dance passive. At rank
            // three their counter replacements still point at the rank-two
            // area buffs; use the corresponding rank-three rows instead.
            if rank == 3 {
                for passive in passives.iter_mut() {
                    if (31100261..=31100265).contains(&passive.skill_id) {
                        passive.skill_id += 240;
                    }
                }
            }
            let skill_id = if rank >= 4 { 31100511 } else { 31100201 };
            if !passives.iter().any(|passive| passive.skill_id == skill_id) {
                passives.push(PassiveSkill {
                    skill_id,
                    source: PassiveSource {
                        kind: PassiveSourceKind::Destiny,
                        rank,
                        source_id: stone,
                    },
                });
            }
            return;
        }
        // These facet effects are described by skill rows but omitted from
        // exchangeSkills in the available 3.9 tables.
        let additions: &[(i32, i32)] = match (hero_id, stone) {
            (3032, 303201) => &[(1, 30320201)],
            (3062, 306201) => &[(1, 30620144), (4, 30620147)],
            (3020, 302001) => &[(1, 303020010), (2, 303020011), (3, 303020012)],
            (3073, 307301) => &[(1, 30730201)],
            (3070, 307001) => &[(2, 307001742), (3, 307001743)],
            (3111, 311101) => &[(1, 31110201), (3, 31110203)],
            (3081, 308101) => &[(1, 30810201)],
            (3088, 308801) => &[(1, 308801911), (1, 308801921), (3, 308802111)],
            _ => return,
        };
        for &(required_rank, skill_id) in additions {
            if rank >= required_rank && !passives.iter().any(|passive| passive.skill_id == skill_id)
            {
                passives.push(PassiveSkill {
                    skill_id,
                    source: PassiveSource {
                        kind: PassiveSourceKind::Destiny,
                        rank,
                        source_id: stone,
                    },
                });
            }
        }
    }

    pub(crate) fn psychube_from(
        game: &config::GameDB,
        equip_id: i32,
        skill_level: Option<i32>,
    ) -> Vec<PassiveSkill> {
        let mut rows = game.equip_skill.iter().filter(|row| row.id == equip_id);
        let row = if let Some(skill_level) = skill_level {
            rows.find(|row| row.skill_lv == skill_level)
        } else {
            rows.next()
        };
        let Some(row) = row else { return Vec::new() };
        let source = PassiveSource {
            kind: PassiveSourceKind::Psychube,
            rank: row.skill_lv,
            source_id: equip_id,
        };
        [row.skill, row.skill2]
            .into_iter()
            .filter(|skill_id| *skill_id != 0)
            .map(|skill_id| PassiveSkill { skill_id, source })
            .collect()
    }

    fn activity_base(game: &config::GameDB, hero_id: i32) -> Option<Vec<i32>> {
        if let Some(r) = game.activity174_role.iter().find(|r| r.hero_id == hero_id)
            && !r.passive_skill.is_empty()
        {
            return Some(
                r.passive_skill
                    .split('|')
                    .filter_map(|v| v.parse().ok())
                    .collect(),
            );
        }

        if let Some(r) = game.activity191_role.iter().find(|r| r.role_id == hero_id)
            && !r.passive_skill.is_empty()
        {
            return Some(
                r.passive_skill
                    .split('|')
                    .filter_map(|v| v.parse().ok())
                    .collect(),
            );
        }

        None
    }

    fn build_ex_map(game: &config::GameDB, hero_id: i32, ex_level: i32) -> HashMap<i32, i32> {
        let mut map = HashMap::new();

        for lvl in 1..=ex_level {
            if let Some(ex) = game
                .skill_ex_level
                .iter()
                .find(|s| s.hero_id == hero_id && s.skill_level == lvl)
            {
                for pair in ex.passive_skill.split('|') {
                    if let Some((d, a)) = pair.split_once('#')
                        && let (Ok(d), Ok(a)) = (d.parse::<i32>(), a.parse::<i32>())
                    {
                        map.insert(d, a);
                    }
                }
            }
        }

        map
    }
}

#[cfg(test)]
mod tests;

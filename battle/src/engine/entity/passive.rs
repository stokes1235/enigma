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
        Self::append_qte(
            game,
            &mut passives,
            hero.hero_id,
            hero.ex_skill_level,
            hero.destiny_stone,
            hero.destiny_rank,
        );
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
        let rank = game
            .character_rank
            .iter()
            .filter(|row| row.hero_id == hero_id)
            .map(|row| row.rank)
            .max()
            .unwrap_or_default();
        Self::ranked(game, hero_id, rank, ex_level, psychube, destiny)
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
        if let Some((psychube_id, psychube_level)) = psychube {
            passives.extend(Self::psychube_from(game, psychube_id, Some(psychube_level)));
        }
        Self::append_qte(
            game,
            &mut passives,
            hero_id,
            ex_level,
            destiny_stone,
            destiny_rank,
        );
        passives
    }

    fn append_qte(
        game: &config::GameDB,
        passives: &mut Vec<PassiveSkill>,
        hero: i32,
        portrait: i32,
        facet: i32,
        facet_rank: i32,
    ) {
        let Some(group) = game
            .character_qte_group(hero, portrait, facet, facet_rank)
            .and_then(|id| {
                game.fight_qte_skillgroup
                    .iter()
                    .find(|row| row.qte_goup_id == id)
            })
        else {
            return;
        };
        for skill_id in [group.passive_id1, group.passive_id2] {
            if skill_id > 0 && !passives.iter().any(|p| p.skill_id == skill_id) {
                passives.push(PassiveSkill {
                    skill_id,
                    source: PassiveSource::new(PassiveSourceKind::Extra),
                });
            }
        }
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
        let grants = game
            .character_rank
            .iter()
            .filter(|row| row.hero_id == hero_id && row.rank <= rank)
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
        // Activity templates can replace skills and grant all Insights up front.
        // Use them only for roles without an ordinary Insight progression.
        let mut rows = game
            .skill_passive_level
            .iter()
            .filter(|row| row.hero_id == hero_id && row.skill_passive != 0)
            .collect::<Vec<_>>();
        if rows.is_empty()
            && let Some(base_ids) = Self::activity_base(game, hero_id)
        {
            return base_ids
                .into_iter()
                .map(|skill_id| PassiveSkill {
                    skill_id,
                    source: PassiveSource::new(PassiveSourceKind::Extra),
                })
                .collect();
        }
        rows.sort_by_key(|row| (row.skill_level == 0, row.skill_level));
        let visible = rows.iter().map(|row| (row.skill_level, row.skill_passive));
        // Hidden parts of the same Insight trigger independently and can have
        // their own portrait replacements (37, Kaalaa Baunaa and Ezra).
        let hidden = rows.iter().flat_map(|row| {
            super::skill::split_ids(&row.ui_filter_skill)
                .into_iter()
                .map(move |id| (row.skill_level, id))
        });
        visible
            .chain(hidden)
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
        passives: &mut Vec<PassiveSkill>,
        hero_id: i32,
        ex_level: i32,
        destiny: Option<&HashMap<i32, i32>>,
        destiny_rank: i32,
        destiny_stone: i32,
    ) {
        let ex_map = Self::build_ex_map(game, hero_id, ex_level);
        for passive in passives.iter_mut() {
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
        Self::append_destiny_passives(passives, hero_id, destiny_stone, destiny_rank);
        // Final-facet portraits can upgrade both exchanged Insights and skills
        // introduced by the facet. A later portrait can replace an earlier one.
        for row in Destiny::portrait_rows(game, destiny_stone, destiny_rank, ex_level) {
            for entry in row
                .passive_skill
                .split('|')
                .chain(row.exchange_skill.split('|'))
            {
                let Some((from, to)) = entry.split_once('#') else {
                    continue;
                };
                let (Ok(from), Ok(to)) = (from.parse::<i32>(), to.parse::<i32>()) else {
                    continue;
                };
                for passive in passives.iter_mut().filter(|p| p.skill_id == from) {
                    passive.skill_id = to;
                    passive.source = PassiveSource {
                        kind: PassiveSourceKind::Destiny,
                        rank: destiny_rank,
                        source_id: destiny_stone,
                    };
                }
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
        // The 3.9 facets list replacements but omit standalone skill grants.
        // Only include independent effects here. For example, both Lilya
        // facets already trigger their rank-three follow-up from the cards.
        let additions: &[(i32, i32)] = match (hero_id, stone) {
            (3004, 300401) => &[(1, 303004010), (2, 303004011), (4, 303004013)],
            (3004, 300402) => &[(1, 303004020), (2, 303004021), (4, 303004023)],
            (3009, 300901) => &[(2, 30090144), (3, 30090145), (4, 30090146)],
            (3020, 302001) => &[(1, 303020010), (2, 303020011), (3, 303020012)],
            (3025, 302501) => &[(1, 228102), (4, 228103)],
            (3032, 303201) => &[(1, 30320201)],
            (3039, 303902) => &[(1, 303901441)],
            (3041, 304101) => &[(1, 30410241)],
            (3043, 304301) => &[(3, 30430144), (4, 30430145)],
            (3047, 304701) => &[(2, 30470161), (3, 30470171)],
            (3048, 304801) => &[(1, 30480241), (3, 30480242)],
            (3051, 305101) => &[(1, 30510144), (2, 30510145), (3, 30510146), (4, 30510147)],
            (3051, 305102) => &[(4, 30510201)],
            (3052, 305201) => &[(2, 303052011), (3, 303052010), (4, 303052018)],
            (3056, 305601) => &[(1, 30560151), (3, 30560152), (4, 30560153)],
            // Rank four replaces the periodic mycelium application itself.
            (3056, 305602) if rank >= 4 => &[(1, 30560204), (3, 30560206)],
            (3056, 305602) => &[(1, 30560202), (3, 30560206)],
            (3062, 306201) => &[(1, 30620144), (4, 30620147)],
            (3063, 306301) => &[(1, 30630151), (2, 30630161), (3, 30630171)],
            // The first rank grants its reader passive through buff 30650202.
            (3065, 306501) => &[(3, 30650202), (4, 30650203)],
            (3066, 306601) => &[(1, 30660151)],
            (3070, 307001) => &[(2, 307001742), (3, 307001743)],
            // The upgraded payout consumes the same stacks as the original.
            (3072, 307201) if rank >= 3 => &[(1, 303072010), (3, 303072012), (4, 303072013)],
            (3072, 307201) => &[(1, 303072010), (2, 303072011)],
            (3073, 307301) => &[(1, 30730201), (4, 30730202)],
            (3074, 307401) => &[(1, 2270001), (3, 2270002)],
            (3074, 307402) => &[(1, 30740203), (1, 30740213), (3, 30740253), (4, 30740263)],
            (3079, 307901) => &[(3, 307903033)],
            (3081, 308101) => &[(1, 30810201), (2, 30810251), (4, 30810301)],
            (3083, 308301) => &[(1, 308301911)],
            (3084, 308401) => &[(1, 230001), (2, 230002), (2, 230003)],
            (3086, 308601) => &[(1, 30864111), (2, 30864112), (3, 30864113)],
            (3087, 308701) => &[(1, 30870301), (2, 30870302)],
            (3088, 308801) => &[(1, 308801911), (1, 308801921), (3, 308802111)],
            (3094, 309401) => &[(3, 30941181)],
            (3095, 309501) => &[(2, 309501511)],
            (3097, 309701) => &[(1, 30970201)],
            (3111, 311101) => &[(1, 31110201), (3, 31110203)],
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

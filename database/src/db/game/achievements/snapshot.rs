use super::super::{activity_state::ActivityStateKind as Kind, block_packages};
use anyhow::Result;
use sqlx::{Sqlite, Transaction};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Facts {
    level: i32,
    login_days: i32,
    heroes: Vec<(i32, i32, i32, i32)>, // hero id, cumulative level, resonance, raw faith
    equips: Vec<(i32, i32)>,           // level, owned count
    episodes: HashMap<i32, i32>,
    packages: i32,
    buildings: i32,
    building_degree: i32,
    activity: Vec<(i32, i32, i32, i32, i32)>, // activity, kind, entry, state, progress
    focus: Vec<(i32, i32, i32)>,
    weekwalk: Vec<(i32, i32)>,
    cups: Vec<i32>,
    explore_finished: HashSet<i32>,
    hero_stories: HashSet<i32>,
    plots: HashSet<(i32, i32)>,
    events: HashSet<(String, i32, i32)>,
    rouge_difficulties: Vec<(i32, i32)>,
    rouge_ends: Vec<(i32, i32)>,
    rouge_events: Vec<i32>,
    rouge2_difficulty: i32,
    rouge2_ends: HashSet<i32>,
    rouge2_events: HashSet<i32>,
    trade_level: i32,
}

fn ids(raw: &str) -> Option<Vec<i32>> {
    raw.split('#')
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()
        .ok()
}
fn json_ids(raw: &str) -> HashSet<i32> {
    serde_json::from_str(raw).unwrap_or_default()
}
fn count(n: usize) -> i32 {
    n.min(i32::MAX as usize) as i32
}

impl Facts {
    pub(super) fn recover_plot_finishes(
        &mut self,
        saved: &HashMap<i32, crate::models::game::achievements::Achievement>,
    ) {
        for task in config::get()
            .achievement_task
            .iter()
            .filter(|t| t.listener_type == "HeroStoryPlotFinish" && t.max_progress == 1)
        {
            if !saved
                .get(&task.id)
                .is_some_and(|a| a.has_finish || a.progress >= 1)
            {
                continue;
            }
            if let Some(p) = ids(&task.listener_param) {
                if let [activity, group] = p.as_slice() {
                    self.plots.insert((*activity, *group));
                }
            }
        }
    }

    pub(super) async fn load(tx: &mut Transaction<'_, Sqlite>, user: i64) -> Result<Self> {
        let (level,login_days) = sqlx::query_as::<_,(i32,i32)>("SELECT users.level, COALESCE(player_info.total_login_days,0) FROM users LEFT JOIN player_info ON player_info.player_id=users.id WHERE users.id=?")
            .bind(user).fetch_optional(&mut **tx).await?.unwrap_or_default();
        let mut f = Self {
            level,
            login_days,
            ..Self::default()
        };
        f.heroes=sqlx::query_as("SELECT hero_id,MAX(level),MAX(talent),MAX(faith) FROM heroes WHERE user_id=? GROUP BY hero_id")
            .bind(user).fetch_all(&mut **tx).await?;
        f.equips = sqlx::query_as("SELECT level,count FROM equipment WHERE user_id=?")
            .bind(user)
            .fetch_all(&mut **tx)
            .await?;
        f.episodes = sqlx::query_as::<_, (i32, i32)>(
            "SELECT episode_id,MAX(star) FROM user_dungeons WHERE user_id=? GROUP BY episode_id",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?
        .into_iter()
        .collect();
        let packages:Vec<(i32,String,String)>=sqlx::query_as("SELECT block_package_id,used_block_ids,unused_block_ids FROM user_block_packages WHERE user_id=?")
            .bind(user).fetch_all(&mut **tx).await?;
        f.packages = count(packages.len());
        f.buildings = sqlx::query_scalar("SELECT COUNT(*) FROM user_buildings WHERE user_id=?")
            .bind(user)
            .fetch_one(&mut **tx)
            .await?;
        let mut block_degrees = HashMap::new();
        let tables = config::get();
        for (package, used, unused) in packages {
            let degree = tables
                .block_package
                .get(package)
                .map_or(0, |p| p.block_build_degree);
            for id in json_ids(&used).union(&json_ids(&unused)) {
                block_degrees.insert(*id, degree);
            }
        }
        let committed:Option<String>=sqlx::query_scalar("SELECT edit_snapshot FROM user_room_state WHERE user_id=? AND edit_snapshot IS NOT NULL")
            .bind(user).fetch_optional(&mut **tx).await?;
        let (blocks, buildings) = if let Some(payload) = committed {
            let info: sonettobuf::GetRoomInfoReply = serde_json::from_str(&payload)?;
            (
                info.infos
                    .into_iter()
                    .filter_map(|b| b.block_id)
                    .collect::<Vec<_>>(),
                info.building_infos
                    .into_iter()
                    .filter_map(|b| b.define_id)
                    .collect::<Vec<_>>(),
            )
        } else {
            (
                sqlx::query_scalar::<_, i32>("SELECT block_id FROM user_blocks WHERE user_id=?")
                    .bind(user)
                    .fetch_all(&mut **tx)
                    .await?,
                sqlx::query_scalar::<_, i32>(
                    "SELECT define_id FROM user_buildings WHERE user_id=? AND in_use=1",
                )
                .bind(user)
                .fetch_all(&mut **tx)
                .await?,
            )
        };
        for id in blocks {
            f.building_degree = f.building_degree.saturating_add(
                block_degrees
                    .get(&id)
                    .copied()
                    .or_else(|| block_packages::initial_block_build_degree(id))
                    .unwrap_or_default(),
            );
        }
        for id in buildings {
            f.building_degree = f
                .building_degree
                .saturating_add(tables.room_building.get(id).map_or(0, |b| b.build_degree));
        }
        f.activity=sqlx::query_as("SELECT activity_id,kind,entry_id,state,progress FROM user_activity_state WHERE user_id=?")
            .bind(user).fetch_all(&mut **tx).await?;
        f.focus = sqlx::query_as(
            "SELECT activity_id,stage_id,star FROM user_activity229_stages WHERE user_id=?",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?;
        f.weekwalk=sqlx::query_as("SELECT map_id,MAX(star) FROM user_weekwalk_battles WHERE user_id=? GROUP BY map_id,battle_id")
            .bind(user).fetch_all(&mut **tx).await?;
        f.cups = sqlx::query_scalar("SELECT result FROM user_weekwalk_v2_cups WHERE user_id=?")
            .bind(user)
            .fetch_all(&mut **tx)
            .await?;
        f.explore_finished = sqlx::query_scalar::<_, i32>(
            "SELECT chapter_id FROM user_explore_chapters WHERE user_id=? AND is_finish=1",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?
        .into_iter()
        .collect();
        f.hero_stories = sqlx::query_scalar::<_, i32>(
            "SELECT story_id FROM user_hero_story_state WHERE user_id=? AND get_reward=1",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?
        .into_iter()
        .collect();
        f.plots=sqlx::query_as::<_,(i32,i32)>("SELECT scope_id,entry_id FROM user_achievement_facts WHERE user_id=? AND kind='hero_plot'")
            .bind(user).fetch_all(&mut **tx).await?.into_iter().collect();
        let finished_plots: Vec<(i32, i32)> = sqlx::query_as(
            "SELECT story_id,plot_id FROM user_necrologist_story_plots WHERE user_id=? AND state=4",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?;
        for (story, plot) in finished_plots {
            if tables
                .hero_story_plot_group
                .get(plot)
                .is_some_and(|g| g.story_id == story)
                && let Some(story) = tables.hero_story.get(story)
            {
                f.plots.insert((story.activity_id, plot));
            }
        }
        f.events = sqlx::query_as::<_, (String, i32, i32)>(
            "SELECT kind,scope_id,entry_id FROM user_achievement_facts WHERE user_id=?",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?
        .into_iter()
        .collect();
        f.rouge_difficulties = sqlx::query_as(
            "SELECT season,difficulty FROM user_rouge_progress WHERE user_id=? AND cleared=1",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?;
        f.rouge_ends = sqlx::query_as(
            "SELECT season,ending_id FROM user_rouge_ending_history WHERE user_id=?",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?;
        f.rouge_events =
            sqlx::query_scalar("SELECT season FROM user_rouge_passed_events WHERE user_id=?")
                .bind(user)
                .fetch_all(&mut **tx)
                .await?;
        if let Some((difficulty,ends,events))=sqlx::query_as::<_,(i32,String,String)>("SELECT max_difficulty,pass_end_ids,pass_event_ids FROM user_rouge2_state WHERE user_id=?")
            .bind(user).fetch_optional(&mut **tx).await? {
            f.rouge2_difficulty=difficulty;f.rouge2_ends=json_ids(&ends);f.rouge2_events=json_ids(&events);
        }
        f.trade_level =
            sqlx::query_scalar("SELECT trade_level FROM user_manufacture_state WHERE user_id=?")
                .bind(user)
                .fetch_optional(&mut **tx)
                .await?
                .unwrap_or_default();
        Ok(f)
    }

    pub(super) fn value(&self, task: &config::achievement_task::AchievementTask) -> Option<i32> {
        let tables = config::get();
        let raw = task.listener_param.as_str();
        let n = raw.parse::<i32>().ok();
        let ps = ids(raw);
        match task.listener_type.as_str() {
            "PlayerLv" => Some(self.level),
            "TotalLoginDays" => Some(self.login_days),
            "HeroCount" if raw == "0" || raw.is_empty() => Some(count(self.heroes.len())),
            "HeroReachLevelCount" => {
                let level = raw.strip_prefix("level=")?.parse::<i32>().ok()?;
                Some(count(
                    self.heroes
                        .iter()
                        .filter(|(_, v, _, _)| *v >= level)
                        .count(),
                ))
            }
            "HeroTalentCount" => {
                let talent = raw.strip_prefix("talent=")?.parse::<i32>().ok()?;
                Some(count(
                    self.heroes
                        .iter()
                        .filter(|(_, _, v, _)| *v >= talent)
                        .count(),
                ))
            }
            "HeroReachFaithCount" => Some(count(
                self.heroes
                    .iter()
                    .filter(|(_, _, _, faith)| {
                        tables.faith_percent(*faith) >= n.unwrap_or(i32::MAX)
                    })
                    .count(),
            )),
            "EquipLvReachCount" => Some(
                self.equips
                    .iter()
                    .filter(|(level, _)| *level >= n.unwrap_or(i32::MAX))
                    .fold(0i32, |sum, (_, owned)| sum.saturating_add((*owned).max(0))),
            ),
            "BlockPackageTotal" => Some(self.packages),
            "BuildingTotal" => Some(self.buildings),
            "BuildingDegree" => Some(self.building_degree),
            "TradeLevel" => Some(self.trade_level),
            "EpisodeFinish" => Some(count(
                ps?.into_iter()
                    .collect::<HashSet<_>>()
                    .iter()
                    .filter(|id| self.episodes.get(id).copied().unwrap_or(0) > 0)
                    .count(),
            )),
            "DungeonPassCount" => {
                let types = ps?;
                Some(count(
                    self.episodes
                        .iter()
                        .filter(|(id, star)| {
                            **star > 0
                                && tables
                                    .episode
                                    .get(**id)
                                    .and_then(|ep| tables.chapter.get(ep.chapter_id))
                                    .is_some_and(|ch| types.contains(&ch.r#type))
                        })
                        .count(),
                ))
            }
            "ChapterAllStarAdvence" => {
                let chapter = n?;
                let episodes = tables
                    .episode
                    .iter()
                    .filter(|ep| ep.chapter_id == chapter && ep.battle_id > 0)
                    .collect::<Vec<_>>();
                Some(i32::from(
                    !episodes.is_empty()
                        && episodes.iter().all(|ep| {
                            let goal = 1 + tables.battle.get(ep.battle_id).map_or(0, |battle| {
                                battle
                                    .advanced_condition
                                    .split('|')
                                    .filter(|s| !s.is_empty())
                                    .count() as i32
                            });
                            self.episodes.get(&ep.id).copied().unwrap_or(0) >= goal
                        }),
                ))
            }
            "Act229Star" => {
                let activity = n?;
                let stages = tables
                    .activity229_episode
                    .iter()
                    .filter(|e| e.activity_id == activity)
                    .map(|e| e.stage)
                    .collect::<HashSet<_>>();
                Some(
                    self.focus
                        .iter()
                        .filter(|(a, stage, _)| *a == activity && stages.contains(stage))
                        .fold(0i32, |sum, (_, _, star)| sum.saturating_add((*star).max(0))),
                )
            }
            "WeekwalkStarTotal" => {
                let p = ps?;
                let [min, max] = p.as_slice() else {
                    return None;
                };
                Some(
                    self.weekwalk
                        .iter()
                        .filter(|(map, _)| {
                            tables
                                .weekwalk
                                .get(*map)
                                .is_some_and(|m| m.r#type >= *min && m.r#type <= *max)
                        })
                        .fold(0i32, |sum, (_, star)| sum.saturating_add((*star).max(0))),
                )
            }
            "WeekwalkVer2SeasonCup" => {
                let p = ps?;
                let [min, max] = p.as_slice() else {
                    return None;
                };
                Some(count(
                    self.cups
                        .iter()
                        .filter(|cup| **cup >= *min && **cup <= *max)
                        .count(),
                ))
            }
            "ExploreFinishChapter" => Some(i32::from(self.explore_finished.contains(&n?))),
            "HeroStoryFinish" => {
                let story = n?;
                Some(i32::from(
                    self.hero_stories.contains(&story)
                        || tables.hero_story_plot_group.iter().any(|group| {
                            group.story_id == story
                                && !group.is_end.is_empty()
                                && self.plots.iter().any(|(_, id)| *id == group.id)
                        }),
                ))
            }
            "HeroStoryPlotFinish" => {
                let p = ps?;
                let [activity, group] = p.as_slice() else {
                    return None;
                };
                Some(i32::from(self.plots.iter().any(|(scope, id)| {
                    id == group && (*activity == 0 || scope == activity)
                })))
            }
            "HeroStoryPlotFinishMultiple" => Some(count(
                ps?.into_iter()
                    .collect::<HashSet<_>>()
                    .iter()
                    .filter(|group| self.plots.iter().any(|(_, id)| id == *group))
                    .count(),
            )),
            "Act244Episode" => {
                let p = ps?;
                let [activity, episode] = p.as_slice() else {
                    return None;
                };
                Some(i32::from(self.events.contains(&(
                    "act244".into(),
                    *activity,
                    *episode,
                ))))
            }
            "Act220" => {
                let p = ps?;
                let [episode, activity] = p.as_slice() else {
                    return None;
                };
                Some(i32::from(self.activity.iter().any(
                    |(a, k, e, state, _)| {
                        a == activity
                            && *k == Kind::Act220Episode.id()
                            && e == episode
                            && *state > 0
                    },
                )))
            }
            "Act128BossTypeHighestPoint" => Some(
                self.activity
                    .iter()
                    .filter_map(|(a, k, e, _, point)| {
                        if *k == Kind::Act128Gallery.id() && Some(*e) == n {
                            Some(*point)
                        } else if *k == Kind::Act128BossScore.id()
                            && tables.activity128_boss_type(*a, *e) == n
                        {
                            Some(*point)
                        } else {
                            None
                        }
                    })
                    .max()
                    .unwrap_or_default(),
            ),
            "Act128TargetPointBossNum" => {
                let p = ps?;
                let [target, activity] = p.as_slice() else {
                    return None;
                };
                Some(count(
                    self.activity
                        .iter()
                        .filter(|(a, k, _, _, point)| {
                            a == activity && *k == Kind::Act128BossScore.id() && point >= target
                        })
                        .count(),
                ))
            }
            "AllAct128BossTypeHighestPointCount" => {
                let p = ps?;
                let [boss_type, target] = p.as_slice() else {
                    return None;
                };
                // Each persisted best proves at least one qualifying game. The
                // live settlement hook additionally records repeat games.
                Some(count(
                    self.activity
                        .iter()
                        .filter(|(a, k, e, _, point)| {
                            *k == Kind::Act128BossScore.id()
                                && point >= target
                                && tables.activity128_boss_type(*a, *e) == Some(*boss_type)
                        })
                        .count(),
                ))
            }
            "RougePassDifficulty" => {
                let p = ps?;
                let [season, difficulty] = p.as_slice() else {
                    return None;
                };
                Some(i32::from(
                    self.rouge_difficulties
                        .iter()
                        .any(|(s, d)| s == season && d >= difficulty),
                ))
            }
            "RougeFinishedEnd" => Some(count(
                self.rouge_ends
                    .iter()
                    .filter(|(season, _)| Some(*season) == n)
                    .count(),
            )),
            "RougeFinishedEvent" => Some(count(
                self.rouge_events
                    .iter()
                    .filter(|season| Some(**season) == n)
                    .count(),
            )),
            "Rouge2PassDifficulty" => Some(i32::from(self.rouge2_difficulty >= n?)),
            "Rouge2FinishedEnd" => Some(count(self.rouge2_ends.len())),
            "Rouge2FinishedEvent" => Some(count(self.rouge2_events.len())),
            _ => None,
        }
    }
}

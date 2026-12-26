use crate::types::{activity_id::ActivityId, copost_const_id::CopostConstId};
use chrono::{NaiveDateTime, TimeZone, Utc};
use sonettobuf::ActivityInfo;

const PERMANENT_END_MS: u64 = 2_145_934_800_000;

pub(super) fn catalog_infos() -> Vec<ActivityInfo> {
    config::configs::get()
        .activity
        .iter()
        .map(|activity| activity_info(activity.id))
        .collect()
}

fn is_open(open_id: i32) -> bool {
    open_id == 0
        || config::configs::get()
            .open
            .get(open_id)
            .is_some_and(|open| open.is_online != 0)
}

pub(super) fn apply_bp_activity(infos: &mut Vec<ActivityInfo>) {
    let Some(bp) = database::db::game::tasks::current_battle_pass() else {
        return;
    };
    if bp.activity_id <= 0 {
        return;
    }

    if let Some(info) = infos
        .iter_mut()
        .find(|info| info.id == Some(bp.activity_id as u32))
    {
        *info = activity_info(bp.activity_id);
    } else {
        infos.push(activity_info(bp.activity_id));
    }
}

pub(super) fn apply_act125_activity(infos: &mut Vec<ActivityInfo>) {
    for activity_id in act125_activity_ids() {
        if infos.iter().all(|info| info.id != Some(activity_id as u32)) {
            infos.push(activity_info(activity_id));
        }
    }
}

pub(super) fn default_act125_activity_id() -> Option<i32> {
    act125_activity_ids().into_iter().next()
}

fn act125_activity_ids() -> Vec<i32> {
    let tables = config::configs::get();
    let mut activity_ids = tables
        .activity125
        .iter()
        .map(|row| row.activity_id)
        .filter(|activity_id| is_activity_online(*activity_id))
        .collect::<Vec<_>>();

    activity_ids.sort_unstable_by(|left, right| right.cmp(left));
    activity_ids.dedup();
    activity_ids
}

pub(super) fn latest_act101_activity_id() -> i32 {
    latest_config_activity_id(
        config::configs::get()
            .activity101
            .iter()
            .map(|row| row.activity_id),
        ActivityId::SilverLitNight,
    )
}

pub(super) fn active_act101_activity_ids_at(now_ms: u64) -> Vec<i32> {
    let mut activity_ids = config::configs::get()
        .activity101
        .iter()
        .map(|row| row.activity_id)
        .filter(|activity_id| {
            super::schedule::get(*activity_id).is_some_and(|schedule| {
                schedule.start_time <= now_ms
                    && now_ms <= schedule.end_time
                    && config::configs::get()
                        .activity
                        .get(*activity_id)
                        .is_none_or(|activity| is_open(activity.open_id))
            })
        })
        .collect::<Vec<_>>();
    activity_ids.sort_unstable();
    activity_ids.dedup();
    activity_ids
}

pub(super) fn latest_act160_activity_id() -> i32 {
    latest_config_activity_id(
        config::configs::get()
            .activity160_mission
            .iter()
            .map(|row| row.activity_id),
        ActivityId::GiftOfTheBeginning,
    )
}

pub(super) fn latest_act165_activity_id() -> i32 {
    latest_config_activity_id(
        config::configs::get()
            .activity165_story
            .iter()
            .map(|row| row.activity_id),
        ActivityId::StoryDeduction,
    )
}

pub(super) fn latest_act212_activity_id() -> i32 {
    latest_config_activity_id(
        config::configs::get()
            .activity212_bonus
            .iter()
            .map(|row| row.activity_id),
        ActivityId::ManyFacesOfParis,
    )
}

pub(super) fn latest_act228_activity_id() -> i32 {
    latest_config_activity_id(
        config::configs::get()
            .activity228
            .iter()
            .map(|row| row.activity_id),
        ActivityId::MoonlightGardening,
    )
}

fn latest_config_activity_id(ids: impl Iterator<Item = i32>, fallback: ActivityId) -> i32 {
    let mut candidates = ids.filter(|id| *id > 0).collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.dedup();

    candidates
        .iter()
        .rev()
        .copied()
        .find(|activity_id| {
            config::configs::get()
                .activity
                .get(*activity_id)
                .is_some_and(|activity| is_open(activity.open_id))
        })
        .or_else(|| candidates.last().copied())
        .unwrap_or_else(|| fallback.id())
}

fn activity_info(activity_id: i32) -> ActivityInfo {
    let (start_time, end_time) = activity_time_range(activity_id);
    let online = is_activity_online(activity_id);

    ActivityInfo {
        id: Some(activity_id as u32),
        start_time: Some(start_time),
        end_time: Some(end_time),
        online: Some(online),
        is_new_stage: Some(false),
        current_stage: Some(0),
        is_unlock: Some(is_unlocked_by_default(activity_id)),
        is_receive_all_bonus: Some(false),
    }
}

fn is_activity_online(activity_id: i32) -> bool {
    is_activity_online_at(
        activity_id,
        common::time::ServerTime::now_ms().max(0) as u64,
    )
}

fn is_activity_online_at(activity_id: i32, now_ms: u64) -> bool {
    super::schedule::get(activity_id)
        .is_some_and(|schedule| schedule.start_time <= now_ms && now_ms <= schedule.end_time)
        && config::configs::get()
            .activity
            .get(activity_id)
            .is_none_or(|activity| is_open(activity.open_id))
}

fn activity_time_range(activity_id: i32) -> (u64, u64) {
    if let Some(schedule) = super::schedule::get(activity_id) {
        return (schedule.start_time, schedule.end_time);
    }

    let is_permanent = config::configs::get()
        .activity
        .get(activity_id)
        .is_some_and(|activity| activity.is_retro_acitivity == 2);
    if is_permanent {
        return (0, PERMANENT_END_MS);
    }

    version_activity_time_range().unwrap_or((0, PERMANENT_END_MS))
}

fn version_activity_time_range() -> Option<(u64, u64)> {
    if config::configs::get().activity.get(14001).is_some() {
        return Some((1_797_501_600_000, 1_801_130_399_000));
    }
    let tables = config::configs::get();
    let start = tables
        .copost_const
        .get(CopostConstId::ActivityStartTime.id())
        .and_then(|row| parse_config_time_millis(&row.value2));
    let end = tables
        .copost_const
        .get(CopostConstId::ActivityEndTime.id())
        .and_then(|row| parse_config_time_millis(&row.value2));

    start.zip(end).filter(|(start, end)| start < end)
}

fn parse_config_time_millis(value: &str) -> Option<u64> {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");

    ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %-H:%M:%S"]
        .into_iter()
        .find_map(|format| NaiveDateTime::parse_from_str(&normalized, format).ok())
        .and_then(|time| {
            Utc.from_utc_datetime(&time)
                .timestamp_millis()
                .try_into()
                .ok()
        })
}

pub(super) fn is_unlocked_by_default(activity_id: i32) -> bool {
    const PERMANENT_RETRO_TYPE: i32 = 2;

    if let Some(schedule) = super::schedule::get(activity_id) {
        return schedule.is_unlock;
    }

    match config::configs::get().activity.get(activity_id) {
        Some(activity) => activity.is_retro_acitivity != PERMANENT_RETRO_TYPE,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_every_configured_activity() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);

        let infos = catalog_infos();
        assert_eq!(infos.len(), config::configs::get().activity.len());
        assert!(
            config::configs::get()
                .activity
                .iter()
                .all(|activity| infos.iter().any(|info| info.id == Some(activity.id as u32)))
        );
    }

    #[test]
    fn permanent_archive_catalog_includes_flowing_feast_and_earlier_role_stories() {
        config::init(&format!(
            "{}/../data/excel2json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let tables = config::get();
        let now = 1_798_199_100_000;
        let roots: std::collections::BTreeSet<_> = tables
            .activity
            .iter()
            .filter(|row| row.type_id == 105 && row.is_retro_acitivity == 2)
            .map(|row| row.id)
            .collect();
        assert_eq!(roots.len(), 21);
        for activity in tables.activity.iter().filter(|row| {
            roots.contains(&row.id) || roots.contains(&row.permanent_parent_acitivity_id)
        }) {
            assert!(
                is_activity_online_at(activity.id, now),
                "permanent activity {} must be visible",
                activity.id
            );
            assert_eq!(activity_info(activity.id).end_time, Some(PERMANENT_END_MS));
        }
        assert!(is_activity_online_at(13222, now));
        assert!(is_activity_online_at(13223, now));
        assert!(!is_activity_online_at(13901, now));
        assert!(!is_activity_online_at(14040, now));
    }

    #[test]
    fn current_schedule_replaces_the_expired_catalog() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let now = 1_797_501_600_000;
        assert!(!is_activity_online_at(13901, now));
        assert!(is_activity_online_at(14001, now));
        let future = super::super::schedule::get(14023).unwrap();
        assert!(!is_activity_online_at(14023, future.start_time - 1));
        assert!(is_activity_online_at(14023, future.start_time));
        assert!(is_activity_online_at(14023, future.end_time));
        assert!(!is_activity_online_at(14023, future.end_time + 1));
        assert!(!is_activity_online_at(14040, now));
    }

    #[test]
    fn all_current_mane_bosses_open_from_version_start_and_lilya_closes_with_version() {
        let _ = config::init(&format!(
            "{}/../data/excel2json",
            env!("CARGO_MANIFEST_DIR")
        ));
        let tables = config::get();
        let version = super::super::schedule::get(14001).unwrap();
        let mane = activity_info(config::ACT128_CURRENT_REGULAR_ID);
        let stages: Vec<_> = tables
            .activity128_stage
            .iter()
            .filter(|row| row.activity_id == 14009)
            .collect();
        assert_eq!(stages.len(), 3);
        assert_eq!(mane.is_unlock, Some(true));
        for stage in stages {
            assert!(
                mane.start_time.unwrap() + (stage.open_day as u64 - 1) * 86400000
                    <= version.start_time
            );
        }
        for episode in tables
            .activity128_episode
            .iter()
            .filter(|row| row.activity_id == 14009)
        {
            assert!(
                mane.start_time.unwrap() + (episode.open_day as u64 - 1) * 86400000
                    <= version.start_time
            );
            let dungeon = tables.episode.get(episode.episode_id).unwrap();
            assert!(tables.battle.get(dungeon.battle_id).is_some());
        }
        let role = activity_info(14013);
        assert_eq!(role.end_time, Some(version.end_time));
        let story_ids: Vec<_> = tables
            .activity220_episode
            .iter()
            .filter(|row| row.activity_id == 14013)
            .map(|row| row.episode_id)
            .collect();
        assert_eq!(story_ids, (1401301..=1401308).collect::<Vec<_>>());
        let activity = tables.activity.get(14013).unwrap();
        assert_eq!(activity.tryout_episode, 4081001);
        let trial = tables.episode.get(activity.tryout_episode).unwrap();
        assert_eq!(tables.chapter.get(trial.chapter_id).unwrap().act_id, 14013);
        assert!(tables.battle.get(trial.battle_id).is_some());
        assert!(is_activity_online_at(14013, version.end_time));
        assert!(!is_activity_online_at(14013, version.end_time + 1));
    }

    #[test]
    fn activity101_login_progress_uses_each_active_schedule_window() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);

        let activity_id = 13905;
        let schedule = crate::activity::schedule::get(activity_id).unwrap();
        assert!(!active_act101_activity_ids_at(schedule.start_time - 1).contains(&activity_id));
        assert!(active_act101_activity_ids_at(schedule.start_time).contains(&activity_id));
        assert!(active_act101_activity_ids_at(schedule.end_time).contains(&activity_id));
        assert!(!active_act101_activity_ids_at(schedule.end_time + 1).contains(&activity_id));
        assert!(!active_act101_activity_ids_at(schedule.start_time).contains(&13714));
    }

    #[test]
    fn permanent_end_matches_lua_millisecond_time_shape() {
        assert_eq!(PERMANENT_END_MS, 2_145_934_800_000);
    }

    #[test]
    fn activity_time_uses_copost_version_window() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);

        assert_eq!(
            version_activity_time_range(),
            Some((1_797_501_600_000, 1_801_130_399_000))
        );
    }

    #[test]
    fn parses_copost_time_with_extra_space() {
        assert_eq!(
            parse_config_time_millis("2026-07-23  4:59:59"),
            Some(1_784_782_799_000)
        );
    }

    #[test]
    fn schedule_preserves_per_activity_windows_and_unlocks() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);

        assert_eq!(
            activity_time_range(13801),
            (1_790_244_000_000, 1_793_872_799_000)
        );
        assert_eq!(
            activity_time_range(12801),
            (1_786_615_200_000, 2_145_934_800_000)
        );
        assert!(!is_unlocked_by_default(12301));
    }

    #[test]
    fn empty_param_request_keeps_the_catalog_and_current_act125() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);

        let mut infos = catalog_infos();
        apply_act125_activity(&mut infos);

        assert!(infos.iter().any(|info| info.id.is_some()));
        let active = infos
            .iter()
            .filter(|info| info.online == Some(true))
            .filter_map(|info| info.id)
            .filter(|id| {
                config::configs::get()
                    .activity
                    .get(*id as i32)
                    .is_some_and(|a| a.type_id == 125)
            })
            .max()
            .map(|id| id as i32);
        assert_eq!(default_act125_activity_id(), active);
        assert!(infos.iter().any(|info| info.id == Some(13924)));
        assert_eq!(
            infos
                .iter()
                .find(|info| info.id == Some(13116))
                .and_then(|info| info.online),
            Some(false)
        );
        assert_eq!(
            infos
                .iter()
                .find(|info| info.id == Some(13612))
                .and_then(|info| info.online),
            Some(false)
        );
    }

    #[test]
    fn current_act125_claim_has_material_reward() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let activity_id = default_act125_activity_id().unwrap();
        let row = config::configs::get()
            .activity125
            .iter()
            .find(|row| row.activity_id == activity_id)
            .unwrap();

        assert!(
            !crate::reward::parse(&row.bonus)
                .material_changes()
                .is_empty()
        );
    }
}

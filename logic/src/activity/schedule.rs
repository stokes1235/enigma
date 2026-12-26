pub(super) use common::config::ActivitySchedule;

pub(super) fn get(id: i32) -> Option<&'static ActivitySchedule> {
    #[cfg(test)]
    crate::init_test_server_config();
    let configured = common::activity_schedule();
    if let Ok(index) = configured.binary_search_by_key(&id, |row| row.id) {
        return Some(&configured[index]);
    }

    // Existing external configs may predate the latest permanent archives.
    // Derive only missing permanent entries; explicit periods and locks win.
    let tables = config::try_get()?;
    static PERMANENT: std::sync::OnceLock<std::collections::BTreeMap<i32, ActivitySchedule>> =
        std::sync::OnceLock::new();
    PERMANENT
        .get_or_init(|| permanent_fallbacks(tables, configured))
        .get(&id)
}

fn permanent_fallbacks(
    tables: &config::GameDB,
    configured: &[ActivitySchedule],
) -> std::collections::BTreeMap<i32, ActivitySchedule> {
    let roots: std::collections::BTreeSet<_> = tables
        .activity
        .iter()
        .filter(|row| row.type_id == 105 && row.is_retro_acitivity == 2)
        .map(|row| row.id)
        .collect();
    let explicit: std::collections::BTreeMap<_, _> =
        configured.iter().map(|row| (row.id, row)).collect();
    tables
        .activity
        .iter()
        .filter_map(|activity| {
            if explicit.contains_key(&activity.id) {
                return None;
            }
            let root = if roots.contains(&activity.id) {
                activity.id
            } else if roots.contains(&activity.permanent_parent_acitivity_id) {
                activity.permanent_parent_acitivity_id
            } else {
                return None;
            };
            let parent = explicit.get(&root);
            Some((
                activity.id,
                ActivitySchedule {
                    id: activity.id,
                    start_time: parent.map_or(0, |row| row.start_time),
                    end_time: parent.map_or(2_145_934_800_000, |row| row.end_time),
                    is_unlock: parent.is_some_and(|row| row.is_unlock),
                },
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_permanent_archive_and_its_children_have_a_schedule() {
        config::init(&format!(
            "{}/../data/excel2json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        crate::init_test_server_config();
        let tables = config::get();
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
            let row = get(activity.id)
                .unwrap_or_else(|| panic!("missing permanent activity {}", activity.id));
            assert_eq!(row.id, activity.id);
            assert_eq!(row.end_time, 2_145_934_800_000);
        }
        for id in [
            11608, 11609, 13102, 13103, 13117, 13118, 13222, 13223, 13229, 13231,
        ] {
            assert!(get(id).is_some(), "archive or role story {id}");
        }
        assert!(
            get(13922).is_none(),
            "seasonal activities must not become permanent"
        );
    }

    #[test]
    fn missing_permanent_schedules_inherit_the_configured_parent() {
        config::init(&format!(
            "{}/../data/excel2json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let configured = [
            ActivitySchedule {
                id: 13222,
                start_time: 100,
                end_time: 200,
                is_unlock: false,
            },
            ActivitySchedule {
                id: 13223,
                start_time: 300,
                end_time: 400,
                is_unlock: true,
            },
        ];
        let fallback = permanent_fallbacks(config::get(), &configured);
        assert!(!fallback.contains_key(&13222));
        assert!(!fallback.contains_key(&13223));
        for id in [13229, 13231] {
            let row = &fallback[&id];
            assert_eq!(
                (row.start_time, row.end_time, row.is_unlock),
                (100, 200, false)
            );
        }
        assert!(!fallback.contains_key(&14001));
    }

    #[test]
    fn configured_schedule_is_sorted_unique_and_current() {
        crate::init_test_server_config();
        let rows = common::activity_schedule();
        assert_eq!(rows.len(), 170);
        assert!(rows.windows(2).all(|rows| rows[0].id < rows[1].id));

        let current = [
            (13901, 1793872800000, 1797501599000),
            (13902, 1793872800000, 1797242399000),
            (13903, 1793872800000, 1797501599000),
            (13904, 1793872800000, 1797501599000),
            (13905, 1793872800000, 1795687199000),
            (13906, 1795687200000, 1797501599000),
            (13907, 1793872800000, 1797501599000),
            (13908, 1795168800000, 1796032799000),
            (13909, 1796810400000, 1797501599000),
            (13910, 1795687200000, 1797501599000),
            (13911, 1796032800000, 1797415199000),
            (13912, 1794564000000, 1795773599000),
            (13913, 1793872800000, 1797501599000),
            (13914, 1794045600000, 1797501599000),
            (13915, 1794045600000, 1797501599000),
            (13916, 1793872800000, 1797501599000),
            (13917, 1794045600000, 1797501599000),
            (13918, 1795687200000, 1797501599000),
            (13919, 1795687200000, 1797501599000),
            (13920, 1793872800000, 1797242399000),
            (13921, 1793872800000, 1797242399000),
            (13923, 1796378400000, 1797501599000),
            (13924, 1796896800000, 1797501599000),
            (13930, 1793872800000, 1797501599000),
        ];

        for (id, start_time, end_time) in current {
            let row = get(id).unwrap();
            assert_eq!((row.start_time, row.end_time), (start_time, end_time));
            assert!(row.is_unlock);
        }
        assert!(get(13922).is_none());
        let new: Vec<_> = rows
            .iter()
            .filter(|row| (14001..=14043).contains(&row.id) || row.id == 14228)
            .collect();
        assert_eq!(new.len(), 36);
        assert!(new.iter().all(|row| row.end_time == 1801130399000));
        assert!(get(14040).is_none());
    }
}

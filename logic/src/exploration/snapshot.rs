use anyhow::{Context, Result, ensure};
use config::exploration::Map;
use database::models::game::explore::state::{InteractState, MapState};
use sonettobuf::{ExploreInfoNo, ExploreInteractNo, ExploreMapNo};

pub(super) fn initial(map: &Map) -> Result<MapState> {
    // ExploreEnum.ItemType.Born identifies the configured entry point.
    let mut entries = map
        .areas
        .values()
        .flat_map(|area| &area.units)
        .filter(|unit| unit.kind == 0);
    let born = entries
        .next()
        .context("exploration entry point is missing")?;
    ensure!(
        entries.next().is_none(),
        "exploration has multiple entry points"
    );
    Ok(MapState {
        map_id: map.id,
        posx: born.node_pos[0],
        posy: born.node_pos[1],
        dir: born.unit_dir,
        challenge_count: 0,
        interacts: map
            .areas
            .values()
            .flat_map(|area| &area.units)
            .map(|unit| InteractState {
                id: unit.id,
                kind: unit.kind,
                status: unit.interact,
                status2: String::new(),
                posx: unit.node_pos[0],
                posy: unit.node_pos[1],
                dir: unit.unit_dir,
            })
            .collect(),
        area_ids: initial_areas(map, born.area_id),
        reset_anchor: None,
        move_nodes: format!("{}#{}", born.node_pos[0], born.node_pos[1]),
        items: Vec::new(),
        use_item_uid: 0,
    })
}

fn initial_areas(map: &Map, born: i32) -> Vec<i32> {
    let hidden: std::collections::BTreeSet<i32> = map.areas.values().flat_map(|a| &a.units)
        .flat_map(|u| u.trigger_effects.iter().chain(&u.done_effects))
        .filter(|effect| effect.0 == 11)
        .filter_map(|effect| effect.1.as_i64().and_then(|id| i32::try_from(id).ok())
            .or_else(|| effect.1.as_str()?.parse().ok())).collect();
    map.areas.keys().copied().filter(|id| *id == born || !hidden.contains(id)).collect()
}

pub(super) fn include_initial_areas(map: &Map, saved: &mut MapState) {
    if let Some(born) = map.areas.values().flat_map(|a| &a.units).find(|u| u.kind == 0) {
        saved.area_ids.extend(initial_areas(map, born.area_id));
        saved.area_ids.sort_unstable();
        saved.area_ids.dedup();
    }
}

pub(super) async fn current(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, player: i64) -> Result<(&'static Map,MapState), crate::error::AppError> {
    use database::db::game::explore::state;
    use crate::error::AppError;
    let id = state::last_map(tx, player).await?.ok_or(AppError::InvalidRequest)?;
    let map = config::get().explore_map.get(id).ok_or(AppError::InvalidRequest)?;
    let mut saved = state::load(tx, player, id).await?.ok_or(AppError::InvalidRequest)?;
    include_initial_areas(map,&mut saved);
    Ok((map,saved))
}

pub(super) fn info(map: MapState, first: bool) -> ExploreInfoNo {
    ExploreInfoNo {
        explore_map: Some(ExploreMapNo {
            map_id: Some(map.map_id),
            posx: Some(map.posx),
            posy: Some(map.posy),
            dir: Some(map.dir),
            interacts: map
                .interacts
                .into_iter()
                .map(|unit| ExploreInteractNo {
                    id: Some(unit.id),
                    r#type: Some(unit.kind),
                    status: Some(unit.status),
                    status2: Some(unit.status2),
                    posx: Some(unit.posx),
                    posy: Some(unit.posy),
                    dir: Some(unit.dir),
                })
                .collect(),
            area_ids: map.area_ids,
            move_nodes: Some(map.move_nodes),
            is_first_enter: Some(first),
            challenge_count: Some(map.challenge_count),
        }),
        explore_items: map
            .items
            .into_iter()
            .map(|item| sonettobuf::ExploreItemNo {
                uid: Some(item.uid),
                item_id: Some(item.item_id),
                quantity: Some(item.quantity),
                status: Some(item.status),
            })
            .collect(),
        use_item_uid: Some(map.use_item_uid),
    }
}

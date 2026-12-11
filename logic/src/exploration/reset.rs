use crate::error::AppError;
use config::exploration::{Map, Node, Unit};
use database::{
    db::game::explore::state,
    models::game::explore::state::{MapState, ResetAnchor},
};
use sqlx::SqlitePool;

use super::{
    movement::{RoleMove, blocked_nodes},
    snapshot,
};

const CHECKPOINT_KIND: i32 = 231;
const VISIBLE_AND_ENABLED: i32 = 3;
const CARDINAL_NEIGHBORS: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

pub(super) fn record_checkpoint(map: &Map, saved: &mut MapState, steps: &[RoleMove]) {
    if let Some(step) = steps
        .iter()
        .rev()
        .find(|step| checkpoint(map, saved, step.x, step.y).is_some())
    {
        saved.reset_anchor = Some(ResetAnchor {
            posx: step.x,
            posy: step.y,
            dir: step.direction,
        });
    }
}

pub(super) async fn return_to_checkpoint(
    db: &SqlitePool,
    player_id: i64,
) -> Result<RoleMove, AppError> {
    let mut tx = db.begin().await?;
    let (map, mut saved) = snapshot::current(&mut tx, player_id).await?;
    let current = map
        .nodes
        .get(&(saved.posx, saved.posy))
        .ok_or(AppError::InvalidRequest)?;
    let area = current.area_id;
    if !map.areas.get(&area).is_some_and(|area| area.can_reset) || !saved.area_ids.contains(&area) {
        return Err(AppError::InvalidRequest);
    }
    let blocked = blocked_nodes(map, &saved)?;
    let usable = |anchor: &ResetAnchor| {
        matches!(anchor.dir, 0 | 90 | 180 | 270)
            && !blocked.contains(&(anchor.posx, anchor.posy))
            && checkpoint(map, &saved, anchor.posx, anchor.posy).is_some()
            && map
                .nodes
                .get(&(anchor.posx, anchor.posy))
                .is_some_and(|node| borders_area(map, node, area))
    };
    let anchor = match saved.reset_anchor {
        Some(anchor) if usable(&anchor) => anchor,
        Some(_) => return Err(AppError::InvalidRequest),
        None => saved
            .move_nodes
            .rsplit('|')
            .filter_map(|position| {
                let (x, y) = position.split_once('#')?;
                let posx = x.parse().ok()?;
                let posy = y.parse().ok()?;
                let marker = checkpoint(map, &saved, posx, posy)?;
                Some(ResetAnchor {
                    posx,
                    posy,
                    dir: marker.unit_dir,
                })
            })
            .find(usable)
            .ok_or(AppError::InvalidRequest)?,
    };
    saved.posx = anchor.posx;
    saved.posy = anchor.posy;
    saved.dir = anchor.dir;
    saved.reset_anchor = Some(anchor);
    if !state::update(&mut tx, player_id, &saved).await? {
        return Err(AppError::InvalidRequest);
    }
    tx.commit().await?;
    Ok(RoleMove {
        x: anchor.posx,
        y: anchor.posy,
        direction: anchor.dir,
    })
}

fn checkpoint<'a>(map: &'a Map, saved: &MapState, x: i32, y: i32) -> Option<&'a Unit> {
    let area_id = map.nodes.get(&(x, y))?.area_id;
    if !saved.area_ids.contains(&area_id) {
        return None;
    }
    map.areas.get(&area_id)?.units.iter().find(|unit| {
        unit.kind == CHECKPOINT_KIND
            && unit.node_pos == [x, y]
            && saved.interacts.iter().any(|object| {
                object.id == unit.id
                    && object.kind == CHECKPOINT_KIND
                    && (object.posx, object.posy) == (x, y)
                    && object.status & VISIBLE_AND_ENABLED == VISIBLE_AND_ENABLED
            })
    })
}

fn borders_area(map: &Map, node: &Node, area: i32) -> bool {
    node.area_id == area
        || CARDINAL_NEIGHBORS.into_iter().any(|(dx, dy)| {
            node.x
                .checked_add(dx)
                .zip(node.y.checked_add(dy))
                .and_then(|neighbor| map.nodes.get(&neighbor))
                .is_some_and(|neighbor| neighbor.area_id == area && neighbor.height == node.height)
        })
}

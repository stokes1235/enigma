use super::*;

pub(super) fn amounts(value: &str) -> Result<BTreeMap<i32, i32>, AppError> {
    let mut result = BTreeMap::<i32, i32>::new();
    for part in value.split('&').filter(|s| !s.is_empty()) {
        let (id, count) = part.split_once(':').ok_or(AppError::InvalidRequest)?;
        let id = id.parse().map_err(|_| AppError::InvalidRequest)?;
        let count: i32 = count.parse().map_err(|_| AppError::InvalidRequest)?;
        if count < 0 || config::configs::get().college_item.get(id).is_none() {
            return Err(AppError::InvalidRequest);
        }
        let old = result.entry(id).or_default();
        *old = old.checked_add(count).ok_or(AppError::InvalidRequest)?;
    }
    Ok(result)
}

pub(super) fn count(scene: &CollegeScene, id: i32) -> i32 {
    scene
        .bag
        .as_ref()
        .into_iter()
        .flat_map(|b| &b.items)
        .filter(|i| i.id == Some(id))
        .map(|i| i.count.unwrap_or_default())
        .sum()
}

pub(super) fn spend(save: &mut Save, value: &str) -> Result<(), AppError> {
    let costs = amounts(value)?;
    if costs.iter().any(|(&id, &n)| count(&save.scene, id) < n) {
        return Err(AppError::InsufficientItems);
    }
    for (id, mut n) in costs {
        for item in &mut save.scene.bag.as_mut().unwrap().items {
            if item.id == Some(id) {
                let take = n.min(item.count.unwrap_or_default());
                item.count = Some(item.count.unwrap_or_default() - take);
                n -= take;
            }
        }
    }
    Ok(())
}

pub(super) fn gain(save: &mut Save, value: &str) -> Result<(), AppError> {
    for (id, count) in amounts(value)? {
        add(save, id, count)?;
    }
    Ok(())
}

pub(super) fn add(save: &mut Save, id: i32, n: i32) -> Result<(), AppError> {
    let config = config::configs::get()
        .college_item
        .get(id)
        .ok_or(AppError::InvalidRequest)?;
    if n < 0 {
        return Err(AppError::InvalidRequest);
    }
    let old_count = count(&save.scene, id);
    let allowed = if config.max > 0 {
        n.min((config.max - old_count).max(0))
    } else {
        n
    };
    let bag = save.scene.bag.get_or_insert_default();
    if let Some(item) = bag.items.iter_mut().find(|i| i.id == Some(id)) {
        item.count = Some(
            item.count
                .unwrap_or_default()
                .checked_add(allowed)
                .ok_or(AppError::InvalidRequest)?,
        );
    } else if allowed > 0 {
        let uid = bag
            .items
            .iter()
            .filter_map(|i| i.uid)
            .max()
            .unwrap_or_default()
            .checked_add(1)
            .ok_or(AppError::InvalidRequest)?;
        bag.items.push(CollegeBagItem {
            uid: Some(uid),
            id: Some(id),
            count: Some(allowed),
        });
    }
    Ok(())
}

fn attrs(values: impl IntoIterator<Item = (i32, i32)>) -> CollegeAttributeContainer {
    CollegeAttributeContainer {
        attributes: values
            .into_iter()
            .map(|(id, value)| CollegeAttributeValue {
                id: Some(id),
                value: Some(value.to_string()),
            })
            .collect(),
    }
}

// Base output is kept here rather than inferred from localization or UI text.
// Client tables supply upgrade costs, slot counts and exploration intervals.
fn production(tags: &str, level: i32, workers: usize) -> [i32; 3] {
    let mut output = [0; 3];
    if level <= 0 || workers == 0 {
        return output;
    }
    for (i, base) in [500, 200, 25].into_iter().enumerate() {
        if tags
            .split('#')
            .any(|tag| tag.ends_with(&format!("mat{}", i + 1)))
        {
            output[i] = base * level * workers as i32;
        }
    }
    output
}

pub(super) fn refresh_attributes(save: &mut Save) -> Result<(), AppError> {
    let tables = config::configs::get();
    for b in &mut save.scene.building_box.as_mut().unwrap().buildings {
        let cfg = tables
            .college_building
            .get(b.id.unwrap_or_default())
            .ok_or(AppError::InvalidRequest)?;
        let out = production(
            &cfg.tags,
            b.level.unwrap_or_default(),
            b.slot_character_uid.len(),
        );
        b.attribute_container =
            Some(attrs((0..3).flat_map(|i| {
                [(1001 + i as i32, out[i]), (-11 - i as i32, out[i])]
            })));
    }
    for a in &mut save.scene.world_map.as_mut().unwrap().areas {
        let cfg = tables
            .college_location
            .get(a.id.unwrap_or_default())
            .ok_or(AppError::InvalidRequest)?;
        let out = production(&cfg.tags, 1, a.slot_character_uid.len());
        a.attribute_container =
            Some(attrs((0..3).flat_map(|i| {
                [(3001 + i as i32, out[i]), (-21 - i as i32, out[i])]
            })));
    }
    // Present zero-valued attributes as numbers so UI multipliers never see nil.
    save.scene.player.as_mut().unwrap().attribute_container = Some(attrs([
        (6001, 0),
        (6002, 0),
        (6003, 0),
        (9021, 0),
        (9022, 0),
    ]));
    for c in &mut save.scene.character_box.as_mut().unwrap().characters {
        c.attribute_container = Some(attrs([(5000, 0), (9011, 0), (9012, 0)]));
    }
    Ok(())
}

pub(super) fn end_round(save: &mut Save) -> Result<(), AppError> {
    spend(save, constant(2)?)?;
    let mut gains = BTreeMap::<i32, i32>::new();
    for b in &save.scene.building_box.as_ref().unwrap().buildings {
        let cfg = config::configs::get()
            .college_building
            .get(b.id.unwrap())
            .ok_or(AppError::InvalidRequest)?;
        let out = production(
            &cfg.tags,
            b.level.unwrap_or_default(),
            b.slot_character_uid.len(),
        );
        for (i, n) in out.into_iter().enumerate() {
            *gains.entry(4002001 + i as i32).or_default() += n;
        }
        *save.progress.produced.entry(b.id.unwrap()).or_default() += out.into_iter().sum::<i32>();
    }
    for a in &mut save.scene.world_map.as_mut().unwrap().areas {
        let cfg = config::configs::get()
            .college_location
            .get(a.id.unwrap())
            .ok_or(AppError::InvalidRequest)?;
        if a.slot_character_uid.is_empty() {
            continue;
        }
        let prop = a
            .exploration_prop
            .as_mut()
            .ok_or(AppError::InvalidRequest)?;
        if prop.progress.unwrap_or_default() < cfg.required_progress {
            let remaining = prop.remain_round.unwrap_or_default();
            if remaining <= 1 {
                prop.progress = Some(
                    (prop.progress.unwrap_or_default() + cfg.progress_per_step)
                        .min(cfg.required_progress),
                );
                prop.remain_round = Some(if prop.progress == Some(cfg.required_progress) {
                    0
                } else {
                    cfg.turns_per_step
                });
            } else {
                prop.remain_round = Some(remaining - 1);
            }
        } else {
            for (i, n) in production(&cfg.tags, 1, a.slot_character_uid.len())
                .into_iter()
                .enumerate()
            {
                *gains.entry(4002001 + i as i32).or_default() += n;
            }
        }
    }
    for (id, n) in gains {
        add(save, id, n)?;
    }
    let prop = save.scene.prop.as_mut().unwrap();
    prop.round = Some(
        prop.round
            .unwrap_or(1)
            .checked_add(1)
            .ok_or(AppError::InvalidRequest)?,
    );
    Ok(())
}

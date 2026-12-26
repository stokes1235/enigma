use super::*;

fn building_mut(save: &mut Save, id: i32) -> Result<&mut CollegeBuilding, AppError> {
    save.scene
        .building_box
        .as_mut()
        .unwrap()
        .buildings
        .iter_mut()
        .find(|b| b.id == Some(id))
        .ok_or(AppError::InvalidRequest)
}

fn character_mut(save: &mut Save, uid: i32) -> Result<&mut CollegeCharacter, AppError> {
    save.scene
        .character_box
        .as_mut()
        .unwrap()
        .characters
        .iter_mut()
        .find(|c| c.uid == Some(uid))
        .ok_or(AppError::InvalidRequest)
}

fn by_type(save: &Save, kind: &str) -> Result<i32, AppError> {
    save.scene
        .building_box
        .as_ref()
        .unwrap()
        .buildings
        .iter()
        .find(|b| {
            b.level.unwrap_or_default() > 0
                && config::configs::get()
                    .college_building
                    .get(b.id.unwrap_or_default())
                    .is_some_and(|r| r.building_type == kind)
        })
        .and_then(|b| b.id)
        .ok_or(AppError::InvalidRequest)
}

fn slots(save: &mut Save, id: i32, uids: Vec<i32>, area: bool) -> Result<(), AppError> {
    let uids: Vec<_> = uids.into_iter().filter(|u| *u != 0).collect();
    let limit = if area {
        if !save
            .scene
            .world_map
            .as_ref()
            .unwrap()
            .areas
            .iter()
            .any(|a| a.id == Some(id))
        {
            return Err(AppError::InvalidRequest);
        }
        config::configs::get()
            .college_location
            .get(id)
            .ok_or(AppError::InvalidRequest)?
            .slots
    } else {
        let b = building_mut(save, id)?;
        building_level(id, b.level.unwrap_or_default())?.slots
    };
    if uids.len() > limit as usize
        || uids.iter().collect::<HashSet<_>>().len() != uids.len()
        || uids.iter().any(|u| {
            !save
                .scene
                .character_box
                .as_ref()
                .unwrap()
                .characters
                .iter()
                .any(|c| c.uid == Some(*u))
        })
    {
        return Err(AppError::InvalidRequest);
    }
    if save
        .scene
        .building_box
        .as_ref()
        .unwrap()
        .buildings
        .iter()
        .any(|b| {
            b.refined_prop
                .as_ref()
                .and_then(|p| p.uid)
                .is_some_and(|u| u != 0 && uids.contains(&u))
        })
    {
        return Err(AppError::InvalidRequest);
    }
    for b in &mut save.scene.building_box.as_mut().unwrap().buildings {
        b.slot_character_uid.retain(|u| !uids.contains(u));
    }
    for a in &mut save.scene.world_map.as_mut().unwrap().areas {
        a.slot_character_uid.retain(|u| !uids.contains(u));
    }
    if area {
        let a = save
            .scene
            .world_map
            .as_mut()
            .unwrap()
            .areas
            .iter_mut()
            .find(|a| a.id == Some(id))
            .unwrap();
        a.slot_character_uid = uids;
        let p = a.exploration_prop.as_mut().unwrap();
        if !a.slot_character_uid.is_empty()
            && p.remain_round.unwrap_or_default() == 0
            && p.progress.unwrap_or_default()
                < config::configs::get()
                    .college_location
                    .get(id)
                    .unwrap()
                    .required_progress
        {
            p.remain_round = Some(
                config::configs::get()
                    .college_location
                    .get(id)
                    .unwrap()
                    .turns_per_step,
            );
        }
    } else {
        building_mut(save, id)?.slot_character_uid = uids;
    }
    Ok(())
}

fn new_entry(save: &mut Save) -> Result<i32, AppError> {
    let mut entries: Vec<_> = config::configs::get()
        .college_entry
        .iter()
        .filter(|e| e.quality == 1)
        .map(|e| e.id)
        .collect();
    entries.sort_unstable();
    let entry = *entries
        .get(save.progress.entry_cursor % entries.len().max(1))
        .ok_or(AppError::InvalidRequest)?;
    save.progress.entry_cursor = save.progress.entry_cursor.wrapping_add(1);
    Ok(entry)
}

fn recruit(save: &mut Save) -> Result<(), AppError> {
    let id = by_type(save, "recruitCharacter")?;
    let level = building_mut(save, id)?.level.unwrap_or_default();
    let cfg = building_level(id, level)?;
    let (count, cost) = cfg.param.split_once('#').ok_or(AppError::InvalidRequest)?;
    let count: usize = count.parse().map_err(|_| AppError::InvalidRequest)?;
    let owned = &save.scene.character_box.as_ref().unwrap().characters;
    let max: usize = constant(1)?.parse().map_err(|_| AppError::InvalidRequest)?;
    if owned.len() >= max {
        return Err(AppError::InvalidRequest);
    }
    let mut candidates: Vec<_> = config::configs::get()
        .college_actor
        .iter()
        .filter(|a| a.r#type != "unique" || !owned.iter().any(|c| c.id == Some(a.id)))
        .map(|a| a.id)
        .collect();
    candidates.sort_unstable();
    if candidates.is_empty() {
        return Err(AppError::InvalidRequest);
    }
    let mut uid = owned.iter().filter_map(|c| c.uid).max().unwrap_or_default();
    economy::spend(save, cost)?;
    let mut characters = Vec::new();
    for i in 0..count {
        uid = uid.checked_add(1).ok_or(AppError::InvalidRequest)?;
        let candidate = candidates[(save.progress.recruit_cursor + i) % candidates.len()];
        let mut c = state::character(uid, candidate);
        c.entries.push(CollegeEntry {
            id: Some(new_entry(save)?),
            locked: Some(false),
        });
        characters.push(c);
    }
    save.progress.recruit_cursor = save.progress.recruit_cursor.wrapping_add(count);
    building_mut(save, id)?.recruitment_prop = Some(CollegeBuildingRecruitmentProp { characters });
    Ok(())
}

pub(super) fn apply(save: &mut Save, op: Operation) -> Result<Vec<i32>, AppError> {
    match op {
        Operation::Build(id) => {
            let level = building_mut(save, id)?.level.unwrap_or_default();
            let cfg = building_level(id, level.checked_add(1).ok_or(AppError::InvalidRequest)?)?;
            economy::spend(save, &cfg.upgrade_cost)?;
            building_mut(save, id)?.level = Some(cfg.level);
        }
        Operation::BuildingSlots(id, uids) => slots(save, id, uids, false)?,
        Operation::AreaSlots(id, uids) => slots(save, id, uids, true)?,
        Operation::EndRound => economy::end_round(save)?,
        Operation::Recruit => recruit(save)?,
        Operation::ConfirmRecruit { choice, index } => {
            let id = by_type(save, "recruitCharacter")?;
            let options = building_mut(save, id)?
                .recruitment_prop
                .as_ref()
                .unwrap()
                .characters
                .clone();
            if options.is_empty() || !matches!(choice, 1..=3) {
                return Err(AppError::InvalidRequest);
            }
            if choice == 1 {
                let selected = options
                    .get(usize::try_from(index).map_err(|_| AppError::InvalidRequest)?)
                    .ok_or(AppError::InvalidRequest)?
                    .clone();
                let characters = &mut save.scene.character_box.as_mut().unwrap().characters;
                let max: usize = constant(1)?.parse().map_err(|_| AppError::InvalidRequest)?;
                if characters.len() >= max || characters.iter().any(|c| c.uid == selected.uid) {
                    return Err(AppError::InvalidRequest);
                }
                characters.push(selected);
            }
            building_mut(save, id)?
                .recruitment_prop
                .as_mut()
                .unwrap()
                .characters
                .clear();
        }
        Operation::UpgradeCharacter(uid) => {
            let c = character_mut(save, uid)?;
            let cfg = growth(
                c.id.ok_or(AppError::InvalidRequest)?,
                c.level.unwrap_or(1) + 1,
            )?;
            economy::spend(save, &cfg.cost)?;
            let entry = new_entry(save)?;
            let c = character_mut(save, uid)?;
            c.level = Some(cfg.level);
            c.entries.push(CollegeEntry {
                id: Some(entry),
                locked: Some(false),
            });
        }
        Operation::DismissCharacter(uid) => {
            let c = character_mut(save, uid)?.clone();
            if config::configs::get()
                .college_actor
                .get(c.id.unwrap_or_default())
                .is_some_and(|a| a.r#type == "unique")
            {
                return Err(AppError::InvalidRequest);
            }
            let cfg = growth(c.id.unwrap_or_default(), c.level.unwrap_or(1))?;
            economy::gain(save, &cfg.dismiss_reward)?;
            for b in &mut save.scene.building_box.as_mut().unwrap().buildings {
                b.slot_character_uid.retain(|u| *u != uid);
                if b.refined_prop.as_ref().and_then(|p| p.uid) == Some(uid) {
                    b.refined_prop = Some(CollegeBuildingRefinedProp {
                        uid: Some(0),
                        ..Default::default()
                    });
                }
            }
            for a in &mut save.scene.world_map.as_mut().unwrap().areas {
                a.slot_character_uid.retain(|u| *u != uid);
            }
            save.scene
                .character_box
                .as_mut()
                .unwrap()
                .characters
                .retain(|c| c.uid != Some(uid));
        }
        Operation::LockEntry { uid, index, locked } => {
            let id = by_type(save, "trainCharacter")?;
            let level = building_mut(save, id)?.level.unwrap_or_default();
            let cfg = building_level(id, level)?;
            let max = cfg
                .param
                .split('_')
                .filter_map(|s| s.split_once('#')?.0.parse::<usize>().ok())
                .max()
                .unwrap_or(0);
            let c = character_mut(save, uid)?;
            if locked && c.entries.iter().filter(|e| e.locked == Some(true)).count() >= max {
                return Err(AppError::InvalidRequest);
            }
            c.entries
                .get_mut(usize::try_from(index).map_err(|_| AppError::InvalidRequest)?)
                .ok_or(AppError::InvalidRequest)?
                .locked = Some(locked);
        }
        Operation::Refine(uid) => {
            let id = by_type(save, "trainCharacter")?;
            if building_mut(save, id)?
                .refined_prop
                .as_ref()
                .and_then(|p| p.uid)
                .unwrap_or_default()
                != 0
            {
                return Err(AppError::InvalidRequest);
            }
            let c = character_mut(save, uid)?.clone();
            if c.entries.is_empty() {
                return Err(AppError::InvalidRequest);
            }
            let locks = c.entries.iter().filter(|e| e.locked == Some(true)).count();
            let cfg = building_level(id, building_mut(save, id)?.level.unwrap_or_default())?;
            let cost = cfg
                .param
                .split('_')
                .find_map(|s| {
                    let (n, cost) = s.split_once('#')?;
                    (n.parse::<usize>().ok() == Some(locks)).then_some(cost)
                })
                .ok_or(AppError::InvalidRequest)?;
            economy::spend(save, cost)?;
            let mut new_entry_id = Vec::new();
            for e in &c.entries {
                new_entry_id.push(if e.locked == Some(true) {
                    e.id.unwrap_or_default()
                } else {
                    new_entry(save)?
                });
            }
            building_mut(save, id)?.refined_prop = Some(CollegeBuildingRefinedProp {
                uid: Some(uid),
                new_entry_id,
            });
        }
        Operation::ConfirmRefine(choice) => {
            if !matches!(choice, 1 | 2) {
                return Err(AppError::InvalidRequest);
            }
            let id = by_type(save, "trainCharacter")?;
            let p = building_mut(save, id)?
                .refined_prop
                .as_ref()
                .unwrap()
                .clone();
            if p.uid.unwrap_or_default() == 0 {
                return Err(AppError::InvalidRequest);
            }
            if choice == 2 {
                let c = character_mut(save, p.uid.unwrap())?;
                if p.new_entry_id.len() != c.entries.len() {
                    return Err(AppError::InvalidRequest);
                }
                for (e, id) in c.entries.iter_mut().zip(p.new_entry_id) {
                    e.id = Some(id);
                }
            }
            building_mut(save, id)?.refined_prop = Some(CollegeBuildingRefinedProp {
                uid: Some(0),
                ..Default::default()
            });
        }
        Operation::ActivateStory(id) => {
            let cfg = config::configs::get()
                .college_story_node
                .get(id)
                .ok_or(AppError::InvalidRequest)?;
            let milestone = save.scene.milestone_box.as_ref().unwrap();
            let theme = milestone
                .theme
                .iter()
                .find(|t| t.id == Some(cfg.theme_id))
                .ok_or(AppError::InvalidRequest)?;
            if !theme.unlock_id.contains(&id) || theme.active_id.contains(&id) {
                return Err(AppError::InvalidRequest);
            }
            economy::spend(save, &cfg.unlock_cost)?;
            let milestone = save.scene.milestone_box.as_mut().unwrap();
            milestone
                .theme
                .iter_mut()
                .find(|t| t.id == Some(cfg.theme_id))
                .unwrap()
                .active_id
                .push(id);
            milestone.score = Some(
                milestone
                    .score
                    .unwrap_or_default()
                    .checked_add(cfg.trace_points)
                    .ok_or(AppError::InvalidRequest)?,
            );
        }
        Operation::ClaimMilestones => {
            let milestone = save.scene.milestone_box.as_mut().unwrap();
            let eligible: Vec<_> = config::configs::get()
                .college_reward
                .iter()
                .filter(|r| {
                    r.score <= milestone.score.unwrap_or_default()
                        && !milestone.gain_id.contains(&r.id)
                })
                .collect();
            if eligible.is_empty() {
                return Err(AppError::InvalidRequest);
            }
            let mut rewards = Vec::new();
            for row in eligible {
                milestone.gain_id.push(row.id);
                rewards.push(row.reward);
            }
            return Ok(rewards);
        }
        Operation::ReadCharacterState(id) => {
            if !config::configs::get()
                .college_character_state
                .iter()
                .any(|r| r.state_id == id)
            {
                return Err(AppError::InvalidRequest);
            }
            let milestone = save.scene.milestone_box.as_mut().unwrap();
            if !milestone.read_state_id.contains(&id) {
                milestone.read_state_id.push(id);
            }
        }
        Operation::ClientData(data) => {
            if data.len() > 64 * 1024
                || !serde_json::from_str::<serde_json::Value>(&data)?.is_object()
            {
                return Err(AppError::InvalidRequest);
            }
            save.scene.prop.as_mut().unwrap().client_data = Some(data);
        }
        Operation::EventOption { event, option } => {
            let cfg = config::configs::get()
                .college_event
                .get(event)
                .ok_or(AppError::InvalidRequest)?;
            if option <= 0
                || cfg
                    .option_ids
                    .split('#')
                    .nth((option - 1) as usize)
                    .is_none()
                || !save
                    .scene
                    .event_box
                    .as_ref()
                    .unwrap()
                    .event_id
                    .contains(&event)
            {
                return Err(AppError::InvalidRequest);
            }
            save.scene
                .event_box
                .as_mut()
                .unwrap()
                .event_id
                .retain(|e| *e != event);
        }
    }
    Ok(Vec::new())
}

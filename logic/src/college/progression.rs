use super::*;

fn target(jump: &str) -> Option<i32> {
    jump.split('#').nth(1)?.parse().ok()
}

pub(super) fn unlock_stage(save: &mut Save) -> Result<(), AppError> {
    let stage = save
        .scene
        .prop
        .as_ref()
        .and_then(|p| p.stage)
        .ok_or(AppError::InvalidRequest)?;
    let tables = config::configs::get();
    let tasks: Vec<_> = tables
        .college_task
        .iter()
        .filter(|r| r.stage_id == stage)
        .collect();
    for cfg in tasks {
        if !save
            .scene
            .task_box
            .as_ref()
            .unwrap()
            .tasks
            .iter()
            .any(|t| t.id == Some(cfg.id))
        {
            save.scene
                .task_box
                .as_mut()
                .unwrap()
                .tasks
                .push(CollegeTask {
                    id: Some(cfg.id),
                    progress: Some(0),
                    state: Some(1),
                });
        }
        if let Some(id) = target(&cfg.jump_id) {
            if tables.college_building.get(id).is_some() {
                let buildings = &mut save.scene.building_box.as_mut().unwrap().buildings;
                if !buildings.iter().any(|b| b.id == Some(id)) {
                    buildings.push(state::building(id, 0));
                }
            } else if tables.college_location.get(id).is_some() {
                let areas = &mut save.scene.world_map.as_mut().unwrap().areas;
                if !areas.iter().any(|a| a.id == Some(id)) {
                    areas.push(CollegeWorldMapArea {
                        id: Some(id),
                        exploration_prop: Some(CollegeAreaExplorationProp {
                            progress: Some(0),
                            remain_round: Some(0),
                        }),
                        attribute_container: Some(CollegeAttributeContainer::default()),
                        ..Default::default()
                    });
                }
            }
        }
    }
    Ok(())
}

pub(super) fn refresh(save: &mut Save) -> Result<(), AppError> {
    let tables = config::configs::get();
    loop {
        let stage = save
            .scene
            .prop
            .as_ref()
            .unwrap()
            .stage
            .ok_or(AppError::InvalidRequest)?;
        let mut completed = Vec::new();
        for cfg in tables.college_task.iter().filter(|t| t.stage_id == stage) {
            if save
                .scene
                .task_box
                .as_ref()
                .unwrap()
                .tasks
                .iter()
                .any(|t| t.id == Some(cfg.id) && t.state == Some(3))
            {
                continue;
            }
            let id = target(&cfg.jump_id).ok_or(AppError::InvalidRequest)?;
            let progress = if tables.college_location.get(id).is_some() {
                let area = save
                    .scene
                    .world_map
                    .as_ref()
                    .unwrap()
                    .areas
                    .iter()
                    .find(|a| a.id == Some(id));
                i32::from(
                    area.and_then(|a| a.exploration_prop.as_ref())
                        .and_then(|p| p.progress)
                        .unwrap_or_default()
                        >= tables.college_location.get(id).unwrap().required_progress,
                )
            } else if tables
                .college_building
                .get(id)
                .is_some_and(|b| b.building_type == "recruitCharacter")
                && cfg.max_progress > 3
            {
                save.scene.character_box.as_ref().unwrap().characters.len() as i32
            } else if cfg.max_progress > 3 {
                save.progress.produced.get(&id).copied().unwrap_or_default()
            } else {
                save.scene
                    .building_box
                    .as_ref()
                    .unwrap()
                    .buildings
                    .iter()
                    .find(|b| b.id == Some(id))
                    .and_then(|b| b.level)
                    .unwrap_or_default()
            }
            .min(cfg.max_progress);
            let task = save
                .scene
                .task_box
                .as_mut()
                .unwrap()
                .tasks
                .iter_mut()
                .find(|t| t.id == Some(cfg.id))
                .ok_or(AppError::InvalidRequest)?;
            task.progress = Some(progress);
            if progress >= cfg.max_progress {
                task.state = Some(3);
                completed.push(cfg.reward.as_str());
            }
        }
        for reward in completed {
            economy::gain(save, reward)?;
        }
        let stage_tasks: Vec<_> = tables
            .college_task
            .iter()
            .filter(|t| t.stage_id == stage)
            .collect();
        let done = !stage_tasks.is_empty()
            && stage_tasks.iter().all(|c| {
                save.scene
                    .task_box
                    .as_ref()
                    .unwrap()
                    .tasks
                    .iter()
                    .any(|t| t.id == Some(c.id) && t.state == Some(3))
            });
        let next = tables
            .college_stage
            .get(stage)
            .map_or(0, |s| s.next_stage_id);
        if !done || next == 0 {
            break;
        }
        save.scene.prop.as_mut().unwrap().stage = Some(next);
        unlock_stage(save)?;
    }
    // Story nodes are exposed in their configured theme; activation and its
    // observer-eye cost remain separate, persistent actions.
    let milestone = save.scene.milestone_box.as_mut().unwrap();
    let rewarded = save
        .scene
        .task_box
        .as_ref()
        .unwrap()
        .tasks
        .iter()
        .filter(|t| t.state == Some(3))
        .count();
    let mut nodes: Vec<_> = tables.college_story_node.iter().collect();
    nodes.sort_by_key(|n| n.id);
    for node in nodes.into_iter().take(rewarded + 1) {
        if !milestone.theme.iter().any(|t| t.id == Some(node.theme_id)) {
            milestone.theme.push(CollegeMilestoneTheme {
                id: Some(node.theme_id),
                ..Default::default()
            });
        }
        let theme = milestone
            .theme
            .iter_mut()
            .find(|t| t.id == Some(node.theme_id))
            .unwrap();
        if !theme.unlock_id.contains(&node.id) {
            theme.unlock_id.push(node.id);
        }
    }
    Ok(())
}

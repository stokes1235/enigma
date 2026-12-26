use super::*;

pub(super) fn building(id: i32, level: i32) -> CollegeBuilding {
    CollegeBuilding {
        id: Some(id),
        level: Some(level),
        // Native CollegeSceneMo.updateCharacterStatus reads refinedProp.uid on
        // every unlocked building, even a level-zero resource building.
        refined_prop: Some(CollegeBuildingRefinedProp {
            uid: Some(0),
            ..Default::default()
        }),
        recruitment_prop: Some(CollegeBuildingRecruitmentProp::default()),
        attribute_container: Some(CollegeAttributeContainer::default()),
        ..Default::default()
    }
}

pub(super) fn character(uid: i32, id: i32) -> CollegeCharacter {
    CollegeCharacter {
        uid: Some(uid),
        id: Some(id),
        level: Some(1),
        attribute_container: Some(CollegeAttributeContainer::default()),
        ..Default::default()
    }
}

pub(super) fn prepare(save: &mut Save) -> Result<(), AppError> {
    let tables = config::configs::get();
    if save.scene.prop.is_none() {
        let scene = &mut save.scene;
        scene.prop = Some(CollegeSceneProp {
            stage: tables.college_stage.iter().map(|r| r.id).min(),
            round: Some(1),
            client_data: Some(String::new()),
            ..Default::default()
        });
        scene.building_box = Some(CollegeBuildingBox {
            buildings: tables
                .college_building
                .iter()
                .filter(|r| matches!(r.building_type.as_str(), "recruitCharacter" | "openReward"))
                .map(|r| building(r.id, i32::from(r.building_type == "openReward")))
                .collect(),
        });
        scene.character_box = Some(CollegeCharacterBox {
            characters: constant(12)?
                .split('#')
                .enumerate()
                .map(|(i, s)| {
                    Ok(character(
                        i as i32 + 1,
                        s.parse().map_err(|_| AppError::InvalidRequest)?,
                    ))
                })
                .collect::<Result<_, AppError>>()?,
        });
        scene.bag = Some(CollegeBag::default());
        economy::gain(save, constant(17)?)?;
    }
    // Repair old Scene-only saves in place, without resetting levels, items,
    // placements, selected stories or client preferences.
    let scene = &mut save.scene;
    scene.building_box.get_or_insert_default();
    scene.character_box.get_or_insert_default();
    scene.bag.get_or_insert_default();
    scene.task_box.get_or_insert_default();
    scene.world_map.get_or_insert_default();
    scene.event_box.get_or_insert_default();
    let milestone = scene.milestone_box.get_or_insert_default();
    milestone.score.get_or_insert(0);
    let player = scene.player.get_or_insert_default();
    player.status_box.get_or_insert_default();
    player.attribute_container.get_or_insert_default();
    for b in &mut scene.building_box.as_mut().unwrap().buildings {
        b.level.get_or_insert(0);
        b.refined_prop
            .get_or_insert_with(|| CollegeBuildingRefinedProp {
                uid: Some(0),
                ..Default::default()
            });
        b.refined_prop.as_mut().unwrap().uid.get_or_insert(0);
        b.recruitment_prop.get_or_insert_default();
        b.attribute_container.get_or_insert_default();
    }
    for a in &mut scene.world_map.as_mut().unwrap().areas {
        a.exploration_prop
            .get_or_insert_with(|| CollegeAreaExplorationProp {
                progress: Some(0),
                remain_round: Some(0),
            });
        a.attribute_container.get_or_insert_default();
    }
    for c in &mut scene.character_box.as_mut().unwrap().characters {
        c.attribute_container.get_or_insert_default();
    }
    progression::unlock_stage(save)?;
    economy::refresh_attributes(save)?;
    Ok(())
}

pub(super) fn diff(before: &CollegeScene, after: &CollegeScene) -> CollegePushs {
    let mut pushes = Vec::new();
    let old = before
        .bag
        .as_ref()
        .map(|b| b.items.as_slice())
        .unwrap_or_default();
    let new = &after.bag.as_ref().unwrap().items;
    let items: Vec<_> = new.iter().filter(|i| !old.contains(i)).cloned().collect();
    if !items.is_empty() {
        pushes.push(CollegePush {
            r#type: Some(1),
            item: items,
            ..Default::default()
        });
    }
    let removed: Vec<_> = old
        .iter()
        .filter(|i| !new.iter().any(|n| n.uid == i.uid))
        .filter_map(|i| i.uid)
        .collect();
    if !removed.is_empty() {
        pushes.push(CollegePush {
            r#type: Some(2),
            int_params: removed,
            ..Default::default()
        });
    }

    let old = before
        .character_box
        .as_ref()
        .map(|b| b.characters.as_slice())
        .unwrap_or_default();
    let new = &after.character_box.as_ref().unwrap().characters;
    let characters: Vec<_> = new.iter().filter(|c| !old.contains(c)).cloned().collect();
    if !characters.is_empty() {
        let recruited = characters
            .iter()
            .any(|c| !old.iter().any(|o| o.uid == c.uid));
        pushes.push(CollegePush {
            r#type: Some(3),
            int_params: vec![if recruited { 11 } else { 0 }],
            character: characters,
            ..Default::default()
        });
    }
    let removed: Vec<_> = old
        .iter()
        .filter(|i| !new.iter().any(|n| n.uid == i.uid))
        .filter_map(|i| i.uid)
        .collect();
    if !removed.is_empty() {
        pushes.push(CollegePush {
            r#type: Some(4),
            int_params: removed,
            ..Default::default()
        });
    }

    let old = before
        .building_box
        .as_ref()
        .map(|b| b.buildings.as_slice())
        .unwrap_or_default();
    let buildings: Vec<_> = after
        .building_box
        .as_ref()
        .unwrap()
        .buildings
        .iter()
        .filter(|b| !old.contains(b))
        .cloned()
        .collect();
    if !buildings.is_empty() {
        pushes.push(CollegePush {
            r#type: Some(11),
            building: buildings,
            ..Default::default()
        });
    }
    let old = before
        .world_map
        .as_ref()
        .map(|b| b.areas.as_slice())
        .unwrap_or_default();
    let areas: Vec<_> = after
        .world_map
        .as_ref()
        .unwrap()
        .areas
        .iter()
        .filter(|a| !old.contains(a))
        .cloned()
        .collect();
    if !areas.is_empty() {
        pushes.push(CollegePush {
            r#type: Some(5),
            area: areas,
            ..Default::default()
        });
    }
    let old = before
        .task_box
        .as_ref()
        .map(|b| b.tasks.as_slice())
        .unwrap_or_default();
    let tasks: Vec<_> = after
        .task_box
        .as_ref()
        .unwrap()
        .tasks
        .iter()
        .filter(|t| !old.contains(t))
        .cloned()
        .collect();
    if !tasks.is_empty() {
        pushes.push(CollegePush {
            r#type: Some(6),
            task: tasks,
            ..Default::default()
        });
    }
    let old = before
        .milestone_box
        .as_ref()
        .map(|b| b.theme.as_slice())
        .unwrap_or_default();
    let themes: Vec<_> = after
        .milestone_box
        .as_ref()
        .unwrap()
        .theme
        .iter()
        .filter(|t| !old.contains(t))
        .cloned()
        .collect();
    if !themes.is_empty() {
        pushes.push(CollegePush {
            r#type: Some(9),
            theme: themes,
            ..Default::default()
        });
    }
    if before.milestone_box != after.milestone_box {
        let m = after.milestone_box.as_ref().unwrap();
        let mut params = vec![m.score.unwrap_or_default()];
        params.extend(&m.gain_id);
        pushes.push(CollegePush {
            r#type: Some(18),
            int_params: params,
            ..Default::default()
        });
    }
    if before.player != after.player {
        pushes.push(CollegePush {
            r#type: Some(15),
            player: after.player.clone(),
            ..Default::default()
        });
    }
    if before.event_box != after.event_box {
        pushes.push(CollegePush {
            r#type: Some(14),
            event_box: after.event_box.clone(),
            ..Default::default()
        });
    }
    if before.prop != after.prop {
        pushes.push(CollegePush {
            r#type: Some(8),
            prop: after.prop.clone(),
            ..Default::default()
        });
    }
    CollegePushs { pushs: pushes }
}

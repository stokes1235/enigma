use sonettobuf::{Fight, FightClue, FightClueAreaInfo, FightCluePosition};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct ClueManager {
    sides: BTreeMap<i32, FightClueAreaInfo>,
    next_uid: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClueChange {
    pub side: i32,
    pub effect_type: i32,
    pub position: FightCluePosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClueCommand {
    Add {
        side: i32,
        position: i32,
        source_uid: i64,
        clue_id: i32,
        limit: i32,
    },
    Collect {
        side: i32,
        position: i32,
        source_uid: i64,
    },
}

impl ClueManager {
    pub fn seed(&mut self, fight: &Fight, ex_point: &super::ex_point::ExPointManager) {
        for (side, team) in [(1, fight.attacker.as_ref()), (2, fight.defender.as_ref())] {
            let Some(team) = team else { continue };
            if team.clue_area.is_some()
                || team
                    .entitys
                    .iter()
                    .any(|e| ex_point.kind(e.uid.unwrap_or_default()) == 5)
            {
                let area = team.clue_area.clone().unwrap_or_default();
                self.next_uid = self.next_uid.max(
                    area.clue_positions
                        .iter()
                        .flat_map(|p| &p.clues)
                        .filter_map(|c| c.uid)
                        .max()
                        .unwrap_or(0),
                );
                self.sides.insert(side, area);
            }
        }
    }
    pub fn info(&self, side: i32) -> Option<&FightClueAreaInfo> {
        self.sides.get(&side)
    }
    pub fn count(&self, side: i32, position: i32, source: i64) -> usize {
        self.info(side)
            .into_iter()
            .flat_map(|a| &a.clue_positions)
            .filter(|p| p.position == Some(position))
            .flat_map(|p| &p.clues)
            .filter(|c| c.entity_uid == Some(source))
            .count()
    }
    pub fn position_count(&self, side: i32, position: i32) -> usize {
        self.info(side)
            .into_iter()
            .flat_map(|a| &a.clue_positions)
            .filter(|p| p.position == Some(position))
            .map(|p| p.clues.len())
            .sum()
    }
    pub fn apply(&mut self, command: ClueCommand) -> Option<ClueChange> {
        match command {
            ClueCommand::Add {
                side,
                position,
                source_uid,
                clue_id,
                limit,
            } => {
                if !(1..=4).contains(&position) || limit <= 0 || source_uid == 0 || clue_id <= 0 {
                    return None;
                }
                if self.position_count(side, position) >= limit as usize {
                    return None;
                }
                self.next_uid = self.next_uid.checked_add(1)?;
                let area = self.sides.entry(side).or_default();
                if !area
                    .clue_positions
                    .iter()
                    .any(|p| p.position == Some(position))
                {
                    area.clue_positions.push(FightCluePosition {
                        position: Some(position),
                        clues: Vec::new(),
                    });
                    area.clue_positions.sort_by_key(|p| p.position);
                }
                let row = area
                    .clue_positions
                    .iter_mut()
                    .find(|p| p.position == Some(position))?;
                let clue = FightClue {
                    uid: Some(self.next_uid),
                    entity_uid: Some(source_uid),
                    clue_id: Some(clue_id),
                };
                row.clues.push(clue);
                Some(ClueChange {
                    side,
                    effect_type: 390,
                    position: FightCluePosition {
                        position: Some(position),
                        clues: vec![clue],
                    },
                })
            }
            ClueCommand::Collect {
                side,
                position,
                source_uid,
            } => {
                let row = self
                    .sides
                    .get_mut(&side)?
                    .clue_positions
                    .iter_mut()
                    .find(|p| p.position == Some(position))?;
                let removed = row
                    .clues
                    .iter()
                    .filter(|c| c.entity_uid == Some(source_uid))
                    .copied()
                    .collect::<Vec<_>>();
                if removed.is_empty() {
                    return None;
                }
                row.clues.retain(|c| c.entity_uid != Some(source_uid));
                Some(ClueChange {
                    side,
                    effect_type: 391,
                    position: FightCluePosition {
                        position: Some(position),
                        clues: removed,
                    },
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clues_limit_each_lane_and_collection_only_removes_the_owners_clues() {
        let mut state = ClueManager::default();
        for _ in 0..4 {
            assert!(
                state
                    .apply(ClueCommand::Add {
                        side: 1,
                        position: 2,
                        source_uid: 10,
                        clue_id: 303201,
                        limit: 4
                    })
                    .is_some()
            )
        }
        assert!(
            state
                .apply(ClueCommand::Add {
                    side: 1,
                    position: 2,
                    source_uid: 20,
                    clue_id: 303201,
                    limit: 4
                })
                .is_none()
        );
        assert!(
            state
                .apply(ClueCommand::Collect {
                    side: 1,
                    position: 2,
                    source_uid: 20
                })
                .is_none()
        );
        let change = state
            .apply(ClueCommand::Collect {
                side: 1,
                position: 2,
                source_uid: 10,
            })
            .unwrap();
        assert_eq!(change.position.clues.len(), 4);
        assert_eq!(state.position_count(1, 2), 0);
    }
}

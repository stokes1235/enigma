use super::*;

// Every participating unit sees the final formation when movement passives
// run. Reserve and special entities are outside these four combat lanes.
type Line = [i64; MAX_COMBAT_POSITION as usize];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormationMove {
    before: Line,
    after: Line,
}

impl FormationMove {
    pub(crate) fn changes(&self) -> impl Iterator<Item = (i64, i32, i32)> + '_ {
        self.before
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(from, uid)| {
                if uid == 0 {
                    return None;
                }
                let to = self.after.iter().position(|&other| other == uid)?;
                (from != to).then_some((uid, from as i32 + 1, to as i32 + 1))
            })
    }

    pub(super) fn events(&self, source_uid: i64) -> Vec<BattleEvent> {
        self.changes()
            .map(|(target_uid, from, to)| BattleEvent::EntityMoved {
                source_uid,
                target_uid,
                from,
                to,
            })
            .collect()
    }
}

impl EntityManager {
    pub(crate) fn combat_position(&self, uid: i64) -> Option<i32> {
        if self.roster_lane(uid) != Some(RosterLane::Main) {
            return None;
        }
        self.identities
            .get(&uid)?
            .position
            .filter(|pos| (1..=MAX_COMBAT_POSITION).contains(pos))
    }

    pub(crate) fn formation_changed(&self, team: i32) -> bool {
        self.reordered_teams.contains(&team)
    }

    fn live_formation(&self, source: i64, hp: &HpManager) -> Option<Line> {
        let mut line = Line::default();
        for uid in self.roster_uids(self.team_type(source)?, RosterLane::Main) {
            if hp.current(uid) <= 0 {
                continue;
            }
            let Some(pos) = self.combat_position(uid) else {
                continue;
            };
            let slot = &mut line[(pos - 1) as usize];
            if *slot != 0 {
                return None;
            }
            *slot = uid;
        }
        Some(line)
    }

    pub(crate) fn plan_formation_move(
        &self,
        source_uid: i64,
        swap_uid: Option<i64>,
        distance: i32,
        hp: &HpManager,
    ) -> Option<FormationMove> {
        let before = self.live_formation(source_uid, hp)?;
        let mut after = before;
        let from = before.iter().position(|&uid| uid == source_uid)?;
        if let Some(target) = swap_uid {
            if target == 0 {
                return None;
            }
            let to = before.iter().position(|&uid| uid == target)?;
            after.swap(from, to);
        } else {
            let first = before.iter().position(|&uid| uid != 0)?;
            let last = before.iter().rposition(|&uid| uid != 0)?;
            let to = (from as i32)
                .saturating_sub(distance)
                .clamp(first as i32, last as i32) as usize;
            if to < from {
                after[to..=from].rotate_right(1);
            } else {
                after[from..=to].rotate_left(1);
            }
        }
        (before != after).then_some(FormationMove { before, after })
    }

    pub(super) fn commit_formation_move(
        &mut self,
        source_uid: i64,
        movement: FormationMove,
        hp: &HpManager,
    ) -> Result<FightEntityInfo, EntityCommandError> {
        if self.live_formation(source_uid, hp) != Some(movement.before) {
            return Err(EntityCommandError::InvalidCommand);
        }
        let team = self
            .team_type(source_uid)
            .ok_or(EntityCommandError::MissingSource)?;
        for (uid, _, to) in movement.changes() {
            self.identities
                .get_mut(&uid)
                .ok_or(EntityCommandError::MissingSource)?
                .position = Some(to);
            if let Some(replacement) = self.replacements.get_mut(&uid) {
                replacement.position = Some(to);
            }
        }
        let mut sorted = movement.after.into_iter().filter(|&uid| uid != 0);
        for uid in &mut self.order {
            if *uid != 0 && movement.before.contains(uid) {
                *uid = sorted.next().ok_or(EntityCommandError::InvalidCommand)?;
            }
        }
        if !self.formation_changed(team) {
            self.reordered_teams.push(team);
        }
        self.identities
            .get(&source_uid)
            .cloned()
            .ok_or(EntityCommandError::MissingSource)
    }
}

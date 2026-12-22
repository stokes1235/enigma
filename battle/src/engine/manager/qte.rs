use std::collections::{HashMap, HashSet};

use sonettobuf::{Fight, FightQteInfo};

/// The shared QTE resource and phase belong to a side, not to the current caster.
#[derive(Debug, Clone, Default)]
pub struct QteManager {
    sides: HashMap<i32, FightQteInfo>,
    initialized: HashSet<i32>,
    reserved_energy: HashMap<i32, Vec<i32>>,
    replacements: HashMap<i64, i32>,
    actions: HashMap<i32, i32>,
    uses: HashMap<i64, i32>,
    damage: HashMap<i32, i64>,
    chance_failures: HashMap<i64, i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QteChange {
    pub team_type: i32,
    pub effect_type: i32,
    pub info: FightQteInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QteCommand {
    Initialize {
        team_type: i32,
    },
    AddEnergy {
        team_type: i32,
        kind: i32,
        amount: i32,
    },
    ReplaceSkill {
        owner_uid: i64,
        skill_id: i32,
    },
    SetChanceFailures {
        buff_uid: i64,
        count: i32,
    },
}

impl QteManager {
    pub fn seed(&mut self, db: &config::GameDB, fight: &Fight) {
        let constant = |id, fallback| {
            db.fight_qte_const
                .get(id)
                .and_then(|row| row.value.parse::<i32>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(fallback)
        };
        for (side, team) in [(1, fight.attacker.as_ref()), (2, fight.defender.as_ref())] {
            let Some(team) = team else { continue };
            let enabled = team.qte_info.is_some()
                || team
                    .entitys
                    .iter()
                    .chain(&team.sub_entitys)
                    .any(|entity| entity.qte_skill_group.unwrap_or_default() > 0);
            if enabled {
                self.sides.insert(
                    side,
                    team.qte_info.clone().unwrap_or(FightQteInfo {
                        max: Some(constant(1, 10)),
                        threshold: Some(constant(2, 6)),
                        status: Some(0),
                        real_max: Some(constant(3, 15)),
                        r#type: Vec::new(),
                    }),
                );
            }
        }
    }

    pub fn info(&self, side: i32) -> Option<&FightQteInfo> {
        self.sides.get(&side)
    }

    pub fn initialization_commands(&self) -> Vec<QteCommand> {
        [1, 2]
            .into_iter()
            .filter(|side| self.sides.contains_key(side) && !self.initialized.contains(side))
            .map(|team_type| QteCommand::Initialize { team_type })
            .collect()
    }
    pub fn action_count(&self, side: i32) -> i32 {
        self.actions.get(&side).copied().unwrap_or(0)
    }
    pub fn use_count(&self, uid: i64) -> i32 {
        self.uses.get(&uid).copied().unwrap_or(0)
    }
    pub fn damage(&self, side: i32) -> i64 {
        self.damage.get(&side).copied().unwrap_or(0)
    }
    pub fn replacement(&self, uid: i64) -> Option<i32> {
        self.replacements.get(&uid).copied()
    }
    pub fn clear_replacements(&mut self) {
        self.replacements.clear();
    }
    pub fn chance_failures(&self, uid: i64) -> i32 {
        self.chance_failures.get(&uid).copied().unwrap_or(0)
    }

    pub fn apply(&mut self, command: QteCommand) -> Option<QteChange> {
        match command {
            QteCommand::Initialize { team_type } => {
                let info = self.sides.get(&team_type)?.clone();
                self.initialized.insert(team_type).then_some(QteChange {
                    team_type,
                    effect_type: 384,
                    info,
                })
            }
            QteCommand::SetChanceFailures { buff_uid, count } => {
                self.chance_failures.insert(buff_uid, count.max(0));
                None
            }
            QteCommand::ReplaceSkill {
                owner_uid,
                skill_id,
            } => {
                if owner_uid != 0 && skill_id > 0 {
                    self.replacements.insert(owner_uid, skill_id);
                }
                None
            }
            QteCommand::AddEnergy {
                team_type,
                kind,
                amount,
            } => {
                let info = self.sides.get_mut(&team_type)?;
                if kind <= 0 || amount <= 0 {
                    return None;
                }
                let available = info.real_max.or(info.max).unwrap_or(15).max(0) as usize;
                let count = (amount as usize).min(available.saturating_sub(info.r#type.len()));
                if count == 0 {
                    return None;
                }
                info.r#type.extend(std::iter::repeat_n(kind, count));
                Some(QteChange {
                    team_type,
                    effect_type: 386,
                    info: info.clone(),
                })
            }
        }
    }

    pub fn can_enter(&self, side: i32) -> bool {
        self.info(side).is_some_and(|info| {
            info.status.unwrap_or_default() == 0
                && info.r#type.len() >= info.threshold.unwrap_or(6).max(1) as usize
        })
    }

    pub fn enter(&mut self, side: i32) -> Option<QteChange> {
        if !self.can_enter(side) {
            return None;
        }
        self.actions.insert(side, 0);
        self.damage.insert(side, 0);
        self.replacements.clear();
        self.chance_failures.clear();
        let info = self.sides.get_mut(&side)?;
        let carried = info.max.unwrap_or(10).max(0) as usize;
        self.reserved_energy
            .insert(side, info.r#type.split_off(carried.min(info.r#type.len())));
        info.status = Some(1);
        Some(QteChange {
            team_type: side,
            effect_type: 387,
            info: info.clone(),
        })
    }

    pub fn can_pay(&self, side: i32, kind: i32, amount: i32) -> bool {
        amount >= 0
            && self.info(side).is_some_and(|info| {
                info.status == Some(1)
                    && info.r#type.iter().filter(|actual| **actual == kind).count()
                        >= amount as usize
            })
    }

    pub fn spend(&mut self, side: i32, kind: i32, amount: i32) -> Option<QteChange> {
        if !self.can_pay(side, kind, amount) {
            return None;
        }
        let info = self.sides.get_mut(&side)?;
        let mut remaining = amount;
        info.r#type.retain(|actual| {
            if *actual == kind && remaining > 0 {
                remaining -= 1;
                false
            } else {
                true
            }
        });
        Some(QteChange {
            team_type: side,
            effect_type: 386,
            info: info.clone(),
        })
    }

    pub fn record_action(&mut self, side: i32, uid: i64, damage: i64) {
        *self.actions.entry(side).or_default() += 1;
        *self.uses.entry(uid).or_default() += 1;
        let total = self.damage.entry(side).or_default();
        *total = total.saturating_add(damage.max(0));
    }

    pub fn phase(&mut self, side: i32, status: i32) -> Option<QteChange> {
        let info = self.sides.get_mut(&side)?;
        if !matches!(status, 0..=2) {
            return None;
        }
        info.status = Some(status);
        if status == 0 {
            // Unused points from a field-clearing phase cannot become a new
            // burst. Only energy reserved beyond this phase's cap is returned.
            info.r#type = self.reserved_energy.remove(&side).unwrap_or_default();
            self.damage.insert(side, 0);
            self.replacements.clear();
        }
        Some(QteChange {
            team_type: side,
            effect_type: 387,
            info: info.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qte_payment_checks_kind_and_does_not_partially_consume() {
        let mut manager = QteManager::default();
        manager.sides.insert(
            1,
            FightQteInfo {
                max: Some(10),
                real_max: Some(15),
                threshold: Some(2),
                status: Some(0),
                r#type: vec![1, 2, 2],
            },
        );
        assert!(manager.enter(1).is_some());
        assert!(manager.spend(1, 2, 3).is_none());
        assert_eq!(manager.info(1).unwrap().r#type, vec![1, 2, 2]);
        assert!(manager.spend(1, 2, 2).is_some());
        assert_eq!(manager.info(1).unwrap().r#type, vec![1]);
        assert!(manager.enter(1).is_none());
        manager.record_action(1, 10, 123);
        manager.record_action(1, 20, 456);
        assert_eq!(manager.action_count(1), 2);
        assert_eq!(manager.use_count(10), 1);
        assert_eq!(manager.damage(1), 579);
    }
}

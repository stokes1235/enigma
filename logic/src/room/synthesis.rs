use super::*;
use config::{formula::Formula, production_line::ProductionLine};
use reward::RewardMaterialType;
use sonettobuf::FormulaProduce;

pub(super) const INSTANT_PRODUCTION: i32 = 2;
const MATERIAL_RECIPE: i32 = 2;

#[derive(Default)]
struct BatchMaterial {
    cost: i32,
    produced: i32,
}

impl RoomManager {
    pub(super) async fn synthesize_materials(
        &self,
        db: &SqlitePool,
        tables: &config::GameDB,
        line: &ProductionLine,
        recipes: &[FormulaProduce],
    ) -> Result<ProductionStart, AppError> {
        if recipes.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        let saved_line = room_ob::find_production_line(&mut *tx, self.player_id, line.id)
            .await?
            .filter(|line| line.level > 0)
            .ok_or(AppError::InvalidRequest)?;
        let room_level = sqlx::query_scalar::<_, i32>(
            "SELECT room_level FROM user_room_state WHERE user_id = ?",
        )
        .bind(self.player_id)
        .fetch_optional(&mut *tx)
        .await?
        .filter(|level| *level > 0)
        .unwrap_or_else(|| tables.initial_room_level());
        if room_level < line.need_room_level {
            return Err(AppError::InvalidRequest);
        }

        let mut count = 0_i32;
        let mut materials = BTreeMap::<(u32, u32), BatchMaterial>::new();
        for recipe in recipes {
            let formula = recipe
                .formula_id
                .and_then(|id| material_recipe(tables, id))
                .ok_or(AppError::InvalidRequest)?;
            if room_level < formula.need_room_level
                || saved_line.level < formula.need_production_level
                || (formula.need_episode_id > 0
                    && dungeons::episode_star_in_transaction(
                        &mut tx,
                        self.player_id,
                        formula.need_episode_id,
                    )
                    .await?
                        <= 0)
            {
                return Err(AppError::InvalidRequest);
            }
            let quantity = recipe
                .count
                .filter(|n| *n > 0)
                .ok_or(AppError::InvalidRequest)?;
            count = count
                .checked_add(quantity)
                .ok_or(AppError::InvalidRequest)?;
            let mut costs = reward::parse_strict(&formula.cost_material)?;
            costs.extend(reward::parse_strict(&formula.cost_score)?);
            costs.checked_scale(quantity)?;
            let mut produces = reward::parse_strict(&formula.produce)?;
            produces.checked_scale(quantity)?;
            // The client lists prerequisite recipes before the recipes they feed.
            // Use materials made during this batch before drawing from inventory.
            for (kind, id, amount) in costs.material_changes() {
                let material = materials.entry((kind, id)).or_default();
                let use_produced = material.produced.min(amount);
                material.produced -= use_produced;
                material.cost = material
                    .cost
                    .checked_add(amount - use_produced)
                    .ok_or(AppError::InvalidRequest)?;
            }
            for (kind, id, amount) in produces.material_changes() {
                let material = materials.entry((kind, id)).or_default();
                material.produced = material
                    .produced
                    .checked_add(amount)
                    .ok_or(AppError::InvalidRequest)?;
            }
        }

        let mut costs = reward::RewardSet::default();
        let mut produces = reward::RewardSet::default();
        for ((kind, id), material) in materials {
            match RewardMaterialType::from_i32(kind as i32) {
                Some(RewardMaterialType::Item) => {
                    if material.cost > 0 {
                        costs.items.push((id, material.cost));
                    }
                    if material.produced > 0 {
                        produces.items.push((id, material.produced));
                    }
                }
                Some(RewardMaterialType::Currency) => {
                    if material.cost > 0 {
                        costs.currencies.push((id as i32, material.cost));
                    }
                    if material.produced > 0 {
                        produces.currencies.push((id as i32, material.produced));
                    }
                }
                _ => return Err(AppError::InvalidRequest),
            }
        }
        let consumed = reward::consume(&mut tx, self.player_id, &costs).await?;
        let material_changes = produces.material_changes();
        let rewards = reward::apply_in_transaction(&mut tx, db, self.player_id, produces).await?;
        tx.commit().await?;

        Ok(ProductionStart {
            reply: StartProductionLineReply {
                production_line: Some(saved_line.into()),
            },
            consumed,
            rewards,
            material_changes,
            count,
        })
    }

    pub async fn recover_queued_synthesis(
        &self,
        db: &SqlitePool,
        tables: &config::GameDB,
    ) -> Result<Option<RoomReward<()>>, AppError> {
        let Some(config) = tables
            .production_line
            .iter()
            .find(|line| line.logic == INSTANT_PRODUCTION)
        else {
            return Ok(None);
        };
        let Some(line) = room_ob::find_production_line(db, self.player_id, config.id)
            .await?
            .filter(|line| {
                line.finish_count > 0 && line.next_finish_time == 0 && line.pause_time == 0
            })
        else {
            return Ok(None);
        };
        let Some(formula) = material_recipe(tables, line.formula_id) else {
            return Ok(None);
        };
        let mut produces = reward::parse_strict(&formula.produce)?;
        produces.checked_scale(line.finish_count)?;
        let material_changes = produces.material_changes();

        let mut tx = db.begin().await?;
        // Earlier builds charged the inputs and left the result on the line.
        // Clearing the stored count and delivering those items must commit together.
        if room_ob::gain_production_lines_in_transaction(&mut tx, self.player_id, &[line])
            .await?
            .is_none()
        {
            return Ok(None);
        }
        let rewards = reward::apply_in_transaction(&mut tx, db, self.player_id, produces).await?;
        tx.commit().await?;
        Ok(Some(RoomReward {
            reply: (),
            rewards,
            material_changes,
        }))
    }
}

fn material_recipe(tables: &config::GameDB, id: i32) -> Option<&Formula> {
    tables
        .formula
        .get(id)
        .filter(|formula| formula.r#type == MATERIAL_RECIPE)
}

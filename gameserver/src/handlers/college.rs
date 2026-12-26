use crate::{
    error::AppError,
    net::{context::ConnectionContext, packet::ClientPacket},
    types::material_get_approach::MaterialGetApproach,
    util::push,
};
use logic::college::Operation;
use prost::Message;
use sonettobuf::*;

#[cfg(test)]
mod tests;

fn required<T>(value: Option<T>) -> Result<T, AppError> {
    value.ok_or(AppError::InvalidRequest)
}

pub async fn on_operation(ctx: &mut ConnectionContext, req: ClientPacket) -> Result<(), AppError> {
    let cmd = CmdId::try_from(req.cmd_id as i32).map_err(|_| AppError::InvalidRequest)?;
    let data = &req.data[..];
    let operation = match cmd {
        CmdId::CollegeBuildingUpgradeCmd => {
            Operation::Build(required(CollegeBuildingUpgradeRequest::decode(data)?.id)?)
        }
        CmdId::CollegeBuildingSlotOperCmd => {
            let m = CollegeBuildingSlotOperRequest::decode(data)?;
            Operation::BuildingSlots(required(m.id)?, m.uid)
        }
        CmdId::CollegeWorldMapSlotOperCmd => {
            let m = CollegeWorldMapSlotOperRequest::decode(data)?;
            Operation::AreaSlots(required(m.area_id)?, m.uid)
        }
        CmdId::CollegeEndRoundCmd => {
            CollegeEndRoundRequest::decode(data)?;
            Operation::EndRound
        }
        CmdId::CollegeBuildingRecruitmentCmd => {
            CollegeBuildingRecruitmentRequest::decode(data)?;
            Operation::Recruit
        }
        CmdId::CollegeBuildingRecruitmentConfirmCmd => {
            let m = CollegeBuildingRecruitmentConfirmRequest::decode(data)?;
            Operation::ConfirmRecruit {
                choice: required(m.r#type)?,
                index: m.index.unwrap_or_default(),
            }
        }
        CmdId::CollegeCharacterUpgradeCmd => Operation::UpgradeCharacter(required(
            CollegeCharacterUpgradeRequest::decode(data)?.uid,
        )?),
        CmdId::CollegeCharacterDismissCmd => Operation::DismissCharacter(required(
            CollegeCharacterDismissRequest::decode(data)?.uid,
        )?),
        CmdId::CollegeBuildingLockEntryCmd => {
            let m = CollegeBuildingLockEntryRequest::decode(data)?;
            Operation::LockEntry {
                uid: required(m.uid)?,
                index: required(m.entry_index)?,
                locked: required(m.lock)?,
            }
        }
        CmdId::CollegeBuildingRefinedCmd => {
            Operation::Refine(required(CollegeBuildingRefinedRequest::decode(data)?.uid)?)
        }
        CmdId::CollegeBuildingConfirmEntryCmd => Operation::ConfirmRefine(required(
            CollegeBuildingConfirmEntryRequest::decode(data)?.r#type,
        )?),
        CmdId::CollegeMilestoneActiveNodeCmd => Operation::ActivateStory(required(
            CollegeMilestoneActiveNodeRequest::decode(data)?.id,
        )?),
        CmdId::CollegeMilestoneClaimCmd => {
            CollegeMilestoneClaimRequest::decode(data)?;
            Operation::ClaimMilestones
        }
        CmdId::CollegeMilestoneReadStateCmd => Operation::ReadCharacterState(required(
            CollegeMilestoneReadStateRequest::decode(data)?.id,
        )?),
        CmdId::CollegeClientDataUpdateCmd => Operation::ClientData(required(
            CollegeClientDataUpdateRequest::decode(data)?.client_data,
        )?),
        CmdId::CollegeEventOptionCmd => {
            let m = CollegeEventOptionRequest::decode(data)?;
            Operation::EventOption {
                event: required(m.event_id)?,
                option: required(m.option_index)?,
            }
        }
        _ => return Err(AppError::InvalidRequest),
    };
    let client_data_only = matches!(operation, Operation::ClientData(_));
    let user = ctx.player()?.id;
    let update = logic::college::operate(ctx.state.db, user, operation).await?;
    push::send_applied_reward_pushes(
        ctx,
        user,
        update.rewards,
        update.material_changes,
        Some(MaterialGetApproach::Activity),
    )
    .await?;
    // Empty replies acknowledge completion; only CollegePushs changes the
    // native scene. Keep pushes ahead of the reply that releases the UI lock.
    if !client_data_only && !update.pushes.pushs.is_empty() {
        ctx.notify(CmdId::CollegePushsCmd, update.pushes).await?;
    }
    macro_rules! reply {
        ($ty:ty) => {
            ctx.send_reply(cmd, <$ty>::default(), 0, req.up_tag).await
        };
    }
    match cmd {
        CmdId::CollegeBuildingUpgradeCmd => reply!(CollegeBuildingUpgradeReply),
        CmdId::CollegeBuildingSlotOperCmd => reply!(CollegeBuildingSlotOperReply),
        CmdId::CollegeWorldMapSlotOperCmd => reply!(CollegeWorldMapSlotOperReply),
        CmdId::CollegeEndRoundCmd => reply!(CollegeEndRoundReply),
        CmdId::CollegeBuildingRecruitmentCmd => reply!(CollegeBuildingRecruitmentReply),
        CmdId::CollegeBuildingRecruitmentConfirmCmd => {
            reply!(CollegeBuildingRecruitmentConfirmReply)
        }
        CmdId::CollegeCharacterUpgradeCmd => reply!(CollegeCharacterUpgradeReply),
        CmdId::CollegeCharacterDismissCmd => reply!(CollegeCharacterDismissReply),
        CmdId::CollegeBuildingLockEntryCmd => reply!(CollegeBuildingLockEntryReply),
        CmdId::CollegeBuildingRefinedCmd => reply!(CollegeBuildingRefinedReply),
        CmdId::CollegeBuildingConfirmEntryCmd => reply!(CollegeBuildingConfirmEntryReply),
        CmdId::CollegeMilestoneActiveNodeCmd => reply!(CollegeMilestoneActiveNodeReply),
        CmdId::CollegeMilestoneClaimCmd => reply!(CollegeMilestoneClaimReply),
        CmdId::CollegeMilestoneReadStateCmd => reply!(CollegeMilestoneReadStateReply),
        CmdId::CollegeClientDataUpdateCmd => reply!(CollegeClientDataUpdateReply),
        CmdId::CollegeEventOptionCmd => reply!(CollegeEventOptionReply),
        _ => Err(AppError::InvalidRequest),
    }
}

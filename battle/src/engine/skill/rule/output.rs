use crate::engine::{
    manager::{
        buff::{BuffCommand, BuffConsume},
        card::CardCommand,
        conduit::ConduitCommand,
        contract::ContractCommand,
        emitter::EmitterCommand,
        entity::EntityCommand,
        entity::EntitySkillCommand,
        eureka::EurekaCommand,
        ex_point::{ExPointCommand, LowestExPointChange},
        field::FieldCommand,
        fight_progress::{FightProgressCommand, FightProgressValueCommand},
        gauge::{GaugeBatchId, GaugeCommand},
        hedone_counter::{HedoneCounterClearCommand, HedoneCounterCommand, HedoneDamageCommand},
        hp::{HpCommand, HpDamage},
        indicator::{IndicatorClearCommand, IndicatorCommand},
        injury::InjuryCommand,
        revive::ReviveCommand,
        shield::ShieldCommand,
        summon::SummonCommand,
        toughness::{ToughnessRecord, ToughnessRecover},
        upgrade::UpgradeCommand,
    },
    mechanic::{
        buff_precast::BuffPrecastCommand, field_transfer::FieldTransferCommand,
        focus_all_entity_buff::FocusAllEntityBuffCommand,
        hedone_device_power::HedoneDevicePowerCommand,
        hedone_starting_charge::HedoneStartingChargeCommand,
        magic_circle_level::MagicCircleLevelCommand, monster_change::MonsterChangeCommand,
        nuo_di_ka::NuoDiKaCommand, shell::ShellCommand,
    },
    skill::action::{SkillInvocation, SkillLifecycle, SkillRequest},
    skill::buff_act::{
        blood_pool::count_add_ex_point::BloodPoolCountAddExPointCommand,
        raspberry::{AddCountCommand, CapacityCommand},
    },
};

#[derive(Debug, Clone, PartialEq)]
pub struct ThresholdSkillCommand {
    pub owner_uid: i64,
    pub buff_uid: i64,
    pub key: crate::engine::skill::rule::DefinitionKey,
    pub threshold: i32,
    pub delta: i32,
    pub invocation: SkillInvocation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectMarker {
    pub target_uid: i64,
    pub effect_type: i32,
    pub effect_num: i32,
    pub effect_num1: Option<i32>,
    pub config_effect: i32,
    pub reserve_id: Option<i64>,
    pub reserve_str: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum BattleCommand {
    Buff(BuffCommand),
    GrantWithReducedResistance {
        grant: crate::engine::manager::buff::BuffGrant,
        ignore_permille: i32,
    },
    BuffBatch(Vec<BuffCommand>),
    Hp(HpCommand),
    HpBatch(Vec<HpCommand>),
    /// One attack with independently limited damage segments.
    HpAttackSegments(Vec<HpDamage>),
    ImmediateReservePromotion(
        crate::engine::manager::battle_rule::ImmediateReservePromotionCommand,
    ),
    MaxRound(crate::engine::manager::battle_rule::MaxRoundCommand),
    Indicator(IndicatorCommand),
    IndicatorClear(IndicatorClearCommand),
    Injury(InjuryCommand),
    Revive(ReviveCommand),
    Shield(ShieldCommand),
    ExPoint(ExPointCommand),
    LowestExPoint(LowestExPointChange),
    Eureka(EurekaCommand),
    Qte(crate::engine::manager::qte::QteCommand),
    Clue(crate::engine::manager::clue::ClueCommand),
    /// Base Rouge magic; separate from eureka and ordinary cloth power.
    RougePowerChange(i32),
    Gauge(GaugeCommand),
    HedoneCounter(HedoneCounterCommand),
    HedoneCounterClear(HedoneCounterClearCommand),
    HedoneDamage(HedoneDamageCommand),
    StartRawGaugeBatch(GaugeBatchId, Vec<GaugeCommand>),
    ContinueRawGaugeBatch(GaugeBatchId),
    CommitRawGaugeBatch(GaugeBatchId),
    Emitter(EmitterCommand),
    Entity(EntityCommand),
    MonsterChange(MonsterChangeCommand),
    EntitySkill(EntitySkillCommand),
    Bullet(crate::engine::skill::behavior::bullet::Command),
    ConfigureSynchronizationEffect {
        target_uid: i64,
        effect: crate::engine::manager::ex_point::SynchronizationEffect,
    },
    Card(CardCommand),
    BuffPrecast(BuffPrecastCommand),
    HedoneDevicePower(HedoneDevicePowerCommand),
    HedoneStartingCharge(HedoneStartingChargeCommand),
    Conduit(ConduitCommand),
    Contract(ContractCommand),
    Field(FieldCommand),
    FightProgress(FightProgressCommand),
    FightProgressValue(FightProgressValueCommand),
    FieldTransfer(FieldTransferCommand),
    MagicCircleLevel(MagicCircleLevelCommand),
    FocusAllEntityBuff(FocusAllEntityBuffCommand),
    Shell(ShellCommand),
    NuoDiKa(NuoDiKaCommand),
    RaspberryCapacity(CapacityCommand),
    RaspberryAddCount(AddCountCommand),
    BloodPoolCountAddExPoint(BloodPoolCountAddExPointCommand),
    Summon(SummonCommand),
    Upgrade(UpgradeCommand),
    ToughnessRecover(ToughnessRecover),
    ToughnessRecord(ToughnessRecord),
    ThresholdSkill(ThresholdSkillCommand),
    HitMoxieAward(crate::engine::skill::buff_act::ex_point_add_by_hit::HitMoxieAward),
    MoxieFieldCredit(crate::engine::manager::buff::moxie_field::Credit),
    MoxieFieldSample(crate::engine::manager::buff::moxie_field::Sample),
    RippleAccrual(crate::engine::skill::buff_act::ripple_accrual::Accrue),
    BloodtitheSpend(crate::engine::mechanic::bloodtithe::spend::SpendCommand),
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum RuleOp {
    DebitUltimate {
        action: crate::engine::skill::action::SkillRequest,
        cost: crate::engine::manager::ex_point::ExPointCommand,
    },
    PayDelegatedUltimate {
        action: crate::engine::skill::action::SkillRequest,
        cost: crate::engine::manager::ex_point::ExPointChange,
        refund_cap: i32,
    },
    Command(BattleCommand),
    Publish(crate::engine::event::payload::BattleEvent),
    Skill(SkillInvocation),
    ProtectionRoundEnd(
        crate::engine::skill::buff_act::protect_target_use_skill::ProtectionRoundEnd,
    ),
    SkillLifecycle(SkillLifecycle),
    ActionHandSettlement {
        origin: crate::engine::skill::rule::CommandOrigin,
    },
    ImmediateReservePromotion,
    DeathSettlement(crate::engine::manager::hp::DeathTransition),
    DeathEventGroupComplete(crate::engine::manager::hp::PendingDeath),
    SubscriberGroupComplete,
    TerminalSettlement,
    BeginSkillAction {
        lifecycle: SkillLifecycle,
        cost: ExPointCommand,
    },
    PaySkillAction {
        action: SkillRequest,
        cost: ExPointCommand,
    },
    PaidSkillStarted(SkillLifecycle),
    BuffFeatureMarker {
        target_uid: i64,
        effect_type: i32,
        effect_num: i32,
        buff_act_id: i32,
    },
    EffectMarker {
        target_uid: i64,
        effect_type: i32,
        effect_num: i32,
        effect_num1: Option<i32>,
        config_effect: i32,
        reserve_id: Option<i64>,
        reserve_str: Option<String>,
    },
    SceneChange {
        scene_id: i32,
    },
    BuffActTrigger(crate::engine::manager::buff::BuffActTriggerResult),
    BuffActInfoMarker(crate::engine::manager::buff::BuffActInfoMarkerResult),
    MarkBuffActFired {
        owner_uid: i64,
        buff_uid: i64,
        key: crate::engine::skill::rule::DefinitionKey,
    },
    ModifyActiveSkillTargets {
        additional_count: i32,
    },
    ExpandActiveSkillTargets {
        additional_count: i32,
        consume: Option<BuffConsume>,
    },
    FreezeActiveSkillRates,
    NuoDiKaHit(crate::engine::mechanic::nuo_di_ka::NuoDiKaHit),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{
        manager::buff::{BuffGrant, CommandOrigin},
        skill::action::SkillRequest,
        skill::rule::{DefinitionKey, RuleDomain},
    };

    #[test]
    fn buff_command_keeps_exact_rule_origin() {
        let origin = CommandOrigin {
            domain: RuleDomain::Behavior,
            key: DefinitionKey::new(20001, "AddBuff"),
        };
        let op = RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
            origin,
            source_uid: 10,
            target_uid: -1,
            buff_id: 20,
            amount: Some(2),
            occurrences: 1,
            child_uid_reservations: 0,
        })));

        assert!(matches!(
            op,
            RuleOp::Command(BattleCommand::Buff(BuffCommand::Grant(grant)))
                if grant.origin == origin
        ));
    }

    #[test]
    fn skill_output_is_not_a_state_command() {
        assert!(matches!(
            RuleOp::Skill(
                SkillRequest {
                    source_uid: 10,
                    skill_id: 20,
                }
                .into(),
            ),
            RuleOp::Skill(_)
        ));
    }
}

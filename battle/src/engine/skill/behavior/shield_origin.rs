use crate::engine::{
    damage::scale_permille,
    manager::hp::{DamageEffectKind, HpCommand, HpDamage, HurtDamageFromType, HurtInfoData},
    skill::{
        behavior::{BehaviorOpContext, registry::BehaviorHandler},
        effect::ParsedBehavior,
        rule::output::{BattleCommand, RuleOp},
    },
};

pub(super) struct Handler;
impl BehaviorHandler for Handler {
    const VALIDATES_ARGUMENTS: bool = true;
    fn supports(behavior: &ParsedBehavior) -> bool {
        matches!(behavior.args.as_slice(),[rate] if *rate>0)
    }
    fn emit_ops(context: BehaviorOpContext<'_>, behavior: &ParsedBehavior) -> Option<Vec<RuleOp>> {
        let shield = context.managers.hp.shield(context.source_uid);
        if shield <= 0 {
            return Some(Vec::new());
        }
        let origin = super::command_origin(behavior)?;
        let amount = scale_permille(shield, behavior.arg(0)?);
        let damage = HpCommand::Damage(HpDamage {
            origin,
            source_uid: context.source_uid,
            target_uid: context.target_uid,
            amount,
            config_effect: behavior.config_effect,
            effect_kind: DamageEffectKind::Genesis,
            assassinate: false,
            ignore_riposte: false,
            hurt: HurtInfoData {
                from_uid: context.source_uid,
                is_crit: false,
                career_restraint: false,
                reduce_hp: 0,
                effect_id: context.active_skill_id,
                skill_id: context.active_skill_id,
                damage_from: HurtDamageFromType::SkillEffect,
                buff_act_id: 0,
                buff_uid: 0,
                hurt_effect_type: sonettobuf::effect_type_enum::EffectType::Origindamage as i32,
                display_amount: None,
            },
        });
        // Destination emission calculates every target against the same shield
        // snapshot, then applies damage and removes the source's shield.
        Some(vec![
            RuleOp::Command(BattleCommand::Hp(damage)),
            RuleOp::Command(BattleCommand::Hp(HpCommand::RemoveShield {
                origin,
                source_uid: context.source_uid,
                target_uid: context.source_uid,
                amount: shield,
            })),
        ])
    }
}

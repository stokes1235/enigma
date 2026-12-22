use super::*;
use crate::engine::{
    entity::attr::AttrId,
    skill::action::{SkillExecutionMode, SkillInvocation, SkillRequest, SkillTarget},
};

const BOSS: i64 = -2;

fn fixture(lost_hp: i32, reconstruction: i32, prayers: &[(i32, i32)], rousing: i32) -> Fight {
    init_config();
    let mut buffs = [109320104, 109320105, 109320113, 109320119].into_iter()
        .enumerate().map(|(i, id)| BuffInfo {
            uid: Some(100 + i as i64), buff_id: Some(id), from_uid: Some(BOSS),
            ..Default::default()
        }).collect::<Vec<_>>();
    for (id, layer, count) in [(109320111, reconstruction, 0),
        (109320110, i32::from(lost_hp >= 10_000_000), 0), (301, 0, rousing)] {
        if layer > 0 || count > 0 {
            buffs.push(BuffInfo { uid: Some(200 + buffs.len() as i64),
                buff_id: Some(id), layer: Some(layer), count: Some(count), from_uid: Some(BOSS),
                ..Default::default() });
        }
    }
    for (i, &(layer, duration)) in prayers.iter().enumerate() {
        buffs.push(BuffInfo { uid: Some(300 + i as i64), buff_id: Some(118353081),
            layer: Some(layer), duration: Some(duration), from_uid: Some(10),
            ..Default::default() });
    }
    Fight {
        version: Some(7), cur_round: Some(9),
        attacker: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(10), team_type: Some(1), career: Some(3), current_hp: Some(1_000_000),
            attr: Some(HeroAttribute { hp: Some(1_000_000), ..Default::default() }),
            ..Default::default()
        }], ..Default::default() }),
        defender: Some(FightTeam { entitys: vec![FightEntityInfo {
            uid: Some(BOSS), model_id: Some(118353111), team_type: Some(2), career: Some(8),
            current_hp: Some(200_000_000 - lost_hp), skill_group1: vec![118353030], buffs,
            attr: Some(HeroAttribute { hp: Some(200_000_000), attack: Some(1000),
                ..Default::default() }), ..Default::default()
        }], ..Default::default() }), ..Default::default()
    }
}

fn managers(fight: &Fight) -> BattleManagers {
    let mut managers = BattleManagers::seeded(fight);
    // Native monster base: +30% DMG. Displayed incantation/ultimate might
    // already includes Reconstruction; it is not another base +25% bonus.
    managers.attribute.override_ex(BOSS, &sonettobuf::HeroExAttribute {
        add_dmg: Some(300), cri: Some(0), ..Default::default()
    });
    managers.attribute.override_sp(BOSS, &sonettobuf::HeroSpAttribute {
        normal_skill_rate: Some(0), clutch: Some(0), ..Default::default()
    });
    managers.attribute.override_ex(10, &sonettobuf::HeroExAttribute {
        drop_dmg: Some(0), ..Default::default()
    });
    managers
}

fn dynamic(managers: &BattleManagers, attr: AttrId) -> i32 {
    managers.buff.active_features(&managers.hp).iter()
        .filter(|feature| feature.owner_uid == BOSS)
        .map(|feature| buff_act::dynamic_attribute_delta(
            feature, attr, &managers.buff, &managers.hp, false)).sum()
}

fn cast(fight: &Fight, managers: &mut BattleManagers) -> i32 {
    let mut action: SkillInvocation = SkillRequest {
        source_uid: BOSS, skill_id: 118353030,
    }.into();
    action.mode = SkillExecutionMode::Active;
    action.target = SkillTarget::Explicit(10);
    let result = drain::run_action(managers, &TargetPool::from_fight(fight),
        &SkillEffectCatalog::from_fight(config::get(), fight),
        &mut RoundDeterminism::with_seed(42), TargetContext { current_round: 9,
            ..Default::default() }, [], action).unwrap();
    let hits = result.events.iter().filter_map(|event| match event {
        BattleEvent::Hit(hit) if hit.source_uid == BOSS && hit.target_uid == 10
            && hit.skill_id == 118353030 => Some(hit.resolved_damage), _ => None,
    }).collect::<Vec<_>>();
    assert_eq!(hits.len(), 1);
    hits[0]
}

#[test]
fn faith_lost_hp_growth_matches_segment_thresholds_and_caps() {
    for (lost, increase, immunity) in [
        (0, 0, 0), (1_999_999, 0, 0), (2_000_000, 0, 200),
        (3_999_999, 0, 200), (4_000_000, 400, 400), (9_999_999, 400, 400),
        (10_000_000, 600, 600), (19_999_999, 600, 600),
        (20_000_000, 700, 650), (69_999_999, 1100, 850),
        (70_000_000, 1200, 900), (88_458_087, 1200, 900), (199_999_999, 1200, 900),
    ] {
        let fight = fixture(lost, 0, &[], 0);
        let managers = managers(&fight);
        assert_eq!(dynamic(&managers, AttrId::PlaymodeDmgIncrease), increase, "lost {lost}");
        assert_eq!(dynamic(&managers, AttrId::PlaymodeDmgImmunity), immunity, "lost {lost}");
    }
}

#[test]
fn faith_growth_damage_matrix_applies_each_bonus_once() {
    // Independently calculated with ATK1000, DEF0 and +30% base damage.
    // The final column is damage before shields and HP clipping.
    let cases = [
        (0, 0, 0, 0, 3900), (4_000_000, 0, 0, 0, 5460),
        (10_000_000, 0, 0, 0, 10400), (20_000_000, 0, 0, 0, 11050),
        (88_458_087, 0, 0, 0, 14300), (88_458_087, 6, 0, 0, 18590),
        (88_458_087, 6, 1, 0, 18218), (88_458_087, 6, 4, 0, 17102),
        (88_458_087, 6, 10, 0, 14872),
        (88_458_087, 6, 4, 1, 23680), (88_458_087, 6, 4, 9, 23680),
    ];
    let mut rows = Vec::new();
    for (lost, reconstruction, prayer, rousing, expected) in cases {
        let prayers = if prayer > 0 { vec![(prayer, 3)] } else { vec![] };
        let fight = fixture(lost, reconstruction, &prayers, rousing);
        let mut managers = managers(&fight);
        let damage = cast(&fight, &mut managers);
        assert_eq!(damage, expected,
            "lost={lost}, reconstruction={reconstruction}, prayer={prayer}, rousing={rousing}");
        rows.push(serde_json::json!({"lostHp":lost,"reconstruction":reconstruction,
            "prayer":prayer,"rousingCharges":rousing,"rawDamage":damage,"expected":expected}));
    }
    if let Some(path) = std::env::var_os("ENIGMA_FAITH_GROWTH_MATRIX_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&rows).unwrap()).unwrap();
    }
}

#[test]
fn faith_prayer_reduction_sums_independent_batches() {
    for prayers in [vec![(4, 3)], vec![(2, 2), (2, 3)], vec![(1, 1); 4]] {
        let fight = fixture(88_458_087, 6, &prayers, 0);
        let mut managers = managers(&fight);
        assert_eq!(managers.buff.attribute_delta(BOSS, AttrId::DmgTakenReduction), 220,
            "six Reconstruction layers minus four Prayer layers");
        assert_eq!(cast(&fight, &mut managers), 17102, "prayers {prayers:?}");
    }
}

#[test]
fn faith_prayer_expires_only_its_own_batch_at_the_configured_stage() {
    let fight = fixture(88_458_087, 6, &[(5, 1), (2, 2), (2, 3)], 0);
    let mut managers = managers(&fight);
    let definition = config::get().skill_bufftype.get(118353081).unwrap();
    assert_eq!(definition.take_stage, 103);
    managers.execute_buff(crate::engine::manager::buff::BuffCommand::AdvanceDuration(
        crate::engine::manager::buff::BuffDurationAdvance::new(103, vec![BOSS], None).unwrap()
    )).unwrap();
    assert_eq!(managers.buff.buff_id_amount(BOSS, 118353081), 4);
    assert_eq!(cast(&fight, &mut managers), 17102);
}

#[test]
fn faith_displayed_might_is_reconstruction_total_not_a_second_base_bonus() {
    let fight = fixture(88_458_087, 6, &[], 0);
    let managers = managers(&fight);
    assert_eq!(managers.attribute.get(BOSS, AttrId::IncantationMight), 0);
    assert_eq!(managers.origin_attribute(BOSS, AttrId::IncantationMight), 300);
    assert_eq!(managers.origin_attribute(BOSS, AttrId::UltimateMight), 300);
    assert_eq!(managers.origin_attribute(BOSS, AttrId::PlaymodeDmgIncrease), 1200);
}

use crate::engine::{
    damage::scale_permille, entity::attr::AttrId, manager::BattleManagers,
    skill::effect::ParsedBehavior,
};

pub(super) fn amount(
    target_uid: i64,
    managers: &BattleManagers,
    behavior: &ParsedBehavior,
) -> Option<i32> {
    let requested = requested_amount(target_uid, managers, behavior)?;
    let hp = managers.hp.get(target_uid);
    let floor = scale_permille(hp.max, managers.buff.lost_life_floor_permille(target_uid));
    Some(requested.min((hp.current - floor).max(0)))
}

pub(super) fn requested_amount(
    target_uid: i64,
    managers: &BattleManagers,
    behavior: &ParsedBehavior,
) -> Option<i32> {
    let [mode, raw_attr, permille] = behavior.args.as_slice() else {
        return None;
    };
    let attr = AttrId::from_raw(*raw_attr)?;
    let hp = managers.hp.get(target_uid);
    let basis = if *mode == 1 {
        hp.current
    } else {
        match attr {
            AttrId::CurrentHp => hp.current,
            AttrId::Hp => hp.max,
            AttrId::LostHp => (hp.max - hp.current).max(0),
            attr => managers.attribute.get(target_uid, attr),
        }
    };
    Some(scale_permille(basis, *permille))
}

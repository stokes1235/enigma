// fight_xcjl_const rows 3 and 5. Keep tenths of HP so small attacks accumulate.
pub const POINT_COST_TENTHS: i32 = 3_000 * 10;

pub fn contribution_tenths(loss: i32, from_attack: bool) -> i32 {
    loss.saturating_mul(if from_attack { 3 } else { 10 })
}

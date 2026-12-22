use super::{ParsedConditionKind, parse::parse_fixed};

pub fn position(opcode: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    let [index] = parse_fixed(args)?;
    (1..=if opcode == 624201 { 5 } else { 4 })
        .contains(&index)
        .then_some(ParsedConditionKind::FormationPosition(index))
}

pub fn moved(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    let [direction, distance, compare] = parse_fixed(args)?;
    (matches!(direction, 1..=3) && distance >= 0 && matches!(compare, 1 | 2)).then_some(
        ParsedConditionKind::Moved {
            direction,
            distance,
            at_least: compare == 2,
        },
    )
}

pub fn per_move(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    let [direction, cap] = parse_fixed(args)?;
    (matches!(direction, 1 | 2) && cap > 0)
        .then_some(ParsedConditionKind::PerMove { direction, cap })
}

pub fn distance(direction: i32, signed: i32) -> Option<i32> {
    match direction {
        1 if signed > 0 => Some(signed),
        2 if signed < 0 => Some(signed.saturating_abs()),
        3 => Some(signed.saturating_abs()),
        _ => None,
    }
}

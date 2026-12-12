use super::parse::{ParsedConditionKind, parse_fixed};

pub fn total(_: i32, _: &str, args: &[String]) -> Option<ParsedConditionKind> {
    let [selector, divisor] = parse_fixed(args)?;
    ((1..=3).contains(&selector) && divisor > 0)
        .then_some(ParsedConditionKind::PerRedOrBlue { selector, divisor })
}

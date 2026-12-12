use super::{arena::Arena, *};
use crate::engine::{
    manager::buff::{BuffGrant, BuffSelector},
    mechanic::field_transfer::FieldTransferCommand,
};

const HEAT: i32 = 31350131;
const ELECTRIC: i32 = 90071;
const BURN: i32 = 4150001;

fn apply(arena: &mut Arena, command: BattleCommand) {
    let result = drain::run(
        &mut arena.managers,
        &arena.pool,
        &arena.catalog,
        &mut arena.random,
        TargetContext::default(),
        [RuleOp::Command(command)],
    )
    .unwrap();
    crate::engine::packet::timeline::project(&result.frames).unwrap();
}

fn grant(arena: &mut Arena, target_uid: i64, buff_id: i32, amount: i32) {
    apply(
        arena,
        BattleCommand::Buff(BuffCommand::Grant(BuffGrant {
            origin: CommandOrigin {
                domain: RuleDomain::Behavior,
                key: DefinitionKey::new(1, "AddBuff"),
            },
            source_uid: 11,
            target_uid,
            buff_id,
            amount: Some(amount),
            occurrences: 1,
            child_uid_reservations: 0,
        })),
    );
}

#[test]
fn grey_blue_counts_enemy_burn_across_targets_and_repeated_heat_thresholds() {
    let mut arena = Arena::new(3135, 0, 0);
    arena.managers.ex_point.set(10, 10, 0, 0);
    let heat = arena.managers.buff.buff_id_amount(10, HEAT);
    let electricity = arena.managers.buff.buff_id_amount(10, ELECTRIC);
    grant(&mut arena, 11, BURN, 3);
    grant(&mut arena, -1, BURN, 2);
    assert_eq!(arena.managers.buff.buff_id_amount(10, HEAT), heat);
    grant(&mut arena, -2, BURN, 7);
    assert_eq!(arena.managers.buff.buff_id_amount(10, HEAT), heat + 6);
    grant(&mut arena, 10, HEAT, 15);
    grant(&mut arena, 10, HEAT, 15);
    assert_eq!(arena.managers.buff.buff_id_amount(10, HEAT), heat + 36);
    assert_eq!(arena.managers.ex_point.get(10), 2);
    assert_eq!(
        arena.managers.buff.buff_id_amount(10, ELECTRIC),
        electricity + 10
    );
}

#[test]
fn grey_blue_earns_heat_for_combined_field_contributions() {
    let mut arena = Arena::new(3135, 0, 0);
    let heat = arena.managers.buff.buff_id_amount(10, HEAT);
    grant(&mut arena, 11, ELECTRIC, 10);
    for (target_uid, expected) in [(10, heat), (11, heat + 5)] {
        apply(
            &mut arena,
            BattleCommand::FieldTransfer(FieldTransferCommand {
                origin: CommandOrigin {
                    domain: RuleDomain::Behavior,
                    key: DefinitionKey::new(60195, "ElectricTransform"),
                },
                target_uid,
                buff: BuffSelector::IdOrType(ELECTRIC),
                limit: 10,
                team: 1,
            }),
        );
        assert_eq!(arena.managers.buff.buff_id_amount(10, HEAT), expected);
    }
}

#[test]
fn grey_blue_choice_channel_spends_once_then_casts_the_configured_tier_in_order() {
    for (portrait, choice, channel, heat, initial, expected) in [
        (0, 313501112, 31350122, 30, 10, vec![31350143, 31350142]),
        (
            0,
            313501112,
            31350122,
            40,
            10,
            vec![31350143, 31350143, 31350141, 31350151, 31350151],
        ),
        (
            1,
            313501114,
            31350124,
            50,
            15,
            vec![31350146, 31350146, 31350145, 31350172, 31350172],
        ),
        (
            3,
            313501115,
            31350125,
            80,
            15,
            vec![31350146, 31350146, 31350146, 31350146, 31350158, 31350158],
        ),
        (
            5,
            313501118,
            31350126,
            80,
            15,
            vec![31350146, 31350146, 31350146, 31350146, 313501581, 313501581],
        ),
    ] {
        let mut arena = Arena::new(3135, portrait, 0);
        let before = arena.managers.buff.buff_id_amount(10, HEAT);
        assert!(arena.catalog.get(choice).is_some());
        arena.cast(10, choice, 10);
        assert_eq!(
            arena.managers.buff.buff_id_amount(10, HEAT),
            before + initial
        );
        assert!(arena.managers.buff.has_active_buff_id(10, channel));
        grant(&mut arena, 10, HEAT, heat - before - initial);
        grant(&mut arena, -2, 31350161, 1);
        let result = run_attacker_round_end(
            &mut arena.managers,
            &arena.pool,
            &arena.catalog,
            &mut arena.random,
            TargetContext::default(),
        )
        .unwrap();
        crate::engine::packet::timeline::project(&result.frames).unwrap();
        let hits = result
            .events
            .iter()
            .filter_map(|event| match event {
                BattleEvent::Hit(hit) => Some((hit.skill_id, hit.target_uid)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            hits.iter().map(|hit| hit.0).collect::<Vec<_>>(),
            expected,
            "portrait {portrait}"
        );
        assert_eq!(hits[0].1, -2);
        assert!(!arena.managers.buff.has_active_buff_id(10, channel));
        assert!(arena.managers.buff.buff_id_amount(10, HEAT) < heat);
    }
}

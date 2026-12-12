use super::{arena::Arena, *};
use crate::engine::manager::buff::{BuffConsume, BuffGrant, BuffSelector, DepletedBuff};

#[test]
fn marcus_experience_counts_gained_layers_even_after_spending_them() {
    let mut arena = Arena::new(3065, 0, 4);
    assert!(arena.managers.buff.has_active_buff_id(10, 30650203));
    let origin = CommandOrigin {
        domain: RuleDomain::Behavior,
        key: DefinitionKey::new(1, "AddBuff"),
    };
    for (round, amount, expected) in [(1, 7, 0), (2, 2, 1), (3, 0, 1), (4, 7, 2)] {
        if amount > 0 {
            arena
                .managers
                .execute_buff(BuffCommand::Grant(BuffGrant {
                    origin,
                    source_uid: 10,
                    target_uid: 10,
                    buff_id: 30650201,
                    amount: Some(amount),
                    occurrences: 1,
                    child_uid_reservations: 0,
                }))
                .unwrap();
            arena
                .managers
                .execute_buff(BuffCommand::Consume(BuffConsume {
                    origin,
                    target_uid: 10,
                    selector: BuffSelector::ExactId(30650201),
                    amount,
                    depleted: DepletedBuff::Remove,
                }))
                .unwrap();
        }
        run_entity_settlement(
            &mut arena.managers,
            &arena.pool,
            &arena.catalog,
            &mut arena.random,
            TargetContext {
                current_round: round,
                ..Default::default()
            },
            &[10],
            SettlementSide::Attacker,
        )
        .unwrap();
        assert_eq!(
            arena.managers.buff.added_count_for_owner(10, &[30650205]),
            expected,
            "round {round}"
        );
        if arena.managers.buff.has_buff_id(10, 30650205) {
            arena
                .managers
                .execute_buff(BuffCommand::Consume(BuffConsume {
                    origin,
                    target_uid: 10,
                    selector: BuffSelector::ExactId(30650205),
                    amount: 1,
                    depleted: DepletedBuff::Remove,
                }))
                .unwrap();
        }
    }
}

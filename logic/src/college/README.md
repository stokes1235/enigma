College / 隙中仙境
=================

This module restores the basic request/state loop that was absent from the
SceneInfo-only implementation: build, assign, advance a turn, recruit, train,
explore, progress tasks, activate stories and claim milestones. Writes and
rewards commit together; handlers send CollegePushs before the command reply.
Existing Scene-only saves deserialize through the flattened Save wrapper.

Verified configuration inputs include building/growth costs and levels, slot
counts, task payouts, exploration intervals/steps, item caps and milestone
rewards. Level tables have composite keys: use (id, level), not generated get(id).

The supplied client screenshot confirms Activity consumption of 30 per unit of
Afterglow (4001001), a maximum of 25 units and a cost of 1 unit per turn. GM
`material 1 4001001 25` grants directly to CollegeBag, respects the cap and sends
CollegePushs rather than ordinary inventory or reward-popup messages.

Compatibility rules that still need an official server reference:

- Base resource output currently uses 500/200/25 per level and worker.
- Task requirements are inferred from jump targets and progress thresholds.
- Story availability follows completed tasks in node-id order.
- Recruit candidates and quality-one entries use persisted cursors; this does
  not reproduce official rarity weights, entry pools or specialist bonuses.
- EventOption validates pending events but does not reproduce their effects.

These rules provide a basic local gameplay loop. Passing functional tests does
not establish full parity for production, traits, events or story unlocks.

Client verification must retain the actual Protobuf message classes: absent
message fields lazily create default objects. A plain table with nil fields
does not emulate that behavior and can produce false initialization failures.

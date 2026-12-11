# 016 - Checkpoint and restore when the capability is offered

- Status: in-progress
- Difficulty: medium (endpoint state machine, DRAFT check)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 011)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/016-checkpoint-capability-state
- Merge into: dev
- Needs: none
- Related: 011 (finding B2)
- Decision: [2026-12-11-016](../../decisions/closed/2026-12-11-016-checkpoint-capability.md) (Henry: A)
- Version impact: Z

## Goal

`Endpoint::new` accepts any capability list, but the endpoint assumes
`checkpoint`/`restore` is never offered (comment in
`bridge/src/protocol/endpoint.rs`, about line 294). With `checkpoint` offered
and agreed, a `checkpoint` in state `idle` gets `P0008 unexpected message
'checkpoint' in state 'idle'`, although DRAFT allows it there.

## Requirements

- R1: Either `Endpoint::new` rejects capabilities the endpoint does not
  implement (clear error), or `checkpoint`/`restore` follow DRAFT when
  agreed. Choose with Henry if unclear.
- R2: Without the capability: behaviour unchanged.

## Edge cases and errors

- Engine asks for `checkpoint` without agreeing on it: unchanged error.

## Affected areas

- `bridge/src/protocol/endpoint.rs`; tests in `bridge/tests/protocol.rs`.

## Out of scope

- Checkpoint support in simavr.

## Decisions and assumptions

- 2026-12-08: found by review; rejecting unknown capabilities is the smaller
  fix (assumed).
- 2026-12-11: Henry chose variant A (decision 2026-12-11-016):
  `Endpoint::new` returns `Result` and rejects `checkpoint` with `EMU029`.

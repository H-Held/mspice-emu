# 017 - Reply timeout also runs while a frame is partial

- Status: in-progress
- Difficulty: medium (session timing, DRAFT 3.3 check)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 011)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/017-reply-timeout-partial-frame
- Merge into: dev
- Needs: none
- Related: 011 (finding B3)
- Decision: none
- Version impact: Z

## Goal

While a frame is partly received, `bridge/src/session.rs` (about line 98)
watches only `T_FRAME` and ignores the `T_REPLY` deadline for `value`.
Example: `timeout_ms=100`, the engine sends the first byte of `value` at
90 ms and the rest at 900 ms: the value is accepted, no `P0006`. Check
against MSpice `docs/protocol/DRAFT.md` section 3.3 first.

## Requirements

- R1: If DRAFT says `T_REPLY` covers the whole reply: a reply completed after
  `T_REPLY` gives `P0006`, also when it started in time.
- R2: If DRAFT says otherwise: document the rule in the session code and add
  a test for it; no behaviour change.
- R3: Other timeouts unchanged.

## Edge cases and errors

- Frame completed exactly at the deadline: as DRAFT says.

## Affected areas

- `bridge/src/session.rs`; `bridge/tests/protocol.rs`.

## Out of scope

- Timeout values.

## Decisions and assumptions

- 2026-12-08: possible bug from review, not reproduced.

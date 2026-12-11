# 015 - Endpoint keeps a sample that follows an output event

<<<<<<< HEAD:tickets/015-sample-after-output-event/rd.md
- Status: in-progress
=======
- Status: done
>>>>>>> origin/ticket/015-sample-after-output-event:tickets/archive/015-sample-after-output-event/rd.md
- Difficulty: medium (endpoint loop, fake adapter test)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 011)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/015-sample-after-output-event
- Merge into: dev
- Needs: none
- Related: 011 (finding B1)
- Decision: none
- Version impact: Z

## Goal

After the first output event, the inner loop of the endpoint
(`bridge/src/protocol/endpoint.rs`, about line 437) calls `advance` and stops
at anything that is not `Event` or `Uart`. A `Stop::Sample` there is dropped:
the engine gets `stopped`, never `sample`, and the next `advance` fails
because the adapter still has its sample open. simavr does not yield
`Sample` there today, so it is latent against the `Adapter` contract.

## Requirements

- R1: A `Sample` after output events in the same advance is sent to the
  engine (`sample`), and the run continues as for a first `Sample`.
- R2: Order of messages to the engine follows simulation time.
- R3: Existing protocol and AVR behaviour unchanged.

## Edge cases and errors

- `Sample` at the same time as the event: event first, then sample.

## Affected areas

- `bridge/src/protocol/endpoint.rs`; `bridge/tests/` (fake adapter).

## Out of scope

- Adapter implementations.

## Decisions and assumptions

- 2026-12-08: order event then sample at equal time (assumed; check DRAFT).

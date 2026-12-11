# 016 - Summary

- Result: done, variant A of decision
  [2026-12-11-016](../../decisions/closed/2026-12-11-016-checkpoint-capability.md).
  `Endpoint::new` returns `Result<Endpoint, Error>` and rejects the
  capability `checkpoint` with `EMU029`
  (`capability 'checkpoint' is offered but the endpoint does not implement it`).
  `protocol::NOT_IMPLEMENTED` lists the rejected capabilities.
- Scope note: the ticket title and goal ("checkpoint and restore when the
  capability is offered") are answered by rejection, not by an
  implementation. Checkpoint/restore support stays out of scope until an
  adapter can snapshot its state; then remove `checkpoint` from
  `NOT_IMPLEMENTED` and handle the messages in `idle` per DRAFT.
- Merged into: `dev`
- Version impact: Z (bridge crate is `publish = false`; no target offers
  `checkpoint`, so CLI and wire behaviour do not change)
- Last complete progress: commit `a0e7220`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Henry: variant A (reject `checkpoint` in `Endpoint::new`) | a clear rejection is better than a half implementation |
| 2026-12-11 | new code `EMU029`, exit code 1 | `EMU028` is taken by emu#018 on its branch; `EMU021` stays free (decision 2026-12-09-007) |
| 2026-12-11 | reject only `checkpoint`, not unknown capability names | Henry's answer names `checkpoint`; other DRAFT capabilities the endpoint does not send (`pulses`) are harmless when offered |
| 2026-12-11 | `checkpoint`/`restore` stay allowed in `idle` in the state table | DRAFT allows them there; without the agreed capability they give `P0009` (R2 unchanged) |
| 2026-12-11 | decision file written directly to `decisions/closed/` | the question was asked in chat; no file in `decisions/open/` existed |

## Rejected approaches

- Variant B (implement checkpoint/restore): no adapter can snapshot state.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --locked -p mspice-emu-bridge --test protocol` | 27 passed (3 new) |
| `cargo test --workspace --locked --no-fail-fast` | all pass except ESP32/STM32 (no emulators locally) and AVR `elf_device_name_without_nul_is_emu011` (local simavr bridge built before emu#014) |
| CI `ticket/016-checkpoint-capability-state` | see merge commit |

## Test changes

None. Existing call sites of `Endpoint::new` in `bridge/tests/` add
`.unwrap()` for the new `Result`; no expectation changed.

## Open points

None.

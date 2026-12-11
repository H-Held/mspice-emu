# 032 - Summary

- Result: done. `Medium::tune` keeps a tuning history per node from its
  horizon on; loss and trace tie order no longer use `seq`.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this `SUMMARY.md` (ticket done in one session, no
  separate `PROGRESS.md` commit)

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | `tune` adds an entry `(horizon, channel)` to a per-node history; a frame counts only if every tuning during `[start, end)` includes its channel | R1; a receiver that switches channel mid-frame cannot decode it; same "not heard, no trace line" result as before, no new result value |
| 2026-12-11 | History entries before every frame still needed are dropped in `settle` | bounded memory; such entries can no longer change a result |
| 2026-12-11 | R3: `seq` stays in `send` call order (documented); random loss uses (seed, sender, sender's own frame count, receiver); trace and delivery tie order (end, sender) instead of (end, seq) | `send` returns `seq` at once, before later frames of other nodes exist: a call-order-free `seq` would change the public API. Everything else is now order free (R2) |
| 2026-12-11 | New loss draw changes which frames a given seed loses | no golden data on it; old draw was not order free (F9); tests compare runs, not fixed loss patterns |

## Rejected approaches

- `seq` assigned at settle in (end, sender) order: `send` and `Delivery.seq`
  would change meaning (public API).
- Tuning read at frame start only: a switch inside a frame would still
  count; not physical.

## Tests

New in `bridge/tests/radio.rs` (section emu#032), all 4 behaviour tests
failed on `origin/dev` before the fix (seen: `a_first false` gives `[]`;
`[1, 2]` instead of `[2]`; `Some(6) -> Some(1)` heard; seed 0 gives other
loss and trace order):

- `tune_after_the_frame_does_not_change_it_in_any_call_order` (C1, pos.)
- `tune_before_the_frame_hides_it_in_any_call_order` (C2, neg.)
- `tune_inside_a_frame_needs_the_channel_for_the_whole_frame` (pos. + neg.)
- `tune_none_listens_to_every_channel_again_from_the_horizon` (edge)
- `tune_of_an_unknown_node_is_emu065` (neg., `EMU065`)
- `call_order_between_nodes_changes_only_the_seq_numbers` (C3, 32 seeds)

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all ok, 219 passed, 0 failed; radio 40 passed, radio_docs 9 passed |
| `cargo fmt --all --check` | ok |
| clippy 1.100 Docker (`-D warnings`) | CLIPPY 0 |
| medium and slow classes | not run locally (need built emulators); CI runs them |

## Test changes

None. Existing radio tests unchanged and passing.

## Open points

None.

# 012 - Protocol trace: record every message, replay as test

- Status: ready
- Difficulty: medium (JSONL writer in the endpoint, replay command, all targets)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/012-protocol-trace
- Merge into: dev
- Needs: none
- Related: MSpice#045 (trace of tool calls, same idea and field style), emu#010
- Decision: none
- Version impact: Y

## Goal

Today nothing records what engine and endpoint said to each other. Errors like
`EMU012` are hard to follow, and real sessions cannot become tests. A trace
file of every message fixes both: read it to debug, replay it to check that the
endpoint still answers the same.

## Requirements

- R1: `mspice-emu serve ... --trace <file>`: one JSON line per message, both
  directions: `seq`, `dir` (`in` from engine, `out` to engine), `sim_t_ps`
  (current `t_acc`), `bytes`, `msg` (the message as sent). No wall clock in
  the record, so two runs give identical files (determinism as emu#005 R7).
- R2: Optional `--trace-wall` adds `wall_ms` (time since start) for speed
  analysis; then files differ between runs (documented).
- R3: Large payloads (`uart` data, `sample` series) stored in full; no cut.
  `--trace-max-msg-bytes <n>` (default 0 = no limit) cuts only on request and
  marks `truncated: true`.
- R4: `mspice-emu replay <trace> --target <t> --firmware <file>`: sends all
  `in` messages, compares every `out` message with the trace. Result
  `replay ok: <n> messages` or first difference with `seq`, expected, got.
  Exit 0 or 1.
- R5: `mspice-emu trace stats <trace>`: counts and bytes per message type,
  largest messages, time span. `--json`.
- R6: Tests: traces of the four AVR examples recorded once and replayed in
  `speed_medium` (Linux only, as the other simavr tests, TC-005-2).

## Edge cases and errors

- Trace file not writable: `error EMU030: cannot write trace '<path>': <reason>`, exit 1 before `hello` (no silent run without trace).
- Replay of a trace from another target: `error EMU031: trace is for target '<a>', not '<b>'`, exit 1.
- Corrupt line in replay: `error EMU032: trace line <n> is not valid JSON`, exit 1.

## Affected areas

- `bridge/` (endpoint writer), `cli/` (`--trace`, `replay`, `trace stats`), `cli/tests/`, `docs/`, `CHANGELOG.md`.

## Out of scope

- Trace on the MSpice engine side (with SIL-01). Sending traces anywhere.

## Decisions and assumptions

- 2026-12-08: Henry: extended logging wanted, early ticket, no hard size limit.
- (assumed) Codes EMU030 to EMU032; change if taken.

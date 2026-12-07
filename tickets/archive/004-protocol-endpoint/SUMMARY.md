# 004 - Summary

- Result: done. `bridge/src/protocol/` (13 messages, own CBOR and JSON codecs,
  framing, endpoint rules without I/O), `bridge/src/transport.rs` (TCP
  loopback, Unix socket, Windows named pipe), `bridge/src/session.rs`
  (timeouts, one client, `P0013` for others), `bridge/src/child.rs`
  (`EMU008` to `EMU010`), `mspice-emu serve`. Test client with own rule
  checks in `bridge/tests/client/`.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: `PROGRESS.md` on the ticket branch (2026-12-08),
  replaced by this summary.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-08 | Own CBOR and JSON code, no `cbor4ii` | draft subset is small and strict (no tags, definite lengths, no trailing bytes); no new crate to verify |
| 2026-12-08 | `windows-sys` 0.61.2 (Windows only) for the named pipe; workspace lint `unsafe_code` from `forbid` to `deny`, `#![allow(unsafe_code)]` only in `bridge/src/transport/pipe.rs` | std has no named pipe server; `forbid` cannot be lifted per module. **Henry to confirm** |
| 2026-12-08 | Pipe reader polls `PeekNamedPipe` (2 ms) and reads only available bytes | synchronous I/O on one pipe handle is serialised: a blocking read would block the reply write |
| 2026-12-08 | Check order in a message: unknown fields, missing fields, wrong types, then `P0010` values; nested names `protocol.min`, `pins[0].v_il` | draft gives no order |
| 2026-12-08 | `pinmap` value checks in the endpoint in the draft order 9.2 (target, pin names, then counts, duplicates, modes, thresholds) | draft 9.2 |
| 2026-12-08 | `P0010` reasons: draft proposals plus `must be at least <n>`, `must have <a> to <b> entries`, `must be at most <n> bytes`, `must be 'a' or 'b'`, `pin '<p>' is mapped twice`, `pin '<p>' is mapped as '<mode>'`, `must be less than v_ih <v>`, `must differ from 'pin'`, `must be finite`, `must be in <a>..<b>` | draft open point 12 |
| 2026-12-08 | Duplicate map keys: `not valid JSON` / `not valid CBOR`; CBOR non-text map keys: `not valid CBOR`; byte strings and `null`: wrong type | draft silent |
| 2026-12-08 | Direction-dependent fields by sender: `hello` (`timeout_ms` engine; `selected`, `targets` endpoint), `checkpoint`/`restore` `at` (reply only); `role` must equal the sender | draft 9.1, 9.11, 9.12 |
| 2026-12-08 | Order inside a session: decode errors, then state (`P0008`), then capability (`P0009`), then context values | draft silent |
| 2026-12-08 | `T_FRAME` replaces the message deadline once a frame has started; a frame cut off by a close is a lost connection | draft silent |
| 2026-12-08 | `serve` handles one session and exits; default `--listen tcp:127.0.0.1:0`, stdout `listening on <address>` | eval setup |
| 2026-12-08 | New code `EMU027` `connection closed by the client without 'bye'` (exit 1) | C11 needs a stable text; `EMU011` to `EMU026` are reserved |
| 2026-12-08 | `EMU006` listen texts without the help hint; extra texts `invalid listen address ...`, `named pipes are supported on Windows only`, `unix sockets are not supported on Windows`, `missing option '--target'`, `invalid encoding '<x>'; expected cbor or json` | rd names two texts only |
| 2026-12-08 | `EMU010` for a signal: `'<program>' was ended by a signal before the handshake`; `wait_ready` returns `Ok(false)` on timeout | no exit code on Unix signals |
| 2026-12-08 | Scripted target in `hello`: `resolution_ps` 1, all pins `out`, no capabilities; events on unmapped pins are not sent and cause no early stop | scripted model has no inputs |
| 2026-12-08 | `Adapter: Send` | session runs in its own thread |
| 2026-12-08 | Fake emulator = the test binary itself (`fake_emulator` test with a mode word) | no extra binary, no test switch in the product |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked` (Linux, Rust 1.97.0) | 80 passed, 0 failed, 0 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings`, Linux and `--target x86_64-pc-windows-gnu` | exit 0 |
| `cargo fmt --check`; `cargo deny check`; `mspice-emu-hygiene check .` | exit 0; `advisories ok, bans ok, licenses ok, sources ok`; `hygiene: ok (102 files)` |
| CI run 47942198674 on ticket branch `475e93f` (ubuntu-24.04, macos-15, windows-2025) | all 4 jobs success, incl. `transports_named_pipe` on Windows. First run hung in `transports_named_pipe` (test client read-ahead, fixed in `bridge: test client without read-ahead on Windows pipes`) |
| C1 `roundtrip_all_messages_and_draft_examples`, `roundtrip_cbor_and_json_items` | all 13 messages, 37 draft examples, JSON and CBOR |
| C2 `decode_rejects_with_exact_text`, `decode_rejects_cbor_details`, `decode_rejects_keeps_frame_buffer_usable` | exact texts; next frame decodes |
| C3 `transports_tcp`, `transports_unix_socket` (Linux, macOS), `transports_named_pipe` (Windows) | pass on the systems that have them; other cases not compiled |
| C4 `transports_rejected_addresses_and_arguments` | `error EMU006: listen address '0.0.0.0:5000' is not a loopback address`, exit 2, stdout empty |
| C5 `demo_sequence_early_stops_and_horizon` (JSON and CBOR) | edges at 1000000, 1500000, 2000000, 2000000 ps, stopped at each, final stopped 3000000 horizon |
| C6 `advance_below_accepted_time_changes_nothing`, `errors_have_exact_text` | `P0010 ... must be greater than 1000000`, `t_acc` unchanged, next valid advance works on the same endpoint object (the connection closes on any error, draft section 10) |
| C7 `errors_have_exact_text`, `errors_frame_of_max_size_accepted` | P0001 with both ranges; P0002; JSON line of 1048576 bytes accepted |
| C8 `oversized_frames_are_refused`, `truncated_frame_times_out`, `silent_client_times_out` | P0005 (JSON and CBOR); P0006 `complete frame` after about 1000 ms; P0006 `hello` after about 5000 ms (< 6000 ms) |
| C9 `child_is_killed_after_bye` | fake emulator gone after `bye` (`kill -0` / `tasklist`) |
| C10 `child_errors_have_exact_text` | EMU008, EMU009 (prefix plus OS text), EMU010 code 3. Library level: no CLI target uses a child yet |
| C11 `child_is_killed_when_client_drops_during_advance`, `protocol_errors_and_lost_connection_exit_1` | child gone; `serve` exit 1, `error EMU027: connection closed by the client without 'bye'` |
| C12 | as C13 test row above |
| C13 temp copy: `cargo add ciborium -p mspice-emu-bridge`, `cargo deny check licenses` | `error[rejected]: failed to satisfy license requirements` for ciborium 0.2.2 |
| C14 `client_checks_rules_itself` | client finds edge after stopped, event after until, event after first event time, unmapped pin, wrong stopped |
| C15 temp copy: endpoint sends `edge` after `stopped` | `demo_sequence...` fails: `rule: message 'edge' after 'stopped' in state 'idle'` |
| C17 temp copy: expected time 1500000 changed to 1500001 | test fails on its assertion |

## Test changes

- `cli/tests/cli.rs` `help_shows_every_command`: expected help now has the
  `serve` lines (R3 adds the command).

## Not verified, open points

- Windows named pipe: tested in CI (windows-2025) only, not on a desktop Windows machine.
- The test client does not check "nothing after `stopped`" on Windows pipes
  (a pending read there blocks the next write).
- `unsafe_code` lint change needs Henry's confirmation.
- Inputs (`edge`, `uart` from the engine) are checked and queued, but the
  scripted target has no input pins; real effect comes with emu#005 to #008.

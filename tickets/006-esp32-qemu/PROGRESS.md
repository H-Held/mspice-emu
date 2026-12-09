# 006 - Progress

Updated: 2026-12-09

## State

Code, examples, tests and docs done; all 136 tests pass locally (Linux,
release). Decision
[2026-12-09-006](../../decisions/closed/2026-12-09-006-esp32-codes-boot-ci.md)
closed: 1A, 2A, 3A, 5A as built; 4: shared CI job `emulators`. Merge waits
for that job in `.github/` (Henry's file; YAML sent to Henry 2026-12-09).

Done:

- `scripts/fetch-esp32.sh` (ESP-IDF v6.1.1, xtensa-esp-elf
  esp-15.2.0_20251204, then runs `build-qemu.sh`), `scripts/build-qemu.sh`
  (pinned QEMU source release esp-develop-9.2.2-20261109 through
  `scripts/fetch.sh`, R2), `scripts/build-examples-esp32.sh` (Python
  packages pinned in `examples/esp32s3/python-requirements.txt`).
- `bridge/include/mspice_emu.h` (ABI 1); `qemu/hooks/` (bridge core, QEMU
  object `mspice-emu`, LEDC model); patches 0001 (GPIO, UART, unimp, LEDC,
  QAPI), 0002 (system timer drift), 0003 (RMT above the catch-all, EMU017),
  0004 (fixed core turns, see below).
- Rust: `bridge/src/line_child.rs` (line protocol shared by simavr and
  QEMU), `bridge/src/qemu.rs` (target `esp32s3`, flash image check EMU018,
  `-no-reboot`), `Stop::Pwm` and endpoint PWM (`pwm` message, or edges
  without agreed `pwm`), EMU010 "during the run", EMU016.
- Examples `blink`, `ledc`, `uart_echo`, `idle` (C12, C19), `panic` (guest
  crash).
- C2 bug found and fixed: a client that left during a long `advance` was
  noticed only at the horizon. Session reader thread now calls the
  adapter's stopper (`Adapter::stopper`); session ends as Lost (EMU027).

## Findings

- Determinism bug in QEMU: under `-icount` each core got "instructions to
  the next timer deadline / 2" per round, and every `advance` horizon is
  such a deadline. The guest then ran differently per step size: `ledc`
  started at 213 ms with one run, 159 ms with 20 ms steps, 202 ms with
  100 ms steps (ESP-IDF waits on core 0 for core 1). Patch 0004: turns end
  at fixed multiples of 1000 instructions or when a core halts. Now the
  same for every step size (test `events_do_not_depend_on_the_step_size`;
  without 0004 it fails). Boot dropped to about 41 ms, host time for 300 ms
  from 4.3 s to 1.2 s.
- `create_unimplemented_device` maps at priority -1000, below the catch-all
  `esp32s3.iomem`: unimp devices never saw an access. Patch 0003 for RMT.
- A guest panic resets the chip; QEMU then started the firmware again
  unseen. `-no-reboot` makes it EMU010 "exited with code 0 during the run".

## Measured (release, -icount shift=2,sleep=off,align=off)

- Boot (ROM, bootloader, ESP-IDF start): about 41 ms virtual time.
- `blink`: 257 edges up to 300 ms, first at 43.003611 ms, all 3.573 to
  3.634 us after the whole ms (limit 10 us). Host 1.2 s for 300 ms.
- `ledc`: `pwm` period 200000000 ps, high 100000000 ps (exact; limit one
  tick 24414 ps); as edges the same times.
- `uart_echo`: bit time 8680469 ps from divider 694 + 7/16 (exact 1/115200 s
  = 8680556 ps, 870 ps per byte apart, limit 1 us), `baud` 115201.
- Test times (release, one test each, s): fast tests 0.0 to 0.1; QEMU tests
  0.1 to 3.5, except step size 20.9, LEDC edges 21.2, UART echo 25.5, UART
  baud 25.3, determinism blink 8.2, ledc 3.9, uart_echo 50.4 (100 ms drain
  check of the test client after each of about 200 ROM banner bytes).

## Eval checks

C1 to C8, C10 to C17, C19 to C25: pass (tests or manual, see below). C9 and
C18: decision 2026-12-09-006 (points 2 and 1). Manual: C3 `git status`
clean after `build-qemu.sh`; C4 `FETCH001` text, file removed; C16
`HYG004`/`HYG003`/`HYG001`, C23 `HYG006` with exact texts in a temp copy;
C21 all 14 QEMU tests fail without the build (13 with the EMU008 text), none
skipped; C25 `LEDC_PERIOD` 201 us in a temp copy: both LEDC tests fail.

## Test changes

- TC-006-1: esp32s3 no longer `planned` (`cli/tests/cli.rs`,
  `cli/tests/serve.rs`, `bridge/tests/target.rs`).
- TC-006-2: help names the esp32s3 flash image (`cli/tests/cli.rs`).

- 2026-12-09: `bridge/tests/abi.rs` failed about 1 in 3 runs under load:
  the host with another ABI exits before the test writes stdin (broken
  pipe). Helper `run` now ignores a broken pipe; assertions unchanged (own
  test, not on `dev`). 30 runs green.

## Open questions

None. Decision 2026-12-09-006 answered; rd.md R9, edge case `advance` and
eval C9, C18 follow the answer.

## Next step

Henry commits the job `emulators`; then CI green on the ticket branch,
SUMMARY, archive, merge (order 006, 007, 008).

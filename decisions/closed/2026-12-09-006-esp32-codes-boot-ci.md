# ESP32-S3 target: flash image code, boot time, advance to t_acc, CI

- Ticket: 006
- Asked: 2026-12-09, DennisPockrandt
- Status: closed

## Question

1. R9 and eval C18 ask for `error EMU015: firmware '<path>' is not a valid
   ESP32-S3 flash image`. `EMU015` is taken since emu#005 ("emulator program
   reported an internal error", in `cli/README.md` and the code). emu#006
   uses `EMU018` (free, in the range reserved for emu#006). OK?
2. Eval C9: `blink` edges at 1, 2, 3, 4, 5 ms. Not possible: ROM, bootloader
   and ESP-IDF start take about 41 ms of virtual time before `app_main`
   (measured, `-icount shift=2`). The firmware starts its 1 ms timer at the
   next whole millisecond after boot. emu#006 checks: at least 10 edges, each
   within 10 us after a whole millisecond (measured 3.573 to 3.634 us), 1 ms
   apart, levels alternate, first edge rising. OK?
3. Ticket edge case "`advance` to the current time: allowed" contradicts
   DRAFT.md section 7 (`until` must be greater than `t_acc`, otherwise
   `P0010`), which emu#004 implements for all targets. emu#006 follows the
   draft and tests both (lower and equal `until` give `P0010`). OK, and the
   ticket line is obsolete?
4. CI: the QEMU tests (14, module `speed_medium`, Linux) need the QEMU build
   and the example images. Without them they fail by design (R10). The
   Linux job in `.github/workflows/rust.yml` (protected, yours) has a step
   for AVR only. Measured locally (12 cores): fetch about 1 min, QEMU build
   about 2.5 min, ESP-IDF Python venv and 5 examples about 4.5 min, QEMU
   tests about 2.5 min. On a 4-core runner maybe 2 to 3 times that.
5. Test classes: 5 QEMU tests take under 2 s (class fast by measurement).
   emu#006 keeps all tests that need QEMU in `speed_medium`, like your answer
   3A for simavr (decision 2026-12-08-005), so the fast run needs no
   downloads. OK?

## Why it matters

1. Error codes are public (README table); MSpice may match on them.
2. Eval C9 cannot pass as written; the replacement check must be accepted.
3. Rule conflict ticket vs. draft; the draft is the contract with MSpice.
4. Without the CI step the Linux job on `dev` turns red after the merge.
5. WORKFLOW calls wrong time classes manipulation.

## Options

| Option | Consequences |
|---|---|
| 1A: `EMU018` (as built) | no clash; R9/C18 text changes only in the code number |
| 1B: `EMU015` for the image, internal error gets a new code | breaks emu#005's public table |
| 2A: edges after boot at n x 1 ms (as built) | checks R5's 10 us limit on every edge; the start time is not fixed |
| 2B: also fix the boot time (e.g. first edge within 40 to 50 ms) | catches boot regressions; breaks with every ESP-IDF or QEMU update |
| 3A: draft rule, `P0010` (as built) | same behaviour on all targets |
| 3B: allow `until == t_acc` | draft change in MSpice first; all endpoints change |
| 4A: add the ESP32 step to the Linux job, timeout 30 -> 45 min, cache `downloads/esp32` | one job; cache key from the hashes of `scripts/fetch-esp32.sh`, `scripts/build-qemu.sh`, `scripts/build-examples-esp32.sh`, `qemu/**`, `examples/esp32s3/**` |
| 4B: own job `esp32` (Linux, 45 min) | AVR and the rest stay fast; one more job to keep |
| 5A: keep all QEMU tests in `speed_medium` (as built) | fast run without downloads; same as 3A of 005 |
| 5B: fast QEMU tests without module | fast run then fails without `scripts/fetch-esp32.sh` |

Step for 4A or 4B (Ubuntu runner):

```yaml
      - name: ESP32-S3 build (QEMU, ESP-IDF examples)
        if: runner.os == 'Linux' && hashFiles('scripts/fetch-esp32.sh') != ''
        run: |
          sudo apt-get update
          sudo apt-get install -y ninja-build python3-venv cmake libglib2.0-dev \
            libpixman-1-dev libgcrypt20-dev libslirp-dev
          sh scripts/fetch-esp32.sh
          sh scripts/build-examples-esp32.sh
```

## Recommendation

1A, 2A, 3A, 4B (or 4A if one job is preferred), 5A.

## Blocked

Merge of emu#006 into `dev` (point 4: CI must run the QEMU tests).

## Can continue

emu#007 and emu#008, eda#001. emu#006 code and tests are done on
`ticket/006-esp32-qemu`; all 136 tests pass locally.

## Answer

Only Henry's explicit answer, with date. Filled in by Henry's AI.

Henry, 2026-12-09: delegated the choice to his AI ("nimm einfach das beste")
after discussing every point; recorded as his answer.

- 2026-12-09, Henry, point 1: **1A.** `EMU018` for the invalid flash image.
  R9 and eval C18 change only in the code number.
- 2026-12-09, Henry, point 2: **2A.** Edges after boot at n x 1 ms, each within
  10 us of a whole millisecond. No fixed boot time. Eval C9 is replaced by the
  check described in point 2.
- 2026-12-09, Henry, point 3: **3A.** `advance` with `until` = `t_acc` gives
  `P0010` on all targets, as DRAFT section 7 and MSpice#043 R3 say. The ticket
  line "advance to the current time: allowed" is obsolete (also in emu#008).
- 2026-12-09, Henry, point 4: **4B, as one shared job `emulators`** (not
  `esp32`): one Linux job holds the ESP32 (this point), STM32 (2026-12-09-007
  point 1) and Verilator (2026-12-09-008 point 4) builds and runs their
  `speed_medium` tests. `actions/cache` for each download and build folder
  (keys as in option 4A), `timeout-minutes: 60` (first run without cache on a
  4-core runner is estimated at 40 to 55 min). The Linux leg of the `test`
  matrix skips the `speed_medium` tests of `esp32`, `stm32` and `rtl`, so it
  stays fast and does not fail by design. Dennis delivers the complete job
  YAML (checkout, Rust, caches, `apt-get update`, test call, skip filter);
  Henry's AI commits it to `.github/` after review.
- 2026-12-09, Henry, point 5: **5A.** All QEMU tests stay in `speed_medium`.

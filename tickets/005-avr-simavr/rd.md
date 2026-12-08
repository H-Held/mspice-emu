# 005 - E1 AVR target (ATmega328P, Arduino Uno) with simavr

- Status: in-progress
- Difficulty: hard (C library in own GPL-3.0 process, cycle-exact time, four peripherals, toolchain download)
- Task: E1
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/005-avr-simavr
- Merge into: dev
- Needs: emu#004 (protocol endpoint and child helper merged on dev), emu#002 (hygiene check and `scripts/fetch.sh` merged on dev)
- Related: MSpice SIL-01, emu#007
- Decision: [2026-12-08-005-avr-pwm-emu012](../../decisions/closed/2026-12-08-005-avr-pwm-emu012.md)
- Version impact: Y

## Goal

Target `atmega328p` (the chip of the Arduino Uno) runs real AVR firmware in
simavr. Pin edges, PWM, ADC and UART go over the protocol. Arduino boards with
this chip use the same target. Other AVR chips: later, one entry each.

## Requirements

- R1: `list-targets` shows `atmega328p` as `available` when the bridge program
  `mspice-emu-simavr` is built. `mspice-emu serve --target atmega328p
  --firmware <file>` starts it as a child process (emu#004) and relays the
  protocol. simavr is linked only into `simavr/`. Licence of `simavr/`:
  GPL-3.0-or-later. Clock 16 MHz: 1 cycle = 62500 ps.
- R2 (GPIO): output pin changes are `edge` events at the cycle where the
  firmware causes them. Example `blink`: Timer1 CTC, prescale 256, `OCR1A` =
  31249, hardware toggle on `OC1A` (PB1): edges at n x 500000000000 ps, each
  within 1 CPU cycle (62500 ps).
- R3 (timer PWM): example `pwm`: Timer0 fast PWM 8 bit, prescale 64, `OCR0A`
  = 64, pin `OC0A` (PD6). Period 1024000000 ps (976.5625 Hz), high time 65
  ticks (260000000 ps), duty 65/256 = 25.390625 %. Rising and
  falling edges are within 1 CPU cycle (62500 ps) of the exact time. If the
  draft has a `pwm` message for this pin, it reports the same frequency and
  duty.
- R4 (ADC): example `adc`: reference AVcc = 5.0 V, 10 bit. Each conversion
  sends `sample` for the mapped node at the conversion time and uses `value`.
  2.5 V gives 512 within 1 LSB, 0.0 V gives 0, 5.0 V gives 1023. Above 5.0 V
  saturates at 1023. Channel without mapped node: the conversion does not
  start, the endpoint sends the draft's error with text `EMU012`.
- R5 (UART): example `uart_echo`: 9600 baud 8N1 with `UBRR` = 103 (bit time
  exactly 104000000 ps). TX bytes become `uart` messages with the start-bit
  time. Bytes from the engine reach the receiver in order and the firmware
  echoes them. A byte sent while the receiver is off is dropped and reported
  as `warning EMU013: UART RX byte 0x<hh> dropped, receiver disabled`.
- R6: Firmware: Intel HEX or ELF given with `--firmware`. Missing or invalid
  file: `error EMU011: firmware '<path>' not found or not a valid AVR image`.
  Wrong chip in ELF: `error EMU011: firmware '<path>' is not for atmega328p`.
- R7: Determinism: two runs of each example give an identical event list.
- R8 (hygiene): `scripts/fetch-avr.sh` (and `.ps1`) download simavr source and
  the AVR toolchain (avr-gcc, avr-libc) through `scripts/fetch.sh` with
  pinned URL and SHA-256 into `downloads/`. Example firmware (own sources
  under `examples/avr/`, no Arduino core, no vendor code) is built by
  `scripts/build-examples-avr.sh` into `downloads/`. No `.hex`, `.elf`, SDK
  or library file is committed. `mspice-emu-hygiene check .` passes. Missing
  fetched files: `EMU008` (emu#004). `THIRD_PARTY.md` rows for simavr and
  avr-gcc/avr-libc with licence and `verify` where unsure.
- R9: Timing tests that need simavr are in `speed_medium` or `speed_slow`
  modules (measure first). A missing build is a failed test, not a skip.
  Tests that need simavr compile only on Linux (`#[cfg(target_os = "linux")]`,
  decision 2026-12-08-005 point 3, test change TC-005-2). On Windows and macOS
  one test checks that `serve --target atmega328p` fails with the existing
  `EMU008` text. CI is green on all three systems.

## Edge cases and errors

- Firmware writes a pin that is not in the pin map: no event, one log line
  `EMU014`: `pin <name> is not mapped, change ignored`.
- `advance` to the current time: `P0010` on the wire (DRAFT 9.3 wins, see
  `PROGRESS.md`). Engine rule "never send it": MSpice#043.
- Event exactly at the horizon: reported first (same rule as emu#001).
- Sleep mode with no wake source: time still advances to the horizon.

## Affected areas

- `simavr/` (bridge program, build files), `bridge/src/target.rs`, `cli/`,
  `examples/avr/`, `scripts/fetch-avr.*`, `scripts/build-examples-avr.sh`,
  `THIRD_PARTY.md`, `docs/PLAN.md` (E1 status), `CHANGELOG.md`.

## Out of scope

- Checkpoints (E4). Other peripherals (I2C, SPI, EEPROM). Arduino core and
  Arduino IDE. Other AVR chips. Linking simavr anywhere outside `simavr/`.

## Decisions and assumptions

- 2026-12-03: simavr source is fetched by pinned archive, not as a submodule,
  because pins and hashes are checked by `fetch.sh` and the hygiene check.
  (assumed)
- 2026-12-03: licences to verify before merge: simavr (GPL-3.0-or-later per
  its headers), avr-gcc (GPL-3.0 with runtime library exception), avr-libc
  (modified BSD). Entries in `THIRD_PARTY.md` say `verify` until checked.
- 2026-12-03: pins (version, URL, SHA-256) are chosen by the worker. Do not
  guess hashes: compute them after download.
- 2026-12-03: PLAN E1 says "1 CPU cycle" for blink and PWM edges. Both use
  that limit. 1 timer tick at prescale 64 is 64 cycles = 4000000 ps.
- 2026-12-08: Henry closed decision 2026-12-08-005: 1A (`pwm` in emu#009),
  2A (EMU012 on stderr, draft code later: MSpice#043, emu#010), 3A (simavr
  tests in `speed_medium`, compiled only on Linux).
- 2026-12-08: WSL check on Henry's PC (Ryzen 5 5600): 103 passed, two runs
  equal; `scripts/fetch-avr.ps1` exit 0. CI on `dev` builds simavr on Linux
  when `scripts/fetch-avr.sh` exists (`173e73e`): Ubuntu green with this branch.

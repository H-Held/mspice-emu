# mspice-emu plan

mspice-emu runs microcontroller firmware in emulators and couples it to the
MSpice circuit simulator. MSpice computes the circuit, the emulator executes
the firmware, and both exchange pin events over an open protocol.

Backlog of this repository. Work runs through [tickets](../tickets/README.md),
for example `Task: E0`. Overall plan and order:
[PRODUCT_PLAN.md](PRODUCT_PLAN.md).

This repository exists separately from MSpice because the emulators it builds
on are GPL-licensed. Running them as separate processes keeps MSpice under its
own licence.

## Architecture

```
MSpice (Apache-2.0 + Commons Clause)        mspice-emu (GPL)
+-------------------------+    socket    +-----------------------------+
| engine: time master     |<------------>| bridge/   protocol endpoint |
| protocol client         |   protocol   | qemu/     ESP32 (Espressif) |
| docs/protocol/ (spec)   |              | simavr/   AVR / ATmega      |
+-------------------------+              | renode/   STM32             |
                                         | fpga/     RTL (Verilator)   |
                                         | examples/ test firmware     |
                                         +-----------------------------+
```

- The protocol specification and the MSpice-side client live in the MSpice
  repository (`docs/protocol/`, task SIL-00 there). Anyone can implement an
  endpoint, also for other emulators or for real hardware.
- This repository contains only code that depends on GPL programs: patches or
  device models for QEMU, a bridge program linking simavr, Renode platform
  files and the shared bridge library.

## How a co-simulation runs

1. MSpice starts the emulator process and connects (TCP on localhost by
   default, a Unix socket or a Windows named pipe as options).
2. Handshake: protocol version, target, pin map (MCU pin to circuit node),
   time resolution.
3. MSpice is the time master. It sends `advance(t_until)`. The emulator runs
   deterministically (QEMU `-icount`, simavr cycle count, Renode virtual time)
   until `t_until` or until a pin event happens first. The emulator never
   goes back in time; if an event lies in the engine's past, the engine
   restores its own snapshot and recomputes (MSpice task SIL-01).
4. The emulator reports output events with time stamps: digital edges, PWM
   configuration (frequency, duty, dead time), RMT pulse trains, UART bytes.
   MSpice turns them into sources in the circuit.
5. Input requests go the other way: an ADC conversion or a digital input read
   asks MSpice for the node voltage at time t; MSpice answers after it has
   computed up to t.
6. Optional endpoint checkpoints (stage E4): the emulator can additionally
   save and restore its state (QEMU snapshots, simavr state copies), which
   allows windowed computation in both directions (MSpice task ENG-11).

Hardware-in-the-loop uses the same protocol: a USB adapter board is another
endpoint instead of an emulator (later stage).

## Message set (draft, to be fixed in MSpice SIL-00)

> Moved: the binding message set is MSpice `docs/protocol/DRAFT.md`
> (protocol 0, implemented in `bridge/src/protocol/`, emu#004). The table
> below is the original sketch.

| Message | Direction | Content |
|---|---|---|
| `hello` | both | protocol version, target, capabilities |
| `pinmap` | MSpice to emu | MCU pin names, direction, circuit node, thresholds |
| `advance` | MSpice to emu | run until time t |
| `stopped` | emu to MSpice | reached time t, or stopped early at event time |
| `edge` | emu to MSpice | pin, time, new level |
| `pwm` | emu to MSpice | channel, time, frequency, duty, dead time, polarity |
| `pulses` | emu to MSpice | channel, time, list of (level, duration) (RMT, WS2812-type data) |
| `sample` | emu to MSpice | request: node voltage at time t (ADC, input read) |
| `value` | MSpice to emu | answer to `sample` |
| `uart` | both | bytes with time stamps |
| `checkpoint` / `restore` | MSpice to emu | id |
| `bye` | both | reason |

Encoding: length-prefixed CBOR for speed, with a JSON-lines mode for debugging
and for tests that are easy to read.

## Folders

| Folder | Content | Licence |
|---|---|---|
| `bridge/` | Shared library: protocol encoding, transport, time bookkeeping | GPL-2.0-or-later (needed by qemu/) |
| `cli/` | Command line tool `mspice-emu` | GPL-2.0-or-later |
| `qemu/` | Patches and device models for the Espressif QEMU fork (GPIO, LEDC/MCPWM, RMT, ADC, UART hooks); the fork itself is a git submodule or a fork repository | GPL-2.0-or-later |
| `simavr/` | Bridge program linking simavr (GPIO, timers/PWM, ADC, UART) | GPL-3.0-or-later |
| `renode/` | Renode platform and peripheral descriptions for STM32 and an endpoint plugin | GPL-2.0-or-later here for uniformity (Renode itself is MIT) |
| `fpga/` | E7 (emu#008): driver program for Verilator models of RTL designs (own adapter, own process) | GPL-2.0-or-later |
| `examples/` | Test firmware: blink, PWM fan with tach, addressable LED over RMT, ADC read, UART echo; small RTL designs | GPL-2.0-or-later |
| `scripts/` | `fetch.sh`/`fetch.ps1` (pinned SHA-256 downloads), per-target fetch and build scripts | GPL-2.0-or-later |
| `tools/hygiene/` | Licence hygiene check `mspice-emu-hygiene` | GPL-2.0-or-later |

ROM files and SDKs: nothing is committed. ROM images, vendor SDKs (ESP-IDF,
CMSIS, STM32 HAL/LL, avr-libc) and emulator sources are downloaded by a script
with a pinned version and SHA-256 into `downloads/` (not tracked). They are
build or run dependencies only, never copied into this repository. Nothing
under ST's SLA0044 is committed or fetched; STM32 examples use own register
definitions. An exception needs Henry's decision and an entry in
`.hygiene-allow`. Earlier text allowed committing esp-rom-elfs (Apache-2.0);
dropped: Apache-2.0 data next to GPL-2.0-only parts needs a legal check first.

## Licences and hygiene

Checked by `mspice-emu-hygiene` (EMU-05) in every `cargo test`. Rules: no
binary or archive files, no files over 1 MiB, no vendor SDK directories, no
SLA0044 marker, SPDX header per folder, no simavr (GPL-3.0) code outside
`simavr/`, downloads only through `scripts/fetch.sh`. Not legal advice.
`verify` = not yet confirmed by a human against the upstream licence text.

| Program | Licence | Used as | Note |
|---|---|---|---|
| QEMU (Espressif fork) | GPL-2.0, per file `verify` (some files GPL-2.0-only) | child process, patches in `qemu/` | patches stay GPL-2.0 compatible |
| simavr | GPL-3.0-or-later `verify` | linked only in `simavr/` program | never linked with QEMU code |
| Renode | MIT, third-party parts `verify` | child process, own models and endpoint in `renode/` (compiled by Renode at start) | pinned 1.17.1 (emu#007) |
| Verilator | LGPL-3.0-only OR Artistic-2.0 `verify` | child process; runtime linked into the `fpga/` driver | use the Artistic-2.0 route, GPL-2.0 compatibility `verify`; generated code `verify` |
| Icarus Verilog | GPL-2.0-or-later `verify`; VPI headers `verify` | possible later adapter | not used yet |
| avr-gcc, avr-libc | GPL-3.0 with runtime exception `verify`; modified BSD `verify` | toolchain for examples | downloaded |
| Arm embedded toolchain, newlib | GPL with runtime exception `verify`; BSD-style `verify` | toolchain for examples | downloaded |
| ESP-IDF, esp-rom-elfs | Apache-2.0 `verify` | build and run dependency | downloaded, never committed |
| ST packages (STM32Cube, HAL, CMSIS device) | SLA0044 or BSD-3-Clause/Apache-2.0, depends on the package `verify` | not used | own register headers instead |
| FPGA vendor libraries and IP (unisims, altera_mf, encrypted `.vp`, bitstreams) | proprietary | never | portable RTL only |

Patents: none known for the open formats used (ELF, Intel HEX, Verilog,
CBOR RFC 8949). No patent search was done `verify`.

## Stages

State 2026-12-03: the Rust base (emu#001) and the Rust takeover (MSpice#002)
are done. Tickets: [board](../tickets/BOARD.md). The protocol draft
(MSpice#004) unlocks emu#003 (version info) and emu#004 (E0 endpoint). The
emulator tickets (emu#005 to #008) follow emu#004 and emu#002 (hygiene). They
are tested against the emu#004 test client. Full co-simulation with MSpice also
needs the MSpice tasks ENG-09 (event-driven gates), ENG-11 (stepwise engine)
and SIL-01.

Languages: Rust for bridge and CLI, a C ABI for QEMU devices (D6). `bridge/`
and `cli/` are GPL-2.0-or-later. Crates available only under Apache-2.0 are
blocked, because QEMU also contains GPL-2.0-only parts. So no `ciborium`.
Candidate for E0: `cbor4ii` (MIT). simavr code (GPL-3.0) runs as its own
program and is never linked with QEMU.

New microcontroller: one entry in the target list plus one emulator adapter.
Studio reads the available targets from emu.

| Stage | Content | Acceptance |
|---|---|---|
| E0 Protocol | Fix the message set with MSpice SIL-00; reference endpoint in `bridge/` with a scripted fake MCU | Conformance tests (positive and negative: wrong version, unknown pin, time going backwards, malformed frame) pass on both sides |
| E1 AVR | simavr bridge: GPIO, timer PWM, ADC, UART; example firmware | Blink and PWM edges match the firmware timing to 1 CPU cycle; ADC reads the node voltage computed by MSpice within 1 LSB |
| E2 ESP32 | QEMU device hooks for GPIO, LEDC/MCPWM, RMT, ADC, UART on ESP32-S3 | Addressable-LED data from RMT decoded by the MSpice load model `generic_rgb_led_addressable`; PWM fan example with tach feedback closes the loop |
| E3 STM32 | Renode platform files and endpoint for one STM32F4 and one STM32G0 | Same example set as E1 passes |
| E4 Checkpoints | `checkpoint`/`restore` on all three targets | Run with restore equals uninterrupted run (bit-identical event list) |
| E5 Speed | Event batching, emulator running ahead with rollback | Firmware-in-the-loop run of 1 s at least 100x faster than a full-circuit transistor-level run of the same circuit (MSpice benchmark) |
| E6 HIL | Endpoint firmware for a USB adapter board | Same conformance tests as E0 pass against hardware |
| E7 FPGA / RTL | Adapter `rtl_verilator`: portable Verilog design plus pin file, simulated by Verilator as its own process; Icarus Verilog (event-driven, 4-state) as possible second adapter. No vendor tools, IP or bitstreams | Example RTL blink: output edges at exact multiples of the clock period (0 ps error); unknown port, wide port, vendor primitive and non-integer half period give exact errors |

Tickets per stage: E0 emu#004 (also emu#003 version info), E1 emu#005,
E2 emu#006 (base, GPIO, LEDC, UART; RMT/MCPWM/PCNT/ADC stay EMU-01 to 04),
E3 emu#007, E7 emu#008. Cross-cutting: EMU-05 emu#002 (licence hygiene),
EMU-06 emu#003 (version info).

State 2026-12-08: E1 on `dev` (emu#005): GPIO, timer PWM as edges, ADC,
UART. `pwm` message: emu#009
([decision](../decisions/closed/2026-12-08-005-avr-pwm-emu012.md)).

State 2026-12-09: E2 base on `ticket/006-esp32-qemu` (emu#006): GPIO, LEDC
as `pwm`, UART, hook ABI, deterministic core turns. Measured: blink edges
3.6 us after each ms (limit 10 us), LEDC period and high time exact to the
timer tick, UART bit time from the divider (8680469 ps for 115200 baud).

State 2026-12-09: E3 on `ticket/007-stm32-renode` (emu#007): STM32F407 and
STM32G071 in Renode 1.17.1 with own timer, ADC and USART models (Renode's
timer counts ARR instead of ARR + 1 ticks: 1 us lost per blink period).
Measured on both chips: blink edges 750 ns after each 500 ms (limit 1 us),
PWM period and high time exact, UART bit time 104187500 ps, echo 6 to 10
cycles after the stop bit.

State 2026-12-09: E7 on `ticket/008-fpga-rtl` (emu#008): `rtl_verilator`
with Verilator 5.054 (Linux, macOS untested, Windows planned). Measured:
blink edges at exactly n x 20000000 ps (0 ps error), inputs at the next
clock edge.

Order: E7 needs only E0, not E1 to E3. Timing accuracy differs: simavr is
cycle exact, QEMU and Renode count instructions, so E2 and E3 limits are in
microseconds or timer ticks, not CPU cycles (measure first).

## Origin

The emulator coupling was task V22 of the earlier internal plan; its engine
side is MSpice SIL-01, its emulator side is stages E0 to E4 here.

## Peripheral model tasks (taken over from MSpice)

These tasks were MCU-01 to MCU-04 in MSpice `docs/TASKS.md` (earlier
tickets 004 to 007). The models run on the emulator side of MSpice SIL-01 and exchange pin events and
analog values with the engine. A shared test firmware reports one result
line per peripheral (`PERIPH <name> PASS|FAIL <values>`); a missing firmware
build counts as a failed test, not as skipped.

### EMU-01 RMT peripheral model

- **Goal.** Remote-control/pulse peripheral used for addressable LEDs and
  1-Wire.
- **Scope.** Transmit and receive channels, pulse memory with refill,
  carrier, idle level; pin events to the engine.
- **Acceptance.** A 1-Wire temperature sensor load (MSpice LIB-02) is read: ROM and
  scratchpad, 96 of 96 bits correct, with memory refill. Addressable LED
  frame timing within the datasheet tolerance of the generic RGB LED part.
- **Tests.** Negative: buffer underrun is reported; unsupported register
  write gives a logged error.
- **Depends on.** MSpice SIL-01; stage E2.

### EMU-02 MCPWM peripheral model

- **Goal.** Motor-control PWM for fans, motors and power stages.
- **Scope.** Timers, operators, comparators, dead time, output inversion,
  synchronisation.
- **Acceptance.** A firmware driving a 4-pin fan at 25 kHz: frequency and
  duty cycle at the pin within one timer tick; dead time and inversion
  checked.
- **Tests.** Negative: dead time longer than the period is reported.
- **Depends on.** MSpice SIL-01; stage E2.

### EMU-03 PCNT peripheral model with fan tachometer load

- **Goal.** Pulse counter for fan speed measurement.
- **Scope.** Counter, edge modes (rising, falling, both), glitch filter,
  thresholds with interrupt flag, 16-bit signed wrap with overflow flag.
  The tachometer pulses come from the generic 4-pin fan load (duty to speed,
  pulses per revolution from its part file).
- **Acceptance.** Firmware reports speed at two or more speeds in 0 to
  3000 rpm with a deviation <= 2 % from the load model; the measurement
  window holds at least 100 pulses so that the +-1 pulse count error stays
  at 1 %.
- **Tests.** Positive: edge modes, filter, threshold. Negative and edge
  cases: pulse shorter than the filter time is not counted; counter
  overflow wraps and sets the flag; duty 0 % gives speed 0 and no error.
- **Depends on.** MSpice SIL-01 and LIB-02; stage E2.

### EMU-04 SAR ADC peripheral model

- **Goal.** Firmware reads analog node voltages from the engine.
- **Scope.** One-shot and continuous conversion, attenuation settings,
  calibration, coupling to an engine node as synchronisation point (MSpice SIL-01).
- **Acceptance.** Firmware readings of known node voltages across the input
  range within +-2 LSB after calibration.
- **Tests.** Negative: channel without mapped node is reported; input above
  the range saturates and is flagged.
- **Depends on.** MSpice SIL-01; stage E2.

### EMU-05 Licence hygiene check

- **Goal.** No vendor SDK, ROM, blob or unclear licence in the repository, and
  no GPL mixing.
- **Acceptance.** Ticket emu#002: every rule has a positive and a negative
  case with exact error text; the repository passes; runs in `cargo test`.
- **Depends on.** none.

### EMU-06 Version info for compatibility checks

- **Goal.** Studio compares emu and protocol version without a handshake.
- **Acceptance.** Ticket emu#003: `mspice-emu --version --json` prints name,
  version and protocol range; wrong arguments give `EMU006`.
- **Depends on.** MSpice#004.

## Tests

Every feature has positive tests (expected events and values) and negative
tests (protocol errors give an exact error message, no hang). CI builds the
bridge and runs the conformance tests on Linux and Windows; emulator builds
run on Linux.

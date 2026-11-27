# mspice-emu plan

mspice-emu runs microcontroller firmware in emulators and couples it to the
MSpice circuit simulator. MSpice computes the circuit, the emulator executes
the firmware, and both exchange pin events over an open protocol.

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
| `qemu/` | Patches and device models for the Espressif QEMU fork (GPIO, LEDC/MCPWM, RMT, ADC, UART hooks); the fork itself is a git submodule or a fork repository | GPL-2.0-or-later |
| `simavr/` | Bridge program linking simavr (GPIO, timers/PWM, ADC, UART) | GPL-3.0-or-later |
| `renode/` | Renode platform and peripheral descriptions for STM32 and an endpoint plugin | GPL-2.0-or-later here for uniformity (Renode itself is MIT) |
| `examples/` | Test firmware: blink, PWM fan with tach, addressable LED over RMT, ADC read, UART echo | GPL-2.0-or-later |

ROM files: ESP32 ROM ELFs (Apache-2.0, esp-rom-elfs) may be redistributed;
everything else that is not clearly redistributable is downloaded by a script,
never committed. Vendor SDKs (ESP-IDF, CMSIS, STM32 HAL/LL, avr-libc) are used
as build dependencies of the example firmware only, never copied into this
repository. Nothing under ST's SLA0044 is committed.

## Stages

Work starts after the MSpice Rust migration (MSpice RST-04) and the MSpice
tasks ENG-09 (event-driven gates) and ENG-11 (stepwise engine). The protocol
(E0) can be designed earlier.

| Stage | Content | Acceptance |
|---|---|---|
| E0 Protocol | Fix the message set with MSpice SIL-00; reference endpoint in `bridge/` with a scripted fake MCU | Conformance tests (positive and negative: wrong version, unknown pin, time going backwards, malformed frame) pass on both sides |
| E1 AVR | simavr bridge: GPIO, timer PWM, ADC, UART; example firmware | Blink and PWM edges match the firmware timing to 1 CPU cycle; ADC reads the node voltage computed by MSpice within 1 LSB |
| E2 ESP32 | QEMU device hooks for GPIO, LEDC/MCPWM, RMT, ADC, UART on ESP32-S3 | Addressable-LED data from RMT decoded by the MSpice load model `generic_rgb_led_addressable`; PWM fan example with tach feedback closes the loop |
| E3 STM32 | Renode platform files and endpoint for one STM32F4 and one STM32G0 | Same example set as E1 passes |
| E4 Checkpoints | `checkpoint`/`restore` on all three targets | Run with restore equals uninterrupted run (bit-identical event list) |
| E5 Speed | Event batching, emulator running ahead with rollback | Firmware-in-the-loop run of 1 s at least 100x faster than a full-circuit transistor-level run of the same circuit (MSpice benchmark) |
| E6 HIL | Endpoint firmware for a USB adapter board | Same conformance tests as E0 pass against hardware |

## Tests

Every feature has positive tests (expected events and values) and negative
tests (protocol errors give an exact error message, no hang). CI builds the
bridge and runs the conformance tests on Linux and Windows; emulator builds
run on Linux.

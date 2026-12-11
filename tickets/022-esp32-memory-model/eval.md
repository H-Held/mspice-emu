# 022 - ESP32 and ESP32-S3 memory - Eval

## Setup

Commands from `docs/TESTING.md`; example firmware with heap hooks.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu modules` | lists variants with sizes for both chips |
| C2 | R1 | negative | `module = "nope"` | `EMU041` `unknown module 'nope'; see 'mspice-emu modules'` |
| C3 | R2 | positive | firmware reports flash size on UART, module 8 MB | prints 8 MB |
| C4 | R2 | negative | firmware probes PSRAM on a module without PSRAM | firmware reports none |
| C5 | R3 | positive | `mspice-emu mem blink.elf --module <s3 module> --json` | used bytes per region equal `idf.py size` output ±0 bytes |
| C6 | R5 | negative | app partition 64 KB, app 200 KB | `EMU040` `app image ... does not fit partition 'factory' of 65536 bytes` |
| C7 | R4 | positive | run with heap-hook example allocating 100 KB | heap minimum free drops by 100 KB ±2 KB |
| C8 | R4 | negative | firmware without hooks | `heap: not reported (firmware lacks hooks)`, exit 0 |
| C9 | R3 | negative | `mem` on a non-ELF file | existing ELF read error code and text |
| C10 | R5 | positive | app 200 KB in a 1 MB partition | no `EMU040`, used/free printed |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).

# 040 - Summary

- Result: done. ESP32-S3 UART0 and UART1 follow the GPIO matrix: `uart`
  outputs carry the routed TX pins (default pins when not routed), `uart`
  inputs reach the UART whose RXD takes from that pin at the byte's time,
  rerouting applies from the next byte, a byte on a pin no UART listens on
  gives `EMU013` once per pin.
- Merged into: dev (by the main session)
- Version impact: Z
- Last complete progress: this branch, `tickets/040-uart1-pin-routing/SUMMARY.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Routing is resolved inside QEMU: the GPIO model reports routes to the bridge core with a new hook `mspice_emu_uart_route`; the core appends the TX pins to its `uart` line and takes RX bytes by pin (`rx <ps> <gpio> <byte>`) | Only QEMU knows the matrix registers at the exact virtual time; R3 (from the next byte) and R2 (pin at the byte's time) follow without a second time base in Rust. |
| 2026-12-11 | `mspice_emu_uart_route` added to ABI 1 without a new number | Additive, existing functions unchanged; same rule as the emu#023 inputs. A model that never calls it (ESP32 classic) keeps the old lines; the line protocol between core and mspice-emu is internal (both built from this repository). |
| 2026-12-11 | TX pins: every pin whose `GPIO_FUNCn_OUT_SEL_CFG` selects UnTXD and whose output is enabled (OEN_SEL 0, or OEN_SEL 1 with the `GPIO_ENABLE` bit); none: the IO_MUX default pin | ESP-IDF releases an old TX pin with `gpio_output_disable` (OEN_SEL 1, enable cleared) but leaves OUT_SEL; without the enable check a moved UART would still be reported on the old pin. The IO_MUX pin is not modelled further (ticket: "default pins when not routed"). |
| 2026-12-11 | TX on two pins: one `uart` message per pin, same time | Ticket edge case (assumed); a second `gpio_matrix_output` really drives both pads. |
| 2026-12-11 | RX: `SIG_IN_SEL` set: pin `IN_SEL` (constant inputs 0x38/0x3C: no pin); clear: the IO_MUX default pin | Register layout of the ESP32-S3 TRM / ESP-IDF `gpio_reg.h`; `uart_set_pin` writes exactly these. |
| 2026-12-11 | R4 reuses `EMU013` ("UART RX bytes on GPIO<n> dropped, no UART listens on this pin", once per pin) instead of `EMU014` | `EMU013` already means "UART byte dropped"; `EMU014` is about outputs on unmapped pins. No new code needed; README table row extended. |
| 2026-12-11 | `uart` input accepted on every ESP32-S3 GPIO mapped `in` (`uart_receiver`); the `in` mode itself stays as before (EN, strapping pins, default RX pins) | Any pin may be routed at run time, so `P0010 has no UART receiver` no longer fits. Offering `in` on every pin would change the pin list in `hello` and an existing test (`en_and_strapping_pins_are_inputs`), and suggest GPIO inputs that are not modelled (EMU-04). The ultrasonic board pins (GPIO3, GPIO46) are strapping pins and already offer `in`. |
| 2026-12-11 | UART2 not routed (no IO_MUX pins, out of scope); ESP32 (classic) unchanged | Ticket scope. |

## Rejected approaches

- Routes as separate `route` lines to mspice-emu and pin resolution in
  Rust: needs ordering of route changes against queued TX bytes and RX
  delivery times on the Rust side; the core already has both queues.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p mspice-emu-bridge --test abi` | 7 passed (new: `routed_uart_follows_its_pins`, `bad_rx_line_is_emu015`) |
| `cargo test -p mspice-emu-bridge --lib` | 43 passed (new: `routed_uart_line_gives_one_event_per_pin`, `uart_receivers_follow_the_routing`) |
| `cargo test --release --locked -p mspice-emu --test esp32 -- route` against the QEMU build without 0008 | failed: UART1 bytes not on GPIO3, `0` on GPIO43 |
| `cargo test --release --locked -p mspice-emu --test esp32` | ok. 56 passed |
| `cargo test --workspace --release --locked -- --skip speed_medium` | all ok |
| `cargo fmt --all --check`, clippy 1.100 in Docker | clean |

## Test changes

None.

## Not verified, open points

- IO_MUX function of the default pins is not checked: a UART moved through
  the matrix is no longer reported on its IO_MUX pin, although a real chip
  would still drive that pin until the firmware gives it another function.
- `in` on arbitrary ESP32-S3 GPIOs (for a UART RX through the matrix on a
  non-strapping pin) waits for GPIO inputs (EMU-04).

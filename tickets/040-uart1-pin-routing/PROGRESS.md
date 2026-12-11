# 040 - Progress

Updated: 2026-12-11 20:30 UTC

## State

Core routing (`mspice_emu_uart_route`, `rx` line), patch 0008, Rust side,
ABI and unit tests done; firmware `uart_route` and `cli/tests/esp32/route.rs`
written, QEMU build running.

## Next step

Run the route tests against the new QEMU, then SUMMARY, CHANGELOG.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p mspice-emu-bridge --test abi` | 7 passed |
| `cargo test -p mspice-emu-bridge --lib` | 43 passed |

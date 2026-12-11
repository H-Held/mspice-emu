# simavr

Bridge program `mspice-emu-simavr` (`bridge.c`) for target `atmega328p`
(emu#005, stage E1). Links simavr 1.7. Licence GPL-3.0-or-later because
simavr is. Only this folder may include simavr headers (HYG006).

Build: `sh scripts/fetch-avr.sh` from the repository root (fetches simavr and
avr-gcc, builds `downloads/simavr/mspice-emu-simavr`). Linux or WSL.

- `mspice-emu` starts the program as a child process. The protocol endpoint
  (framing, encodings, states, timeouts) stays in `mspice-emu` (GPL-2.0);
  the program gets the emulator part as text lines on stdin/stdout. Commands
  and answers: comment at the top of `bridge.c`.
- Time: simavr cycle counter only. Sleep does not wait for the wall clock
  (`exact_sleep`). Two runs give the same lines.
- GPIO: changes of driven pins (DDR bit set). UART: USART0 TX byte with
  start-bit cycle (`max(write cycle, end of previous frame)`), RX via cycle
  timers. ADC: each conversion asks for the voltage (`sample`, `value`).
- Power (emu#028): `SLEEP` reports the sleep mode of SMCR.SM at its cycle,
  the wake-up `active`; limits in `docs/power.md`.

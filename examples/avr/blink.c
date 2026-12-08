// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// blink (emu#005 R2): Timer1 CTC, prescale 256, OCR1A = 31249, hardware
// toggle of OC1A (PB1). One toggle every 31250 * 256 = 8000000 cycles
// (0.5 s at 16 MHz).
//
// Alignment: TCNT1 = 1 is written at cycle 257 (START_PAD pads the
// start-up code to that cycle), so the first match comes 31249 ticks later,
// at 257 + 31249 * 256 = 8000001 cycles: the edges lie at n x 0.5 s plus
// 1 cycle (R2 allows 1 cycle). Exactly 8000000 is not possible: simavr 1.7
// takes a timer base of cycle 0 as "timer not started" (avr_timer.c,
// `tov_base == 0`). START_PAD is fixed for the pinned avr-gcc; the tests
// check the edge times.

#include <avr/io.h>
#include <avr/sleep.h>
#include <avr/interrupt.h>

#ifndef START_PAD
#define START_PAD 226
#endif

int main(void)
{
	DDRB = _BV(DDB1);
	OCR1A = 31249;
	TCCR1A = _BV(COM1A0);
	TCCR1B = _BV(WGM12) | _BV(CS12);
	__builtin_avr_delay_cycles(START_PAD);
	TCNT1 = 1;
	set_sleep_mode(SLEEP_MODE_IDLE);
	sei();
	for (;;)
		sleep_mode();
}

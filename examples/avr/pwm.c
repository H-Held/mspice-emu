// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// pwm (emu#005 R3): Timer0 fast PWM 8 bit, prescale 64, OCR0A = 64,
// non-inverting output OC0A (PD6). Period 256 * 64 = 16384 cycles
// (1.024 ms), high time 65 * 64 = 4160 cycles (260 us).

#include <avr/io.h>
#include <avr/sleep.h>
#include <avr/interrupt.h>

int main(void)
{
	DDRD = _BV(DDD6);
	OCR0A = 64;
	TCCR0A = _BV(COM0A1) | _BV(WGM01) | _BV(WGM00);
	TCCR0B = _BV(CS01) | _BV(CS00);
	set_sleep_mode(SLEEP_MODE_IDLE);
	sei();
	for (;;)
		sleep_mode();
}

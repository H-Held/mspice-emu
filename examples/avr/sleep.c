// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Power states (emu#028): power-down until INT0 (PD2 low), PB5 high, idle
// until Timer1 compare (1 ms), PB5 low, then power-down with interrupts
// off for good. mspice-emu reports `cpu` `active` -> `power_down` ->
// `active` -> `idle` -> `active` -> `power_down`.

#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/sleep.h>

// Low level wakes from power-down; it would fire again while PD2 stays low.
ISR(INT0_vect)
{
	EIMSK = 0;
}

ISR(TIMER1_COMPA_vect)
{
	TIMSK1 = 0;
}

int main(void)
{
	DDRB = _BV(PB5);
	PORTD = _BV(PD2); // pull-up for a button to ground
	EICRA = 0;        // INT0 on low level
	EIMSK = _BV(INT0);
	set_sleep_mode(SLEEP_MODE_PWR_DOWN);
	sei();
	sleep_mode();

	PORTB = _BV(PB5);
	OCR1A = 2000 - 1; // 1 ms at 16 MHz / 8
	TCCR1B = _BV(WGM12) | _BV(CS11);
	TIMSK1 = _BV(OCIE1A);
	set_sleep_mode(SLEEP_MODE_IDLE);
	sleep_mode();

	PORTB = 0;
	cli();
	set_sleep_mode(SLEEP_MODE_PWR_DOWN);
	sleep_mode();
	for (;;) {
	}
}

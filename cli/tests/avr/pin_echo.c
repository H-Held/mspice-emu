// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Test firmware (emu#030): copies input PD2 to output PB0, a few cycles
// later. Built by cli/tests/avr.rs with the fetched avr-gcc.

#include <avr/io.h>

int main(void)
{
	DDRB = _BV(PB0);
	for (;;)
		PORTB = (PIND >> PD2) & 1;
}

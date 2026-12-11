// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Test firmware (emu#031): 9600 baud, 8 data bits, 1 stop bit, parity mode
// UPM0 = UPM (0 to 3, set with -DUPM=...); sends 'A' and 'B' back to back.
// Built by cli/tests/avr.rs with the fetched avr-gcc.

#include <avr/io.h>

int main(void)
{
	UBRR0H = 0;
	UBRR0L = 103;
	UCSR0C = (UPM << UPM00) | _BV(UCSZ01) | _BV(UCSZ00);
	UCSR0B = _BV(TXEN0);
	// Transmit buffer plus shift register take two bytes at once. No wait
	// for UDRE0: simavr sets it only after its own 11 bit frame, so the
	// second byte would never be back to back.
	UDR0 = 'A';
	UDR0 = 'B';
	for (;;)
		;
}

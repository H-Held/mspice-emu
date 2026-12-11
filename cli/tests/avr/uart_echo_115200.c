// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Test firmware (emu#042): 115200 baud 8N1 with U2X0 (UBRR0 = 16, 136
// cycles per bit, 117647 baud), echoes every received byte. Built by
// cli/tests/avr.rs with the fetched avr-gcc.

#include <avr/io.h>

int main(void)
{
	UBRR0H = 0;
	UBRR0L = 16;
	UCSR0A = _BV(U2X0);
	UCSR0C = _BV(UCSZ01) | _BV(UCSZ00);
	UCSR0B = _BV(TXEN0) | _BV(RXEN0);
	for (;;) {
		while (!(UCSR0A & _BV(RXC0)))
			;
		unsigned char c = UDR0;
		while (!(UCSR0A & _BV(UDRE0)))
			;
		UDR0 = c;
	}
}

// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Test firmware (emu#042): receiver on at 115200 baud 8N1 (as
// uart_echo_115200.c), never reads UDR0, so the RX FIFO overruns. Built by
// cli/tests/avr.rs with the fetched avr-gcc.

#include <avr/io.h>

int main(void)
{
	UBRR0H = 0;
	UBRR0L = 16;
	UCSR0A = _BV(U2X0);
	UCSR0C = _BV(UCSZ01) | _BV(UCSZ00);
	UCSR0B = _BV(RXEN0);
	for (;;)
		;
}

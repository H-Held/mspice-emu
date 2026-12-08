// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// USART0 helpers of the examples: 9600 baud 8N1, UBRR0 = 103 at 16 MHz
// (bit time 16 * 104 = 1664 cycles = 104 us).

#include <avr/io.h>

static inline void uart_init(unsigned char receive)
{
	UBRR0H = 0;
	UBRR0L = 103;
	UCSR0C = _BV(UCSZ01) | _BV(UCSZ00);
	UCSR0B = _BV(TXEN0) | (receive ? _BV(RXEN0) : 0);
}

static inline void uart_put(unsigned char c)
{
	while (!(UCSR0A & _BV(UDRE0)))
		;
	UDR0 = c;
}

static inline unsigned char uart_get(void)
{
	while (!(UCSR0A & _BV(RXC0)))
		;
	return UDR0;
}

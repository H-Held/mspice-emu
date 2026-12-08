// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// adc (emu#005 R4): reference AVcc, channel ADC0 (PC0), 10 bit. Every 10 ms
// one conversion; the result goes out over USART0 as decimal text and a
// newline ("512\n").

#include <avr/io.h>
#include <util/delay.h>
#include "uart.h"

static unsigned read_adc0(void)
{
	ADMUX = _BV(REFS0);
	ADCSRA |= _BV(ADSC);
	while (ADCSRA & _BV(ADSC))
		;
	return ADC;
}

static void put_number(unsigned v)
{
	char digits[5];
	int n = 0;
	do {
		digits[n++] = (char)('0' + v % 10);
		v /= 10;
	} while (v);
	while (n)
		uart_put((unsigned char)digits[--n]);
	uart_put('\n');
}

int main(void)
{
	uart_init(0);
	ADCSRA = _BV(ADEN) | _BV(ADPS2) | _BV(ADPS1) | _BV(ADPS0);
	for (;;) {
		_delay_ms(10);
		put_number(read_adc0());
	}
}

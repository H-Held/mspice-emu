// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// adc (emu#007 R4): ADC channel 0 (PA0), 12 bit, reference 3.3 V. Every
// 10 ms one conversion; the result goes out over USART2 as decimal text and
// a newline ("2048\n").

#include "regs.h"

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
	clocks_on();
	uart_init(0);
	pin_mode(0, GPIO_MODE_ANALOG, 0);
	adc_on();
	for (;;) {
		delay_ms(10);
		put_number(adc_read());
	}
}

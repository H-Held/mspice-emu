// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// uart_echo (emu#005 R5): 9600 baud 8N1 (UBRR0 = 103). The receiver is
// switched on 1 ms after reset; bytes before that are lost. Every received
// byte is sent back.

#include <avr/io.h>
#include <util/delay.h>
#include "uart.h"

int main(void)
{
	uart_init(0);
	_delay_ms(1);
	uart_init(1);
	for (;;)
		uart_put(uart_get());
}

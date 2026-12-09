// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// uart_echo (emu#007 R5): USART2 9600 baud 8N1 (BRR 1667). The receiver is
// switched on 1 ms after reset; bytes before that are dropped. Every
// received byte is sent back.

#include "regs.h"

int main(void)
{
	clocks_on();
	uart_init(0);
	delay_ms(1);
	uart_init(1);
	for (;;)
		uart_put(uart_get());
}

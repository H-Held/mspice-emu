// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// uart_echo (emu#021 R3): UART0 (TX GPIO1, RX GPIO3), 115200 baud 8N1,
// clock APB 80 MHz. Sends '<' and '>' (start markers, as
// examples/esp32s3/uart_echo; the ESP32 has no receiver clock gate), then
// every received byte back.

#include "driver/uart.h"

static void put(uint8_t byte)
{
	uart_write_bytes(UART_NUM_0, &byte, 1);
	uart_wait_tx_done(UART_NUM_0, portMAX_DELAY);
}

void app_main(void)
{
	const uart_config_t config = {
		.baud_rate = 115200,
		.data_bits = UART_DATA_8_BITS,
		.parity = UART_PARITY_DISABLE,
		.stop_bits = UART_STOP_BITS_1,
		.flow_ctrl = UART_HW_FLOWCTRL_DISABLE,
		.source_clk = UART_SCLK_APB,
	};
	ESP_ERROR_CHECK(uart_driver_install(UART_NUM_0, 256, 0, 0, NULL, 0));
	ESP_ERROR_CHECK(uart_param_config(UART_NUM_0, &config));
	put('<');
	put('>');
	for (;;) {
		uint8_t byte;
		if (uart_read_bytes(UART_NUM_0, &byte, 1, portMAX_DELAY) == 1)
			uart_write_bytes(UART_NUM_0, &byte, 1);
	}
}

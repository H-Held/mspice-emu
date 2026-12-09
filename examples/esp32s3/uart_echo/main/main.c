// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// uart_echo (emu#006 R7): UART0 (TX GPIO43, RX GPIO44), 115200 baud 8N1,
// clock APB 80 MHz. Switches the receiver off (UART_RX_SCLK_EN = 0), sends
// '<', waits about 1 ms, switches the receiver on and sends '>': bytes
// between '<' and '>' are lost. Then every received byte is sent back.

#include "driver/uart.h"
#include "esp_rom_sys.h"
#include "soc/uart_struct.h"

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
	UART0.clk_conf.rx_sclk_en = 0;
	put('<');
	esp_rom_delay_us(1000);
	UART0.clk_conf.rx_sclk_en = 1;
	put('>');
	for (;;) {
		uint8_t byte;
		if (uart_read_bytes(UART_NUM_0, &byte, 1, portMAX_DELAY) == 1)
			uart_write_bytes(UART_NUM_0, &byte, 1);
	}
}

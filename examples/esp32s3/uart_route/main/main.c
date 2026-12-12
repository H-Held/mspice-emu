// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// uart_route (emu#040): UART pins through the GPIO matrix, 115200 baud 8N1.
//
// 1. UART1 on TX GPIO3, RX GPIO46 (as on the ultrasonic board): sends '<'.
// 2. UART0 TX moved to GPIO5: sends '0'.
// 3. UART1 sends '>', then echoes every received byte on its TX pins.
//    Commands (echoed after the change):
//    'm' TX moves to GPIO4 (uart_set_pin releases GPIO3);
//    'd' TX also on GPIO6 (second matrix output, GPIO4 stays);
//    'r' RX back to the IO_MUX pin GPIO18 (GPIO46 no longer listens).

#include "driver/gpio.h"
#include "driver/uart.h"
#include "esp_rom_gpio.h"
#include "soc/gpio_sig_map.h"

static void put(uart_port_t uart, uint8_t byte)
{
	uart_write_bytes(uart, &byte, 1);
	uart_wait_tx_done(uart, portMAX_DELAY);
}

static void start(uart_port_t uart)
{
	const uart_config_t config = {
		.baud_rate = 115200,
		.data_bits = UART_DATA_8_BITS,
		.parity = UART_PARITY_DISABLE,
		.stop_bits = UART_STOP_BITS_1,
		.flow_ctrl = UART_HW_FLOWCTRL_DISABLE,
		.source_clk = UART_SCLK_APB,
	};
	ESP_ERROR_CHECK(uart_driver_install(uart, 256, 0, 0, NULL, 0));
	ESP_ERROR_CHECK(uart_param_config(uart, &config));
}

void app_main(void)
{
	start(UART_NUM_1);
	ESP_ERROR_CHECK(uart_set_pin(UART_NUM_1, 3, 46, UART_PIN_NO_CHANGE, UART_PIN_NO_CHANGE));
	put(UART_NUM_1, '<');

	start(UART_NUM_0);
	ESP_ERROR_CHECK(uart_set_pin(UART_NUM_0, 5, UART_PIN_NO_CHANGE, UART_PIN_NO_CHANGE,
				     UART_PIN_NO_CHANGE));
	put(UART_NUM_0, '0');

	put(UART_NUM_1, '>');
	for (;;) {
		uint8_t byte;
		if (uart_read_bytes(UART_NUM_1, &byte, 1, portMAX_DELAY) != 1)
			continue;
		if (byte == 'm')
			ESP_ERROR_CHECK(uart_set_pin(UART_NUM_1, 4, UART_PIN_NO_CHANGE,
						     UART_PIN_NO_CHANGE, UART_PIN_NO_CHANGE));
		else if (byte == 'd')
			esp_rom_gpio_connect_out_signal(GPIO_NUM_6, U1TXD_OUT_IDX, false, false);
		else if (byte == 'r')
			ESP_ERROR_CHECK(uart_set_pin(UART_NUM_1, UART_PIN_NO_CHANGE, 18,
						     UART_PIN_NO_CHANGE, UART_PIN_NO_CHANGE));
		put(UART_NUM_1, byte);
	}
}

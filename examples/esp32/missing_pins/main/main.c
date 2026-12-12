// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// missing_pins (emu#044): writes to the bits of GPIOs the ESP32 does not
// have (GPIO24, GPIO28 to GPIO31) must not reach the bridge.
//
// 1. GPIO4 and GPIO33 outputs, low.
// 2. The missing pins enabled (GPIO_ENABLE_W1TS), then all bits of
//    GPIO_OUT and GPIO_OUT1 set: only GPIO4 and GPIO33 may go high.
// 3. The missing pins only: GPIO_ENABLE_W1TC, GPIO_ENABLE (plain write),
//    GPIO_OUT_W1TC, GPIO_OUT_W1TS.
// 4. GPIO_OUT and GPIO_OUT1 written 0: GPIO4 and GPIO33 low.
// 5. "missing_pins done" on UART0 (GPIO1).
// 6. From the next whole 10 ms, GPIO4 toggles every 10 ms (esp_timer in
//    the ISR): the session goes on.

#include "driver/gpio.h"
#include "esp_bit_defs.h"
#include "esp_rom_sys.h"
#include "esp_timer.h"
#include "soc/gpio_reg.h"
#include "soc/soc.h"

#define MISSING (BIT(24) | BIT(28) | BIT(29) | BIT(30) | BIT(31))

static int level;

static void toggle(void *arg)
{
	(void)arg;
	level = !level;
	gpio_set_level(GPIO_NUM_4, level);
}

void app_main(void)
{
	const gpio_config_t config = {
		.pin_bit_mask = BIT64(GPIO_NUM_4) | BIT64(GPIO_NUM_33),
		.mode = GPIO_MODE_OUTPUT,
	};
	ESP_ERROR_CHECK(gpio_config(&config));

	REG_WRITE(GPIO_ENABLE_W1TS_REG, MISSING);
	REG_WRITE(GPIO_OUT_REG, 0xFFFFFFFF);
	REG_WRITE(GPIO_OUT1_REG, 0xFFFFFFFF);

	REG_WRITE(GPIO_ENABLE_W1TC_REG, MISSING);
	REG_WRITE(GPIO_ENABLE_REG, REG_READ(GPIO_ENABLE_REG) | MISSING);
	REG_WRITE(GPIO_OUT_W1TC_REG, MISSING);
	REG_WRITE(GPIO_OUT_W1TS_REG, MISSING);

	REG_WRITE(GPIO_OUT_REG, 0);
	REG_WRITE(GPIO_OUT1_REG, 0);

	esp_rom_printf("missing_pins done\n");

	const esp_timer_create_args_t args = {
		.callback = toggle,
		.dispatch_method = ESP_TIMER_ISR,
		.name = "missing",
	};
	esp_timer_handle_t timer;
	ESP_ERROR_CHECK(esp_timer_create(&args, &timer));
	// Wait for the next whole 10 ms, then start.
	int64_t start = (esp_timer_get_time() / 10000 + 1) * 10000;
	while (esp_timer_get_time() < start)
		;
	ESP_ERROR_CHECK(esp_timer_start_periodic(timer, 10000));
}

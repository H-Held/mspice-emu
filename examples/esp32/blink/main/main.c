// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// blink (emu#021 R3, as examples/esp32s3/blink): GPIO2 toggles every 1 ms,
// driven by a periodic esp_timer (ISR dispatch). The timer starts at a
// whole millisecond of esp_timer time. GPIO33 follows GPIO2 (pins 32 and
// up: GPIO_OUT1 and GPIO_ENABLE1 registers).

#include "driver/gpio.h"
#include "esp_timer.h"

static int level;

static void toggle(void *arg)
{
	(void)arg;
	level = !level;
	gpio_set_level(GPIO_NUM_2, level);
	gpio_set_level(GPIO_NUM_33, level);
}

void app_main(void)
{
	gpio_reset_pin(GPIO_NUM_2);
	gpio_set_direction(GPIO_NUM_2, GPIO_MODE_OUTPUT);
	gpio_set_level(GPIO_NUM_2, 0);
	gpio_reset_pin(GPIO_NUM_33);
	gpio_set_direction(GPIO_NUM_33, GPIO_MODE_OUTPUT);
	gpio_set_level(GPIO_NUM_33, 0);
	const esp_timer_create_args_t args = {
		.callback = toggle,
		.dispatch_method = ESP_TIMER_ISR,
		.name = "blink",
	};
	esp_timer_handle_t timer;
	ESP_ERROR_CHECK(esp_timer_create(&args, &timer));
	// Wait for the next whole millisecond, then start.
	int64_t start = (esp_timer_get_time() / 1000 + 1) * 1000;
	while (esp_timer_get_time() < start)
		;
	ESP_ERROR_CHECK(esp_timer_start_periodic(timer, 1000));
}

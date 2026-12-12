// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// gpio_bank1 (emu#038): GPIO32 to GPIO48 as plain outputs.
//
// 1. GPIO36, GPIO40 and GPIO48 outputs (GPIO_ENABLE1), all low.
// 2. Register check: GPIO_OUT1_W1TS sets GPIO36, GPIO40, GPIO48,
//    GPIO_OUT1_W1TC clears GPIO40; GPIO_OUT1, GPIO_ENABLE1 and GPIO_IN1
//    are read, then GPIO_OUT1 is written 0. The values go out on UART0
//    (GPIO43) as "OUT1=00010010 ENABLE1=00010110 IN1=00010010".
// 3. GPIO22 (the ESP32-S3 has no such pin) enabled and set high in
//    GPIO_ENABLE/GPIO_OUT: no pin may report it.
// 4. From the next whole 10 ms, every 10 ms: GPIO40 and GPIO36 toggle,
//    GPIO48 the opposite way (esp_timer in the ISR).

#include "driver/gpio.h"
#include "esp_bit_defs.h"
#include "esp_rom_sys.h"
#include "esp_timer.h"
#include "soc/gpio_reg.h"
#include "soc/soc.h"

static int level;

static void toggle(void *arg)
{
	(void)arg;
	level = !level;
	gpio_set_level(GPIO_NUM_40, level);
	gpio_set_level(GPIO_NUM_36, level);
	gpio_set_level(GPIO_NUM_48, !level);
}

void app_main(void)
{
	const gpio_config_t config = {
		.pin_bit_mask = BIT64(GPIO_NUM_36) | BIT64(GPIO_NUM_40) | BIT64(GPIO_NUM_48),
		.mode = GPIO_MODE_OUTPUT,
	};
	ESP_ERROR_CHECK(gpio_config(&config));

	REG_WRITE(GPIO_OUT1_W1TS_REG, BIT(36 - 32) | BIT(40 - 32) | BIT(48 - 32));
	REG_WRITE(GPIO_OUT1_W1TC_REG, BIT(40 - 32));
	uint32_t out1 = REG_READ(GPIO_OUT1_REG);
	uint32_t enable1 = REG_READ(GPIO_ENABLE1_REG);
	uint32_t in1 = REG_READ(GPIO_IN1_REG);
	REG_WRITE(GPIO_OUT1_REG, 0);

	REG_WRITE(GPIO_ENABLE_W1TS_REG, BIT(22));
	REG_WRITE(GPIO_OUT_W1TS_REG, BIT(22));

	esp_rom_printf("OUT1=%08x ENABLE1=%08x IN1=%08x\n", out1, enable1, in1);

	const esp_timer_create_args_t args = {
		.callback = toggle,
		.dispatch_method = ESP_TIMER_ISR,
		.name = "bank1",
	};
	esp_timer_handle_t timer;
	ESP_ERROR_CHECK(esp_timer_create(&args, &timer));
	// Wait for the next whole 10 ms, then start.
	int64_t start = (esp_timer_get_time() / 10000 + 1) * 10000;
	while (esp_timer_get_time() < start)
		;
	ESP_ERROR_CHECK(esp_timer_start_periodic(timer, 10000));
}

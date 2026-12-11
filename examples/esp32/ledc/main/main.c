// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// ledc (emu#021 R2): both LEDC groups of the ESP32.
// - High speed channel 0 on GPIO4 from high speed timer 0: 13 bit, APB
//   80 MHz, 5000 Hz (period 200 us), duty 4096 of 8192 (50 %).
// - Low speed channel 1 on GPIO5 from low speed timer 1: 10 bit, APB
//   80 MHz, 1000 Hz (period 1 ms), duty 256 of 1024 (25 %).

#include "driver/ledc.h"

static void pwm(ledc_mode_t mode, ledc_timer_t timer_num, ledc_timer_bit_t bits, uint32_t hz,
		ledc_channel_t ch, int gpio, uint32_t duty)
{
	const ledc_timer_config_t timer = {
		.speed_mode = mode,
		.duty_resolution = bits,
		.timer_num = timer_num,
		.freq_hz = hz,
		.clk_cfg = LEDC_USE_APB_CLK,
	};
	ESP_ERROR_CHECK(ledc_timer_config(&timer));
	const ledc_channel_config_t channel = {
		.gpio_num = gpio,
		.speed_mode = mode,
		.channel = ch,
		.timer_sel = timer_num,
		.duty = duty,
		.hpoint = 0,
	};
	ESP_ERROR_CHECK(ledc_channel_config(&channel));
}

void app_main(void)
{
	pwm(LEDC_HIGH_SPEED_MODE, LEDC_TIMER_0, LEDC_TIMER_13_BIT, 5000, LEDC_CHANNEL_0, 4, 4096);
	pwm(LEDC_LOW_SPEED_MODE, LEDC_TIMER_1, LEDC_TIMER_10_BIT, 1000, LEDC_CHANNEL_1, 5, 256);
}

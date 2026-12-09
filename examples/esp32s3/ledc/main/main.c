// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// ledc (emu#006 R6): LEDC channel 0 on GPIO4 from timer 0: 13 bit, APB
// 80 MHz, divider 80 MHz / (5000 Hz * 8192) = 1.953125, duty 4096 of 8192.
// Period 200 us (5000 Hz), duty 50 %.

#include "driver/ledc.h"

void app_main(void)
{
	const ledc_timer_config_t timer = {
		.speed_mode = LEDC_LOW_SPEED_MODE,
		.duty_resolution = LEDC_TIMER_13_BIT,
		.timer_num = LEDC_TIMER_0,
		.freq_hz = 5000,
		.clk_cfg = LEDC_USE_APB_CLK,
	};
	ESP_ERROR_CHECK(ledc_timer_config(&timer));
	const ledc_channel_config_t channel = {
		.gpio_num = 4,
		.speed_mode = LEDC_LOW_SPEED_MODE,
		.channel = LEDC_CHANNEL_0,
		.timer_sel = LEDC_TIMER_0,
		.duty = 4096,
		.hpoint = 0,
	};
	ESP_ERROR_CHECK(ledc_channel_config(&channel));
}

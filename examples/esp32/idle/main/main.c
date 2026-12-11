// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// idle (emu#021, as examples/esp32s3/idle): high speed LEDC timer 0 runs
// and GPIO4 is routed to high speed channel 0, but the channel is never
// configured or started: no PWM, GPIO4 stays at level 0. Then one write to
// the RMT block, which the emulator does not model (EMU017).

#include "driver/ledc.h"
#include "esp_rom_gpio.h"
#include "soc/gpio_sig_map.h"
#include "soc/soc.h"

void app_main(void)
{
	const ledc_timer_config_t timer = {
		.speed_mode = LEDC_HIGH_SPEED_MODE,
		.duty_resolution = LEDC_TIMER_13_BIT,
		.timer_num = LEDC_TIMER_0,
		.freq_hz = 5000,
		.clk_cfg = LEDC_USE_APB_CLK,
	};
	ESP_ERROR_CHECK(ledc_timer_config(&timer));
	esp_rom_gpio_connect_out_signal(4, LEDC_HS_SIG_OUT0_IDX, false, false);
	REG_WRITE(DR_REG_RMT_BASE + 0x00a0, 1);
}

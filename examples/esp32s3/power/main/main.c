// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// power (emu#028): one FreeRTOS tick idle (WAITI of the idle task), then
// the CPU clock from 160 MHz (ESP-IDF default) to 80 MHz, then idle
// forever. Prints the esp_timer time (us) on UART0 before the delay (`S`),
// after it (`W`) and after the clock change (`C`), so a test can compare
// it with the `power` messages of mspice-emu. Espressif QEMU models no
// light or deep sleep (RTC_CNTL), so the example does not use them.

#include "esp_rom_sys.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "soc/rtc.h"

void app_main(void)
{
	esp_rom_printf("S %u\n", (unsigned)esp_timer_get_time());
	vTaskDelay(1);
	esp_rom_printf("W %u\n", (unsigned)esp_timer_get_time());

	rtc_cpu_freq_config_t config;
	if (rtc_clk_cpu_freq_mhz_to_config(80, &config))
		rtc_clk_cpu_freq_set_config(&config);
	esp_rom_printf("C %u\n", (unsigned)esp_timer_get_time());
}

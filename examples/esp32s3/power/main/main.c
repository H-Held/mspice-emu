// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// power (emu#028): WAITI until the next interrupt (FreeRTOS tick), then the
// CPU clock from 160 MHz (ESP-IDF default) to 80 MHz, then app_main ends
// and the idle task waits. Prints the esp_timer times (us) taken right
// before the WAITI (`S`), after the wake-up and its interrupt (`W`) and
// after the clock change (`C`) on UART0, so a test can compare them with
// the `power` messages of mspice-emu. Espressif QEMU models no light or
// deep sleep (RTC_CNTL), so the example does not use them.

#include "esp_rom_sys.h"
#include "esp_timer.h"
#include "soc/rtc.h"

void app_main(void)
{
	const int64_t sleep = esp_timer_get_time();
	__asm__ volatile("waiti 0" ::: "memory");
	const int64_t wake = esp_timer_get_time();

	rtc_cpu_freq_config_t config;
	if (rtc_clk_cpu_freq_mhz_to_config(80, &config))
		rtc_clk_cpu_freq_set_config(&config);
	const int64_t clock = esp_timer_get_time();
	esp_rom_printf("S %u\nW %u\nC %u\n", (unsigned)sleep, (unsigned)wake, (unsigned)clock);
}

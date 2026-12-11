// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// mem (emu#022 C3, C4, C7): one source for examples/esp32/mem and
// examples/esp32s3/mem. Prints on UART0
//   flash <n> MB          size of the flash chip (JEDEC ID)
//   psram <n> MB | none   PSRAM found at boot
// then takes 100 KiB of internal RAM in 10 blocks of 10 KiB and, with
// PSRAM, 1 MiB of it, keeps both and waits. The mspice_mem component
// reports the heap and stack high-water marks.

#include <string.h>

#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "esp_flash.h"
#include "esp_heap_caps.h"
#include "esp_psram.h"
#include "esp_rom_sys.h"
#include "mspice_mem.h"

void app_main(void)
{
	mspice_mem_start();
	uint32_t flash = 0;
	esp_flash_get_physical_size(NULL, &flash);
	esp_rom_printf("flash %u MB\n", (unsigned)(flash >> 20));
	if (esp_psram_is_initialized())
		esp_rom_printf("psram %u MB\n", (unsigned)(esp_psram_get_size() >> 20));
	else
		esp_rom_printf("psram none\n");
	for (int i = 0; i < 10; i++) {
		void *block = heap_caps_malloc(10 * 1024, MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT);
		if (block)
			memset(block, i, 10 * 1024);
	}
	void *big = heap_caps_malloc(1024 * 1024, MALLOC_CAP_SPIRAM);
	if (big)
		memset(big, 1, 1024 * 1024);
	esp_rom_printf("mem done\n");
	for (;;)
		vTaskDelay(portMAX_DELAY);
}

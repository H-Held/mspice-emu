// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// mspice_mem: see include/mspice_mem.h.

#include <stdbool.h>
#include <string.h>

#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "esp_freertos_hooks.h"
#include "esp_heap_caps.h"
#include "esp_rom_sys.h"
#include "mspice_mem.h"
#include "sdkconfig.h"

#ifndef CONFIG_SPIRAM
#define CONFIG_SPIRAM 0
#endif

struct values {
	unsigned internal_free, internal_min;
	unsigned spiram_total, spiram_free, spiram_min;
	unsigned main_stack_min;
};

static char main_name[configMAX_TASK_NAME_LEN];
static struct values last;
static bool printed;
static TickType_t last_tick;

static void publish(void)
{
	struct values now = {
		.internal_free = heap_caps_get_free_size(MALLOC_CAP_INTERNAL),
		.internal_min = heap_caps_get_minimum_free_size(MALLOC_CAP_INTERNAL),
		.spiram_total = heap_caps_get_total_size(MALLOC_CAP_SPIRAM),
		.spiram_free = heap_caps_get_free_size(MALLOC_CAP_SPIRAM),
		.spiram_min = heap_caps_get_minimum_free_size(MALLOC_CAP_SPIRAM),
	};
	// By name: the handle is gone once the task ended.
	TaskHandle_t task = xTaskGetHandle(main_name);
	now.main_stack_min = task ? uxTaskGetStackHighWaterMark(task) : 0;
	if (printed && memcmp(&now, &last, sizeof now) == 0)
		return;
	last = now;
	printed = true;
	esp_rom_printf("mspice-mem v1 internal_free=%u internal_min=%u spiram_cfg=%d spiram_total=%u "
		       "spiram_free=%u spiram_min=%u main_stack_min=%u\n",
		       now.internal_free, now.internal_min, CONFIG_SPIRAM ? 1 : 0, now.spiram_total,
		       now.spiram_free, now.spiram_min, now.main_stack_min);
}

static bool idle_hook(void)
{
	TickType_t tick = xTaskGetTickCount();
	if (tick - last_tick >= pdMS_TO_TICKS(10)) {
		last_tick = tick;
		publish();
	}
	return true;
}

void mspice_mem_start(void)
{
	strncpy(main_name, pcTaskGetName(NULL), sizeof main_name - 1);
	last_tick = xTaskGetTickCount();
	publish();
	esp_register_freertos_idle_hook_for_cpu(idle_hook, 0);
}

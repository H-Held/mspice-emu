// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// panic (emu#006 edge case "guest crash"): GPIO2 high, then abort(). The
// panic handler resets the chip; QEMU runs with -no-reboot and exits.

#include <stdlib.h>

#include "driver/gpio.h"

void app_main(void)
{
	gpio_set_direction(GPIO_NUM_2, GPIO_MODE_OUTPUT);
	gpio_set_level(GPIO_NUM_2, 1);
	abort();
}

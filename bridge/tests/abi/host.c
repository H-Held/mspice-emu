/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */
/*
 * Test host for the bridge core (emu#006 R4, bridge/tests/abi.rs): plain C
 * instead of QEMU. One device model with ABI number FIXTURE_ABI registers
 * like a QEMU model at realize; with the right number it toggles pin 2
 * every 1000 ps of its own virtual time.
 */
#include "mspice_emu.h"
#include "mspice_emu_core.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef FIXTURE_ABI
#define FIXTURE_ABI MSPICE_EMU_ABI
#endif

static const struct mspice_emu_model fixture = { FIXTURE_ABI, "fixture" };
static uint64_t now;
static uint64_t deadline = MSPICE_EMU_NEVER;

static uint64_t host_now_ps(void *ctx)
{
	(void)ctx;
	return now;
}

static void host_arm(void *ctx, uint64_t ps)
{
	(void)ctx;
	deadline = ps;
}

static int host_read_line(void *ctx, char *buf, size_t size)
{
	(void)ctx;
	if (!fgets(buf, (int)size, stdin))
		return -1;
	buf[strcspn(buf, "\n")] = '\0';
	return 0;
}

static void host_write_line(void *ctx, const char *line)
{
	(void)ctx;
	printf("%s\n", line);
	fflush(stdout);
}

static void host_quit(void *ctx, int status)
{
	(void)ctx;
	fflush(stdout);
	exit(status);
}

int main(void)
{
	const struct mspice_emu_host host = {
		NULL, host_now_ps, host_arm, host_read_line, host_write_line, host_quit,
	};
	int level = 0;

	mspice_emu_core_init(&host);
	if (mspice_emu_register(&fixture) != 0)
		return 2; /* not reached: the core ends with EMU016 */
	mspice_emu_core_start();
	for (;;) {
		uint64_t edge = now - now % 1000 + 1000;
		if (deadline <= edge) {
			now = deadline;
			deadline = MSPICE_EMU_NEVER;
			mspice_emu_core_timer();
		} else {
			now = edge;
			level = !level;
			mspice_emu_pin(&fixture, 2, level);
		}
	}
}

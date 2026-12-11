/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * Power state of the CPU (emu#028): "idle" at a WAITI that halts core 0,
 * "active <hz>" when it wakes up or the firmware changes the CPU clock.
 * The time is the virtual clock at the instruction (WAITI ends its
 * translation block, -icount counts it exactly). The core reports only
 * after `power 1` from mspice-emu.
 */

#include <stddef.h>

#include "mspice_emu.h"
#include "mspice_emu_cpu.h"

static const struct mspice_emu_model model = { MSPICE_EMU_ABI, "cpu" };
static uint64_t clock_hz;
static int idle;

void mspice_emu_cpu_waiti(int index)
{
	if (index != 0 || idle)
		return;
	idle = 1;
	mspice_emu_power(&model, "cpu", "idle", 0, NULL);
}

void mspice_emu_cpu_wake(int index)
{
	if (index != 0 || !idle)
		return;
	idle = 0;
	mspice_emu_power(&model, "cpu", "active", clock_hz, NULL);
}

void mspice_emu_cpu_clock_reset(uint64_t hz)
{
	clock_hz = hz;
}

void mspice_emu_cpu_clock(uint64_t hz)
{
	if (hz == clock_hz)
		return;
	clock_hz = hz;
	if (!idle)
		mspice_emu_power(&model, "cpu", "active", clock_hz, NULL);
}

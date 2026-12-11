/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * Power state of the CPU (emu#028), for the Xtensa CPU and the clock
 * models. Only core 0 (PRO CPU) is reported, as domain "cpu".
 */

#ifndef MSPICE_EMU_CPU_H
#define MSPICE_EMU_CPU_H

#include <stdint.h>

/* WAITI of core <index> halts it: "idle". */
void mspice_emu_cpu_waiti(int index);
/* Core <index> leaves the halt of a WAITI: "active" with its clock. */
void mspice_emu_cpu_wake(int index);
/* CPU clock from reset, not reported. */
void mspice_emu_cpu_clock_reset(uint64_t hz);
/* The firmware set the CPU clock: "active <hz>" when it changed. */
void mspice_emu_cpu_clock(uint64_t hz);

#endif

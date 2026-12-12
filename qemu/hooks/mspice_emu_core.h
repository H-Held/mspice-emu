/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * Bridge core inside the emulator (emu#006): implements mspice_emu.h,
 * keeps the line protocol to mspice-emu and the pending inputs. Plain C,
 * no emulator headers: the emulator gives time, one timer and stdio
 * through struct mspice_emu_host (QEMU: mspice_emu_qemu.c; ABI test:
 * bridge/tests/abi/host.c).
 *
 * Lines to mspice-emu (stdout), times in ps:
 *   ready                                  machine built, waiting for run
 *   edge <ps> <gpio> <0|1>                 output level change
 *   pwm <ps> <channel> <gpio> <period_ps> <high_ps> <1|0>
 *                                          PWM from <ps>; last: active high
 *   uart <ps> <uart> <bit_ps> <format> <byte> [<gpio>,...]
 *                                          start bit of a TX byte; with the
 *                                          pins once the UART is routed (emu#040)
 *   wifi <ps> <hex>                        Wi-Fi message of the firmware (emu#025)
 *   stopped <ps> <event|horizon>
 *   log <code> <text>                      one line for stderr
 *   error <code> <text>                    fatal, the emulator exits 1
 *
 * Lines from mspice-emu (stdin):
 *   run <ps>                               run until <ps> or the first output
 *   uart <ps> <uart> <byte>                RX byte for <uart> at <ps> (pending)
 *   rx <ps> <gpio> <byte>                  RX byte on <gpio> at <ps> for the UARTs
 *                                          that listen there then (pending, emu#040)
 *   input <ps> <gpio|EN> <0|1>             input level from <ps> (pending, emu#023)
 *   wifi <ps> <hex>                        Wi-Fi message for the firmware at <ps>
 *                                          (pending, emu#025)
 *   discard <ps>                           drop pending inputs after <ps>
 *   quit                                   exit 0
 *
 * Every output stops the run: the emulator thread waits in
 * mspice_emu_core_wait() for the next run. So no instruction runs between
 * an output and the answer of mspice-emu, and two runs give the same lines.
 */

#ifndef MSPICE_EMU_CORE_H
#define MSPICE_EMU_CORE_H

#include <stddef.h>
#include <stdint.h>

#define MSPICE_EMU_NEVER UINT64_MAX

struct mspice_emu_host {
	void *ctx;
	/* Virtual time in ps. */
	uint64_t (*now_ps)(void *ctx);
	/* One timer: call mspice_emu_core_timer() at <ps> (MSPICE_EMU_NEVER: off). */
	void (*arm)(void *ctx, uint64_t ps);
	/* One line without '\n' into <buf>; 0, or -1 at end of input. */
	int (*read_line)(void *ctx, char *buf, size_t size);
	/* One line, '\n' added, flushed. */
	void (*write_line)(void *ctx, const char *line);
	/* Ends the emulator with <status>. Does not return. */
	void (*quit)(void *ctx, int status);
};

void mspice_emu_core_init(const struct mspice_emu_host *host);

/* Writes "ready" and waits for the first run. */
void mspice_emu_core_start(void);

/* The timer of the host fired. */
void mspice_emu_core_timer(void);

#endif

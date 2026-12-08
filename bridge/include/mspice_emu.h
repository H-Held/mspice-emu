/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * mspice_emu.h: C ABI between emulator device models and the mspice-emu
 * bridge inside the emulator (emu#006 R4). A device model (GPIO, LEDC,
 * UART, ...) registers once, then reports output changes. The bridge
 * stamps them with the virtual time and sends them to mspice-emu.
 *
 * Plain C99, no emulator headers: the same header serves QEMU device
 * models and the ABI test (bridge/tests/abi.rs).
 *
 * ABI rule: a change of a function or struct below needs a new
 * MSPICE_EMU_ABI. The bridge refuses a model with another number:
 * "error EMU016: ABI version mismatch: device model <m>, bridge <b>".
 */

#ifndef MSPICE_EMU_H
#define MSPICE_EMU_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MSPICE_EMU_ABI 1

/* One device model. Static storage: the bridge keeps the pointer. */
struct mspice_emu_model {
	int abi;          /* MSPICE_EMU_ABI the model was built with */
	const char *name; /* for messages, e.g. "esp32s3.gpio" */
};

/* Called by a UART model for a byte from mspice-emu (RX). */
typedef void (*mspice_emu_rx_fn)(void *opaque, uint8_t byte);

/*
 * Registers a model. 0: accepted. -1: ABI mismatch; the bridge has
 * reported EMU016 and the emulator must stop. A model calls nothing else
 * after -1. Models call the functions below only after 0.
 */
int mspice_emu_register(const struct mspice_emu_model *model);

/* Output level of GPIO <pin> changed to <level> (0 or 1). */
void mspice_emu_pin(const struct mspice_emu_model *model, unsigned pin, int level);

/*
 * PWM on GPIO <pin> from now on: <period_ps> > 0, 0 <= <high_ps> <=
 * <period_ps>, <active_high> 1: active = level 1. <channel>: name for
 * display ("ledc0"). The waveform holds until the next call or
 * mspice_emu_pin for the same pin.
 */
void mspice_emu_pwm(const struct mspice_emu_model *model, const char *channel, unsigned pin,
		    uint64_t period_ps, uint64_t high_ps, int active_high);

/*
 * Byte <byte> written to the TX FIFO of UART <uart>. <bit_ps>: one bit
 * time; <format>: like "8N1". The bridge serialises bytes: a byte starts
 * when the line is free.
 */
void mspice_emu_uart_tx(const struct mspice_emu_model *model, unsigned uart, uint8_t byte,
			uint64_t bit_ps, const char *format);

/* Where bytes for UART <uart> go. One handler per UART. */
void mspice_emu_uart_rx_handler(const struct mspice_emu_model *model, unsigned uart,
				mspice_emu_rx_fn handler, void *opaque);

/* A UART receiver that is off dropped <byte> (log line EMU013). */
void mspice_emu_uart_dropped(const struct mspice_emu_model *model, unsigned uart, uint8_t byte);

/* Write to a register no model implements (log line EMU017, once per address). */
void mspice_emu_unmodelled_write(const struct mspice_emu_model *model, uint64_t addr);

#ifdef __cplusplus
}
#endif

#endif

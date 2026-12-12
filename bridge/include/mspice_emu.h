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

#include <stddef.h>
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

/*
 * Pins of UART <uart> through the GPIO matrix (emu#040), from now on.
 * Added to ABI 1 without a new number, like the inputs below. A byte whose
 * start bit comes later goes out on every GPIO n with bit n of <tx_pins>
 * (none: on no pin); bytes from mspice-emu for GPIO <rx_pin> reach this
 * UART (-1: it listens on no pin). Without a call the bridge names the
 * UART by its number and mspice-emu uses its default pins.
 */
void mspice_emu_uart_route(const struct mspice_emu_model *model, unsigned uart,
			   uint64_t tx_pins, int rx_pin);

/* A UART receiver that is off dropped <byte> (log line EMU013). */
void mspice_emu_uart_dropped(const struct mspice_emu_model *model, unsigned uart, uint8_t byte);

/* Write to a register no model implements (log line EMU017, once per address). */
void mspice_emu_unmodelled_write(const struct mspice_emu_model *model, uint64_t addr);

/*
 * Inputs from mspice-emu (emu#023). Added to ABI 1 without a new number:
 * the functions above are unchanged, so a model built for them still works.
 *
 * <pin>: a GPIO number, or one of the pseudo pins below.
 */
#define MSPICE_EMU_PIN_EN    0x10000u /* chip enable (EN, CHIP_PU) */
#define MSPICE_EMU_PIN_START 0x10001u /* once at time 0, after the inputs at time 0; level 1 */

/* Input level of <pin> changed to <level> (0 or 1) at the current time. */
typedef void (*mspice_emu_input_fn)(void *opaque, unsigned pin, int level);

/*
 * Where engine inputs go. One handler. 0: the bridge is active and will
 * call <handler> (MSPICE_EMU_PIN_START at time 0 first, then every input
 * at its time). -1: no bridge (plain emulator use); nothing will be called.
 */
int mspice_emu_input_handler(const struct mspice_emu_model *model, mspice_emu_input_fn handler,
			     void *opaque);

/*
 * Wi-Fi messages (emu#025). Added to ABI 1 without a new number, like the
 * inputs above. A message is opaque here: the bridge in mspice-emu and the
 * firmware shim give it its meaning (mspice-emu bridge/src/wifi/msg.rs).
 * At most MSPICE_EMU_WIFI_MAX bytes.
 */
#define MSPICE_EMU_WIFI_MAX 1600

/* A message from mspice-emu for the firmware, at the current time. */
typedef void (*mspice_emu_wifi_fn)(void *opaque, const uint8_t *msg, size_t len);

/* Message <msg> of <len> bytes from the firmware to mspice-emu, now. */
void mspice_emu_wifi_tx(const struct mspice_emu_model *model, const uint8_t *msg, size_t len);

/* Where messages from mspice-emu go. One handler. 0: the bridge is active;
 * -1: no bridge, nothing will be called. */
int mspice_emu_wifi_rx_handler(const struct mspice_emu_model *model, mspice_emu_wifi_fn handler,
			       void *opaque);

/* Fatal error of a model: "error <code> <text>" to mspice-emu, the
 * emulator exits 1. Does not return when the bridge is active. */
void mspice_emu_fail(const struct mspice_emu_model *model, const char *code, const char *text);

#ifdef __cplusplus
}
#endif

#endif

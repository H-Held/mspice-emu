/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * ESP32 UART with the mspice-emu hooks (emu#021): subclass of the
 * Espressif ESP32 UART model (esp_soc.uart) for the esp32 machine, like
 * esp32s3_uart.c for the ESP32-S3. Reports TX bytes with the bit time of
 * UART_CLKDIV and the clock of UART_CONF0 TICK_REF_ALWAYS_ON (1: APB,
 * 0: REF_TICK 1 MHz), and takes RX bytes from mspice-emu. The ESP32 has
 * no receiver clock gate: no byte is dropped.
 */

#pragma once

#include <stdint.h>

#define TYPE_MSPICE_ESP32_UART "mspice.esp32.uart"

/* APB clock in Hz (40 MHz from XTAL after reset, 80 MHz with the PLL);
 * the esp32 machine calls it on every clock change. */
void mspice_esp32_uart_set_apb_hz(uint32_t hz);

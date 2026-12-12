/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */
/*
 * Test host for the bridge core (emu#006 R4, bridge/tests/abi.rs): plain C
 * instead of QEMU. One device model with ABI number FIXTURE_ABI registers
 * like a QEMU model at realize; with the right number it toggles pin 2
 * every 1000 ps of its own virtual time.
 *
 * With FIXTURE_INPUT (emu#023) it also takes the engine inputs and prints
 * each as "in <now> <pin|EN|START> <level>".
 *
 * With FIXTURE_WIFI (emu#025) it prints each Wi-Fi message as
 * "wrx <now> <len> <first byte>" and sends it back with the first byte
 * plus 1.
 *
 * With FIXTURE_UART (emu#040) it is a UART model instead of the pin
 * toggle: UART1 routed to TX GPIO3 and GPIO46, RX GPIO46; at 1000 ps it
 * sends 'A' on UART1 and 'B' on UART0 (not routed); at 2000 ps it moves
 * UART1 to TX GPIO4, RX none and sends 'C'; at 3000 ps it routes UART1 TX
 * to no pin and sends 'D'. Received bytes print as "rx <now> <uart> <byte>".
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

#ifdef FIXTURE_INPUT
static void fixture_input(void *opaque, unsigned pin, int level)
{
	(void)opaque;
	if (pin == MSPICE_EMU_PIN_EN)
		printf("in %llu EN %d\n", (unsigned long long)now, level);
	else if (pin == MSPICE_EMU_PIN_START)
		printf("in %llu START %d\n", (unsigned long long)now, level);
	else
		printf("in %llu %u %d\n", (unsigned long long)now, pin, level);
	fflush(stdout);
}
#endif

#ifdef FIXTURE_WIFI
static void fixture_wifi(void *opaque, const uint8_t *msg, size_t len)
{
	(void)opaque;
	static uint8_t back[MSPICE_EMU_WIFI_MAX];
	printf("wrx %llu %zu %u\n", (unsigned long long)now, len, msg[0]);
	fflush(stdout);
	memcpy(back, msg, len);
	back[0]++;
	mspice_emu_wifi_tx(&fixture, back, len);
}
#endif

#ifdef FIXTURE_UART
static void fixture_rx(void *opaque, uint8_t byte)
{
	printf("rx %llu %u %u\n", (unsigned long long)now, *(const unsigned *)opaque, byte);
	fflush(stdout);
}

static void fixture_uart(unsigned step)
{
	if (step == 1) {
		mspice_emu_uart_tx(&fixture, 1, 'A', 10, "8N1");
		mspice_emu_uart_tx(&fixture, 0, 'B', 10, "8N1");
	} else if (step == 2) {
		mspice_emu_uart_route(&fixture, 1, 1ull << 4, -1);
		mspice_emu_uart_tx(&fixture, 1, 'C', 10, "8N1");
	} else if (step == 3) {
		mspice_emu_uart_route(&fixture, 1, 0, -1);
		mspice_emu_uart_tx(&fixture, 1, 'D', 10, "8N1");
	}
}
#endif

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
#ifdef FIXTURE_INPUT
	if (mspice_emu_input_handler(&fixture, fixture_input, NULL) != 0)
		return 3;
#endif
#ifdef FIXTURE_WIFI
	if (mspice_emu_wifi_rx_handler(&fixture, fixture_wifi, NULL) != 0)
		return 4;
#endif
#ifdef FIXTURE_UART
	static const unsigned uart1 = 1;
	mspice_emu_uart_rx_handler(&fixture, 1, fixture_rx, (void *)&uart1);
	mspice_emu_uart_route(&fixture, 1, (1ull << 3) | (1ull << 46), 46);
#endif
	mspice_emu_core_start();
	for (;;) {
		uint64_t edge = now - now % 1000 + 1000;
		if (deadline <= edge) {
			now = deadline;
			deadline = MSPICE_EMU_NEVER;
			mspice_emu_core_timer();
		} else {
			now = edge;
#ifdef FIXTURE_UART
			(void)level;
			fixture_uart((unsigned)(now / 1000));
#else
			level = !level;
			mspice_emu_pin(&fixture, 2, level);
#endif
		}
	}
}

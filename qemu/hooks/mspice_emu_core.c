/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/* Bridge core, see mspice_emu_core.h. */

#include "mspice_emu.h"
#include "mspice_emu_core.h"

#include <ctype.h>
#include <inttypes.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define UARTS 4
/* emu#021: 1024, the ESP32 ROM banner alone is 325 bytes, sent faster than
 * the line (the QEMU UARTs have no TX FIFO back pressure). */
#define TX_QUEUE 1024
#define RX_QUEUE 4096
#define PIN_QUEUE 4096
#define UNMODELLED 1024
/* emu#025: Wi-Fi messages waiting for their time. */
#define WIFI_QUEUE 64
/* Longest command line: "wifi <ps> <hex of MSPICE_EMU_WIFI_MAX bytes>". */
#define LINE_MAX (2 * MSPICE_EMU_WIFI_MAX + 64)

struct tx {
	uint64_t start;
	uint64_t bit_ps;
	char format[4];
	uint8_t byte;
};

/* RX byte for <uart>, or with <by_pin> for whatever UART listens on GPIO
 * <uart> at its time (emu#040). */
struct rx {
	uint64_t time;
	unsigned uart;
	int by_pin;
	uint8_t byte;
};

/* 0: no mspice-emu object; the hooks do nothing (plain emulator use). */
static int active;
static struct mspice_emu_host host;
static uint64_t horizon = MSPICE_EMU_NEVER;

/* TX per UART: bytes wait for their start bit (line busy until busy_until). */
static struct tx tx_queue[UARTS][TX_QUEUE];
static size_t tx_count[UARTS];
static uint64_t busy_until[UARTS];

/* RX bytes from mspice-emu, sorted by time, equal times in arrival order. */
static struct rx rx_queue[RX_QUEUE];
static size_t rx_count;
static mspice_emu_rx_fn rx_handler[UARTS];
static void *rx_opaque[UARTS];

/* UART pins of the GPIO matrix (emu#040), set by mspice_emu_uart_route. */
#define RX_PINS 1024
static int routed[UARTS];
static uint64_t route_tx[UARTS];
static int route_rx[UARTS];
/* GPIOs whose dropped RX bytes were logged (EMU013, once per pin). */
static unsigned char rx_unheard[RX_PINS];

/* Pin inputs from mspice-emu (emu#023), sorted like rx_queue. */
struct pin_input {
	uint64_t time;
	unsigned pin;
	int level;
};

static struct pin_input pin_queue[PIN_QUEUE];
static size_t pin_count;
static mspice_emu_input_fn input_handler;
static void *input_opaque;
/* The first run enqueues MSPICE_EMU_PIN_START. */
static int started;

struct wifi_msg {
	uint64_t time;
	size_t len;
	uint8_t data[MSPICE_EMU_WIFI_MAX];
};

static struct wifi_msg wifi_queue[WIFI_QUEUE];
static size_t wifi_count;
static mspice_emu_wifi_fn wifi_handler;
static void *wifi_opaque;

static uint64_t unmodelled[UNMODELLED];
static size_t unmodelled_count;

#if defined(__GNUC__)
#define PRINTF_LIKE __attribute__((format(printf, 1, 2)))
#else
#define PRINTF_LIKE
#endif

static void say(const char *format, ...) PRINTF_LIKE;
static void fail(const char *format, ...) PRINTF_LIKE;

static void say(const char *format, ...)
{
	char line[256];
	va_list ap;
	va_start(ap, format);
	vsnprintf(line, sizeof line, format, ap);
	va_end(ap);
	host.write_line(host.ctx, line);
}

static void fail(const char *format, ...)
{
	char text[200];
	va_list ap;
	va_start(ap, format);
	vsnprintf(text, sizeof text, format, ap);
	va_end(ap);
	say("error %s", text);
	host.quit(host.ctx, 1);
}

static uint64_t next_wakeup(void)
{
	uint64_t next = horizon;
	for (unsigned uart = 0; uart < UARTS; uart++) {
		if (tx_count[uart] && tx_queue[uart][0].start < next)
			next = tx_queue[uart][0].start;
	}
	if (rx_count && rx_queue[0].time < next)
		next = rx_queue[0].time;
	if (pin_count && pin_queue[0].time < next)
		next = pin_queue[0].time;
	if (wifi_count && wifi_queue[0].time < next)
		next = wifi_queue[0].time;
	return next;
}

static void rearm(void)
{
	host.arm(host.ctx, next_wakeup());
}

static void add_rx(uint64_t time, unsigned uart, int by_pin, uint8_t byte)
{
	if (rx_count == RX_QUEUE)
		fail("EMU015 more than %d pending UART bytes", RX_QUEUE);
	size_t at = rx_count;
	while (at > 0 && rx_queue[at - 1].time > time) {
		rx_queue[at] = rx_queue[at - 1];
		at--;
	}
	rx_queue[at] = (struct rx){ .time = time, .uart = uart, .by_pin = by_pin, .byte = byte };
	rx_count++;
}

static void add_pin(uint64_t time, unsigned pin, int level)
{
	if (pin_count == PIN_QUEUE)
		fail("EMU015 more than %d pending pin inputs", PIN_QUEUE);
	size_t at = pin_count;
	while (at > 0 && pin_queue[at - 1].time > time) {
		pin_queue[at] = pin_queue[at - 1];
		at--;
	}
	pin_queue[at] = (struct pin_input){ .time = time, .pin = pin, .level = level };
	pin_count++;
}

/* "<hex>" into a new pending message at <time>; 0 on success. */
static int add_wifi(uint64_t time, const char *hex)
{
	size_t digits = strlen(hex);
	if (digits == 0 || digits % 2 || digits / 2 > MSPICE_EMU_WIFI_MAX)
		return -1;
	if (wifi_count == WIFI_QUEUE)
		fail("EMU015 more than %d pending Wi-Fi messages", WIFI_QUEUE);
	struct wifi_msg msg = { .time = time, .len = digits / 2 };
	for (size_t i = 0; i < msg.len; i++) {
		unsigned byte;
		char pair[3] = { hex[2 * i], hex[2 * i + 1], 0 };
		char *end;
		byte = (unsigned)strtoul(pair, &end, 16);
		if (*end || !isxdigit((unsigned char)pair[0]) || !isxdigit((unsigned char)pair[1]))
			return -1;
		msg.data[i] = (uint8_t)byte;
	}
	size_t at = wifi_count;
	while (at > 0 && wifi_queue[at - 1].time > time) {
		wifi_queue[at] = wifi_queue[at - 1];
		at--;
	}
	wifi_queue[at] = msg;
	wifi_count++;
	return 0;
}

/* "<n>" (GPIO number) or "EN"; 0 on success. */
static int parse_pin(const char *text, unsigned *pin)
{
	if (!strcmp(text, "EN")) {
		*pin = MSPICE_EMU_PIN_EN;
		return 0;
	}
	char *end;
	unsigned long n = strtoul(text, &end, 10);
	if (end == text || *end || n >= 1024)
		return -1;
	*pin = (unsigned)n;
	return 0;
}

/* Reads commands until a run with a horizon after now. */
static void wait_for_run(void)
{
	static char line[LINE_MAX];
	for (;;) {
		if (host.read_line(host.ctx, line, sizeof line) != 0)
			host.quit(host.ctx, 0);
		uint64_t ps;
		unsigned uart, byte, pin, level;
		char name[16];
		if (sscanf(line, "run %" SCNu64, &ps) == 1) {
			uint64_t now = host.now_ps(host.ctx);
			if (ps <= now) {
				say("stopped %" PRIu64 " horizon", now);
				continue;
			}
			if (!started) {
				/* After the inputs at time 0, which came before the first run. */
				started = 1;
				if (input_handler)
					add_pin(0, MSPICE_EMU_PIN_START, 1);
			}
			horizon = ps;
			rearm();
			return;
		} else if (sscanf(line, "input %" SCNu64 " %15s %u", &ps, name, &level) == 3 &&
			   level < 2 && parse_pin(name, &pin) == 0) {
			add_pin(ps, pin, (int)level);
		} else if (sscanf(line, "uart %" SCNu64 " %u %u", &ps, &uart, &byte) == 3 &&
			   uart < UARTS && byte < 256) {
			add_rx(ps, uart, 0, (uint8_t)byte);
		} else if (sscanf(line, "rx %" SCNu64 " %u %u", &ps, &pin, &byte) == 3 &&
			   pin < RX_PINS && byte < 256) {
			add_rx(ps, pin, 1, (uint8_t)byte);
		} else if (!strncmp(line, "wifi ", 5) && sscanf(line, "wifi %" SCNu64, &ps) == 1 &&
			   strchr(line + 5, ' ') && add_wifi(ps, strchr(line + 5, ' ') + 1) == 0) {
			/* added */
		} else if (sscanf(line, "discard %" SCNu64, &ps) == 1) {
			while (rx_count && rx_queue[rx_count - 1].time > ps)
				rx_count--;
			while (pin_count && pin_queue[pin_count - 1].time > ps)
				pin_count--;
			while (wifi_count && wifi_queue[wifi_count - 1].time > ps)
				wifi_count--;
		} else if (!strcmp(line, "quit")) {
			host.quit(host.ctx, 0);
		} else {
			fail("EMU015 unknown command '%.60s'", line);
		}
	}
}

/* emu#040: an RX byte on GPIO <pin> reaches every UART that listens on it
 * now; none: EMU013 once per pin. */
static void deliver_by_pin(unsigned pin, uint8_t byte)
{
	int heard = 0;
	for (unsigned uart = 0; uart < UARTS; uart++) {
		if (!routed[uart] || route_rx[uart] != (int)pin)
			continue;
		heard = 1;
		if (rx_handler[uart])
			rx_handler[uart](rx_opaque[uart], byte);
		else
			say("log EMU013 UART RX byte 0x%02x dropped, no receiver on UART%u", byte, uart);
	}
	if (!heard && !rx_unheard[pin]) {
		rx_unheard[pin] = 1;
		say("log EMU013 UART RX bytes on GPIO%u dropped, no UART listens on this pin", pin);
	}
}

/* After an output line: stop at <time> and wait for the next run. */
static void stop_event(uint64_t time)
{
	say("stopped %" PRIu64 " event", time);
	horizon = MSPICE_EMU_NEVER;
	wait_for_run();
}

void mspice_emu_core_init(const struct mspice_emu_host *h)
{
	host = *h;
	active = 1;
}

void mspice_emu_core_start(void)
{
	say("ready");
	wait_for_run();
}

void mspice_emu_core_timer(void)
{
	for (;;) {
		uint64_t now = host.now_ps(host.ctx);
		/* Outputs first, then inputs, then the horizon (an output at the
		 * horizon is reported before "stopped ... horizon"). */
		unsigned first = UARTS;
		for (unsigned uart = 0; uart < UARTS; uart++) {
			if (tx_count[uart] && tx_queue[uart][0].start <= now &&
			    (first == UARTS || tx_queue[uart][0].start < tx_queue[first][0].start))
				first = uart;
		}
		if (first < UARTS) {
			struct tx tx = tx_queue[first][0];
			memmove(&tx_queue[first][0], &tx_queue[first][1],
				--tx_count[first] * sizeof tx_queue[first][0]);
			if (!routed[first]) {
				say("uart %" PRIu64 " %u %" PRIu64 " %s %u", tx.start, first, tx.bit_ps,
				    tx.format, tx.byte);
			} else if (route_tx[first]) {
				/* emu#040: the pins of the route at the start bit. */
				char pins[200] = "";
				size_t used = 0;
				for (unsigned pin = 0; pin < 64; pin++) {
					if ((route_tx[first] >> pin) & 1)
						used += (size_t)snprintf(pins + used, sizeof pins - used,
									 used ? ",%u" : "%u", pin);
				}
				say("uart %" PRIu64 " %u %" PRIu64 " %s %u %s", tx.start, first, tx.bit_ps,
				    tx.format, tx.byte, pins);
			} else {
				/* Routed to no pin: the byte leaves the chip nowhere. */
				continue;
			}
			stop_event(tx.start);
			continue;
		}
		/* Pin inputs before UART bytes of the same time. */
		if (pin_count && pin_queue[0].time <= now &&
		    !(rx_count && rx_queue[0].time < pin_queue[0].time)) {
			struct pin_input in = pin_queue[0];
			memmove(&pin_queue[0], &pin_queue[1], --pin_count * sizeof pin_queue[0]);
			if (input_handler)
				input_handler(input_opaque, in.pin, in.level);
			continue;
		}
		if (rx_count && rx_queue[0].time <= now) {
			struct rx rx = rx_queue[0];
			memmove(&rx_queue[0], &rx_queue[1], --rx_count * sizeof rx_queue[0]);
			if (rx.by_pin) {
				deliver_by_pin(rx.uart, rx.byte);
				continue;
			}
			if (rx_handler[rx.uart])
				rx_handler[rx.uart](rx_opaque[rx.uart], rx.byte);
			else
				say("log EMU013 UART RX byte 0x%02x dropped, no receiver on UART%u", rx.byte,
				    rx.uart);
			continue;
		}
		/* Wi-Fi messages after pins and UART bytes of the same time. */
		if (wifi_count && wifi_queue[0].time <= now &&
		    !(rx_count && rx_queue[0].time <= wifi_queue[0].time) &&
		    !(pin_count && pin_queue[0].time <= wifi_queue[0].time)) {
			static struct wifi_msg msg;
			msg = wifi_queue[0];
			memmove(&wifi_queue[0], &wifi_queue[1], --wifi_count * sizeof wifi_queue[0]);
			if (wifi_handler)
				wifi_handler(wifi_opaque, msg.data, msg.len);
			continue;
		}
		if (horizon <= now) {
			say("stopped %" PRIu64 " horizon", horizon);
			horizon = MSPICE_EMU_NEVER;
			wait_for_run();
			continue;
		}
		break;
	}
	rearm();
}

/* ------------------------------------------------------------ mspice_emu.h */

int mspice_emu_register(const struct mspice_emu_model *model)
{
	if (!model || model->abi != MSPICE_EMU_ABI) {
		if (!active)
			return -1;
		fail("EMU016 ABI version mismatch: device model %d, bridge %d", model ? model->abi : 0,
		     MSPICE_EMU_ABI);
		return -1;
	}
	return 0;
}

void mspice_emu_pin(const struct mspice_emu_model *model, unsigned pin, int level)
{
	(void)model;
	if (!active)
		return;
	uint64_t now = host.now_ps(host.ctx);
	say("edge %" PRIu64 " %u %d", now, pin, level ? 1 : 0);
	stop_event(now);
}

void mspice_emu_pwm(const struct mspice_emu_model *model, const char *channel, unsigned pin,
		    uint64_t period_ps, uint64_t high_ps, int active_high)
{
	(void)model;
	if (!active)
		return;
	uint64_t now = host.now_ps(host.ctx);
	if (period_ps == 0 || high_ps > period_ps)
		fail("EMU015 PWM %s: period %" PRIu64 " ps, high %" PRIu64 " ps", channel, period_ps,
		     high_ps);
	say("pwm %" PRIu64 " %s %u %" PRIu64 " %" PRIu64 " %d", now, channel, pin, period_ps, high_ps,
	    active_high ? 1 : 0);
	stop_event(now);
}

/* Bits per frame of a format like "8N1": start, data, parity, stop. */
static unsigned frame_bits(const char *format)
{
	unsigned data = (unsigned)(format[0] - '0');
	unsigned parity = format[1] == 'N' ? 0 : 1;
	unsigned stop = (unsigned)(format[2] - '0');
	return 1 + data + parity + stop;
}

void mspice_emu_uart_tx(const struct mspice_emu_model *model, unsigned uart, uint8_t byte,
			uint64_t bit_ps, const char *format)
{
	(void)model;
	if (!active)
		return;
	if (uart >= UARTS)
		return;
	if (tx_count[uart] == TX_QUEUE)
		fail("EMU015 UART%u: more than %d bytes wait for the line", uart, TX_QUEUE);
	uint64_t now = host.now_ps(host.ctx);
	uint64_t start = busy_until[uart] > now ? busy_until[uart] : now;
	struct tx *tx = &tx_queue[uart][tx_count[uart]++];
	tx->start = start;
	tx->bit_ps = bit_ps;
	snprintf(tx->format, sizeof tx->format, "%.3s", format);
	tx->byte = byte;
	busy_until[uart] = start + frame_bits(tx->format) * bit_ps;
	/* A byte that starts now is reported at once; later ones by the timer. */
	if (start == now)
		mspice_emu_core_timer();
	else
		rearm();
}

void mspice_emu_uart_rx_handler(const struct mspice_emu_model *model, unsigned uart,
				mspice_emu_rx_fn handler, void *opaque)
{
	(void)model;
	if (uart < UARTS) {
		rx_handler[uart] = handler;
		rx_opaque[uart] = opaque;
	}
}

void mspice_emu_uart_route(const struct mspice_emu_model *model, unsigned uart,
			   uint64_t tx_pins, int rx_pin)
{
	(void)model;
	/* Kept also before the bridge starts: the GPIO model reports the
	 * routes of its reset, which may come first. */
	if (uart >= UARTS)
		return;
	routed[uart] = 1;
	route_tx[uart] = tx_pins;
	route_rx[uart] = rx_pin;
}

void mspice_emu_uart_dropped(const struct mspice_emu_model *model, unsigned uart, uint8_t byte)
{
	(void)model;
	(void)uart;
	if (active)
		say("log EMU013 UART RX byte 0x%02x dropped, receiver disabled", byte);
}

void mspice_emu_unmodelled_write(const struct mspice_emu_model *model, uint64_t addr)
{
	(void)model;
	if (!active)
		return;
	for (size_t i = 0; i < unmodelled_count; i++) {
		if (unmodelled[i] == addr)
			return;
	}
	if (unmodelled_count < UNMODELLED)
		unmodelled[unmodelled_count++] = addr;
	say("log EMU017 write to unmodelled register 0x%08" PRIx64 " ignored", addr);
}

int mspice_emu_input_handler(const struct mspice_emu_model *model, mspice_emu_input_fn handler,
			     void *opaque)
{
	(void)model;
	if (!active)
		return -1;
	input_handler = handler;
	input_opaque = opaque;
	return 0;
}

void mspice_emu_fail(const struct mspice_emu_model *model, const char *code, const char *text)
{
	(void)model;
	if (active)
		fail("%s %s", code, text);
}

void mspice_emu_wifi_tx(const struct mspice_emu_model *model, const uint8_t *msg, size_t len)
{
	(void)model;
	if (!active)
		return;
	if (len == 0 || len > MSPICE_EMU_WIFI_MAX)
		fail("EMU015 Wi-Fi message of %zu bytes (1 to %d)", len, MSPICE_EMU_WIFI_MAX);
	static char line[LINE_MAX];
	static const char hex[] = "0123456789abcdef";
	uint64_t now = host.now_ps(host.ctx);
	int at = snprintf(line, sizeof line, "wifi %" PRIu64 " ", now);
	for (size_t i = 0; i < len; i++) {
		line[at++] = hex[msg[i] >> 4];
		line[at++] = hex[msg[i] & 15];
	}
	line[at] = 0;
	host.write_line(host.ctx, line);
	stop_event(now);
}

int mspice_emu_wifi_rx_handler(const struct mspice_emu_model *model, mspice_emu_wifi_fn handler,
			       void *opaque)
{
	(void)model;
	if (!active)
		return -1;
	wifi_handler = handler;
	wifi_opaque = opaque;
	return 0;
}

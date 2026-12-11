// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright 2026 The MSpice Authors
//
// mspice-emu-simavr: runs ATmega328P firmware in simavr for mspice-emu.
//
// Usage: mspice-emu-simavr <firmware.hex|firmware.elf>
//
// mspice-emu starts this program as a child process. The protocol endpoint
// (framing, encodings, states, timeouts) stays in mspice-emu; this program
// gets the protocol messages that concern the emulator as text lines on
// stdin and answers on stdout. All times are CPU cycles (16 MHz, 1 cycle =
// 62500 ps); mspice-emu converts them.
//
//   stdin                         meaning
//   adc <channel>...              ADC channels with a mapped node (once)
//   uart <cycle> <byte>           byte from the engine for RXD0 (pending)
//   pin <cycle> <pin> <0|1>       input level from the engine (pending)
//   run <cycle>                   advance until <cycle> or the first output
//   value <millivolts>            answer to the open sample
//   discard <cycle>               drop pending inputs after <cycle>
//   quit                          end
//
//   stdout                        meaning
//   ready                         firmware loaded
//   edge <cycle> <pin> <0|1>      output pin change
//   uart <cycle> <pin> <cpb> <format> <b>
//                                 byte sent by USART0: start bit at cycle,
//                                 <cpb> cycles per bit, format like 8N1
//   sample <cycle> <pin>          ADC conversion, waits for `value`
//   power <cycle> cpu <state> <hz>
//                                 CPU power state change (emu#028): the
//                                 sleep mode of SMCR at SLEEP (hz 0),
//                                 `active` (hz 16000000) on wake-up
//   stopped <cycle> <event|horizon>
//   log <code> <text>             one log line for stderr
//   error <code> <text>           fatal, the program exits with 1
//
// Time is the simavr cycle counter only (no wall clock): two runs give the
// same lines.

#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <gelf.h>
#include <inttypes.h>
#include <libelf.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include "avr_adc.h"
#include "avr_ioport.h"
#include "avr_uart.h"
#include "sim_avr.h"
#include "sim_elf.h"
#include "sim_hex.h"

#define MCU "atmega328p"
#define FREQUENCY 16000000
#define AVCC_MV 5000

// Data space addresses of the ATmega328P (datasheet, register summary).
#define DDRB 0x24
#define DDRC 0x27
#define DDRD 0x2A
#define UCSR0B 0xC1
#define UCSR0C 0xC2
#define UBRR0L 0xC4
#define UBRR0H 0xC5
#define UCSR0A 0xC0
#define RXEN0 4
#define U2X0 1
#define SMCR 0x53

static avr_t *avr;
static const char *firmware_path;

// ---------------------------------------------------------------- line protocol

static void say(const char *format, ...)
{
	va_list ap;
	va_start(ap, format);
	vfprintf(stdout, format, ap);
	va_end(ap);
	fputc('\n', stdout);
	fflush(stdout);
}

// Next command line from stdin without line end; 0 at end of input.
static int read_line(char *line, size_t size)
{
	if (!fgets(line, (int)size, stdin))
		return 0;
	line[strcspn(line, "\r\n")] = 0;
	return 1;
}

static void fatal(const char *code, const char *format, ...)
{
	char text[512];
	va_list ap;
	va_start(ap, format);
	vsnprintf(text, sizeof text, format, ap);
	va_end(ap);
	say("error %s %s", code, text);
	exit(1);
}

// simavr messages go to stderr, never to the line protocol on stdout.
static void quiet_logger(avr_t *a, const int level, const char *format, va_list ap)
{
	(void)a;
	// Overrun: EMU033 on the line protocol instead (emu#042).
	if (strstr(format, "RX buffer overrun"))
		return;
	if (level <= LOG_ERROR)
		vfprintf(stderr, format, ap);
}

// ---------------------------------------------------------------- events

enum kind { EV_EDGE, EV_UART, EV_POWER };

struct event {
	uint64_t cycle;
	enum kind kind;
	char pin[4];
	int level;
	unsigned cycles_per_bit;
	char format[4];
	unsigned byte;
	const char *state; // EV_POWER
	unsigned hz;       // EV_POWER, 0: no clock
};

#define MAX_EVENTS 4096
static struct event events[MAX_EVENTS];
static int n_events;

static void push_event(struct event e)
{
	if (n_events == MAX_EVENTS)
		fatal("EMU015", "too many output events in one step");
	// Keep the list sorted by cycle (stable for equal cycles).
	int i = n_events;
	while (i > 0 && events[i - 1].cycle > e.cycle) {
		events[i] = events[i - 1];
		i--;
	}
	events[i] = e;
	n_events++;
}

// ---------------------------------------------------------------- power

// emu#028: the CPU state as reported last (0 active, 1 asleep).
static int asleep;

static void push_power(uint64_t cycle, const char *state, unsigned hz)
{
	struct event e = {.cycle = cycle, .kind = EV_POWER, .state = state, .hz = hz};
	push_event(e);
}

// Sleep mode bits SM2..0 of SMCR (datasheet 10.11.1). simavr sleeps on
// SLEEP whatever SE says, and keeps every peripheral running.
static const char *sleep_state(void)
{
	static const char *const modes[8] = {
		"idle",    "adc_noise_reduction", "power_down", "power_save",
		"sleep_4", "sleep_5",             "standby",    "extended_standby",
	};
	return modes[(avr->data[SMCR] >> 1) & 7];
}

// Deterministic sleep: simavr's default sleep waits for the wall clock and
// then adds one cycle. Here it does not wait, and it takes the extra cycle
// back so the CPU wakes exactly at the cycle of the next timer.
//
// The first call after SLEEP reports the sleep state at the SLEEP cycle and
// does not sleep at all (simavr adds 1 + how_long afterwards): the run stops
// at that event, before time moves on, so inputs after it still come in
// time. The next call sleeps.
static void exact_sleep(avr_t *a, avr_cycle_count_t how_long)
{
	if (!asleep) {
		asleep = 1;
		push_power(a->cycle - 1, sleep_state(), 0);
		a->cycle -= 1 + how_long;
		return;
	}
	if (how_long > 0)
		a->cycle -= 1;
}

// ---------------------------------------------------------------- pins

struct pin {
	char name[4];
	char port;
	int bit;
	int ddr;
	int level;
};

static struct pin pins[] = {
	{"PB0", 'B', 0, DDRB, 0}, {"PB1", 'B', 1, DDRB, 0}, {"PB2", 'B', 2, DDRB, 0},
	{"PB3", 'B', 3, DDRB, 0}, {"PB4", 'B', 4, DDRB, 0}, {"PB5", 'B', 5, DDRB, 0},
	{"PC0", 'C', 0, DDRC, 0}, {"PC1", 'C', 1, DDRC, 0}, {"PC2", 'C', 2, DDRC, 0},
	{"PC3", 'C', 3, DDRC, 0}, {"PC4", 'C', 4, DDRC, 0}, {"PC5", 'C', 5, DDRC, 0},
	{"PD0", 'D', 0, DDRD, 0}, {"PD1", 'D', 1, DDRD, 0}, {"PD2", 'D', 2, DDRD, 0},
	{"PD3", 'D', 3, DDRD, 0}, {"PD4", 'D', 4, DDRD, 0}, {"PD5", 'D', 5, DDRD, 0},
	{"PD6", 'D', 6, DDRD, 0}, {"PD7", 'D', 7, DDRD, 0},
};
#define N_PINS (int)(sizeof pins / sizeof pins[0])

static void pin_changed(struct avr_irq_t *irq, uint32_t value, void *param)
{
	(void)irq;
	struct pin *p = param;
	int level = value & 1;
	// Only a driven pin (DDR bit set) is an output.
	if (!(avr->data[p->ddr] & (1 << p->bit)))
		return;
	if (level == p->level)
		return;
	p->level = level;
	struct event e = {.cycle = avr->cycle, .kind = EV_EDGE, .level = level};
	memcpy(e.pin, p->name, sizeof e.pin);
	push_event(e);
}

// ---------------------------------------------------------------- UART

static uint64_t tx_free; // first cycle the transmitter is free again

static unsigned uart_cycles_per_bit(void)
{
	unsigned ubrr = avr->data[UBRR0L] | ((avr->data[UBRR0H] & 0x0f) << 8);
	unsigned per_bit = (ubrr + 1) * 8;
	if (!(avr->data[UCSR0A] & (1 << U2X0)))
		per_bit *= 2;
	return per_bit;
}

// Frame settings in UCSR0C: data bits 5 to 8, parity mode UPM0 (0 none,
// 1 reserved, taken as none, 2 even, 3 odd), stop bits 1 or 2.
struct uart_frame {
	unsigned data;
	unsigned upm;
	unsigned stop;
};

static struct uart_frame uart_frame(void)
{
	uint8_t c = avr->data[UCSR0C];
	return (struct uart_frame){
		.data = 5 + ((c >> 1) & 3),
		.upm = (c >> 4) & 3,
		.stop = (c & (1 << 3)) ? 2 : 1,
	};
}

static void uart_format(struct uart_frame f, char out[4])
{
	out[0] = (char)('0' + f.data);
	out[1] = f.upm == 2 ? 'E' : f.upm == 3 ? 'O' : 'N';
	out[2] = (char)('0' + f.stop);
	out[3] = 0;
}

static unsigned uart_bits_per_frame(struct uart_frame f)
{
	// Reserved UPM0 = 01 is no parity, as in uart_format (emu#031).
	unsigned parity = f.upm >= 2 ? 1 : 0;
	return 1 + f.data + parity + f.stop;
}

// simavr 1.7 counts a parity bit in every frame (avr_uart_baud_write:
// 1 + data + 1 + stop bits), so with parity `N` its receiver and transmitter
// are one bit per byte slow. Back-to-back input then fills its RX FIFO and
// bytes are lost (emu#042). The bridge sets simavr's frame time to the real
// one before each input and each output byte; simavr recomputes it only when
// the firmware writes UBRR0L.
// Accessors of simavr's RX FIFO type (declared in avr_uart.h).
DEFINE_FIFO(uint16_t, uart_fifo);

static avr_uart_t *uart0(void)
{
	static avr_uart_t *found;
	for (avr_io_t *io = avr->io_port; io && !found; io = io->next)
		if (!strcmp(io->kind, "uart") && ((avr_uart_t *)io)->name == '0')
			found = (avr_uart_t *)io;
	return found;
}

static void uart_frame_time(void)
{
	avr_uart_t *u = uart0();
	if (u)
		u->cycles_per_byte = uart_cycles_per_bit() * uart_bits_per_frame(uart_frame());
}

static void uart_out(struct avr_irq_t *irq, uint32_t value, void *param)
{
	(void)irq;
	(void)param;
	uart_frame_time();
	unsigned per_bit = uart_cycles_per_bit();
	struct uart_frame f = uart_frame();
	uint64_t start = avr->cycle > tx_free ? avr->cycle : tx_free;
	tx_free = start + (uint64_t)per_bit * uart_bits_per_frame(f);
	struct event e = {.cycle = start, .kind = EV_UART, .cycles_per_bit = per_bit,
			  .byte = value & 0xff};
	uart_format(f, e.format);
	memcpy(e.pin, "PD1", sizeof e.pin);
	push_event(e);
}

// Pending inputs from the engine. simavr 1.7 has only MAX_CYCLE_TIMERS (64)
// timer slots, shared with the firmware's peripherals; one timer per input
// would lose inputs and stall the peripherals when the pool is full (emu#030).
// So each kind keeps its own queue sorted by cycle and holds at most one
// simavr timer, armed for the earliest entry.

struct input {
	uint64_t cycle; // cycle of the engine (for `discard`)
	uint64_t when;  // cycle it is applied: cycle, or the add cycle if in the past
	int pin;        // index in pins[] (levels only)
	unsigned value; // byte or level
};

#define MAX_INPUTS 4096

struct input_queue {
	struct input items[MAX_INPUTS];
	int n;
	int armed;           // our simavr timer is registered
	uint64_t armed_when; // ... for this cycle
	void (*apply)(const struct input *in);
	const char *full;    // EMU015 text when MAX_INPUTS are pending
};

static void apply_uart(const struct input *in)
{
	if (!(avr->data[UCSR0B] & (1 << RXEN0))) {
		say("log EMU013 UART RX byte 0x%02x dropped, receiver disabled", in->value);
		return;
	}
	uart_frame_time();
	// Full RX FIFO: simavr sets DOR and drops the byte (emu#042).
	avr_uart_t *u = uart0();
	if (u && uart_fifo_isfull(&u->input))
		say("log EMU033 UART RX byte 0x%02x lost, receiver overrun", in->value);
	avr_raise_irq(avr_io_getirq(avr, AVR_IOCTL_UART_GETIRQ('0'), UART_IRQ_INPUT), in->value);
}

static void apply_level(const struct input *in)
{
	struct pin *p = &pins[in->pin];
	avr_raise_irq(avr_io_getirq(avr, AVR_IOCTL_IOPORT_GETIRQ(p->port), p->bit), in->value);
}

static struct input_queue uart_queue = {.apply = apply_uart, .full = "too many pending UART bytes"};
static struct input_queue level_queue = {.apply = apply_level,
					 .full = "too many pending input levels"};

static avr_cycle_count_t input_due(avr_t *a, avr_cycle_count_t when, void *param);

// Registers the queue's timer for its first entry (cancels it when empty).
// Unchanged first entry: the timer stays as it is.
static void arm(struct input_queue *q)
{
	if (q->n == 0) {
		if (q->armed)
			avr_cycle_timer_cancel(avr, input_due, q);
		q->armed = 0;
		return;
	}
	uint64_t when = q->items[0].when;
	if (q->armed && q->armed_when == when)
		return;
	// simavr adds the current cycle to the delay. Inside input_due the
	// next entry may already be due (when < cycle): the unsigned delay
	// wraps and simavr's sum is `when` again, so the timer sits at its
	// cycle among the other due timers, as one timer per input did.
	avr_cycle_timer_register(avr, (avr_cycle_count_t)(when - avr->cycle), input_due, q);
	q->armed = 1;
	q->armed_when = when;
}

// Timer of a queue: applies every entry of the first cycle in arrival
// order, then arms the timer for the next one.
static avr_cycle_count_t input_due(avr_t *a, avr_cycle_count_t when, void *param)
{
	(void)a;
	(void)when;
	struct input_queue *q = param;
	q->armed = 0;
	if (q->n == 0)
		return 0;
	uint64_t at = q->items[0].when;
	int n = 0;
	while (n < q->n && q->items[n].when == at)
		q->apply(&q->items[n++]);
	memmove(q->items, q->items + n, (size_t)(q->n - n) * sizeof q->items[0]);
	q->n -= n;
	arm(q);
	return 0;
}

static void add_pending(struct input_queue *q, uint64_t cycle, int pin, unsigned value)
{
	if (q->n == MAX_INPUTS)
		fatal("EMU015", "%s", q->full);
	// An input in the past or now is applied at once (at the current cycle).
	struct input in = {.cycle = cycle, .when = cycle > avr->cycle ? cycle : avr->cycle,
			   .pin = pin, .value = value};
	// Sorted by `when`, stable: same cycle keeps the arrival order.
	int i = q->n;
	while (i > 0 && q->items[i - 1].when > in.when) {
		q->items[i] = q->items[i - 1];
		i--;
	}
	q->items[i] = in;
	q->n++;
	arm(q);
}

static void add_input(uint64_t cycle, unsigned byte)
{
	add_pending(&uart_queue, cycle, 0, byte);
}

static void add_level(uint64_t cycle, const char *name, int level)
{
	int index = -1;
	for (int i = 0; i < N_PINS; i++)
		if (!strcmp(pins[i].name, name)) {
			index = i;
			break;
		}
	if (index < 0)
		fatal("EMU015", "unknown pin '%s'", name);
	add_pending(&level_queue, cycle, index, (unsigned)level);
}

// Drops the entries after `after` (engine cycle); the rest keep their order.
static void discard_queue(struct input_queue *q, uint64_t after)
{
	int kept = 0;
	for (int i = 0; i < q->n; i++)
		if (q->items[i].cycle <= after)
			q->items[kept++] = q->items[i];
	q->n = kept;
	arm(q);
}

static void discard_inputs(uint64_t after)
{
	discard_queue(&uart_queue, after);
	discard_queue(&level_queue, after);
}

// ---------------------------------------------------------------- ADC

static int adc_mapped[8];

static void adc_trigger(struct avr_irq_t *irq, uint32_t value, void *param)
{
	(void)irq;
	(void)param;
	union {
		avr_adc_mux_t mux;
		uint32_t v;
	} e = {.v = value};
	if (e.mux.kind != ADC_MUX_SINGLE)
		return;
	unsigned channel = e.mux.src;
	if (channel > 5 || !adc_mapped[channel])
		fatal("EMU012", "ADC channel %u has no mapped node", channel);
	say("sample %" PRIu64 " PC%u", (uint64_t)avr->cycle, channel);
	char line[256];
	if (!read_line(line, sizeof line))
		exit(0);
	long millivolts;
	if (sscanf(line, "value %ld", &millivolts) != 1)
		fatal("EMU015", "expected 'value', got '%s'", line);
	if (millivolts < 0)
		millivolts = 0;
	avr_raise_irq(avr_io_getirq(avr, AVR_IOCTL_ADC_GETIRQ, ADC_IRQ_ADC0 + channel),
		      (uint32_t)millivolts);
}

// ---------------------------------------------------------------- firmware

// Device name of an avr-gcc ELF from the note `.note.gnu.avr.deviceinfo`.
// Empty when the note is missing.
// Returns 0, or -1 if the device name runs to the section end without NUL.
static int elf_device(const char *path, char *name, size_t size)
{
	int bad = 0;
	name[0] = 0;
	int fd = open(path, O_RDONLY);
	if (fd < 0)
		return 0;
	elf_version(EV_CURRENT);
	Elf *elf = elf_begin(fd, ELF_C_READ, NULL);
	size_t shstrndx;
	if (elf && elf_getshdrstrndx(elf, &shstrndx) == 0) {
		Elf_Scn *scn = NULL;
		while ((scn = elf_nextscn(elf, scn))) {
			GElf_Shdr shdr;
			gelf_getshdr(scn, &shdr);
			const char *sname = elf_strptr(elf, shstrndx, shdr.sh_name);
			if (!sname || strcmp(sname, ".note.gnu.avr.deviceinfo"))
				continue;
			Elf_Data *data = elf_getdata(scn, NULL);
			if (!data || data->d_size < 12)
				break;
			const uint8_t *b = data->d_buf;
			uint32_t namesz, descsz;
			memcpy(&namesz, b, 4);
			memcpy(&descsz, b + 4, 4);
			size_t desc = 12 + ((namesz + 3) & ~3u);
			// Descriptor (avr-libc crt): 6 words flash/sram/eeprom
			// start and size, string table length, offset of the
			// device name in the string table, string table.
			if (desc + 32 > data->d_size || descsz < 32)
				break;
			uint32_t offset;
			memcpy(&offset, b + desc + 28, 4);
			size_t start = desc + 32 + (size_t)offset;
			if (start < data->d_size) {
				// Bounded by the section end: no read past d_buf.
				const char *text = (const char *)b + start;
				const char *end = memchr(text, 0, data->d_size - start);
				if (!end) {
					bad = -1;
					break;
				}
				snprintf(name, size, "%.*s", (int)(end - text), text);
				for (char *c = name; *c; c++)
					*c = (char)tolower((unsigned char)*c);
			}
			break;
		}
	}
	if (elf)
		elf_end(elf);
	close(fd);
	return bad;
}

static void not_valid(void)
{
	fatal("EMU011", "firmware '%s' not found or not a valid AVR image", firmware_path);
}

static void load_firmware(void)
{
	FILE *f = fopen(firmware_path, "rb");
	if (!f)
		not_valid();
	unsigned char magic[4] = {0};
	size_t got = fread(magic, 1, 4, f);
	fclose(f);
	if (got == 4 && !memcmp(magic, "\x7f" "ELF", 4)) {
		char device[64];
		if (elf_device(firmware_path, device, sizeof device))
			not_valid();
		if (device[0] && strcmp(device, MCU))
			fatal("EMU011", "firmware '%s' is not for " MCU, firmware_path);
		elf_firmware_t fw;
		memset(&fw, 0, sizeof fw);
		if (elf_read_firmware(firmware_path, &fw) != 0 || !fw.flash || !fw.flashsize)
			not_valid();
		if (fw.mmcu[0] && strcmp(fw.mmcu, MCU))
			fatal("EMU011", "firmware '%s' is not for " MCU, firmware_path);
		fw.frequency = FREQUENCY;
		avr_load_firmware(avr, &fw);
		return;
	}
	if (got < 1 || magic[0] != ':')
		not_valid();
	ihex_chunk_p chunks = NULL;
	int count = read_ihex_chunks(firmware_path, &chunks);
	if (count <= 0)
		not_valid();
	int flash = 0;
	for (int i = 0; i < count; i++) {
		// Flash only; other segments (EEPROM at 0x810000) are ignored.
		if (chunks[i].baseaddr < 0x810000 && chunks[i].size) {
			if (chunks[i].baseaddr + chunks[i].size > avr->flashend + 1u)
				not_valid();
			avr_loadcode(avr, chunks[i].data, chunks[i].size, chunks[i].baseaddr);
			flash = 1;
		}
	}
	free_ihex_chunks(chunks);
	if (!flash)
		not_valid();
}

// ---------------------------------------------------------------- run

static int stop_reached;

static avr_cycle_count_t stop_timer(avr_t *a, avr_cycle_count_t when, void *param)
{
	(void)a;
	(void)when;
	(void)param;
	stop_reached = 1;
	return 0;
}

// Reports every event at the first event cycle if it is <= until.
static int report_first(uint64_t until)
{
	if (n_events == 0 || events[0].cycle > until)
		return 0;
	uint64_t at = events[0].cycle;
	int n = 0;
	while (n < n_events && events[n].cycle == at) {
		struct event *e = &events[n];
		if (e->kind == EV_EDGE)
			say("edge %" PRIu64 " %s %d", e->cycle, e->pin, e->level);
		else if (e->kind == EV_POWER)
			say("power %" PRIu64 " cpu %s %u", e->cycle, e->state, e->hz);
		else
			say("uart %" PRIu64 " %s %u %s %u", e->cycle, e->pin, e->cycles_per_bit,
			    e->format, e->byte);
		n++;
	}
	memmove(events, events + n, (size_t)(n_events - n) * sizeof events[0]);
	n_events -= n;
	say("stopped %" PRIu64 " event", at);
	return 1;
}

static void run(uint64_t until)
{
	if (report_first(until))
		return;
	if (avr->cycle < until) {
		stop_reached = 0;
		avr_cycle_timer_register(avr, until - avr->cycle, stop_timer, NULL);
		// Stop when an event is due (start bit of a queued UART byte may
		// lie in the future) or the horizon is reached.
		while (avr->cycle < until && !(n_events && events[0].cycle <= avr->cycle)) {
			uint64_t before = avr->cycle;
			int state = avr_run(avr);
			if (asleep && state == cpu_Running) {
				// An interrupt of a timer at `before` woke the CPU.
				asleep = 0;
				push_power(before, "active", FREQUENCY);
			}
			if (state == cpu_Done && !asleep) {
				// SLEEP with interrupts off: asleep for good.
				asleep = 1;
				push_power(before, sleep_state(), 0);
			}
			if (state == cpu_Done || state == cpu_Crashed) {
				// Sleep with interrupts off or a crash: the CPU stays
				// halted, time still advances to the horizon.
				avr->cycle = until;
				break;
			}
		}
		avr_cycle_timer_cancel(avr, stop_timer, NULL);
	}
	if (report_first(until))
		return;
	say("stopped %" PRIu64 " horizon", until);
}

// ---------------------------------------------------------------- main

int main(int argc, char **argv)
{
	if (argc != 2) {
		fprintf(stderr, "usage: mspice-emu-simavr <firmware.hex|firmware.elf>\n");
		return 2;
	}
	firmware_path = argv[1];
	avr_global_logger_set(quiet_logger);
	avr = avr_make_mcu_by_name(MCU);
	if (!avr)
		fatal("EMU009", "simavr has no core '" MCU "'");
	avr_init(avr);
	avr->frequency = FREQUENCY;
	avr->vcc = AVCC_MV;
	avr->avcc = AVCC_MV;
	avr->aref = AVCC_MV;
	avr->sleep = exact_sleep;
	avr->log = LOG_ERROR;
	load_firmware();
	avr->frequency = FREQUENCY;

	for (int i = 0; i < N_PINS; i++) {
		char port = pins[i].port;
		avr_irq_register_notify(avr_io_getirq(avr, AVR_IOCTL_IOPORT_GETIRQ(port), pins[i].bit),
					pin_changed, &pins[i]);
	}
	// No console copy of UART lines (stdout is the line protocol) and no
	// host sleep while the firmware polls the UART status.
	uint32_t flags = 0;
	avr_ioctl(avr, AVR_IOCTL_UART_GET_FLAGS('0'), &flags);
	flags &= ~(uint32_t)(AVR_UART_FLAG_STDIO | AVR_UART_FLAG_POLL_SLEEP);
	avr_ioctl(avr, AVR_IOCTL_UART_SET_FLAGS('0'), &flags);
	avr_irq_register_notify(avr_io_getirq(avr, AVR_IOCTL_UART_GETIRQ('0'), UART_IRQ_OUTPUT),
				uart_out, NULL);
	avr_irq_register_notify(avr_io_getirq(avr, AVR_IOCTL_ADC_GETIRQ, ADC_IRQ_OUT_TRIGGER),
				adc_trigger, NULL);
	say("ready");

	char line[256];
	while (read_line(line, sizeof line)) {
		uint64_t cycle;
		unsigned value;
		char name[4];
		if (sscanf(line, "run %" SCNu64, &cycle) == 1) {
			run(cycle);
		} else if (sscanf(line, "uart %" SCNu64 " %u", &cycle, &value) == 2) {
			add_input(cycle, value & 0xff);
		} else if (sscanf(line, "pin %" SCNu64 " %3s %u", &cycle, name, &value) == 3) {
			add_level(cycle, name, value ? 1 : 0);
		} else if (sscanf(line, "discard %" SCNu64, &cycle) == 1) {
			discard_inputs(cycle);
		} else if (!strncmp(line, "adc", 3)) {
			char *p = line + 3;
			char *end;
			for (;;) {
				long ch = strtol(p, &end, 10);
				if (end == p)
					break;
				if (ch >= 0 && ch < 8)
					adc_mapped[ch] = 1;
				p = end;
			}
		} else if (!strcmp(line, "quit")) {
			break;
		} else {
			fatal("EMU015", "unknown command '%s'", line);
		}
	}
	return 0;
}

// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// mspice-emu driver for a Verilated RTL design (emu#008). Built per design
// by bridge/src/rtl.rs with `verilator --cc --exe --build --prefix Vtop`,
// together with the generated port table `mspice_ports.h`. Linked with the
// Verilator runtime (used under its Artistic-2.0 option).
//
// Line protocol of bridge/src/line_child.rs on stdout/stdin, times in ps:
//
//   to mspice-emu:   ready | edge <ps> <port> <0|1> | stopped <ps>
//                    <event|horizon> | error <code> <text>
//   from mspice-emu: run <ps> | pin <ps> <port> <0|1> | discard <ps> | quit
//
// Time: the driver owns the clock. The clock port is 1 at 0 ps and toggles
// every `half` ps (argv[1]): falling edges at odd, rising edges at even
// multiples of `half`, so rising edge n (n >= 1) is at n * 2 * half. Output
// edges carry the time of the clock edge that caused them (zero-delay RTL).
// An input takes effect at the next clock edge at or after its time, just
// before that edge. $display output goes to stderr (stdout carries the
// protocol); $finish ends the run with EMU026.

#include <cerrno>
#include <cstdarg>
#include <cinttypes>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <list>
#include <memory>
#include <string>
#include <unistd.h>

#include "Vtop.h"
#include "verilated.h"
#include "mspice_ports.h"

namespace {

struct Input {
	uint64_t time;
	int port;
	int level;
};

FILE *proto;

void say(const char *format, ...) __attribute__((format(printf, 1, 2)));

void say(const char *format, ...)
{
	va_list args;
	va_start(args, format);
	vfprintf(proto, format, args);
	va_end(args);
	fputc('\n', proto);
	fflush(proto);
}

[[noreturn]] void fail(const char *code, const std::string &text)
{
	say("error %s %s", code, text.c_str());
	exit(1);
}

int in_port(const char *name)
{
	for (int i = 0; i < MSPICE_N_IN; i++)
		if (strcmp(name, mspice_in_names[i]) == 0)
			return i;
	return -1;
}

uint64_t number(const char *text, const char *line)
{
	char *end;
	errno = 0;
	unsigned long long value = strtoull(text, &end, 10);
	if (errno != 0 || end == text || *end != '\0')
		fail("EMU015", std::string("bad line '") + line + "'");
	return value;
}

} // namespace

int main(int argc, char **argv)
{
	// The protocol keeps the real stdout; fd 1 becomes stderr, so that
	// $display and Verilator messages go to the log.
	int fd = dup(1);
	if (fd < 0 || dup2(2, 1) < 0 || !(proto = fdopen(fd, "w"))) {
		perror("mspice-rtl: stdout");
		return 1;
	}
	if (argc != 2) {
		say("error EMU015 usage: mspice-rtl <half period in ps>");
		return 1;
	}
	const uint64_t half = number(argv[1], argv[1]);
	if (half == 0)
		fail("EMU015", "half period 0");

	auto context = std::make_unique<VerilatedContext>();
	auto top = std::make_unique<Vtop>(context.get());
	int clock = 1;
	MSPICE_CLOCK(top) = clock;
	for (int i = 0; i < MSPICE_N_IN; i++)
		mspice_set_in(top.get(), i, 0);

	int levels[MSPICE_N_OUT > 0 ? MSPICE_N_OUT : 1] = {0};
	std::list<Input> pending;
	// Last clock edge done: index (edge k at k * half); -1: not even the
	// state at 0 ps evaluated yet.
	int64_t done = -1;

	say("ready");
	char line[256];
	while (fgets(line, sizeof line, stdin)) {
		line[strcspn(line, "\r\n")] = '\0';
		char word[16], a[32], b[64], c[8];
		int fields = sscanf(line, "%15s %31s %63s %7s", word, a, b, c);
		if (fields <= 0)
			continue;
		if (strcmp(word, "quit") == 0)
			return 0;
		if (strcmp(word, "pin") == 0 && fields == 4) {
			int port = in_port(b);
			if (port < 0)
				fail("EMU015", std::string("unknown input port '") + b + "'");
			pending.push_back({number(a, line), port, strcmp(c, "1") == 0});
			continue;
		}
		if (strcmp(word, "discard") == 0 && fields == 2) {
			uint64_t after = number(a, line);
			pending.remove_if([after](const Input &input) { return input.time > after; });
			continue;
		}
		if (strcmp(word, "run") != 0 || fields != 2)
			fail("EMU015", std::string("unknown command '") + line + "'");
		const uint64_t horizon = number(a, line);
		for (;;) {
			const uint64_t t = done < 0 ? 0 : (uint64_t)(done + 1) * half;
			if (done >= 0 && t > horizon) {
				say("stopped %" PRIu64 " horizon", horizon);
				break;
			}
			// Inputs due at this edge, in arrival order.
			for (auto it = pending.begin(); it != pending.end();) {
				if (it->time <= t) {
					mspice_set_in(top.get(), it->port, it->level);
					it = pending.erase(it);
				} else {
					++it;
				}
			}
			if (done >= 0) {
				clock = !clock;
				MSPICE_CLOCK(top) = clock;
			}
			top->eval();
			done++;
			if (context->gotFinish())
				fail("EMU026", "design called $finish at " + std::to_string(t) + " ps");
			bool changed = false;
			for (int i = 0; i < MSPICE_N_OUT; i++) {
				int level = mspice_get_out(top.get(), i);
				if (level != levels[i]) {
					levels[i] = level;
					changed = true;
					say("edge %" PRIu64 " %s %d", t, mspice_out_names[i], level);
				}
			}
			if (changed) {
				say("stopped %" PRIu64 " event", t);
				break;
			}
		}
	}
	top->final();
	return 0;
}

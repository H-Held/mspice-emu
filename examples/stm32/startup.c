// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Own startup code of the STM32 examples (emu#007 R7): vector table with
// the initial stack and the reset handler, .data copy, .bss clear, main().
// Other exceptions stop in a loop. SysTick calls systick_handler, which an
// example may define (emu#028, power.c). Symbols come from f4.ld / g0.ld.

#include <stdint.h>

extern uint32_t _estack, _sidata, _sdata, _edata, _sbss, _ebss;
int main(void);
void reset_handler(void);
void default_handler(void);
void systick_handler(void) __attribute__((weak, alias("default_handler")));

__attribute__((section(".vectors"), used))
const void *const vectors[16] = {
	&_estack,
	reset_handler,
	default_handler, // NMI
	default_handler, // HardFault
	[15] = systick_handler,
};

void reset_handler(void)
{
	uint32_t *src = &_sidata;
	for (uint32_t *dst = &_sdata; dst < &_edata;)
		*dst++ = *src++;
	for (uint32_t *dst = &_sbss; dst < &_ebss;)
		*dst++ = 0;
	main();
	for (;;)
		;
}

void default_handler(void)
{
	for (;;)
		;
}

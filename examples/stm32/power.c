// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Power states (emu#028): WFI until the SysTick interrupt after 1 ms
// (`sleep`), AHB prescaler 2 (core clock 8 MHz), then Stop mode (SLEEPDEEP,
// F4: PWR_CR.PDDS = 0, G0: PWR_CR1.LPMS = Stop 0) without a wake-up source.
// mspice-emu reports `cpu` `run` 16 MHz -> `sleep` -> `run` 16 MHz ->
// `run` 8 MHz -> `stop`. In the emulator the CPU keeps its speed.

#include "regs.h"

#define SCB_SCR REG(0xE000ED10u)
#define SCB_SCR_SLEEPDEEP (1u << 2)
#define SYST_CSR_TICKINT (1u << 1)
#define PWR_CR REG(0x40007000u)

#if defined(STM32F4)
#define RCC_CFGR REG(RCC_BASE + 0x08u)
#define RCC_CFGR_HPRE_DIV2 (8u << 4)
#define RCC_APB1ENR_PWREN (1u << 28)
#define PWR_ON() (RCC_APB1ENR |= RCC_APB1ENR_PWREN)
#define PWR_STOP (1u << 0) // LPDS, PDDS = 0: Stop mode
#else
#define RCC_CFGR REG(RCC_BASE + 0x08u)
#define RCC_CFGR_HPRE_DIV2 (8u << 8)
#define RCC_APBENR1_PWREN (1u << 28)
#define PWR_ON() (RCC_APBENR1 |= RCC_APBENR1_PWREN)
#define PWR_STOP 0u // LPMS = 000: Stop 0
#endif

void systick_handler(void)
{
	SYST_CSR = 0; // one tick only
}

int main(void)
{
	SYST_RVR = F_CPU / 1000u - 1u;
	SYST_CVR = 0;
	SYST_CSR = SYST_CSR_ENABLE | SYST_CSR_TICKINT | SYST_CSR_CLKSOURCE;
	__asm__ volatile("wfi");

	RCC_CFGR = RCC_CFGR_HPRE_DIV2;

	PWR_ON();
	PWR_CR = PWR_STOP;
	SCB_SCR = SCB_SCR_SLEEPDEEP;
	__asm__ volatile("wfi");
	for (;;)
		;
}

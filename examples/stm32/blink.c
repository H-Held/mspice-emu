// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// blink (emu#007 R2): TIM2 CH1 output compare toggle on PA5. Prescaler 15
// (1 MHz tick), ARR = CCR1 = 499999: PA5 toggles every 500 ms, first after
// 499999 ticks.

#include "regs.h"

int main(void)
{
	clocks_on();
	pin_mode(5, GPIO_MODE_AF, AF_TIM2);
	TIM_PSC(TIM2_BASE) = 15;
	TIM_ARR(TIM2_BASE) = 499999;
	TIM_CCR1(TIM2_BASE) = 499999;
	TIM_CCMR1(TIM2_BASE) = TIM_CCMR1_OC1M_TOGGLE;
	TIM_CCER(TIM2_BASE) = TIM_CCER_CC1E;
	TIM_EGR(TIM2_BASE) = TIM_EGR_UG;
	TIM_CR1(TIM2_BASE) = TIM_CR1_CEN;
	for (;;)
		__asm__ volatile("wfi");
}

// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// pwm (emu#007 R3): TIM3 CH1 PWM mode 1 on PA6. Prescaler 15 (1 MHz tick),
// ARR 999, CCR1 250: 1 kHz, 25 % duty, high first.

#include "regs.h"

int main(void)
{
	clocks_on();
	pin_mode(6, GPIO_MODE_AF, AF_TIM3);
	TIM_PSC(TIM3_BASE) = 15;
	TIM_ARR(TIM3_BASE) = 999;
	TIM_CCR1(TIM3_BASE) = 250;
	TIM_CCMR1(TIM3_BASE) = TIM_CCMR1_OC1M_PWM1 | TIM_CCMR1_OC1PE;
	TIM_CCER(TIM3_BASE) = TIM_CCER_CC1E;
	TIM_EGR(TIM3_BASE) = TIM_EGR_UG;
	TIM_CR1(TIM3_BASE) = TIM_CR1_ARPE | TIM_CR1_CEN;
	for (;;)
		__asm__ volatile("wfi");
}

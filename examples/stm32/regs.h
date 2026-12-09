// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// Own register definitions of the STM32 examples (emu#007 R7), written from
// the reference manuals: RM0090 (STM32F405/407, build with -DSTM32F4) and
// RM0444 (STM32G071, build with -DSTM32G0). Only what the examples use. No
// ST header, HAL or CMSIS file is used.
//
// Pins of the examples (same on both chips):
//   PA5  TIM2 CH1 (blink)        PA6  TIM3 CH1 (pwm)
//   PA0  ADC channel 0 (adc)     PA2  USART2 TX, PA3 USART2 RX
// Clock: HSI 16 MHz after reset, no PLL.

#ifndef MSPICE_STM32_REGS_H
#define MSPICE_STM32_REGS_H

#include <stdint.h>

#define REG(address) (*(volatile uint32_t *)(address))

#define F_CPU 16000000u

// SysTick (Arm v6-M/v7-M system control space)
#define SYST_CSR REG(0xE000E010u)
#define SYST_RVR REG(0xE000E014u)
#define SYST_CVR REG(0xE000E018u)
#define SYST_CSR_ENABLE (1u << 0)
#define SYST_CSR_CLKSOURCE (1u << 2)
#define SYST_CSR_COUNTFLAG (1u << 16)

// General purpose timers TIM2/TIM3 (same layout on both chips)
#define TIM2_BASE 0x40000000u
#define TIM3_BASE 0x40000400u
#define TIM_CR1(t) REG((t) + 0x00u)
#define TIM_EGR(t) REG((t) + 0x14u)
#define TIM_CCMR1(t) REG((t) + 0x18u)
#define TIM_CCER(t) REG((t) + 0x20u)
#define TIM_PSC(t) REG((t) + 0x28u)
#define TIM_ARR(t) REG((t) + 0x2Cu)
#define TIM_CCR1(t) REG((t) + 0x34u)
#define TIM_CR1_CEN (1u << 0)
#define TIM_CR1_ARPE (1u << 7)
#define TIM_EGR_UG (1u << 0)
#define TIM_CCMR1_OC1PE (1u << 3)
#define TIM_CCMR1_OC1M_TOGGLE (3u << 4)
#define TIM_CCMR1_OC1M_PWM1 (6u << 4)
#define TIM_CCER_CC1E (1u << 0)

// GPIO port A (same register layout on both chips)
#define GPIO_MODER(p) REG((p) + 0x00u)
#define GPIO_AFRL(p) REG((p) + 0x20u)
#define GPIO_MODE_AF 2u
#define GPIO_MODE_ANALOG 3u

#if defined(STM32F4)

#define RCC_BASE 0x40023800u
#define RCC_AHB1ENR REG(RCC_BASE + 0x30u)
#define RCC_APB1ENR REG(RCC_BASE + 0x40u)
#define RCC_APB2ENR REG(RCC_BASE + 0x44u)
#define GPIOA_BASE 0x40020000u

// Alternate functions (datasheet DS8626 table 9)
#define AF_TIM2 1u
#define AF_TIM3 2u
#define AF_USART2 7u

static inline void clocks_on(void)
{
	RCC_AHB1ENR |= 1u << 0;                         // GPIOAEN
	RCC_APB1ENR |= (1u << 0) | (1u << 1) | (1u << 17); // TIM2, TIM3, USART2
	RCC_APB2ENR |= 1u << 8;                         // ADC1EN
}

// USART2 (RM0090 30.6)
#define USART2_BASE 0x40004400u
#define USART_SR REG(USART2_BASE + 0x00u)
#define USART_DR REG(USART2_BASE + 0x04u)
#define USART_BRR REG(USART2_BASE + 0x08u)
#define USART_CR1 REG(USART2_BASE + 0x0Cu)
#define USART_CR1_UE (1u << 13)
#define USART_TXE (1u << 7)
#define USART_RXNE (1u << 5)
#define USART_TDR USART_DR
#define USART_RDR USART_DR
#define USART_FLAGS USART_SR

// ADC1 (RM0090 13.13)
#define ADC_BASE 0x40012000u
#define ADC_SR REG(ADC_BASE + 0x00u)
#define ADC_CR2 REG(ADC_BASE + 0x08u)
#define ADC_SQR3 REG(ADC_BASE + 0x34u)
#define ADC_DR REG(ADC_BASE + 0x4Cu)

static inline void adc_on(void)
{
	ADC_SQR3 = 0;           // channel 0 first in the sequence
	ADC_CR2 = 1u << 0;      // ADON
}

static inline unsigned adc_read(void)
{
	ADC_CR2 |= 1u << 30;    // SWSTART
	while (!(ADC_SR & (1u << 1))) // EOC
		;
	return ADC_DR;
}

#elif defined(STM32G0)

#define RCC_BASE 0x40021000u
#define RCC_IOPENR REG(RCC_BASE + 0x34u)
#define RCC_APBENR1 REG(RCC_BASE + 0x3Cu)
#define RCC_APBENR2 REG(RCC_BASE + 0x40u)
#define GPIOA_BASE 0x50000000u

// Alternate functions (datasheet DS12232 table 13)
#define AF_TIM2 2u
#define AF_TIM3 1u
#define AF_USART2 1u

static inline void clocks_on(void)
{
	RCC_IOPENR |= 1u << 0;                             // GPIOAEN
	RCC_APBENR1 |= (1u << 0) | (1u << 1) | (1u << 17); // TIM2, TIM3, USART2
	RCC_APBENR2 |= 1u << 20;                           // ADCEN
}

// USART2 (RM0444 33.8)
#define USART2_BASE 0x40004400u
#define USART_CR1 REG(USART2_BASE + 0x00u)
#define USART_BRR REG(USART2_BASE + 0x0Cu)
#define USART_FLAGS REG(USART2_BASE + 0x1Cu)
#define USART_RDR REG(USART2_BASE + 0x24u)
#define USART_TDR REG(USART2_BASE + 0x28u)
#define USART_CR1_UE (1u << 0)
#define USART_TXE (1u << 7)
#define USART_RXNE (1u << 5)

// ADC (RM0444 15.12)
#define ADC_BASE 0x40012400u
#define ADC_ISR REG(ADC_BASE + 0x00u)
#define ADC_CR REG(ADC_BASE + 0x08u)
#define ADC_CHSELR REG(ADC_BASE + 0x28u)
#define ADC_DR REG(ADC_BASE + 0x40u)

static inline void adc_on(void)
{
	ADC_CR = 1u << 28;              // ADVREGEN
	ADC_CR |= 1u << 31;             // ADCAL
	while (ADC_CR & (1u << 31))
		;
	ADC_CHSELR = 1u << 0;           // channel 0
	ADC_CR |= 1u << 0;              // ADEN
	while (!(ADC_ISR & (1u << 0)))  // ADRDY
		;
}

static inline unsigned adc_read(void)
{
	ADC_CR |= 1u << 2;              // ADSTART
	while (!(ADC_ISR & (1u << 2)))  // EOC
		;
	return ADC_DR;
}

#else
#error "build with -DSTM32F4 or -DSTM32G0"
#endif

#define USART_CR1_TE (1u << 3)
#define USART_CR1_RE (1u << 2)

static inline void pin_mode(unsigned pin, unsigned mode, unsigned af)
{
	GPIO_MODER(GPIOA_BASE) = (GPIO_MODER(GPIOA_BASE) & ~(3u << (2 * pin))) | (mode << (2 * pin));
	if (pin < 8)
		GPIO_AFRL(GPIOA_BASE) = (GPIO_AFRL(GPIOA_BASE) & ~(0xFu << (4 * pin))) | (af << (4 * pin));
}

// Busy wait with SysTick on the 16 MHz core clock.
static inline void delay_ms(unsigned ms)
{
	SYST_RVR = F_CPU / 1000u - 1u;
	SYST_CVR = 0;
	SYST_CSR = SYST_CSR_ENABLE | SYST_CSR_CLKSOURCE;
	while (ms--)
		while (!(SYST_CSR & SYST_CSR_COUNTFLAG))
			;
	SYST_CSR = 0;
}

// USART2, 9600 baud 8N1: BRR = 16 MHz / 9600 = 1667 (oversampling 16),
// bit time 1667 / 16 MHz = 104.1875 us.
static inline void uart_init(int receive)
{
	pin_mode(2, GPIO_MODE_AF, AF_USART2);
	pin_mode(3, GPIO_MODE_AF, AF_USART2);
	USART_BRR = 1667u;
	USART_CR1 = USART_CR1_UE | USART_CR1_TE | (receive ? USART_CR1_RE : 0u);
}

static inline void uart_put(unsigned char c)
{
	while (!(USART_FLAGS & USART_TXE))
		;
	USART_TDR = c;
}

static inline unsigned char uart_get(void)
{
	while (!(USART_FLAGS & USART_RXNE))
		;
	return (unsigned char)USART_RDR;
}

#endif

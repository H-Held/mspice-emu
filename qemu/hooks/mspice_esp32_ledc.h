/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * ESP32 LED PWM controller (LEDC), emu#021: high-speed and low-speed
 * groups, 8 channels and 4 timers each. Register layout: ESP-IDF
 * components/soc/esp32/register/soc/ledc_reg.h. Replaces the Espressif
 * model misc.esp32.ledc (duty as LED intensity only) in the esp32 machine.
 * Like esp32s3_ledc.c, the model computes the waveform of a channel; the
 * GPIO model asks for it through the GPIO matrix (signals
 * LEDC_HS_SIG_OUT0_IDX + n and LEDC_LS_SIG_OUT0_IDX + n) and reports it.
 */

#pragma once

#include "hw/sysbus.h"
#include "hw/gpio/esp32_gpio.h"

#define TYPE_MSPICE_ESP32_LEDC "mspice.esp32.ledc"
OBJECT_DECLARE_SIMPLE_TYPE(MspiceEsp32LedcState, MSPICE_ESP32_LEDC)

/* Groups: 0 high speed, 1 low speed */
#define MSPICE_ESP32_LEDC_GROUPS 2
#define MSPICE_ESP32_LEDC_CHANNELS 8
#define MSPICE_ESP32_LEDC_TIMERS 4
/* LEDC_HS_SIG_OUT0_IDX in ESP-IDF soc/gpio_sig_map.h; LS follows at +8 */
#define MSPICE_ESP32_LEDC_SIGNAL0 71

struct MspiceEsp32LedcState {
    SysBusDevice parent_obj;
    MemoryRegion iomem;
    Esp32GpioState *gpio;

    /* Registers as written, [group][channel or timer] */
    uint32_t ch_conf0[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS];
    uint32_t ch_hpoint[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS];
    uint32_t ch_duty[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS];
    uint32_t ch_conf1[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS];
    uint32_t timer_conf[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_TIMERS];
    uint32_t conf;
    uint32_t int_raw;
    uint32_t int_ena;

    /* Values in effect */
    uint32_t duty[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS];
    uint32_t timer_sel[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS];
    bool out_en[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS];
    uint32_t duty_res[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_TIMERS];
    uint32_t clk_div[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_TIMERS];
    bool tick_sel[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_TIMERS];
};

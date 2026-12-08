/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * ESP32-S3 LED PWM controller (LEDC), low-speed channels 0 to 7 and
 * timers 0 to 3 (emu#006 R6). Register layout: ESP-IDF
 * components/soc/esp32s3/register/soc/ledc_reg.h. The model computes the
 * waveform of a channel; the GPIO model asks for it through the GPIO
 * matrix (signals LEDC_LS_SIG_OUT0_IDX + n) and reports it.
 */

#pragma once

#include "hw/sysbus.h"
#include "hw/gpio/esp32_gpio.h"

#define TYPE_ESP32S3_LEDC "esp32s3.ledc"
OBJECT_DECLARE_SIMPLE_TYPE(ESP32S3LEDCState, ESP32S3_LEDC)

#define ESP32S3_LEDC_CHANNELS 8
#define ESP32S3_LEDC_TIMERS 4
/* LEDC_LS_SIG_OUT0_IDX in ESP-IDF soc/gpio_sig_map.h */
#define ESP32S3_LEDC_SIGNAL0 73

struct ESP32S3LEDCState {
    SysBusDevice parent_obj;
    MemoryRegion iomem;
    Esp32GpioState *gpio;

    /* Registers as written */
    uint32_t ch_conf0[ESP32S3_LEDC_CHANNELS];
    uint32_t ch_hpoint[ESP32S3_LEDC_CHANNELS];
    uint32_t ch_duty[ESP32S3_LEDC_CHANNELS];
    uint32_t ch_conf1[ESP32S3_LEDC_CHANNELS];
    uint32_t timer_conf[ESP32S3_LEDC_TIMERS];
    uint32_t conf;
    uint32_t int_raw;
    uint32_t int_ena;

    /* Values in effect (latched by PARA_UP) */
    uint32_t duty[ESP32S3_LEDC_CHANNELS];
    uint32_t timer_sel[ESP32S3_LEDC_CHANNELS];
    bool out_en[ESP32S3_LEDC_CHANNELS];
    uint32_t duty_res[ESP32S3_LEDC_TIMERS];
    uint32_t clk_div[ESP32S3_LEDC_TIMERS];
};

/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * ESP32-S3 LEDC model (emu#006), see esp32s3_ledc.h.
 *
 * Kept simple: a channel runs when its timer is neither in reset nor
 * paused, SIG_OUT_EN is set and PARA_UP latched the settings. Then the
 * output is a PWM of period 2^DUTY_RES * CLK_DIV / f_clk and high time
 * DUTY * CLK_DIV / f_clk (CLK_DIV: 10.8 fixed point, DUTY: integer part of
 * the 4 bit fraction register). Not modelled: HPOINT phase, duty fading
 * (CONF1), overflow counters, interrupts, timer counter values.
 */

#include "qemu/osdep.h"
#include "qemu/log.h"
#include "qapi/error.h"
#include "hw/qdev-properties.h"
#include "hw/misc/esp32s3_ledc.h"

#define A_CH(n)        (0x14 * (n))
#define A_TIMER(n)     (0xa0 + 8 * (n))
#define A_INT_RAW      0xc0
#define A_INT_ST       0xc4
#define A_INT_ENA      0xc8
#define A_INT_CLR      0xcc
#define A_CONF         0xd0
#define A_DATE         0xfc

#define CH_TIMER_SEL(v)  ((v) & 3)
#define CH_SIG_OUT_EN    (1u << 2)
#define CH_IDLE_LV       (1u << 3)
#define CH_PARA_UP       (1u << 4)
#define TM_DUTY_RES(v)   ((v) & 0xf)
#define TM_CLK_DIV(v)    (((v) >> 4) & 0x3ffff)
#define TM_PAUSE         (1u << 22)
#define TM_RST           (1u << 23)
#define TM_PARA_UP       (1u << 25)

static const char *const channel_names[ESP32S3_LEDC_CHANNELS] = {
    "ledc0", "ledc1", "ledc2", "ledc3", "ledc4", "ledc5", "ledc6", "ledc7",
};

/* Source clock in Hz (LEDC_CONF APB_CLK_SEL: 1 APB, 2 RC_FAST, 3 XTAL). */
static uint64_t clock_hz(ESP32S3LEDCState *s)
{
    switch (s->conf & 3) {
    case 2:
        return 17500000;
    case 3:
        return 40000000;
    default:
        return 80000000;
    }
}

/* ticks * clk_div / 256 / f in ps, rounded. */
static uint64_t ticks_ps(ESP32S3LEDCState *s, uint64_t ticks, uint32_t clk_div)
{
    unsigned __int128 n = (unsigned __int128)ticks * clk_div * 1000000000000ULL;
    unsigned __int128 d = (unsigned __int128)256 * clock_hz(s);
    return (uint64_t)((n + d / 2) / d);
}

static int ledc_signal_wave(void *opaque, unsigned signal, struct esp32_gpio_wave *wave)
{
    ESP32S3LEDCState *s = ESP32S3_LEDC(opaque);
    if (signal < ESP32S3_LEDC_SIGNAL0 || signal >= ESP32S3_LEDC_SIGNAL0 + ESP32S3_LEDC_CHANNELS) {
        return -1;
    }
    unsigned ch = signal - ESP32S3_LEDC_SIGNAL0;
    unsigned t = s->timer_sel[ch];
    uint32_t conf = s->timer_conf[t];
    bool running = s->out_en[ch] && !(conf & (TM_PAUSE | TM_RST)) &&
                   s->duty_res[t] > 0 && s->clk_div[t] > 0;
    memset(wave, 0, sizeof(*wave));
    if (!running) {
        wave->level = (s->ch_conf0[ch] & CH_IDLE_LV) ? 1 : 0;
        return 0;
    }
    uint64_t full = 1ull << s->duty_res[t];
    uint64_t duty = s->duty[ch] >> 4;
    if (duty > full) {
        duty = full;
    }
    wave->pwm = true;
    wave->channel = channel_names[ch];
    wave->period_ps = ticks_ps(s, full, s->clk_div[t]);
    wave->high_ps = ticks_ps(s, duty, s->clk_div[t]);
    wave->active_high = true;
    return 0;
}

static void refresh(ESP32S3LEDCState *s)
{
    if (s->gpio) {
        esp32_gpio_refresh(s->gpio);
    }
}

static uint64_t ledc_read(void *opaque, hwaddr addr, unsigned int size)
{
    ESP32S3LEDCState *s = ESP32S3_LEDC(opaque);
    if (addr < A_CH(ESP32S3_LEDC_CHANNELS)) {
        unsigned ch = addr / 0x14;
        switch (addr % 0x14) {
        case 0x0:
            return s->ch_conf0[ch] & ~CH_PARA_UP;
        case 0x4:
            return s->ch_hpoint[ch];
        case 0x8:
            return s->ch_duty[ch];
        case 0xc:
            return s->ch_conf1[ch];
        default:
            return s->duty[ch];
        }
    }
    if (addr >= A_TIMER(0) && addr < A_TIMER(ESP32S3_LEDC_TIMERS)) {
        unsigned t = (addr - A_TIMER(0)) / 8;
        return (addr & 4) ? 0 : (s->timer_conf[t] & ~TM_PARA_UP);
    }
    switch (addr) {
    case A_INT_RAW:
        return s->int_raw;
    case A_INT_ST:
        return s->int_raw & s->int_ena;
    case A_INT_ENA:
        return s->int_ena;
    case A_CONF:
        return s->conf;
    case A_DATE:
        return 0x19072601;
    default:
        return 0;
    }
}

static void ledc_write(void *opaque, hwaddr addr, uint64_t value, unsigned int size)
{
    ESP32S3LEDCState *s = ESP32S3_LEDC(opaque);
    uint32_t v = (uint32_t)value;
    if (addr < A_CH(ESP32S3_LEDC_CHANNELS)) {
        unsigned ch = addr / 0x14;
        switch (addr % 0x14) {
        case 0x0:
            s->ch_conf0[ch] = v;
            if (v & CH_PARA_UP) {
                s->timer_sel[ch] = CH_TIMER_SEL(v);
                s->out_en[ch] = (v & CH_SIG_OUT_EN) != 0;
                s->duty[ch] = s->ch_duty[ch];
            } else if (!(v & CH_SIG_OUT_EN)) {
                /* Clearing SIG_OUT_EN stops the output at once (idle level). */
                s->out_en[ch] = false;
            }
            break;
        case 0x4:
            s->ch_hpoint[ch] = v;
            break;
        case 0x8:
            s->ch_duty[ch] = v & 0x7ffff;
            break;
        case 0xc:
            s->ch_conf1[ch] = v;
            break;
        default:
            break;
        }
        refresh(s);
        return;
    }
    if (addr >= A_TIMER(0) && addr < A_TIMER(ESP32S3_LEDC_TIMERS)) {
        unsigned t = (addr - A_TIMER(0)) / 8;
        if (!(addr & 4)) {
            s->timer_conf[t] = v;
            if (v & TM_PARA_UP) {
                s->duty_res[t] = TM_DUTY_RES(v);
                s->clk_div[t] = TM_CLK_DIV(v);
            }
            refresh(s);
        }
        return;
    }
    switch (addr) {
    case A_INT_ENA:
        s->int_ena = v;
        break;
    case A_INT_CLR:
        s->int_raw &= ~v;
        break;
    case A_CONF:
        s->conf = v;
        refresh(s);
        break;
    default:
        break;
    }
}

static const MemoryRegionOps ledc_ops = {
    .read = ledc_read,
    .write = ledc_write,
    .endianness = DEVICE_LITTLE_ENDIAN,
    .valid.min_access_size = 4,
    .valid.max_access_size = 4,
};

static void ledc_reset_hold(Object *obj, ResetType type)
{
    ESP32S3LEDCState *s = ESP32S3_LEDC(obj);
    Esp32GpioState *gpio = s->gpio;
    memset(&s->ch_conf0, 0, sizeof(*s) - offsetof(ESP32S3LEDCState, ch_conf0));
    for (int t = 0; t < ESP32S3_LEDC_TIMERS; t++) {
        /* Reset value: timer held in reset (LEDC_LSTIMERn_RST = 1). */
        s->timer_conf[t] = TM_RST;
    }
    s->gpio = gpio;
}

static void ledc_realize(DeviceState *dev, Error **errp)
{
    ESP32S3LEDCState *s = ESP32S3_LEDC(dev);
    if (!s->gpio) {
        error_setg(errp, "esp32s3.ledc: property 'gpio' not set");
        return;
    }
    s->gpio->signal_wave = ledc_signal_wave;
    s->gpio->signal_opaque = s;
}

static void ledc_init(Object *obj)
{
    ESP32S3LEDCState *s = ESP32S3_LEDC(obj);
    memory_region_init_io(&s->iomem, obj, &ledc_ops, s, TYPE_ESP32S3_LEDC, 0x1000);
    sysbus_init_mmio(SYS_BUS_DEVICE(obj), &s->iomem);
}

static Property ledc_properties[] = {
    DEFINE_PROP_LINK("gpio", ESP32S3LEDCState, gpio, TYPE_ESP32_GPIO, Esp32GpioState *),
    DEFINE_PROP_END_OF_LIST(),
};

static void ledc_class_init(ObjectClass *klass, void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass);
    ResettableClass *rc = RESETTABLE_CLASS(klass);
    rc->phases.hold = ledc_reset_hold;
    dc->realize = ledc_realize;
    device_class_set_props(dc, ledc_properties);
}

static const TypeInfo ledc_info = {
    .name = TYPE_ESP32S3_LEDC,
    .parent = TYPE_SYS_BUS_DEVICE,
    .instance_size = sizeof(ESP32S3LEDCState),
    .instance_init = ledc_init,
    .class_init = ledc_class_init,
};

static void ledc_register_types(void)
{
    type_register_static(&ledc_info);
}

type_init(ledc_register_types)

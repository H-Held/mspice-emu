/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * ESP32 LEDC model (emu#021), see mspice_esp32_ledc.h. Same simple model
 * as esp32s3_ledc.c, with the ESP32 register map and update rules:
 *
 * - High speed: channel and timer settings act at once; DUTY_START in
 *   CONF1 takes over the duty.
 * - Low speed: PARA_UP in the channel CONF0 takes over timer select,
 *   SIG_OUT_EN and duty; PARA_UP in the timer register takes over its
 *   settings.
 * - Clearing SIG_OUT_EN stops the output at once (idle level).
 * - DUTY_START reads 0 (the duty change is done at once).
 *
 * Output: PWM of period 2^DUTY_RES * DIV_NUM / f_clk and high time
 * DUTY * DIV_NUM / f_clk (DIV_NUM: 10.8 fixed point, DUTY: integer part
 * of the 4 bit fraction register). Clock: high speed TICK_SEL 1 APB
 * (80 MHz), 0 REF_TICK (1 MHz); low speed TICK_SEL 1 SLOW_CLK (LEDC_CONF
 * APB_CLK_SEL: 1 APB, 0 RC_FAST 8 MHz), 0 REF_TICK. Not modelled: HPOINT
 * phase, duty fading, overflow counters, interrupts, counter values.
 */

#include "qemu/osdep.h"
#include "qemu/log.h"
#include "qapi/error.h"
#include "hw/qdev-properties.h"
#include "hw/misc/mspice_esp32_ledc.h"

#define GROUP_SIZE     0xa0
#define A_CH(g, n)     (GROUP_SIZE * (g) + 0x14 * (n))
#define A_TIMER(g, n)  (0x140 + 0x20 * (g) + 8 * (n))
#define A_TIMER_END    0x180
#define A_INT_RAW      0x180
#define A_INT_ST       0x184
#define A_INT_ENA      0x188
#define A_INT_CLR      0x18c
#define A_CONF         0x190
#define A_DATE         0x1fc

#define HS 0
#define LS 1

#define CH_TIMER_SEL(v)  ((v) & 3)
#define CH_SIG_OUT_EN    (1u << 2)
#define CH_IDLE_LV       (1u << 3)
#define CH_PARA_UP       (1u << 4)     /* low speed only */
#define CH_DUTY_START    (1u << 31)
#define TM_DUTY_RES(v)   ((v) & 0x1f)
#define TM_DIV_NUM(v)    (((v) >> 5) & 0x3ffff)
#define TM_PAUSE         (1u << 23)
#define TM_RST           (1u << 24)
#define TM_TICK_SEL      (1u << 25)
#define TM_PARA_UP       (1u << 26)    /* low speed only */

#define APB_HZ           80000000
#define RC_FAST_HZ       8000000
#define REF_TICK_HZ      1000000

static const char *const channel_names[MSPICE_ESP32_LEDC_GROUPS][MSPICE_ESP32_LEDC_CHANNELS] = {
    { "ledc_hs0", "ledc_hs1", "ledc_hs2", "ledc_hs3",
      "ledc_hs4", "ledc_hs5", "ledc_hs6", "ledc_hs7" },
    { "ledc_ls0", "ledc_ls1", "ledc_ls2", "ledc_ls3",
      "ledc_ls4", "ledc_ls5", "ledc_ls6", "ledc_ls7" },
};

static uint64_t clock_hz(MspiceEsp32LedcState *s, unsigned g, unsigned t)
{
    if (!s->tick_sel[g][t]) {
        return REF_TICK_HZ;
    }
    if (g == HS) {
        return APB_HZ;
    }
    return (s->conf & 1) ? APB_HZ : RC_FAST_HZ;
}

/* ticks * div / 256 / f in ps, rounded. */
static uint64_t ticks_ps(uint64_t ticks, uint32_t div, uint64_t hz)
{
    unsigned __int128 n = (unsigned __int128)ticks * div * 1000000000000ULL;
    unsigned __int128 d = (unsigned __int128)256 * hz;
    return (uint64_t)((n + d / 2) / d);
}

static int ledc_signal_wave(void *opaque, unsigned signal, struct esp32_gpio_wave *wave)
{
    MspiceEsp32LedcState *s = MSPICE_ESP32_LEDC(opaque);
    unsigned all = MSPICE_ESP32_LEDC_GROUPS * MSPICE_ESP32_LEDC_CHANNELS;
    if (signal < MSPICE_ESP32_LEDC_SIGNAL0 || signal >= MSPICE_ESP32_LEDC_SIGNAL0 + all) {
        return -1;
    }
    unsigned g = (signal - MSPICE_ESP32_LEDC_SIGNAL0) / MSPICE_ESP32_LEDC_CHANNELS;
    unsigned ch = (signal - MSPICE_ESP32_LEDC_SIGNAL0) % MSPICE_ESP32_LEDC_CHANNELS;
    unsigned t = s->timer_sel[g][ch];
    uint32_t conf = s->timer_conf[g][t];
    bool running = s->out_en[g][ch] && !(conf & (TM_PAUSE | TM_RST)) &&
                   s->duty_res[g][t] > 0 && s->clk_div[g][t] > 0;
    memset(wave, 0, sizeof(*wave));
    if (!running) {
        wave->level = (s->ch_conf0[g][ch] & CH_IDLE_LV) ? 1 : 0;
        return 0;
    }
    uint64_t full = 1ull << s->duty_res[g][t];
    uint64_t duty = s->duty[g][ch] >> 4;
    if (duty > full) {
        duty = full;
    }
    uint64_t hz = clock_hz(s, g, t);
    wave->pwm = true;
    wave->channel = channel_names[g][ch];
    wave->period_ps = ticks_ps(full, s->clk_div[g][t], hz);
    wave->high_ps = ticks_ps(duty, s->clk_div[g][t], hz);
    wave->active_high = true;
    return 0;
}

static void refresh(MspiceEsp32LedcState *s)
{
    if (s->gpio) {
        esp32_gpio_refresh(s->gpio);
    }
}

static void timer_latch(MspiceEsp32LedcState *s, unsigned g, unsigned t)
{
    uint32_t v = s->timer_conf[g][t];
    s->duty_res[g][t] = TM_DUTY_RES(v);
    s->clk_div[g][t] = TM_DIV_NUM(v);
    s->tick_sel[g][t] = (v & TM_TICK_SEL) != 0;
}

static uint64_t ledc_read(void *opaque, hwaddr addr, unsigned int size)
{
    MspiceEsp32LedcState *s = MSPICE_ESP32_LEDC(opaque);
    if (addr < A_CH(MSPICE_ESP32_LEDC_GROUPS, 0)) {
        unsigned g = addr / GROUP_SIZE;
        unsigned ch = (addr % GROUP_SIZE) / 0x14;
        switch (addr % 0x14) {
        case 0x0:
            return s->ch_conf0[g][ch] & ~CH_PARA_UP;
        case 0x4:
            return s->ch_hpoint[g][ch];
        case 0x8:
            return s->ch_duty[g][ch];
        case 0xc:
            return s->ch_conf1[g][ch] & ~CH_DUTY_START;
        default:
            return s->duty[g][ch];
        }
    }
    if (addr >= A_TIMER(HS, 0) && addr < A_TIMER_END) {
        unsigned g = (addr - A_TIMER(HS, 0)) / 0x20;
        unsigned t = ((addr - A_TIMER(HS, 0)) % 0x20) / 8;
        return (addr & 4) ? 0 : (s->timer_conf[g][t] & ~TM_PARA_UP);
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
        return 0x16031700;
    default:
        return 0;
    }
}

static void channel_write(MspiceEsp32LedcState *s, unsigned g, unsigned ch, hwaddr reg,
                          uint32_t v)
{
    switch (reg) {
    case 0x0:
        s->ch_conf0[g][ch] = v;
        if (g == HS || (v & CH_PARA_UP)) {
            s->timer_sel[g][ch] = CH_TIMER_SEL(v);
            s->out_en[g][ch] = (v & CH_SIG_OUT_EN) != 0;
            if (g == LS) {
                s->duty[g][ch] = s->ch_duty[g][ch];
            }
        } else if (!(v & CH_SIG_OUT_EN)) {
            s->out_en[g][ch] = false;
        }
        break;
    case 0x4:
        s->ch_hpoint[g][ch] = v;
        break;
    case 0x8:
        s->ch_duty[g][ch] = v & 0x1ffffff;
        break;
    case 0xc:
        s->ch_conf1[g][ch] = v;
        if (g == HS && (v & CH_DUTY_START)) {
            s->duty[g][ch] = s->ch_duty[g][ch];
        }
        break;
    default:
        break;
    }
}

static void ledc_write(void *opaque, hwaddr addr, uint64_t value, unsigned int size)
{
    MspiceEsp32LedcState *s = MSPICE_ESP32_LEDC(opaque);
    uint32_t v = (uint32_t)value;
    if (addr < A_CH(MSPICE_ESP32_LEDC_GROUPS, 0)) {
        channel_write(s, addr / GROUP_SIZE, (addr % GROUP_SIZE) / 0x14, addr % 0x14, v);
        refresh(s);
        return;
    }
    if (addr >= A_TIMER(HS, 0) && addr < A_TIMER_END) {
        unsigned g = (addr - A_TIMER(HS, 0)) / 0x20;
        unsigned t = ((addr - A_TIMER(HS, 0)) % 0x20) / 8;
        if (!(addr & 4)) {
            s->timer_conf[g][t] = v;
            if (g == HS || (v & TM_PARA_UP)) {
                timer_latch(s, g, t);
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
    MspiceEsp32LedcState *s = MSPICE_ESP32_LEDC(obj);
    Esp32GpioState *gpio = s->gpio;
    memset(&s->ch_conf0, 0, sizeof(*s) - offsetof(MspiceEsp32LedcState, ch_conf0));
    for (int g = 0; g < MSPICE_ESP32_LEDC_GROUPS; g++) {
        for (int t = 0; t < MSPICE_ESP32_LEDC_TIMERS; t++) {
            /* Reset value: timer held in reset (LEDC_xSTIMERn_RST = 1). */
            s->timer_conf[g][t] = TM_RST;
        }
    }
    s->gpio = gpio;
}

static void ledc_realize(DeviceState *dev, Error **errp)
{
    MspiceEsp32LedcState *s = MSPICE_ESP32_LEDC(dev);
    if (!s->gpio) {
        error_setg(errp, "mspice.esp32.ledc: property 'gpio' not set");
        return;
    }
    /* The esp32 machine does not reset its LEDC: reset values here. */
    ledc_reset_hold(OBJECT(dev), RESET_TYPE_COLD);
    s->gpio->signal_wave = ledc_signal_wave;
    s->gpio->signal_opaque = s;
}

static void ledc_init(Object *obj)
{
    MspiceEsp32LedcState *s = MSPICE_ESP32_LEDC(obj);
    memory_region_init_io(&s->iomem, obj, &ledc_ops, s, TYPE_MSPICE_ESP32_LEDC, 0x1000);
    sysbus_init_mmio(SYS_BUS_DEVICE(obj), &s->iomem);
}

static Property ledc_properties[] = {
    DEFINE_PROP_LINK("gpio", MspiceEsp32LedcState, gpio, TYPE_ESP32_GPIO, Esp32GpioState *),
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
    .name = TYPE_MSPICE_ESP32_LEDC,
    .parent = TYPE_SYS_BUS_DEVICE,
    .instance_size = sizeof(MspiceEsp32LedcState),
    .instance_init = ledc_init,
    .class_init = ledc_class_init,
};

static void ledc_register_types(void)
{
    type_register_static(&ledc_info);
}

type_init(ledc_register_types)

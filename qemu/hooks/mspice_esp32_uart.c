/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/* ESP32 UART hooks (emu#021), see mspice_esp32_uart.h. */

#include "qemu/osdep.h"
#include "qapi/error.h"
#include "hw/char/esp32_uart.h"
#include "hw/misc/mspice_emu.h"
#include "hw/misc/mspice_esp32_uart.h"

#define CONF0_TICK_REF_ALWAYS_ON  (1u << 27)
/* UART_CONF0_REG reset value (ESP-IDF uart_reg.h): 8N1, APB clock */
#define CONF0_RESET               0x0800001cu
#define REF_TICK_HZ               1000000

typedef struct MspiceEsp32UartClass {
    ESP32UARTClass parent_class;
    DeviceRealize parent_realize;
} MspiceEsp32UartClass;

#define MSPICE_ESP32_UART_GET_CLASS(obj) \
    OBJECT_GET_CLASS(MspiceEsp32UartClass, obj, TYPE_MSPICE_ESP32_UART)
#define MSPICE_ESP32_UART_CLASS(klass) \
    OBJECT_CLASS_CHECK(MspiceEsp32UartClass, klass, TYPE_MSPICE_ESP32_UART)

static const struct mspice_emu_model uart_model = { MSPICE_EMU_ABI, "esp32.uart" };

/* One SoC per QEMU process. */
static uint32_t apb_hz = 40000000;

void mspice_esp32_uart_set_apb_hz(uint32_t hz)
{
    if (hz) {
        apb_hz = hz;
    }
}

static unsigned uart_index(ESP32UARTState *s)
{
    const char *name = object_get_canonical_path_component(OBJECT(s));
    size_t len = name ? strlen(name) : 0;
    return len ? (unsigned)(name[len - 1] - '0') : 0;
}

/* One bit in ps: (CLKDIV + FRAG / 16) / f_clk. */
static uint64_t bit_ps(ESP32UARTState *s)
{
    uint64_t hz = (s->reg[R_UART_CONF0] & CONF0_TICK_REF_ALWAYS_ON) ? apb_hz : REF_TICK_HZ;
    uint32_t cd = s->reg[R_UART_CLKDIV];
    uint64_t div16 = 16 * (cd & 0xfffff) + ((cd >> 20) & 0xf);
    unsigned __int128 n = (unsigned __int128)1000000000000ULL * div16;
    unsigned __int128 d = (unsigned __int128)16 * hz;
    return n ? (uint64_t)((n + d / 2) / d) : 1;
}

static void mspice_tx(ESP32UARTState *s, uint8_t byte)
{
    uint32_t conf0 = s->reg[R_UART_CONF0];
    char format[4] = {
        (char)('5' + ((conf0 >> 2) & 3)),
        (conf0 & 2) ? ((conf0 & 1) ? 'O' : 'E') : 'N',
        ((conf0 >> 4) & 3) == 3 ? '2' : '1',
        0,
    };
    mspice_emu_uart_tx(&uart_model, uart_index(s), byte, bit_ps(s), format);
}

static void mspice_rx(void *opaque, uint8_t byte)
{
    esp32_uart_receive_byte(opaque, byte);
}

static void mspice_reset(ESP32UARTState *s)
{
    s->reg[R_UART_CONF0] = CONF0_RESET;
}

static void uart_realize(DeviceState *dev, Error **errp)
{
    MspiceEsp32UartClass *class = MSPICE_ESP32_UART_GET_CLASS(dev);
    class->parent_realize(dev, errp);
    if (mspice_emu_register(&uart_model) != 0) {
        error_setg(errp, "esp32.uart: mspice-emu ABI mismatch");
        return;
    }
    mspice_emu_uart_rx_handler(&uart_model, uart_index(ESP32_UART(dev)), mspice_rx, dev);
}

static void uart_class_init(ObjectClass *klass, void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass);
    ESP32UARTClass *esp32 = ESP32_UART_CLASS(klass);
    MspiceEsp32UartClass *own = MSPICE_ESP32_UART_CLASS(klass);
    device_class_set_parent_realize(dc, uart_realize, &own->parent_realize);
    esp32->mspice_tx = mspice_tx;
    esp32->mspice_reset = mspice_reset;
}

static const TypeInfo uart_info = {
    .name = TYPE_MSPICE_ESP32_UART,
    .parent = TYPE_ESP32_UART,
    .instance_size = sizeof(ESP32UARTState),
    .class_init = uart_class_init,
    .class_size = sizeof(MspiceEsp32UartClass),
};

static void uart_register_types(void)
{
    type_register_static(&uart_info);
}

type_init(uart_register_types)

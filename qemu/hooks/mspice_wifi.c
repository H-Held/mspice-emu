/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/* mspice-wifi device (emu#025), see mspice_wifi.h. */

#include "qemu/osdep.h"
#include "qapi/error.h"
#include "exec/address-spaces.h"
#include "hw/irq.h"
#include "hw/qdev-core.h"
#include "hw/sysbus.h"
#include "hw/misc/mspice_emu.h"
#include "hw/misc/mspice_wifi.h"

OBJECT_DECLARE_SIMPLE_TYPE(MspiceWifiState, MSPICE_WIFI)

#define RX_QUEUE 32

struct MspiceWifiState {
	SysBusDevice parent;
	MemoryRegion iomem;
	qemu_irq irq;
	uint32_t int_ena;
	uint8_t tx[MSPICE_EMU_WIFI_MAX];
	uint32_t tx_len;
	uint32_t tx_at;
	uint8_t rx[RX_QUEUE][MSPICE_EMU_WIFI_MAX];
	uint32_t rx_len[RX_QUEUE];
	uint32_t rx_head;
	uint32_t rx_count;
	uint32_t rx_at;
	uint32_t rx_dropped;
};

static const struct mspice_emu_model model = { MSPICE_EMU_ABI, "mspice.wifi" };

static void update_irq(MspiceWifiState *s)
{
	qemu_set_irq(s->irq, (s->int_ena & 1) && s->rx_count > 0);
}

static void wifi_rx(void *opaque, const uint8_t *msg, size_t len)
{
	MspiceWifiState *s = opaque;
	if (s->rx_count == RX_QUEUE) {
		s->rx_dropped++;
		return;
	}
	uint32_t slot = (s->rx_head + s->rx_count) % RX_QUEUE;
	memcpy(s->rx[slot], msg, len);
	s->rx_len[slot] = (uint32_t)len;
	s->rx_count++;
	update_irq(s);
}

static uint64_t wifi_read(void *opaque, hwaddr addr, unsigned size)
{
	MspiceWifiState *s = opaque;
	switch (addr) {
	case 0x00:
		return MSPICE_WIFI_ID;
	case 0x04:
		return 1;
	case 0x08:
		return s->rx_count > 0;
	case 0x0c:
		return s->int_ena;
	case 0x30:
		return s->rx_count ? s->rx_len[s->rx_head] : 0;
	case 0x34: {
		uint32_t word = 0;
		if (!s->rx_count)
			return 0;
		for (int i = 0; i < 4; i++) {
			if (s->rx_at < s->rx_len[s->rx_head])
				word |= (uint32_t)s->rx[s->rx_head][s->rx_at] << (8 * i);
			s->rx_at++;
		}
		return word;
	}
	case 0x3c:
		return s->rx_dropped;
	default:
		return 0;
	}
}

static void wifi_write(void *opaque, hwaddr addr, uint64_t value, unsigned size)
{
	MspiceWifiState *s = opaque;
	switch (addr) {
	case 0x0c:
		s->int_ena = value & 1;
		update_irq(s);
		break;
	case 0x20:
		s->tx_len = value <= MSPICE_EMU_WIFI_MAX ? (uint32_t)value : 0;
		s->tx_at = 0;
		break;
	case 0x24:
		for (int i = 0; i < 4 && s->tx_at < s->tx_len; i++)
			s->tx[s->tx_at++] = (uint8_t)(value >> (8 * i));
		break;
	case 0x28:
		if (s->tx_len > 0 && s->tx_at == s->tx_len)
			mspice_emu_wifi_tx(&model, s->tx, s->tx_len);
		s->tx_len = 0;
		s->tx_at = 0;
		break;
	case 0x38:
		if (s->rx_count) {
			s->rx_head = (s->rx_head + 1) % RX_QUEUE;
			s->rx_count--;
		}
		s->rx_at = 0;
		update_irq(s);
		break;
	default:
		break;
	}
}

static const MemoryRegionOps wifi_ops = {
	.read = wifi_read,
	.write = wifi_write,
	.endianness = DEVICE_LITTLE_ENDIAN,
	.valid = { .min_access_size = 4, .max_access_size = 4 },
};

static void wifi_realize(DeviceState *dev, Error **errp)
{
	MspiceWifiState *s = MSPICE_WIFI(dev);
	if (mspice_emu_register(&model) != 0) {
		error_setg(errp, "mspice-wifi: bridge ABI mismatch");
		return;
	}
	mspice_emu_wifi_rx_handler(&model, wifi_rx, s);
}

static void wifi_reset(DeviceState *dev)
{
	MspiceWifiState *s = MSPICE_WIFI(dev);
	s->int_ena = 0;
	s->tx_len = 0;
	s->tx_at = 0;
	s->rx_head = 0;
	s->rx_count = 0;
	s->rx_at = 0;
	update_irq(s);
}

static void wifi_init(Object *obj)
{
	MspiceWifiState *s = MSPICE_WIFI(obj);
	memory_region_init_io(&s->iomem, obj, &wifi_ops, s, TYPE_MSPICE_WIFI, 0x100);
	sysbus_init_mmio(SYS_BUS_DEVICE(obj), &s->iomem);
	sysbus_init_irq(SYS_BUS_DEVICE(obj), &s->irq);
}

static void wifi_class_init(ObjectClass *klass, void *data)
{
	DeviceClass *dc = DEVICE_CLASS(klass);
	dc->realize = wifi_realize;
	device_class_set_legacy_reset(dc, wifi_reset);
}

static const TypeInfo wifi_info = {
	.name = TYPE_MSPICE_WIFI,
	.parent = TYPE_SYS_BUS_DEVICE,
	.instance_size = sizeof(MspiceWifiState),
	.instance_init = wifi_init,
	.class_init = wifi_class_init,
};

static void wifi_register_types(void)
{
	type_register_static(&wifi_info);
}

type_init(wifi_register_types)

int mspice_wifi_attach(void)
{
	static const struct {
		const char *intmatrix;
		hwaddr base;
	} chips[] = {
		{ "misc.esp32.intmatrix", MSPICE_WIFI_BASE_ESP32 },
		{ "misc.esp32s3.intmatrix", MSPICE_WIFI_BASE_ESP32S3 },
	};
	for (size_t i = 0; i < ARRAY_SIZE(chips); i++) {
		Object *intmatrix = object_resolve_path_type("", chips[i].intmatrix, NULL);
		if (!intmatrix)
			continue;
		DeviceState *dev = qdev_new(TYPE_MSPICE_WIFI);
		SysBusDevice *sbd = SYS_BUS_DEVICE(dev);
		sysbus_realize_and_unref(sbd, &error_fatal);
		memory_region_add_subregion_overlap(get_system_memory(), chips[i].base,
						    sysbus_mmio_get_region(sbd, 0), 1);
		/* ETS_WIFI_MAC_INTR_SOURCE */
		sysbus_connect_irq(sbd, 0, qdev_get_gpio_in(DEVICE(intmatrix), 0));
		return 0;
	}
	return -1;
}

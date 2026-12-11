/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * esp_wifi shim for mspice-emu (emu#025). The esp_wifi API of ESP-IDF
 * v6.1 talks to the emulator device mspice-wifi (a mailbox, see
 * qemu/hooks/mspice_wifi.h); the bridge simulates the MAC, the access
 * points and the radio medium. Message layout: bridge/src/wifi/msg.rs.
 *
 * Supported: station (open, WPA2-PSK), soft-AP, scan, the events
 * WIFI_EVENT_STA_START/STOP/CONNECTED/DISCONNECTED, SCAN_DONE,
 * AP_START/STOP/STACONNECTED/STADISCONNECTED, and through ESP-IDF's netif
 * glue IP_EVENT_STA_GOT_IP. Functions not listed here do not exist (link
 * error); settings without effect in the simulation (power save, storage,
 * bandwidth, protocol, country, TX power) return ESP_OK.
 */

#include <string.h>
#include "esp_wifi.h"
#include "esp_private/wifi.h"
#include "esp_private/wifi_os_adapter.h"
#include "esp_event.h"
#include "esp_intr_alloc.h"
#include "esp_log.h"
#include "esp_mac.h"
#include "freertos/FreeRTOS.h"
#include "freertos/event_groups.h"
#include "freertos/task.h"
#include "soc/interrupts.h"

#if CONFIG_IDF_TARGET_ESP32
#define MSWF_BASE 0x3ff73000u
#else
#define MSWF_BASE 0x60033000u
#endif
#define MSWF_ID 0x4d535746u
#define MSWF_MAX 1600

#define REG(off) (*(volatile uint32_t *)(MSWF_BASE + (off)))
#define R_ID REG(0x00)
#define R_INT_ENA REG(0x0c)
#define R_TX_LEN REG(0x20)
#define R_TX_DATA REG(0x24)
#define R_TX_GO REG(0x28)
#define R_RX_LEN REG(0x30)
#define R_RX_DATA REG(0x34)
#define R_RX_POP REG(0x38)

enum {
	C_START = 0x01,
	C_STOP = 0x02,
	C_CONNECT = 0x03,
	C_DISCONNECT = 0x04,
	C_SCAN = 0x05,
	C_TX = 0x06,
	C_DEAUTH_STA = 0x07,
	E_SCAN_DONE = 0x81,
	E_STA_CONNECTED = 0x82,
	E_STA_DISCONNECTED = 0x83,
	E_AP_STA_CONNECTED = 0x84,
	E_AP_STA_DISCONNECTED = 0x85,
	E_RX = 0x86,
};

#define SCAN_MAX 32
#define SCAN_DONE_BIT BIT0

ESP_EVENT_DEFINE_BASE(WIFI_EVENT);

/* Referenced by WIFI_INIT_CONFIG_DEFAULT(); unused by the shim. */
wifi_osi_funcs_t g_wifi_osi_funcs;

static const char *TAG = "mspice_wifi";

static struct {
	bool init;
	bool started;
	wifi_mode_t mode;
	wifi_config_t sta;
	wifi_config_t ap;
	uint8_t mac[2][6];
	wifi_rxcb_t rxcb[2];
	TaskHandle_t task;
	intr_handle_t intr;
	EventGroupHandle_t events;
	portMUX_TYPE lock;
	wifi_ap_record_t scan[SCAN_MAX];
	uint16_t scan_count;
	bool connected;
	wifi_ap_record_t ap_info;
	wifi_sta_list_t stations;
	uint8_t scan_id;
} s = { .lock = portMUX_INITIALIZER_UNLOCKED };

/* Message builder. */
typedef struct {
	uint8_t b[MSWF_MAX];
	size_t n;
} msg_t;

static void put(msg_t *m, const void *data, size_t len)
{
	if (m->n + len > sizeof(m->b))
		len = sizeof(m->b) - m->n;
	memcpy(m->b + m->n, data, len);
	m->n += len;
}

static void put8(msg_t *m, uint8_t v)
{
	put(m, &v, 1);
}

static void put_text(msg_t *m, const uint8_t *text, size_t max)
{
	size_t len = strnlen((const char *)text, max);
	put8(m, (uint8_t)len);
	put(m, text, len);
}

static void send_raw(const uint8_t *head, size_t head_len, const uint8_t *body, size_t body_len)
{
	size_t len = head_len + body_len;
	if (len > MSWF_MAX)
		return;
	portENTER_CRITICAL(&s.lock);
	R_TX_LEN = len;
	uint32_t word = 0;
	size_t at = 0;
	for (size_t i = 0; i < len; i++) {
		uint8_t byte = i < head_len ? head[i] : body[i - head_len];
		word |= (uint32_t)byte << (8 * at);
		if (++at == 4) {
			R_TX_DATA = word;
			word = 0;
			at = 0;
		}
	}
	if (at)
		R_TX_DATA = word;
	R_TX_GO = 1;
	portEXIT_CRITICAL(&s.lock);
}

static void send(const msg_t *m)
{
	send_raw(m->b, m->n, NULL, 0);
}

static void post(int32_t id, const void *data, size_t len)
{
	esp_event_post(WIFI_EVENT, id, data, len, portMAX_DELAY);
}

/* Event reader. */
typedef struct {
	const uint8_t *p;
	size_t n;
	bool bad;
} rd_t;

static uint8_t get8(rd_t *r)
{
	if (r->n < 1) {
		r->bad = true;
		return 0;
	}
	r->n--;
	return *r->p++;
}

static uint16_t get16(rd_t *r)
{
	uint16_t lo = get8(r);
	return lo | (uint16_t)get8(r) << 8;
}

static void get(rd_t *r, void *out, size_t len)
{
	for (size_t i = 0; i < len; i++)
		((uint8_t *)out)[i] = get8(r);
}

/* SSID into `out` (size `max`, NUL terminated if room); returns length. */
static uint8_t get_text(rd_t *r, uint8_t *out, size_t max)
{
	uint8_t len = get8(r);
	for (size_t i = 0; i < len; i++) {
		uint8_t byte = get8(r);
		if (i < max)
			out[i] = byte;
	}
	if (len < max)
		out[len] = 0;
	return len < max ? len : (uint8_t)max;
}

static void record_defaults(wifi_ap_record_t *rec, uint8_t authmode)
{
	rec->authmode = authmode;
	rec->pairwise_cipher = authmode ? WIFI_CIPHER_TYPE_CCMP : WIFI_CIPHER_TYPE_NONE;
	rec->group_cipher = rec->pairwise_cipher;
	rec->phy_11b = 1;
	rec->phy_11g = 1;
	rec->phy_11n = 1;
	rec->bandwidth = WIFI_BW20;
}

static void station_add(const uint8_t *mac)
{
	wifi_sta_list_t *l = &s.stations;
	for (int i = 0; i < l->num; i++)
		if (!memcmp(l->sta[i].mac, mac, 6))
			return;
	if (l->num < ESP_WIFI_MAX_CONN_NUM) {
		memset(&l->sta[l->num], 0, sizeof(l->sta[0]));
		memcpy(l->sta[l->num].mac, mac, 6);
		l->sta[l->num].phy_11b = l->sta[l->num].phy_11g = l->sta[l->num].phy_11n = 1;
		l->num++;
	}
}

static void station_remove(const uint8_t *mac)
{
	wifi_sta_list_t *l = &s.stations;
	for (int i = 0; i < l->num; i++) {
		if (!memcmp(l->sta[i].mac, mac, 6)) {
			l->sta[i] = l->sta[--l->num];
			return;
		}
	}
}

static void handle(const uint8_t *msg, size_t len)
{
	rd_t r = { msg + 1, len - 1, false };
	switch (msg[0]) {
	case E_SCAN_DONE: {
		wifi_event_sta_scan_done_t done = { 0 };
		done.status = get8(&r);
		uint8_t count = get8(&r);
		s.scan_count = 0;
		for (int i = 0; i < count && !r.bad; i++) {
			wifi_ap_record_t rec = { 0 };
			get(&r, rec.bssid, 6);
			rec.primary = get8(&r);
			rec.rssi = (int8_t)get8(&r);
			uint8_t authmode = get8(&r);
			get_text(&r, rec.ssid, sizeof(rec.ssid) - 1);
			record_defaults(&rec, authmode);
			if (s.scan_count < SCAN_MAX)
				s.scan[s.scan_count++] = rec;
		}
		done.number = (uint8_t)s.scan_count;
		done.scan_id = ++s.scan_id;
		xEventGroupSetBits(s.events, SCAN_DONE_BIT);
		post(WIFI_EVENT_SCAN_DONE, &done, sizeof(done));
		break;
	}
	case E_STA_CONNECTED: {
		wifi_event_sta_connected_t ev = { 0 };
		wifi_ap_record_t rec = { 0 };
		get(&r, ev.bssid, 6);
		ev.channel = get8(&r);
		ev.authmode = get8(&r);
		ev.aid = get16(&r);
		rec.rssi = (int8_t)get8(&r);
		ev.ssid_len = get_text(&r, ev.ssid, sizeof(ev.ssid));
		if (r.bad)
			break;
		memcpy(rec.bssid, ev.bssid, 6);
		memcpy(rec.ssid, ev.ssid, ev.ssid_len);
		rec.primary = ev.channel;
		record_defaults(&rec, ev.authmode);
		s.ap_info = rec;
		s.connected = true;
		post(WIFI_EVENT_STA_CONNECTED, &ev, sizeof(ev));
		break;
	}
	case E_STA_DISCONNECTED: {
		wifi_event_sta_disconnected_t ev = { 0 };
		get(&r, ev.bssid, 6);
		uint16_t reason = get16(&r);
		ev.reason = reason > 255 ? 255 : (uint8_t)reason;
		ev.rssi = (int8_t)get8(&r);
		ev.ssid_len = get_text(&r, ev.ssid, sizeof(ev.ssid));
		if (r.bad)
			break;
		s.connected = false;
		post(WIFI_EVENT_STA_DISCONNECTED, &ev, sizeof(ev));
		break;
	}
	case E_AP_STA_CONNECTED: {
		wifi_event_ap_staconnected_t ev = { 0 };
		get(&r, ev.mac, 6);
		ev.aid = (uint8_t)get16(&r);
		if (r.bad)
			break;
		station_add(ev.mac);
		post(WIFI_EVENT_AP_STACONNECTED, &ev, sizeof(ev));
		break;
	}
	case E_AP_STA_DISCONNECTED: {
		wifi_event_ap_stadisconnected_t ev = { 0 };
		get(&r, ev.mac, 6);
		ev.aid = (uint8_t)get16(&r);
		ev.reason = get16(&r);
		if (r.bad)
			break;
		station_remove(ev.mac);
		post(WIFI_EVENT_AP_STADISCONNECTED, &ev, sizeof(ev));
		break;
	}
	case E_RX: {
		uint8_t iface = get8(&r);
		int8_t rssi = (int8_t)get8(&r);
		if (r.bad || iface > 1 || !s.rxcb[iface] || r.n == 0)
			break;
		if (iface == WIFI_IF_STA)
			s.ap_info.rssi = rssi;
		/* Freed by esp_wifi_internal_free_rx_buffer (eb = buffer). */
		void *buffer = malloc(r.n);
		if (!buffer)
			break;
		memcpy(buffer, r.p, r.n);
		s.rxcb[iface](buffer, (uint16_t)r.n, buffer);
		break;
	}
	default:
		break;
	}
}

static void IRAM_ATTR wifi_isr(void *arg)
{
	BaseType_t woken = pdFALSE;
	R_INT_ENA = 0;
	vTaskNotifyGiveFromISR(s.task, &woken);
	portYIELD_FROM_ISR(woken);
}

static void wifi_task(void *arg)
{
	static uint8_t msg[MSWF_MAX];
	for (;;) {
		ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
		for (;;) {
			portENTER_CRITICAL(&s.lock);
			uint32_t len = R_RX_LEN;
			if (len > MSWF_MAX)
				len = MSWF_MAX;
			for (uint32_t i = 0; i < len; i += 4) {
				uint32_t word = R_RX_DATA;
				for (int k = 0; k < 4 && i + k < len; k++)
					msg[i + k] = (uint8_t)(word >> (8 * k));
			}
			if (len)
				R_RX_POP = 1;
			portEXIT_CRITICAL(&s.lock);
			if (!len)
				break;
			handle(msg, len);
		}
		R_INT_ENA = 1;
	}
}

esp_err_t esp_wifi_init(const wifi_init_config_t *config)
{
	if (s.init)
		return ESP_OK;
	if (!config)
		return ESP_ERR_INVALID_ARG;
	if (R_ID != MSWF_ID) {
		ESP_LOGE(TAG, "no mspice-wifi device; serve with --radio <cosim.toml>");
		return ESP_ERR_NOT_FOUND;
	}
	esp_read_mac(s.mac[WIFI_IF_STA], ESP_MAC_WIFI_STA);
	esp_read_mac(s.mac[WIFI_IF_AP], ESP_MAC_WIFI_SOFTAP);
	s.events = xEventGroupCreate();
	if (!s.events)
		return ESP_ERR_NO_MEM;
	if (xTaskCreate(wifi_task, "mspice_wifi", 4096, NULL, configMAX_PRIORITIES - 2, &s.task) != pdPASS)
		return ESP_ERR_NO_MEM;
	esp_err_t err = esp_intr_alloc(ETS_WIFI_MAC_INTR_SOURCE, ESP_INTR_FLAG_LEVEL1, wifi_isr, NULL, &s.intr);
	if (err != ESP_OK)
		return err;
	/* Soft-AP defaults of ESP-IDF. */
	strcpy((char *)s.ap.ap.ssid, "ESP_");
	snprintf((char *)s.ap.ap.ssid + 4, 7, "%02X%02X%02X", s.mac[1][3], s.mac[1][4], s.mac[1][5]);
	s.ap.ap.channel = 1;
	s.ap.ap.max_connection = 4;
	s.ap.ap.authmode = WIFI_AUTH_OPEN;
	s.ap.ap.beacon_interval = 100;
	s.mode = WIFI_MODE_STA;
	s.init = true;
	R_INT_ENA = 1;
	return ESP_OK;
}

esp_err_t esp_wifi_deinit(void)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (s.started)
		esp_wifi_stop();
	R_INT_ENA = 0;
	esp_intr_free(s.intr);
	vTaskDelete(s.task);
	vEventGroupDelete(s.events);
	s.init = false;
	return ESP_OK;
}

esp_err_t esp_wifi_set_mode(wifi_mode_t mode)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (mode >= WIFI_MODE_MAX || mode == WIFI_MODE_NAN)
		return ESP_ERR_INVALID_ARG;
	s.mode = mode;
	return ESP_OK;
}

esp_err_t esp_wifi_get_mode(wifi_mode_t *mode)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!mode)
		return ESP_ERR_INVALID_ARG;
	*mode = s.mode;
	return ESP_OK;
}

static bool has_sta(void)
{
	return s.mode == WIFI_MODE_STA || s.mode == WIFI_MODE_APSTA;
}

static bool has_ap(void)
{
	return s.mode == WIFI_MODE_AP || s.mode == WIFI_MODE_APSTA;
}

esp_err_t esp_wifi_start(void)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (s.started)
		return ESP_OK;
	msg_t m = { .n = 0 };
	put8(&m, C_START);
	put8(&m, (uint8_t)s.mode);
	put(&m, s.mac[WIFI_IF_STA], 6);
	put(&m, s.mac[WIFI_IF_AP], 6);
	wifi_ap_config_t *ap = &s.ap.ap;
	put8(&m, ap->channel ? ap->channel : 1);
	put8(&m, ap->max_connection);
	put8(&m, ap->ssid_hidden ? 1 : 0);
	size_t ssid_len = ap->ssid_len ? ap->ssid_len : strnlen((char *)ap->ssid, sizeof(ap->ssid));
	put8(&m, (uint8_t)ssid_len);
	put(&m, ap->ssid, ssid_len);
	if (ap->authmode == WIFI_AUTH_OPEN)
		put8(&m, 0);
	else
		put_text(&m, ap->password, sizeof(ap->password));
	send(&m);
	s.started = true;
	s.stations.num = 0;
	if (has_sta())
		post(WIFI_EVENT_STA_START, NULL, 0);
	if (has_ap())
		post(WIFI_EVENT_AP_START, NULL, 0);
	return ESP_OK;
}

esp_err_t esp_wifi_stop(void)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!s.started)
		return ESP_OK;
	msg_t m = { .n = 0 };
	put8(&m, C_STOP);
	send(&m);
	s.started = false;
	s.connected = false;
	if (has_sta())
		post(WIFI_EVENT_STA_STOP, NULL, 0);
	if (has_ap())
		post(WIFI_EVENT_AP_STOP, NULL, 0);
	return ESP_OK;
}

esp_err_t esp_wifi_restore(void)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	memset(&s.sta, 0, sizeof(s.sta));
	return ESP_OK;
}

esp_err_t esp_wifi_connect(void)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!s.started)
		return ESP_ERR_WIFI_NOT_STARTED;
	if (!has_sta())
		return ESP_ERR_WIFI_MODE;
	wifi_sta_config_t *sta = &s.sta.sta;
	if (!sta->ssid[0])
		return ESP_ERR_WIFI_SSID;
	msg_t m = { .n = 0 };
	put8(&m, C_CONNECT);
	put_text(&m, sta->ssid, sizeof(sta->ssid));
	put_text(&m, sta->password, sizeof(sta->password));
	put8(&m, sta->bssid_set ? 1 : 0);
	put(&m, sta->bssid, 6);
	put8(&m, sta->channel);
	send(&m);
	return ESP_OK;
}

esp_err_t esp_wifi_disconnect(void)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!s.started)
		return ESP_ERR_WIFI_NOT_STARTED;
	msg_t m = { .n = 0 };
	put8(&m, C_DISCONNECT);
	send(&m);
	return ESP_OK;
}

esp_err_t esp_wifi_set_config(wifi_interface_t interface, wifi_config_t *conf)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!conf)
		return ESP_ERR_INVALID_ARG;
	if (interface == WIFI_IF_STA)
		s.sta = *conf;
	else if (interface == WIFI_IF_AP)
		s.ap = *conf;
	else
		return ESP_ERR_WIFI_IF;
	return ESP_OK;
}

esp_err_t esp_wifi_get_config(wifi_interface_t interface, wifi_config_t *conf)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!conf)
		return ESP_ERR_INVALID_ARG;
	if (interface == WIFI_IF_STA)
		*conf = s.sta;
	else if (interface == WIFI_IF_AP)
		*conf = s.ap;
	else
		return ESP_ERR_WIFI_IF;
	return ESP_OK;
}

esp_err_t esp_wifi_scan_start(const wifi_scan_config_t *config, bool block)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!s.started)
		return ESP_ERR_WIFI_NOT_STARTED;
	if (!has_sta())
		return ESP_ERR_WIFI_MODE;
	msg_t m = { .n = 0 };
	put8(&m, C_SCAN);
	if (config && config->ssid)
		put_text(&m, config->ssid, 32);
	else
		put8(&m, 0);
	put8(&m, config ? config->channel : 0);
	put8(&m, config && config->show_hidden ? 1 : 0);
	uint32_t dwell = 120;
	if (config && config->scan_type == WIFI_SCAN_TYPE_PASSIVE && config->scan_time.passive)
		dwell = config->scan_time.passive;
	else if (config && config->scan_time.active.max)
		dwell = config->scan_time.active.max;
	put8(&m, (uint8_t)dwell);
	put8(&m, (uint8_t)(dwell >> 8));
	xEventGroupClearBits(s.events, SCAN_DONE_BIT);
	send(&m);
	if (block)
		xEventGroupWaitBits(s.events, SCAN_DONE_BIT, pdFALSE, pdTRUE, portMAX_DELAY);
	return ESP_OK;
}

esp_err_t esp_wifi_scan_stop(void)
{
	return s.init ? ESP_OK : ESP_ERR_WIFI_NOT_INIT;
}

esp_err_t esp_wifi_scan_get_ap_num(uint16_t *number)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!number)
		return ESP_ERR_INVALID_ARG;
	*number = s.scan_count;
	return ESP_OK;
}

esp_err_t esp_wifi_scan_get_ap_records(uint16_t *number, wifi_ap_record_t *ap_records)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!number || !ap_records)
		return ESP_ERR_INVALID_ARG;
	if (*number > s.scan_count)
		*number = s.scan_count;
	memcpy(ap_records, s.scan, *number * sizeof(s.scan[0]));
	/* As ESP-IDF: the list is freed after it was read. */
	s.scan_count = 0;
	return ESP_OK;
}

esp_err_t esp_wifi_scan_get_ap_record(wifi_ap_record_t *ap_record)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!ap_record)
		return ESP_ERR_INVALID_ARG;
	if (!s.scan_count)
		return ESP_FAIL;
	*ap_record = s.scan[0];
	memmove(s.scan, s.scan + 1, --s.scan_count * sizeof(s.scan[0]));
	return ESP_OK;
}

esp_err_t esp_wifi_clear_ap_list(void)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	s.scan_count = 0;
	return ESP_OK;
}

esp_err_t esp_wifi_sta_get_ap_info(wifi_ap_record_t *ap_info)
{
	if (!ap_info)
		return ESP_ERR_INVALID_ARG;
	if (!s.init || !s.connected)
		return ESP_ERR_WIFI_NOT_CONNECT;
	*ap_info = s.ap_info;
	return ESP_OK;
}

esp_err_t esp_wifi_sta_get_rssi(int *rssi)
{
	if (!rssi)
		return ESP_ERR_INVALID_ARG;
	if (!s.init || !s.connected)
		return ESP_ERR_WIFI_NOT_CONNECT;
	*rssi = s.ap_info.rssi;
	return ESP_OK;
}

esp_err_t esp_wifi_deauth_sta(uint16_t aid)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!s.started || !has_ap())
		return ESP_ERR_WIFI_MODE;
	msg_t m = { .n = 0 };
	put8(&m, C_DEAUTH_STA);
	put8(&m, (uint8_t)aid);
	put8(&m, (uint8_t)(aid >> 8));
	send(&m);
	return ESP_OK;
}

esp_err_t esp_wifi_ap_get_sta_list(wifi_sta_list_t *sta)
{
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (!sta)
		return ESP_ERR_INVALID_ARG;
	if (!has_ap())
		return ESP_ERR_WIFI_MODE;
	*sta = s.stations;
	return ESP_OK;
}

esp_err_t esp_wifi_get_mac(wifi_interface_t ifx, uint8_t mac[6])
{
	if (!mac)
		return ESP_ERR_INVALID_ARG;
	if (ifx > WIFI_IF_AP)
		return ESP_ERR_WIFI_IF;
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	memcpy(mac, s.mac[ifx], 6);
	return ESP_OK;
}

esp_err_t esp_wifi_set_mac(wifi_interface_t ifx, const uint8_t mac[6])
{
	if (!mac)
		return ESP_ERR_INVALID_ARG;
	if (ifx > WIFI_IF_AP)
		return ESP_ERR_WIFI_IF;
	if (!s.init)
		return ESP_ERR_WIFI_NOT_INIT;
	if (mac[0] & 1)
		return ESP_ERR_WIFI_MAC;
	memcpy(s.mac[ifx], mac, 6);
	return ESP_OK;
}

/* Settings without effect in the simulation. */
esp_err_t esp_wifi_set_ps(wifi_ps_type_t type)
{
	return ESP_OK;
}

esp_err_t esp_wifi_get_ps(wifi_ps_type_t *type)
{
	if (type)
		*type = WIFI_PS_NONE;
	return ESP_OK;
}

esp_err_t esp_wifi_set_storage(wifi_storage_t storage)
{
	return ESP_OK;
}

esp_err_t esp_wifi_set_bandwidth(wifi_interface_t ifx, wifi_bandwidth_t bw)
{
	return ESP_OK;
}

esp_err_t esp_wifi_set_protocol(wifi_interface_t ifx, uint8_t protocol_bitmap)
{
	return ESP_OK;
}

esp_err_t esp_wifi_set_country_code(const char *country, bool ieee80211d_enabled)
{
	return ESP_OK;
}

esp_err_t esp_wifi_set_max_tx_power(int8_t power)
{
	return ESP_OK;
}

/* Called by ESP-IDF's netif glue (wifi_netif.c, wifi_default.c). */
esp_err_t esp_wifi_internal_reg_rxcb(wifi_interface_t ifx, wifi_rxcb_t fn)
{
	if (ifx > WIFI_IF_AP)
		return ESP_ERR_WIFI_IF;
	s.rxcb[ifx] = fn;
	return ESP_OK;
}

void esp_wifi_internal_free_rx_buffer(void *buffer)
{
	free(buffer);
}

int esp_wifi_internal_tx(wifi_interface_t wifi_if, void *buffer, uint16_t len)
{
	if (wifi_if > WIFI_IF_AP || !s.started)
		return ESP_ERR_WIFI_IF;
	uint8_t head[2] = { C_TX, (uint8_t)wifi_if };
	send_raw(head, 2, buffer, len);
	return ESP_OK;
}

esp_err_t esp_wifi_internal_tx_by_ref(wifi_interface_t ifx, void *buffer, size_t len, void *netstack_buf)
{
	return esp_wifi_internal_tx(ifx, buffer, (uint16_t)len);
}

esp_err_t esp_wifi_internal_reg_netstack_buf_cb(wifi_netstack_buf_ref_cb_t ref, wifi_netstack_buf_free_cb_t free)
{
	return ESP_OK;
}

esp_err_t esp_wifi_internal_set_sta_ip(void)
{
	return ESP_OK;
}

/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright 2026 The MSpice Authors */

/*
 * Wi-Fi example (emu#025): joins the simulated access point "mspice-lab"
 * (WPA2-PSK) of examples/esp32s3-wifi-http/cosim.toml, gets an address by
 * DHCP, fetches http://192.168.4.1:18080/hello (the access point's NAT
 * sends it to port 18080 of the host) and prints the body on UART0.
 * Plain ESP-IDF code: only the build uses the esp_wifi shim.
 *
 * UART0 lines: "wifi: started", "wifi: disconnected <reason>" (then it
 * tries again, at most 3 times), "wifi: got ip <a.b.c.d>",
 * "http: status <n> length <n>", the body, "http: done" or
 * "http: failed <error>".
 */

#include <stdio.h>
#include <string.h>
#include "esp_event.h"
#include "esp_http_client.h"
#include "esp_netif.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/event_groups.h"
#include "nvs_flash.h"

#define SSID "mspice-lab"
#define PASSWORD "emulated-psk"
#define URL "http://192.168.4.1:18080/hello"
#define RETRIES 3

#define GOT_IP BIT0
#define FAILED BIT1

static EventGroupHandle_t events;
static int retries;

static void on_event(void *arg, esp_event_base_t base, int32_t id, void *data)
{
	if (base == WIFI_EVENT && id == WIFI_EVENT_STA_START) {
		printf("wifi: started\n");
		esp_wifi_connect();
	} else if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED) {
		wifi_event_sta_disconnected_t *ev = data;
		printf("wifi: disconnected %d\n", ev->reason);
		if (++retries <= RETRIES)
			esp_wifi_connect();
		else
			xEventGroupSetBits(events, FAILED);
	} else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) {
		ip_event_got_ip_t *ev = data;
		printf("wifi: got ip " IPSTR "\n", IP2STR(&ev->ip_info.ip));
		retries = 0;
		xEventGroupSetBits(events, GOT_IP);
	}
}

static void fetch(void)
{
	esp_http_client_config_t config = { .url = URL, .timeout_ms = 5000 };
	esp_http_client_handle_t client = esp_http_client_init(&config);
	esp_err_t err = esp_http_client_open(client, 0);
	if (err == ESP_OK) {
		int length = (int)esp_http_client_fetch_headers(client);
		printf("http: status %d length %d\n", esp_http_client_get_status_code(client), length);
		char buf[128];
		int n;
		while ((n = esp_http_client_read(client, buf, sizeof(buf))) > 0)
			fwrite(buf, 1, n, stdout);
		printf("\nhttp: done\n");
	} else {
		printf("http: failed %s\n", esp_err_to_name(err));
	}
	esp_http_client_cleanup(client);
}

void app_main(void)
{
	if (nvs_flash_init() != ESP_OK) {
		nvs_flash_erase();
		nvs_flash_init();
	}
	events = xEventGroupCreate();
	ESP_ERROR_CHECK(esp_netif_init());
	ESP_ERROR_CHECK(esp_event_loop_create_default());
	esp_netif_create_default_wifi_sta();
	wifi_init_config_t init = WIFI_INIT_CONFIG_DEFAULT();
	ESP_ERROR_CHECK(esp_wifi_init(&init));
	ESP_ERROR_CHECK(esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, on_event, NULL));
	ESP_ERROR_CHECK(esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, on_event, NULL));
	wifi_config_t config = {
		.sta = { .ssid = SSID, .password = PASSWORD,
			 .threshold.authmode = WIFI_AUTH_WPA2_PSK },
	};
	ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_STA));
	ESP_ERROR_CHECK(esp_wifi_set_config(WIFI_IF_STA, &config));
	ESP_ERROR_CHECK(esp_wifi_start());
	EventBits_t bits = xEventGroupWaitBits(events, GOT_IP | FAILED, pdFALSE, pdFALSE, portMAX_DELAY);
	if (bits & GOT_IP)
		fetch();
	else
		printf("wifi: gave up\n");
	fflush(stdout);
}

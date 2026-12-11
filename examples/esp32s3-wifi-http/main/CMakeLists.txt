# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
idf_component_register(SRCS "main.c"
    PRIV_REQUIRES esp_wifi esp_netif esp_event esp_http_client nvs_flash)

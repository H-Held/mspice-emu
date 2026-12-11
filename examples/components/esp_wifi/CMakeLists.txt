# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# esp_wifi shim (emu#025): replaces the ESP-IDF component esp_wifi in a
# project (same name, project components win). The esp_wifi API goes to
# the mspice-emu device mspice-wifi; no Wi-Fi blob, no PHY. The netif glue
# of ESP-IDF (wifi_default.c, wifi_netif.c, wifi_default_ap.c) and its
# headers are used from IDF_PATH unchanged.
set(idf_wifi $ENV{IDF_PATH}/components/esp_wifi)
idf_component_register(
    SRCS mspice_wifi.c
         ${idf_wifi}/src/wifi_default.c
         ${idf_wifi}/src/wifi_netif.c
         ${idf_wifi}/src/wifi_default_ap.c
    INCLUDE_DIRS ${idf_wifi}/include
                 ${idf_wifi}/include/local
                 ${idf_wifi}/wifi_apps/include
                 ${idf_wifi}/wifi_apps/nan_app/include
    REQUIRES esp_event esp_phy esp_netif
    PRIV_REQUIRES esp_timer esp_hw_support lwip)

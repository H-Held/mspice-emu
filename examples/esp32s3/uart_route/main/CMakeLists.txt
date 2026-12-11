# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
idf_component_register(SRCS "main.c" PRIV_REQUIRES esp_driver_uart esp_driver_gpio esp_rom)

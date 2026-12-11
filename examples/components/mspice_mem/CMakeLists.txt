# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
idf_component_register(SRCS "mspice_mem.c" INCLUDE_DIRS "include" PRIV_REQUIRES heap freertos esp_rom esp_system)

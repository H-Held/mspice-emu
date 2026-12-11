# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
cmake_minimum_required(VERSION 3.22)
# The esp_wifi shim of mspice-emu replaces ESP-IDF's esp_wifi (emu#025).
set(EXTRA_COMPONENT_DIRS ${CMAKE_CURRENT_LIST_DIR}/../components/esp_wifi)
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(wifi_http)

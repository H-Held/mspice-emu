#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/fetch-esp32-rom.sh    (from the repository root; also run
#        by scripts/fetch-esp32.sh)
#
# Target esp32 (emu#021 R4). Downloads the ESP32 ROM images of the PRO and
# APP core from the QEMU tag that scripts/build-qemu.sh builds, with pinned
# SHA-256, through scripts/fetch.sh into
#   downloads/esp32/rom/esp32-v3-rom.bin
#   downloads/esp32/rom/esp32-v3-rom-app.bin
# Never committed or shipped: same open redistribution terms as the
# ESP32-S3 ROM (emu#018).

set -u

ROM_BASE=https://raw.githubusercontent.com/espressif/qemu/esp-develop-9.2.2-20261109/pc-bios
ROM_SHA=9115bbcd03da9f54d3baca5ad94d588a43da54ed332347137ba3dc9010df258b
ROM_APP_SHA=6d3240e7cdb1ec9c1d683515e0a8578e9fb8ece3e7736cb9a996512c656e8442

if [ ! -f scripts/fetch.sh ]; then
    printf 'error FETCH003: run from the repository root\n' >&2
    exit 1
fi

d=downloads/esp32/rom
sh scripts/fetch.sh "$ROM_BASE/esp32-v3-rom.bin" "$ROM_SHA" "$d/esp32-v3-rom.bin" || exit 1
sh scripts/fetch.sh "$ROM_BASE/esp32-v3-rom-app.bin" "$ROM_APP_SHA" "$d/esp32-v3-rom-app.bin" || exit 1

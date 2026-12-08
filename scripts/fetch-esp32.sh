#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/fetch-esp32.sh    (from the repository root, Linux or WSL)
#
# Target esp32s3 (emu#006). Downloads, with pinned URL and SHA-256 through
# scripts/fetch.sh, into downloads/esp32/:
#   - Espressif QEMU fork source, release esp-develop-9.2.2-20261109
#     (GPL-2.0, with the ESP32-S3 ROM image pc-bios/esp32s3_rev0_rom.bin)
#   - ESP-IDF v6.1.1 (Apache-2.0)
#   - xtensa-esp-elf toolchain esp-15.2.0_20251204 (the one ESP-IDF v6.1.1
#     pins in tools/tools.json, x64 Linux build)
# unpacks them and builds QEMU with scripts/build-qemu.sh. Then:
# scripts/build-examples-esp32.sh.
# Needs: the tools of scripts/fetch.sh, tar, xz, unzip, and those of
# scripts/build-qemu.sh.

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

QEMU_URL=https://github.com/espressif/qemu/releases/download/esp-develop-9.2.2-20261109/qemu-esp_develop_9.2.2_20261109-src.tar.xz
QEMU_SHA=8de22e32eccaccfdc4c3429abf9a3a546c76120fcf129ee8d66a75383e33bdc4
IDF_URL=https://github.com/espressif/esp-idf/releases/download/v6.1.1/esp-idf-v6.1.1.zip
IDF_SHA=07572e75dd4ea96aea493af1614f3314ea90c5e205259b485d2c809e8d45986d
GCC_URL=https://github.com/espressif/crosstool-NG/releases/download/esp-15.2.0_20251204/xtensa-esp-elf-15.2.0_20251204-x86_64-linux-gnu.tar.xz
GCC_SHA=3d50f5cd5f173acfd524e07c1cd69bc99585731a415ca2e5bce879997fe602b8

[ -d qemu/hooks ] || fail "FETCH003: run from the repository root"

d=downloads/esp32
sh scripts/fetch.sh "$QEMU_URL" "$QEMU_SHA" "$d/qemu-src.tar.xz" || exit 1
sh scripts/fetch.sh "$IDF_URL" "$IDF_SHA" "$d/esp-idf-v6.1.1.zip" || exit 1
sh scripts/fetch.sh "$GCC_URL" "$GCC_SHA" "$d/xtensa-esp-elf.tar.xz" || exit 1

# Fresh unpack: the archives are the only source.
rm -rf "$d/qemu-src" "$d/esp-idf-v6.1.1" "$d/xtensa-esp-elf"
mkdir -p "$d/qemu-src"
tar -xJf "$d/qemu-src.tar.xz" -C "$d/qemu-src" --strip-components=1 \
    || fail "FETCH004: cannot unpack the QEMU source"
unzip -q "$d/esp-idf-v6.1.1.zip" -d "$d" || fail "FETCH004: cannot unpack ESP-IDF"
tar -xJf "$d/xtensa-esp-elf.tar.xz" -C "$d" || fail "FETCH004: cannot unpack xtensa-esp-elf"
printf 'fetch-esp32: sources in %s\n' "$d"
# QEMU with the mspice-emu patches (also alone after a patch change).
exec sh scripts/build-qemu.sh

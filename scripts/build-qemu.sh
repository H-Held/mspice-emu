#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/build-qemu.sh    (from the repository root, Linux or WSL;
#        also run by scripts/fetch-esp32.sh)
#
# Target esp32s3 (emu#006). Fetches the pinned Espressif QEMU source release
# with scripts/fetch.sh (kept when its SHA-256 matches), unpacks it fresh,
# adds the bridge (qemu/hooks/, bridge/include/mspice_emu.h), applies
# qemu/patches/*.patch and builds qemu-system-xtensa into
#   downloads/esp32/qemu/bin/qemu-system-xtensa
#   downloads/esp32/qemu/share/qemu/esp32s3_rev0_rom.bin  (ROM, from the source)
# Needs: the tools of scripts/fetch.sh, tar, xz, patch, a C compiler, ninja, python3 with venv, pkg-config,
# glib2, pixman, libgcrypt and libslirp with headers
# (Debian/Ubuntu: ninja-build python3-venv libglib2.0-dev libpixman-1-dev
# libgcrypt20-dev libslirp-dev).

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

QEMU_URL=https://github.com/espressif/qemu/releases/download/esp-develop-9.2.2-20261109/qemu-esp_develop_9.2.2_20261109-src.tar.xz
QEMU_SHA=8de22e32eccaccfdc4c3429abf9a3a546c76120fcf129ee8d66a75383e33bdc4

[ -d qemu/hooks ] || fail "FETCH003: run from the repository root"

d=downloads/esp32
sh scripts/fetch.sh "$QEMU_URL" "$QEMU_SHA" "$d/qemu-src.tar.xz" || exit 1

rm -rf "$d/qemu-src" "$d/qemu-build" "$d/qemu"
mkdir -p "$d/qemu-src" "$d/qemu-build"
tar -xJf "$d/qemu-src.tar.xz" -C "$d/qemu-src" --strip-components=1 \
    || fail "FETCH004: cannot unpack the QEMU source"

src=$d/qemu-src
for file in mspice_emu_core.c mspice_emu_qemu.c mspice_emu_cpu.c esp32s3_ledc.c mspice_esp32_ledc.c \
    mspice_esp32_uart.c; do
    cp "qemu/hooks/$file" "$src/hw/misc/" || fail "FETCH005: cannot copy qemu/hooks/$file"
done
for header in bridge/include/mspice_emu.h qemu/hooks/mspice_emu_core.h qemu/hooks/esp32s3_ledc.h \
    qemu/hooks/mspice_esp32_ledc.h qemu/hooks/mspice_esp32_uart.h qemu/hooks/mspice_emu_cpu.h; do
    # Both places: QEMU files use "hw/misc/<name>", the core its own folder.
    cp "$header" "$src/include/hw/misc/" && cp "$header" "$src/hw/misc/" \
        || fail "FETCH005: cannot copy $header"
done
for p in qemu/patches/*.patch; do
    patch -d "$src" -p1 --forward --quiet <"$p" || fail "FETCH005: patch $p does not apply"
done

prefix=$(pwd)/$d/qemu
(
    cd "$d/qemu-build" &&
    ../qemu-src/configure --prefix="$prefix" --target-list=xtensa-softmmu \
        --enable-gcrypt --enable-slirp --disable-werror --disable-docs --disable-tools \
        --disable-sdl --disable-gtk --disable-vnc --disable-capstone --disable-user \
        --disable-guest-agent &&
    ninja &&
    ninja install
) >"$d/qemu-build.log" 2>&1 || fail "FETCH005: QEMU build failed, see $d/qemu-build.log"

[ -x "$d/qemu/bin/qemu-system-xtensa" ] && [ -f "$d/qemu/share/qemu/esp32s3_rev0_rom.bin" ] \
    || fail "FETCH005: QEMU build gave no qemu-system-xtensa or ROM, see $d/qemu-build.log"
printf 'build-qemu: %s/qemu/bin/qemu-system-xtensa built\n' "$d"

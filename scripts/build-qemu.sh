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
# libgcrypt20-dev libslirp-dev; Ubuntu 22.04 with Python 3.10 also
# python3-tomli).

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
for file in mspice_emu_core.c mspice_emu_qemu.c esp32s3_ledc.c; do
    cp "qemu/hooks/$file" "$src/hw/misc/" || fail "FETCH005: cannot copy qemu/hooks/$file"
done
for header in bridge/include/mspice_emu.h qemu/hooks/mspice_emu_core.h qemu/hooks/esp32s3_ledc.h; do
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
    # Only what the esp32s3 machine needs (emu#018 R8, measured 2026-12-11 on
    # Ubuntu 22.04: links libgcrypt, libgpg-error, zlib and glibc; the full
    # default build about 100 libraries). The fork compiles net/slirp.c in
    # any case, so slirp stays on. No firmware blobs: the ESP32-S3 ROM is
    # copied below, the others are not used.
    ../qemu-src/configure --prefix="$prefix" --target-list=xtensa-softmmu \
        --without-default-features --enable-tcg --enable-gcrypt --enable-slirp \
        --disable-werror --disable-docs --disable-tools --disable-user \
        --disable-guest-agent --disable-install-blobs &&
    ninja &&
    ninja install
) >"$d/qemu-build.log" 2>&1 || fail "FETCH005: QEMU build failed, see $d/qemu-build.log"
# ROM for the repository build (bridge/src/rom.rs: checked against its SHA-256).
mkdir -p "$d/qemu/share/qemu"
cp "$src/pc-bios/esp32s3_rev0_rom.bin" "$d/qemu/share/qemu/" \
    || fail "FETCH005: no pc-bios/esp32s3_rev0_rom.bin in the QEMU source"

[ -x "$d/qemu/bin/qemu-system-xtensa" ] && [ -f "$d/qemu/share/qemu/esp32s3_rev0_rom.bin" ] \
    || fail "FETCH005: QEMU build gave no qemu-system-xtensa or ROM, see $d/qemu-build.log"
printf 'build-qemu: %s/qemu/bin/qemu-system-xtensa built\n' "$d"

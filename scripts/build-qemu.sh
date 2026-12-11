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
# MSPICE_QEMU_CROSS=x86_64-w64-mingw32: Windows cross build into
#   downloads/esp32/qemu-win/bin/qemu-system-xtensa.exe
# (run by scripts/build-qemu-windows.sh in its container, emu#018 R1, R8).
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

cross=${MSPICE_QEMU_CROSS:-}
if [ -n "$cross" ]; then
    # No device trees for xtensa: without --disable-fdt meson fetches dtc
    # with git during configure (not in the MinGW sysroot).
    out=qemu-win exe=.exe cross_option="--cross-prefix=$cross- --disable-fdt"
else
    out=qemu exe= cross_option=
fi
src=$d/$out-src
rm -rf "$src" "$d/$out-build" "$d/$out"
mkdir -p "$src" "$d/$out-build"
tar -xJf "$d/qemu-src.tar.xz" -C "$src" --strip-components=1 \
    || fail "FETCH004: cannot unpack the QEMU source"
for file in mspice_emu_core.c mspice_emu_qemu.c esp32s3_ledc.c mspice_esp32_ledc.c mspice_esp32_uart.c; do
    cp "qemu/hooks/$file" "$src/hw/misc/" || fail "FETCH005: cannot copy qemu/hooks/$file"
done
for header in bridge/include/mspice_emu.h qemu/hooks/mspice_emu_core.h qemu/hooks/esp32s3_ledc.h \
    qemu/hooks/mspice_esp32_ledc.h qemu/hooks/mspice_esp32_uart.h; do
    # Both places: QEMU files use "hw/misc/<name>", the core its own folder.
    cp "$header" "$src/include/hw/misc/" && cp "$header" "$src/hw/misc/" \
        || fail "FETCH005: cannot copy $header"
done
for p in qemu/patches/*.patch; do
    patch -d "$src" -p1 --forward --quiet <"$p" || fail "FETCH005: patch $p does not apply"
done

prefix=$(pwd)/$d/$out
(
    cd "$d/$out-build" &&
    # Only what the esp32s3 machine needs (emu#018 R8, measured 2026-12-11 on
    # Ubuntu 22.04: links libgcrypt, libgpg-error, zlib and glibc; the full
    # default build about 100 libraries). The fork compiles net/slirp.c in
    # any case, so slirp stays on. No firmware blobs: the ESP32-S3 ROM is
    # copied below, the others are not used.
    # shellcheck disable=SC2086 # empty or one word
    "../$out-src/configure" $cross_option --prefix="$prefix" --target-list=xtensa-softmmu \
        --without-default-features --enable-tcg --enable-gcrypt --enable-slirp \
        --disable-werror --disable-docs --disable-tools --disable-user \
        --disable-guest-agent --disable-install-blobs &&
    ninja &&
    ninja install
) >"$d/$out-build.log" 2>&1 || fail "FETCH005: QEMU build failed, see $d/$out-build.log"
# Windows install puts the program into the prefix itself: same layout as
# Linux (bin/), QEMU gets its data folders with -L (bridge/src/qemu.rs).
if [ -n "$cross" ] && [ -f "$d/$out/qemu-system-xtensa.exe" ]; then
    mkdir -p "$d/$out/bin" && mv "$d/$out/qemu-system-xtensa.exe" "$d/$out/bin/"
fi
# ROM for the repository build (bridge/src/rom.rs: checked against its SHA-256).
mkdir -p "$d/$out/share/qemu"
cp "$src/pc-bios/esp32s3_rev0_rom.bin" "$d/$out/share/qemu/" \
    || fail "FETCH005: no pc-bios/esp32s3_rev0_rom.bin in the QEMU source"

[ -f "$d/$out/bin/qemu-system-xtensa$exe" ] && [ -f "$d/$out/share/qemu/esp32s3_rev0_rom.bin" ] \
    || fail "FETCH005: QEMU build gave no qemu-system-xtensa$exe or ROM, see $d/$out-build.log"
printf 'build-qemu: %s/%s/bin/qemu-system-xtensa%s built\n' "$d" "$out" "$exe"

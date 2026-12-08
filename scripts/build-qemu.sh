#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/build-qemu.sh    (after scripts/fetch-esp32.sh; Linux or WSL)
#
# Target esp32s3 (emu#006). Unpacks the pinned Espressif QEMU source fresh,
# adds the bridge (qemu/hooks/, bridge/include/mspice_emu.h), applies
# qemu/patches/*.patch and builds qemu-system-xtensa into
#   downloads/esp32/qemu/bin/qemu-system-xtensa
#   downloads/esp32/qemu/share/qemu/esp32s3_rev0_rom.bin  (ROM, from the source)
# Needs: tar, xz, patch, a C compiler, ninja, python3 with venv, pkg-config,
# glib2, pixman, libgcrypt and libslirp with headers
# (Debian/Ubuntu: ninja-build python3-venv libglib2.0-dev libpixman-1-dev
# libgcrypt20-dev libslirp-dev).

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

[ -d qemu/hooks ] || fail "FETCH003: run from the repository root"

d=downloads/esp32
[ -f "$d/qemu-src.tar.xz" ] \
    || fail "EMU008: target 'esp32s3' needs '$d/qemu-src.tar.xz'; run scripts/fetch-esp32.sh"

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

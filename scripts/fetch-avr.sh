#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/fetch-avr.sh    (from the repository root, Linux or WSL)
#
# Target atmega328p (emu#005). Downloads, with pinned URL and SHA-256 through
# scripts/fetch.sh, into downloads/:
#   - simavr 1.7 source (GPL-3.0-or-later)
#   - avr-gcc 15.2.0 toolchain with binutils and avr-libc (x64 Linux build)
# then builds libsimavr and the bridge program
#   downloads/simavr/mspice-emu-simavr  (from simavr/bridge.c)
# Needs: the tools of scripts/fetch.sh, tar, bzip2, make, a C compiler (cc), libelf with headers
# (Debian/Ubuntu: libelf-dev, Arch: libelf).

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

SIMAVR_URL=https://github.com/buserror/simavr/archive/refs/tags/v1.7.tar.gz
SIMAVR_SHA=e7b3d5f0946e84fbe76a37519d0f146d162bbf88641ee91883b3970b02c77093
GCC_URL=https://github.com/ZakKemble/avr-gcc-build/releases/download/v15.2.0-1/avr-gcc-15.2.0-x64-linux.tar.bz2
GCC_SHA=d90765e6d975950afa235aa998122f97aae8b00504399068b6c9d0bf4994b0fe

[ -f simavr/bridge.c ] || fail "FETCH003: run from the repository root"

sh scripts/fetch.sh "$SIMAVR_URL" "$SIMAVR_SHA" downloads/avr/simavr-1.7.tar.gz || exit 1
sh scripts/fetch.sh "$GCC_URL" "$GCC_SHA" downloads/avr/avr-gcc-15.2.0-x64-linux.tar.bz2 || exit 1

# Fresh unpack: the archives are the only source.
rm -rf downloads/avr/simavr-1.7 downloads/avr/avr-gcc-15.2.0-x64-linux
tar -xzf downloads/avr/simavr-1.7.tar.gz -C downloads/avr || fail "FETCH004: cannot unpack simavr"
tar -xjf downloads/avr/avr-gcc-15.2.0-x64-linux.tar.bz2 -C downloads/avr || fail "FETCH004: cannot unpack avr-gcc"

tc=$(pwd)/downloads/avr/avr-gcc-15.2.0-x64-linux
src=downloads/avr/simavr-1.7/simavr
cc=${CC:-cc}

# Serial make: the simavr makefile races with -j.
make -C "$src" CC="$cc" AVR_ROOT="$tc/avr" AVR_INC="$tc/avr" AVR="$tc/bin/avr-" \
    RELEASE=1 libsimavr >downloads/avr/simavr-build.log 2>&1 \
    || fail "FETCH005: simavr build failed, see downloads/avr/simavr-build.log"

lib=$(ls "$src"/obj-*/libsimavr.a 2>/dev/null | head -n 1)
[ -n "$lib" ] || fail "FETCH005: simavr build failed, see downloads/avr/simavr-build.log"

mkdir -p downloads/simavr
"$cc" -O2 -std=gnu99 -Wall -Wextra -I"$src/sim" -I"$src" simavr/bridge.c "$lib" -lelf \
    -o downloads/simavr/mspice-emu-simavr \
    || fail "FETCH005: bridge build failed (libelf headers installed?)"
printf 'fetch-avr: downloads/simavr/mspice-emu-simavr built\n'

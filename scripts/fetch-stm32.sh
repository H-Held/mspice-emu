#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/fetch-stm32.sh    (from the repository root, Linux)
#
# Targets stm32f4 and stm32g0 (emu#007). Downloads, with pinned URL and
# SHA-256 through scripts/fetch.sh, into downloads/stm32/:
#   - Renode 1.17.1 portable release for Linux (MIT, with third-party parts)
#   - Arm GNU Toolchain 15.2.Rel1 arm-none-eabi for x86_64 Linux (GPL with
#     runtime exception, newlib)
# and unpacks them to downloads/renode/ and downloads/arm-none-eabi/. An
# unpacked copy of the pinned archive is kept (stamp file .mspice-sha256).
# Then: scripts/build-examples-stm32.sh.
# Needs: the tools of scripts/fetch.sh, tar, gzip, xz.

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

RENODE_URL=https://github.com/renode/renode/releases/download/v1.17.1/renode-1.17.1.linux-portable.tar.gz
RENODE_SHA=ac94177678f0ad8f76f0a95bb1b8ad666b448d9a71545b1a06c80b3a847f8d9c
GCC_URL=https://developer.arm.com/-/media/Files/downloads/gnu/15.2.rel1/binrel/arm-gnu-toolchain-15.2.rel1-x86_64-arm-none-eabi.tar.xz
GCC_SHA=597893282ac8c6ab1a4073977f2362990184599643b4c5ee34870a8215783a16

[ -f renode/mspice.resc ] || fail "FETCH003: run from the repository root"

d=downloads/stm32
sh scripts/fetch.sh "$RENODE_URL" "$RENODE_SHA" "$d/renode-1.17.1.linux-portable.tar.gz" || exit 1
sh scripts/fetch.sh "$GCC_URL" "$GCC_SHA" "$d/arm-gnu-toolchain-15.2.rel1-x86_64-arm-none-eabi.tar.xz" || exit 1

# unpack <archive> <tar option> <dest> <sha256>: fresh copy unless the stamp
# names the same archive.
unpack() {
    if [ "$(cat "$3/.mspice-sha256" 2>/dev/null)" = "$4" ]; then
        printf 'fetch-stm32: %s already unpacked\n' "$3"
        return 0
    fi
    rm -rf "$3"
    mkdir -p "$3"
    tar "$2" -xf "$1" -C "$3" --strip-components=1 || fail "FETCH004: cannot unpack $1"
    printf '%s\n' "$4" >"$3/.mspice-sha256"
}

unpack "$d/renode-1.17.1.linux-portable.tar.gz" -z downloads/renode "$RENODE_SHA"
unpack "$d/arm-gnu-toolchain-15.2.rel1-x86_64-arm-none-eabi.tar.xz" -J downloads/arm-none-eabi "$GCC_SHA"
printf 'fetch-stm32: downloads/renode/renode and downloads/arm-none-eabi/bin ready\n'

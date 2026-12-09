#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/fetch-verilator.sh    (from the repository root, Linux or WSL)
#
# Target rtl_verilator (emu#008). Downloads the Verilator 5.054 source
# release (LGPL-3.0-only OR Artistic-2.0) with pinned SHA-256 through
# scripts/fetch.sh into downloads/verilator/, then builds and installs it
# into downloads/verilator/install/ (bin/verilator). An install of the
# pinned archive is kept (stamp file .mspice-sha256).
# Needs: the tools of scripts/fetch.sh, tar, gzip, make, a C++ compiler
# (g++ or clang++), autoconf, flex with its header FlexLexer.h (Debian and
# Ubuntu: package libfl-dev), bison, perl, python3. No man pages are built
# (help2man not needed).

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

URL=https://github.com/verilator/verilator/archive/refs/tags/v5.054.tar.gz
SHA=18658731b46922ef660bcb650be0aa503d751e5c17eb9d4644fdfabb11835198

[ -d fpga ] || fail "FETCH003: run from the repository root"

d=downloads/verilator
sh scripts/fetch.sh "$URL" "$SHA" "$d/verilator-5.054.tar.gz" || exit 1

if [ "$(cat "$d/install/.mspice-sha256" 2>/dev/null)" = "$SHA" ]; then
    printf 'fetch-verilator: %s/install already built\n' "$d"
    exit 0
fi

# Fresh unpack and build: the archive is the only source.
rm -rf "$d/verilator-5.054" "$d/install"
tar -xzf "$d/verilator-5.054.tar.gz" -C "$d" || fail "FETCH004: cannot unpack Verilator"
prefix=$(pwd)/$d/install
jobs=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)
log=$(pwd)/$d/build.log
# flex 2.7 (e.g. Arch Linux) declares virtual yyread() in FlexLexer.h; the
# Verilator lexer has its own YY_INPUT, so flex leaves yyread() undefined
# and the link fails. Define it when the header declares it.
cxx=${CXX:-g++}
if printf '#include <FlexLexer.h>\nint yyFlexLexer::yyread(char *b, size_t n) { return LexerInput(b, (int)n); }\n' |
    "$cxx" -fsyntax-only -x c++ - 2>/dev/null; then
    cat >>"$d/verilator-5.054/src/V3ParseLex.cpp" <<'PATCH'

// mspice (scripts/fetch-verilator.sh): flex 2.7 declares yyread().
int V3LexerBase::yyread(char* buf, size_t max_size) {
    return LexerInput(buf, static_cast<int>(max_size));
}
PATCH
fi
(
    cd "$d/verilator-5.054" &&
        autoconf &&
        ./configure --prefix="$prefix" &&
        make -j"$jobs" VL_INST_MAN_FILES= &&
        make VL_INST_MAN_FILES= install
) >"$log" 2>&1 || {
    # Last lines on stderr: CI keeps no files of a failed run.
    tail -n 40 "$log" >&2
    fail "FETCH005: Verilator build failed, see $d/build.log"
}
printf '%s\n' "$SHA" >"$d/install/.mspice-sha256"
printf 'fetch-verilator: %s/install/bin/verilator built\n' "$d"

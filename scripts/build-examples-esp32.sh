#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/build-examples-esp32.sh   (after scripts/fetch-esp32.sh)
#
# Builds the ESP-IDF projects of examples/esp32s3/ (blink, ledc, uart_echo,
# idle, panic, gpio_bank1, uart_route, mem), examples/esp32/ (blink, ledc,
# uart_echo, idle; emu#021; mem, emu#022; missing_pins, emu#044) and
# examples/esp32s3-wifi-http/ for both chips as wifi_http (emu#025)
# with the fetched ESP-IDF v6.1.1 and xtensa-esp-elf into
#   downloads/examples/esp32s3/<name>.bin   (4 MB flash image for QEMU)
#   downloads/examples/esp32/<name>.bin
# The Python packages of ESP-IDF come from PyPI in the exact versions of
# examples/esp32s3/python-requirements.txt (venv downloads/esp32/python).
# Needs: python3 with venv, cmake, ninja.

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

[ -d examples/esp32s3 ] || fail "FETCH003: run from the repository root"

root=$(pwd)
d=$root/downloads/esp32
idf=$d/esp-idf-v6.1.1
tc=$d/xtensa-esp-elf/bin
[ -d "$idf" ] || fail "EMU008: target 'esp32s3' needs 'downloads/esp32/esp-idf-v6.1.1'; run scripts/fetch-esp32.sh"
[ -x "$tc/xtensa-esp32s3-elf-gcc" ] \
    || fail "EMU008: target 'esp32s3' needs 'downloads/esp32/xtensa-esp-elf'; run scripts/fetch-esp32.sh"
[ -x "$tc/xtensa-esp32-elf-gcc" ] \
    || fail "EMU008: target 'esp32' needs 'downloads/esp32/xtensa-esp-elf'; run scripts/fetch-esp32.sh"

# Python environment, made again when the pinned list changes.
req=$root/examples/esp32s3/python-requirements.txt
py=$d/python
if ! cmp -s "$req" "$py/requirements.txt" 2>/dev/null; then
    rm -rf "$py"
    python3 -m venv "$py" || fail "BUILD002: cannot make a Python venv (python3-venv installed?)"
    "$py/bin/pip" install --quiet --disable-pip-version-check -r "$req" \
        >"$d/python-install.log" 2>&1 \
        || fail "BUILD002: Python packages for ESP-IDF not installed, see downloads/esp32/python-install.log"
    cp "$req" "$py/requirements.txt"
fi

export IDF_PATH="$idf" IDF_TOOLS_PATH="$d" IDF_PYTHON_ENV_PATH="$py" IDF_COMPONENT_MANAGER=0
PATH=$tc:$py/bin:$PATH
export PATH

# build <chip> <names>: examples/<chip>/<name> into downloads/examples/<chip>/.
# A <name> of the form <dir>=<name> builds the project examples/<dir> with
# its own sdkconfig.defaults after the chip's (emu#025: esp32s3-wifi-http).
build() {
    chip=$1
    shift
    out=$root/downloads/examples/$chip
    mkdir -p "$out"
    for name in "$@"; do
        src=examples/$chip/$name
        case $name in
        *=*)
            src=examples/${name%%=*}
            name=${name#*=}
            ;;
        esac
        build=$out/build-$name
        # Settings of the project itself (mem: PSRAM, wifi_http) after the shared ones.
        defaults=$root/examples/$chip/sdkconfig.defaults
        [ -f "$src/sdkconfig.defaults" ] \
            && defaults="$defaults;$root/$src/sdkconfig.defaults"
        # Python dependencies: pinned above (idf.py sets the same flag after its check).
        cmake -G Ninja -S "$src" -B "$build" -DIDF_TARGET="$chip" \
            -DSDKCONFIG="$build/sdkconfig" \
            -DSDKCONFIG_DEFAULTS="$defaults" \
            -DPYTHON="$py/bin/python" -DPYTHON_DEPS_CHECKED=1 >"$build.log" 2>&1 \
            && ninja -C "$build" >>"$build.log" 2>&1 \
            || fail "BUILD001: $name does not build, see downloads/examples/$chip/build-$name.log"
        (cd "$build" && "$py/bin/python" -m esptool --chip "$chip" merge-bin --pad-to-size 4MB \
            -o "$out/$name.bin" @flash_args) >>"$build.log" 2>&1 \
            || fail "BUILD001: $name: no flash image, see downloads/examples/$chip/build-$name.log"
    done
    printf 'build-examples-esp32: downloads/examples/%s/{%s}.bin\n' "$chip" \
        "$(echo "$@" | sed 's/[^ ]*=//g' | tr ' ' ',')"
}
build esp32s3 blink ledc uart_echo idle panic gpio_bank1 uart_route mem esp32s3-wifi-http=wifi_http
build esp32 blink ledc uart_echo idle mem missing_pins esp32s3-wifi-http=wifi_http

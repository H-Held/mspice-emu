#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/build-examples-stm32.sh   (after scripts/fetch-stm32.sh)
#
# Builds the example firmware of examples/stm32/ (blink, pwm, adc,
# uart_echo) for STM32F4 and STM32G0 with the fetched Arm toolchain into
# downloads/examples/stm32/<f4|g0>/<name>.elf. Own headers, startup code and
# linker scripts only (R7).

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

tc=downloads/arm-none-eabi/bin
[ -x "$tc/arm-none-eabi-gcc" ] \
    || fail "EMU008: target 'stm32f4' needs '$tc/arm-none-eabi-gcc'; run scripts/fetch-stm32.sh"

for chip in f4 g0; do
    case $chip in
    f4) flags="-mcpu=cortex-m4 -DSTM32F4" ;;
    g0) flags="-mcpu=cortex-m0plus -DSTM32G0" ;;
    esac
    out=downloads/examples/stm32/$chip
    mkdir -p "$out"
    for name in blink pwm adc uart_echo power; do
        # shellcheck disable=SC2086
        "$tc/arm-none-eabi-gcc" $flags -mthumb -Os -std=c11 -Wall -Wextra -Werror \
            -ffreestanding -nostdlib -Wl,--gc-sections -Wl,--no-warn-rwx-segments \
            -T "examples/stm32/$chip.ld" -o "$out/$name.elf" \
            examples/stm32/startup.c "examples/stm32/$name.c" -lgcc \
            || fail "BUILD001: $chip/$name does not compile"
    done
done
printf 'build-examples-stm32: downloads/examples/stm32/{f4,g0}/{blink,pwm,adc,uart_echo,power}.elf\n'

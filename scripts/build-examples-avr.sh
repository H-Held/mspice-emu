#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/build-examples-avr.sh   (after scripts/fetch-avr.sh)
#
# Builds the example firmware of examples/avr/ (blink, pwm, adc, uart_echo)
# with the fetched avr-gcc into downloads/examples/avr/<name>.elf and .hex.

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

tc=downloads/avr/avr-gcc-15.2.0-x64-linux/bin
[ -x "$tc/avr-gcc" ] || fail "EMU008: target 'atmega328p' needs '$tc/avr-gcc'; run scripts/fetch-avr.sh"

out=downloads/examples/avr
mkdir -p "$out"
for name in blink pwm adc uart_echo sleep; do
    "$tc/avr-gcc" -mmcu=atmega328p -DF_CPU=16000000UL -Os -Wall -Wextra -Werror \
        -o "$out/$name.elf" "examples/avr/$name.c" || fail "BUILD001: $name does not compile"
    "$tc/avr-objcopy" -O ihex -R .eeprom "$out/$name.elf" "$out/$name.hex" \
        || fail "BUILD001: $name: no HEX"
done
printf 'build-examples-avr: %s/{blink,pwm,adc,uart_echo,sleep}.{elf,hex}\n' "$out"

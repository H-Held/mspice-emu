# examples

Test firmware used by the acceptance tests: blink, PWM fan with tach
feedback, addressable LED over RMT, ADC read, UART echo. Built against vendor
SDKs that are downloaded, never committed.

`stm32/` (emu#007): blink, pwm, adc, uart_echo for STM32F407 and STM32G071
from one source each (`-DSTM32F4` or `-DSTM32G0`), with an own register
header (`regs.h`), startup code and linker scripts written from the
reference manuals. No ST package (STM32Cube, HAL/LL, CMSIS device headers).
Built by `scripts/build-examples-stm32.sh` into `downloads/examples/stm32/`.

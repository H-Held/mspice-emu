# examples

Test firmware used by the acceptance tests: blink, PWM fan with tach
feedback, addressable LED over RMT, ADC read, UART echo. Built against vendor
SDKs that are downloaded, never committed.

`stm32/` (emu#007): blink, pwm, adc, uart_echo for STM32F407 and STM32G071
from one source each (`-DSTM32F4` or `-DSTM32G0`), with an own register
header (`regs.h`), startup code and linker scripts written from the
reference manuals. No ST package (STM32Cube, HAL/LL, CMSIS device headers).
Built by `scripts/build-examples-stm32.sh` into `downloads/examples/stm32/`.

`rtl/` (emu#008): portable Verilog designs with their pins files for
`rtl_verilator`. `blink.v`: `led` toggles every 1000 rising clock edges.
`echo.v`: `out` takes `in` at each rising clock edge. Built at `serve` time
into `downloads/rtl-cache/`.

`esp32s3/gpio_bank1` (emu#038): plain outputs GPIO36, GPIO40, GPIO48
(`GPIO_OUT1`), register read-back on UART0, a write to the missing GPIO22.

`esp32s3/uart_route` (emu#040): UART1 on TX GPIO3 / RX GPIO46 through the
GPIO matrix, UART0 TX on GPIO5, an echo with commands that move the pins.

`esp32/` (emu#021): ESP-IDF blink (GPIO2 and GPIO33), ledc (high and low
speed channel), uart_echo, idle and missing_pins (emu#044: writes to the
missing GPIO24, GPIO28 to GPIO31, then GPIO4 toggles) for the ESP32
(classic), settings in
`esp32/sdkconfig.defaults`. Built by `scripts/build-examples-esp32.sh`
(with `esp32s3/`) into `downloads/examples/esp32/`.

`esp32s3-wifi-http/` (emu#025): ESP-IDF project that joins the simulated
access point of its `cosim.toml` (WPA2-PSK), gets an address by DHCP,
fetches `http://192.168.4.1:18080/hello` (port 18080 of the host through
the access point's NAT) and prints the body on UART0. Plain `esp_wifi`
code; the build replaces ESP-IDF's `esp_wifi` with the shim
`components/esp_wifi/`. Built for both chips as `wifi_http.bin` by
`scripts/build-examples-esp32.sh`. See [docs/wifi.md](../docs/wifi.md).

`esp32s3-upload/` (emu#023): auto-reset circuit of an ESP32-S3 board
(USB-UART DTR/RTS, two NPN, EN with and without RC delay) as MSpice
netlists with the co-simulation pin map, for `serve --serial` and
`mspice-emu upload`. See its README.

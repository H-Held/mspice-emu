# 014 - Progress

- 2026-12-11: new test `elf_device_name_without_nul_is_emu011`
  (`cli/tests/avr.rs`): builds `blink.c` for atmega328p, fills the device
  name in `.note.gnu.avr.deviceinfo` with `x` to the section end. Before the
  fix: `is not for atmega328p` (name read past the section); after: the
  bad-firmware text of `EMU011`. The unchanged ELF still gives the HEX events.
- 2026-12-11: `simavr/bridge.c` `elf_device`: name bounded by the section end
  (`memchr`, `%.*s`); no NUL -> `not_valid()` (EMU011). Name exactly at the
  section end: empty name as before.
- AVR tests: 16 passed (bridge built with `scripts/fetch-avr.sh` in the
  worktree).

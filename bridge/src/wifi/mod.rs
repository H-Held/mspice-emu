// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Wi-Fi station and access point on the simulated radio medium (emu#025).
//! The firmware keeps the ESP-IDF `esp_wifi` API; a shim component
//! (`examples/components/esp_wifi/`) sends [`msg::Command`]s through the
//! QEMU device `mspice-wifi` and gets [`msg::Event`]s back. The 802.11
//! MAC of every node runs here ([`World`]), frames travel over
//! [`crate::radio::Medium`]. Simulated access points (`[[radio.ap]]`)
//! hand out addresses by DHCP and can bridge to the host by user-mode NAT.
//! Docs: `docs/wifi.md`.

pub mod frame;
pub mod msg;
mod net;
mod world;

pub use world::{Output, World, reason};

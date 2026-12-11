// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Channels, path loss, walls, band overlap, noise. Pure functions.

use std::fmt;

use super::RadioError;

/// Speed of light in m/s (exact, SI).
const SPEED_OF_LIGHT: f64 = 299_792_458.0;

/// Shorter distances count as this one: free-space loss has no meaning in
/// the near field and is infinite at 0 m (assumed, 2026-12-11).
pub const MIN_DISTANCE_M: f64 = 0.1;

/// Thermal noise density at 290 K in dBm/Hz.
const THERMAL_NOISE_DBM_HZ: f64 = -174.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelKind {
    /// 2.4 GHz Wi-Fi, channels 1 to 13, 20 MHz.
    Wifi,
    /// Bluetooth Low Energy, channel index 0 to 39, 2 MHz.
    Ble,
}

impl fmt::Display for ChannelKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Wifi => "wifi",
            Self::Ble => "ble",
        })
    }
}

/// One radio channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Channel {
    kind: ChannelKind,
    number: u8,
}

impl Channel {
    /// Wi-Fi 1..=13, BLE 0..=39 (link layer channel index); else `EMU061`.
    pub fn new(kind: ChannelKind, number: i64) -> Result<Self, RadioError> {
        let range = match kind {
            ChannelKind::Wifi => 1..=13,
            ChannelKind::Ble => 0..=39,
        };
        match u8::try_from(number) {
            Ok(n) if range.contains(&n) => Ok(Self { kind, number: n }),
            _ => Err(RadioError::InvalidChannel {
                channel: number,
                kind,
            }),
        }
    }

    pub fn wifi(number: i64) -> Result<Self, RadioError> {
        Self::new(ChannelKind::Wifi, number)
    }

    pub fn ble(number: i64) -> Result<Self, RadioError> {
        Self::new(ChannelKind::Ble, number)
    }

    pub const fn kind(self) -> ChannelKind {
        self.kind
    }

    pub const fn number(self) -> u8 {
        self.number
    }

    /// Centre frequency in MHz. Wi-Fi: 2407 + 5 n. BLE: advertising 37,
    /// 38, 39 at 2402, 2426, 2480; data 0..=10 at 2404 + 2 n, 11..=36 at
    /// 2406 + 2 n (Bluetooth Core, LE channel index).
    pub fn centre_mhz(self) -> f64 {
        let n = f64::from(self.number);
        match (self.kind, self.number) {
            (ChannelKind::Wifi, _) => 2407.0 + 5.0 * n,
            (ChannelKind::Ble, 37) => 2402.0,
            (ChannelKind::Ble, 38) => 2426.0,
            (ChannelKind::Ble, 39) => 2480.0,
            (ChannelKind::Ble, 0..=10) => 2404.0 + 2.0 * n,
            (ChannelKind::Ble, _) => 2406.0 + 2.0 * n,
        }
    }

    /// Occupied bandwidth in MHz (rectangular model).
    pub fn bandwidth_mhz(self) -> f64 {
        match self.kind {
            ChannelKind::Wifi => 20.0,
            ChannelKind::Ble => 2.0,
        }
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind, self.number)
    }
}

pub fn distance_m(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Log-distance path loss in dB: free space at 1 m plus `10 n log10(d)`.
/// `n = 2` is exactly free space (Friis).
pub fn path_loss_db(distance_m: f64, freq_mhz: f64, exponent: f64) -> f64 {
    let d = distance_m.max(MIN_DISTANCE_M);
    let at_1m = 20.0 * (4.0 * std::f64::consts::PI * freq_mhz * 1e6 / SPEED_OF_LIGHT).log10();
    at_1m + 10.0 * exponent * d.log10()
}

fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Whether the path from `p` to `q` (x/y) crosses the wall from `a` to `b`.
/// Touching counts; a path along the wall does not.
pub fn crosses(p: [f64; 2], q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let d1 = orient(a, b, p);
    let d2 = orient(a, b, q);
    if d1 == 0.0 && d2 == 0.0 {
        return false;
    }
    let d3 = orient(p, q, a);
    let d4 = orient(p, q, b);
    d1 * d2 <= 0.0 && d3 * d4 <= 0.0
}

/// Part of a transmitter's power that falls into a receiver's band, 0 to 1.
pub fn band_fraction(tx_centre: f64, tx_width: f64, rx_centre: f64, rx_width: f64) -> f64 {
    let lo = (tx_centre - tx_width / 2.0).max(rx_centre - rx_width / 2.0);
    let hi = (tx_centre + tx_width / 2.0).min(rx_centre + rx_width / 2.0);
    if hi <= lo { 0.0 } else { (hi - lo) / tx_width }
}

/// Noise floor in dBm: thermal noise in the band plus the noise figure.
pub fn noise_dbm(width_mhz: f64, noise_figure_db: f64) -> f64 {
    THERMAL_NOISE_DBM_HZ + 10.0 * (width_mhz * 1e6).log10() + noise_figure_db
}

pub fn dbm_to_mw(dbm: f64) -> f64 {
    10f64.powf(dbm / 10.0)
}

pub fn mw_to_db(mw: f64) -> f64 {
    10.0 * mw.log10()
}

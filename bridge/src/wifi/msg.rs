// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Messages between the `esp_wifi` shim in the firmware and the bridge
//! (emu#025). Binary, little endian; the QEMU device `mspice-wifi` carries
//! them unchanged (line protocol: `wifi <ps> <hex>`). Layout: first byte
//! the type, then the fields below. Strings: length byte, bytes. The shim
//! (`examples/components/esp_wifi/mspice_wifi.c`) has the same layout.

/// Largest message: type, interface, RSSI and an Ethernet frame of 1514
/// bytes, with room.
pub const MAX_LEN: usize = 1600;

/// Interface of a frame: station or access point (`wifi_interface_t`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Iface {
    Sta = 0,
    Ap = 1,
}

/// Network seen by a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanRecord {
    pub bssid: [u8; 6],
    pub ssid: Vec<u8>,
    pub channel: u8,
    pub rssi: i8,
    /// `wifi_auth_mode_t`: 0 open, 3 WPA2-PSK.
    pub authmode: u8,
}

/// Access point settings of `START` (`wifi_ap_config_t`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApSettings {
    pub ssid: Vec<u8>,
    pub password: Vec<u8>,
    pub channel: u8,
    pub max_connection: u8,
    pub hidden: bool,
}

/// Firmware to bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// `esp_wifi_start`: `mode` 1 station, 2 access point, 3 both.
    Start {
        mode: u8,
        sta_mac: [u8; 6],
        ap_mac: [u8; 6],
        ap: ApSettings,
    },
    /// `esp_wifi_stop`.
    Stop,
    /// `esp_wifi_connect` with the station config. `channel` 0: any.
    Connect {
        ssid: Vec<u8>,
        password: Vec<u8>,
        bssid: Option<[u8; 6]>,
        channel: u8,
    },
    /// `esp_wifi_disconnect`.
    Disconnect,
    /// `esp_wifi_scan_start`. Empty `ssid`: every network; `channel` 0:
    /// channels 1 to 13. `dwell_ms`: time per channel.
    Scan {
        ssid: Vec<u8>,
        channel: u8,
        show_hidden: bool,
        dwell_ms: u16,
    },
    /// Ethernet frame to send on `iface`.
    Tx { iface: Iface, frame: Vec<u8> },
    /// `esp_wifi_deauth_sta`: `aid` 0: every station.
    DeauthSta { aid: u16 },
}

/// Bridge to firmware.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// `status` 0: done, 1: failed (station busy connecting).
    ScanDone {
        status: u8,
        records: Vec<ScanRecord>,
    },
    StaConnected {
        bssid: [u8; 6],
        ssid: Vec<u8>,
        channel: u8,
        authmode: u8,
        aid: u16,
        rssi: i8,
    },
    StaDisconnected {
        bssid: [u8; 6],
        ssid: Vec<u8>,
        reason: u16,
        rssi: i8,
    },
    ApStaConnected {
        mac: [u8; 6],
        aid: u16,
    },
    ApStaDisconnected {
        mac: [u8; 6],
        aid: u16,
        reason: u16,
    },
    /// Ethernet frame received on `iface`; `rssi` of its radio frame.
    Rx {
        iface: Iface,
        rssi: i8,
        frame: Vec<u8>,
    },
}

const START: u8 = 0x01;
const STOP: u8 = 0x02;
const CONNECT: u8 = 0x03;
const DISCONNECT: u8 = 0x04;
const SCAN: u8 = 0x05;
const TX: u8 = 0x06;
const DEAUTH_STA: u8 = 0x07;

const SCAN_DONE: u8 = 0x81;
const STA_CONNECTED: u8 = 0x82;
const STA_DISCONNECTED: u8 = 0x83;
const AP_STA_CONNECTED: u8 = 0x84;
const AP_STA_DISCONNECTED: u8 = 0x85;
const RX: u8 = 0x86;

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Option<u8> {
        let (&first, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(first)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.bytes.len() < n {
            return None;
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Some(head)
    }

    fn mac(&mut self) -> Option<[u8; 6]> {
        self.take(6)?.try_into().ok()
    }

    fn text(&mut self) -> Option<Vec<u8>> {
        let n = usize::from(self.u8()?);
        Some(self.take(n)?.to_vec())
    }

    fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes).to_vec()
    }

    fn end(&self) -> Option<()> {
        self.bytes.is_empty().then_some(())
    }
}

fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    let n = text.len().min(255);
    out.push(n as u8);
    out.extend_from_slice(&text[..n]);
}

impl Command {
    /// `None`: unknown type, short or long message.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader { bytes };
        let command = match r.u8()? {
            START => {
                let mode = r.u8()?;
                let sta_mac = r.mac()?;
                let ap_mac = r.mac()?;
                let channel = r.u8()?;
                let max_connection = r.u8()?;
                let hidden = r.u8()? != 0;
                let ssid = r.text()?;
                let password = r.text()?;
                Self::Start {
                    mode,
                    sta_mac,
                    ap_mac,
                    ap: ApSettings {
                        ssid,
                        password,
                        channel,
                        max_connection,
                        hidden,
                    },
                }
            }
            STOP => Self::Stop,
            CONNECT => {
                let ssid = r.text()?;
                let password = r.text()?;
                let bssid_set = r.u8()? != 0;
                let bssid = r.mac()?;
                let channel = r.u8()?;
                Self::Connect {
                    ssid,
                    password,
                    bssid: bssid_set.then_some(bssid),
                    channel,
                }
            }
            DISCONNECT => Self::Disconnect,
            SCAN => {
                let ssid = r.text()?;
                let channel = r.u8()?;
                let show_hidden = r.u8()? != 0;
                let dwell_ms = r.u16()?;
                Self::Scan {
                    ssid,
                    channel,
                    show_hidden,
                    dwell_ms,
                }
            }
            TX => {
                let iface = match r.u8()? {
                    0 => Iface::Sta,
                    1 => Iface::Ap,
                    _ => return None,
                };
                let frame = r.rest();
                if frame.len() < 14 {
                    return None;
                }
                Self::Tx { iface, frame }
            }
            DEAUTH_STA => Self::DeauthSta { aid: r.u16()? },
            _ => return None,
        };
        r.end()?;
        Some(command)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Start {
                mode,
                sta_mac,
                ap_mac,
                ap,
            } => {
                out.extend([START, *mode]);
                out.extend(sta_mac);
                out.extend(ap_mac);
                out.extend([ap.channel, ap.max_connection, u8::from(ap.hidden)]);
                put_text(&mut out, &ap.ssid);
                put_text(&mut out, &ap.password);
            }
            Self::Stop => out.push(STOP),
            Self::Connect {
                ssid,
                password,
                bssid,
                channel,
            } => {
                out.push(CONNECT);
                put_text(&mut out, ssid);
                put_text(&mut out, password);
                out.push(u8::from(bssid.is_some()));
                out.extend(bssid.unwrap_or_default());
                out.push(*channel);
            }
            Self::Disconnect => out.push(DISCONNECT),
            Self::Scan {
                ssid,
                channel,
                show_hidden,
                dwell_ms,
            } => {
                out.push(SCAN);
                put_text(&mut out, ssid);
                out.extend([*channel, u8::from(*show_hidden)]);
                out.extend(dwell_ms.to_le_bytes());
            }
            Self::Tx { iface, frame } => {
                out.extend([TX, *iface as u8]);
                out.extend(frame);
            }
            Self::DeauthSta { aid } => {
                out.push(DEAUTH_STA);
                out.extend(aid.to_le_bytes());
            }
        }
        out
    }
}

impl Event {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::ScanDone { status, records } => {
                out.extend([SCAN_DONE, *status, records.len().min(255) as u8]);
                for record in records.iter().take(255) {
                    out.extend(record.bssid);
                    out.extend([record.channel, record.rssi as u8, record.authmode]);
                    put_text(&mut out, &record.ssid);
                }
            }
            Self::StaConnected {
                bssid,
                ssid,
                channel,
                authmode,
                aid,
                rssi,
            } => {
                out.push(STA_CONNECTED);
                out.extend(bssid);
                out.extend([*channel, *authmode]);
                out.extend(aid.to_le_bytes());
                out.push(*rssi as u8);
                put_text(&mut out, ssid);
            }
            Self::StaDisconnected {
                bssid,
                ssid,
                reason,
                rssi,
            } => {
                out.push(STA_DISCONNECTED);
                out.extend(bssid);
                out.extend(reason.to_le_bytes());
                out.push(*rssi as u8);
                put_text(&mut out, ssid);
            }
            Self::ApStaConnected { mac, aid } => {
                out.push(AP_STA_CONNECTED);
                out.extend(mac);
                out.extend(aid.to_le_bytes());
            }
            Self::ApStaDisconnected { mac, aid, reason } => {
                out.push(AP_STA_DISCONNECTED);
                out.extend(mac);
                out.extend(aid.to_le_bytes());
                out.extend(reason.to_le_bytes());
            }
            Self::Rx { iface, rssi, frame } => {
                out.extend([RX, *iface as u8, *rssi as u8]);
                out.extend(frame);
            }
        }
        out
    }

    /// `None`: unknown type, short or long message.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader { bytes };
        let event = match r.u8()? {
            SCAN_DONE => {
                let status = r.u8()?;
                let count = r.u8()?;
                let mut records = Vec::new();
                for _ in 0..count {
                    let bssid = r.mac()?;
                    let channel = r.u8()?;
                    let rssi = r.u8()? as i8;
                    let authmode = r.u8()?;
                    let ssid = r.text()?;
                    records.push(ScanRecord {
                        bssid,
                        ssid,
                        channel,
                        rssi,
                        authmode,
                    });
                }
                Self::ScanDone { status, records }
            }
            STA_CONNECTED => {
                let bssid = r.mac()?;
                let channel = r.u8()?;
                let authmode = r.u8()?;
                let aid = r.u16()?;
                let rssi = r.u8()? as i8;
                let ssid = r.text()?;
                Self::StaConnected {
                    bssid,
                    ssid,
                    channel,
                    authmode,
                    aid,
                    rssi,
                }
            }
            STA_DISCONNECTED => {
                let bssid = r.mac()?;
                let reason = r.u16()?;
                let rssi = r.u8()? as i8;
                let ssid = r.text()?;
                Self::StaDisconnected {
                    bssid,
                    ssid,
                    reason,
                    rssi,
                }
            }
            AP_STA_CONNECTED => Self::ApStaConnected {
                mac: r.mac()?,
                aid: r.u16()?,
            },
            AP_STA_DISCONNECTED => Self::ApStaDisconnected {
                mac: r.mac()?,
                aid: r.u16()?,
                reason: r.u16()?,
            },
            RX => {
                let iface = match r.u8()? {
                    0 => Iface::Sta,
                    1 => Iface::Ap,
                    _ => return None,
                };
                let rssi = r.u8()? as i8;
                Self::Rx {
                    iface,
                    rssi,
                    frame: r.rest(),
                }
            }
            _ => return None,
        };
        r.end()?;
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_round_trip() {
        let commands = [
            Command::Start {
                mode: 3,
                sta_mac: [1, 2, 3, 4, 5, 6],
                ap_mac: [1, 2, 3, 4, 5, 7],
                ap: ApSettings {
                    ssid: b"esp".to_vec(),
                    password: b"12345678".to_vec(),
                    channel: 6,
                    max_connection: 4,
                    hidden: true,
                },
            },
            Command::Stop,
            Command::Connect {
                ssid: b"home".to_vec(),
                password: Vec::new(),
                bssid: Some([2, 0, 0, 0, 0, 1]),
                channel: 11,
            },
            Command::Connect {
                ssid: b"home".to_vec(),
                password: b"secret12".to_vec(),
                bssid: None,
                channel: 0,
            },
            Command::Disconnect,
            Command::Scan {
                ssid: Vec::new(),
                channel: 0,
                show_hidden: false,
                dwell_ms: 120,
            },
            Command::Tx {
                iface: Iface::Ap,
                frame: vec![0xff; 60],
            },
            Command::DeauthSta { aid: 2 },
        ];
        for command in commands {
            assert_eq!(Command::decode(&command.encode()), Some(command.clone()));
        }
    }

    #[test]
    fn events_round_trip() {
        let events = [
            Event::ScanDone {
                status: 0,
                records: vec![ScanRecord {
                    bssid: [2, 0, 0, 0, 0, 1],
                    ssid: b"home".to_vec(),
                    channel: 6,
                    rssi: -48,
                    authmode: 3,
                }],
            },
            Event::StaConnected {
                bssid: [2, 0, 0, 0, 0, 1],
                ssid: b"home".to_vec(),
                channel: 6,
                authmode: 3,
                aid: 1,
                rssi: -40,
            },
            Event::StaDisconnected {
                bssid: [0; 6],
                ssid: b"home".to_vec(),
                reason: 201,
                rssi: -128,
            },
            Event::ApStaConnected {
                mac: [1; 6],
                aid: 1,
            },
            Event::ApStaDisconnected {
                mac: [1; 6],
                aid: 1,
                reason: 8,
            },
            Event::Rx {
                iface: Iface::Sta,
                rssi: -60,
                frame: vec![1; 64],
            },
        ];
        for event in events {
            assert_eq!(Event::decode(&event.encode()), Some(event.clone()));
        }
    }

    #[test]
    fn broken_commands_are_none() {
        // Negative: unknown type, short, trailing bytes, short frame, bad iface.
        assert_eq!(Command::decode(&[]), None);
        assert_eq!(Command::decode(&[0x7f]), None);
        assert_eq!(Command::decode(&[CONNECT, 4, b'h']), None);
        assert_eq!(Command::decode(&[STOP, 0]), None);
        assert_eq!(Command::decode(&[TX, 0, 1, 2, 3]), None);
        assert_eq!(Command::decode(&[TX, 2].repeat(10)), None);
        assert_eq!(Event::decode(&[RX, 5, 0]), None);
    }
}

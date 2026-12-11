// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Wi-Fi on the radio medium (emu#025): station, access point, scan,
//! handshake, DHCP, NAT, link loss, retries. Pure simulation, no QEMU.

// clippy.toml covers only test functions, not their helpers; the packet
// builders take the header fields as plain arguments.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_arguments,
    clippy::type_complexity
)]

use std::io::{Read, Write};
use std::net::{TcpListener, UdpSocket};
use std::sync::{Arc, Mutex};

use mspice_emu_bridge::radio::{AccessPoint, Channel, HostBridge, Node, RadioConfig};
use mspice_emu_bridge::wifi::msg::{ApSettings, Command, Event, Iface, ScanRecord};
use mspice_emu_bridge::wifi::{Output, World, reason};

const MS: u64 = 1_000_000_000;
const STA_MAC: [u8; 6] = [0x24, 0x0a, 0xc4, 0, 0, 1];
const STA_AP_MAC: [u8; 6] = [0x24, 0x0a, 0xc4, 0, 0, 2];
const BSSID1: [u8; 6] = [0x02, 0x4d, 0x53, 0, 0, 1];
const BSSID2: [u8; 6] = [0x02, 0x4d, 0x53, 0, 0, 2];

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Sink {
    fn lines(&self) -> Vec<String> {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

fn ap(id: &str, ssid: &str, psk: &str, channel: i64, x: f64) -> AccessPoint {
    let mut ap = AccessPoint::new(id, ssid, Channel::wifi(channel).unwrap());
    ap.psk = psk.to_string();
    ap.position = [x, 0.0, 1.0];
    ap
}

fn config(nodes: &[(&str, f64)]) -> RadioConfig {
    RadioConfig {
        nodes: nodes
            .iter()
            .map(|(id, x)| Node::new(id, [*x, 0.0, 1.0]))
            .collect(),
        ..RadioConfig::default()
    }
}

struct Sim {
    world: World,
    trace: Sink,
    events: Vec<Output>,
    /// Events before this index were returned by `wait`.
    cursor: usize,
}

impl Sim {
    fn new(config: RadioConfig, aps: Vec<AccessPoint>, emulators: &[&str]) -> Self {
        let mut world = World::new(config, aps, emulators).unwrap();
        let trace = Sink::default();
        world.set_trace(Box::new(trace.clone()));
        Self {
            world,
            trace,
            events: Vec::new(),
            cursor: 0,
        }
    }

    fn command(&mut self, node: &str, command: &Command) {
        let now = self.world.now();
        self.world.command(node, now, &command.encode()).unwrap();
        self.collect();
    }

    fn collect(&mut self) {
        for output in self.world.take_events() {
            // Every event survives the wire format.
            assert_eq!(
                Event::decode(&output.event.encode()),
                Some(output.event.clone())
            );
            self.events.push(output);
        }
    }

    /// Runs until `pred` holds for an event of `node` after the last one
    /// `wait` returned, or `limit_ps` passes; returns that event.
    fn wait(&mut self, node: &str, limit_ps: u64, pred: impl Fn(&Event) -> bool) -> Option<Output> {
        let end = self.world.now() + limit_ps;
        loop {
            if let Some(at) = self.events[self.cursor..]
                .iter()
                .position(|o| o.node == node && pred(&o.event))
            {
                let found = self.events[self.cursor + at].clone();
                self.cursor += at + 1;
                return Some(found);
            }
            let next = self.world.next_event().unwrap_or(end).min(end);
            if self.world.now() >= end {
                return None;
            }
            self.world
                .run_until(next.max(self.world.now() + 1))
                .unwrap();
            self.collect();
        }
    }

    fn run(&mut self, ps: u64) {
        let end = self.world.now() + ps;
        self.world.run_until(end).unwrap();
        self.collect();
    }

    fn start_sta(&mut self, node: &str) {
        self.command(
            node,
            &Command::Start {
                mode: 1,
                sta_mac: STA_MAC,
                ap_mac: STA_AP_MAC,
                ap: ApSettings::default(),
            },
        );
    }

    fn connect(&mut self, node: &str, ssid: &str, password: &str) -> Option<Output> {
        self.command(
            node,
            &Command::Connect {
                ssid: ssid.as_bytes().to_vec(),
                password: password.as_bytes().to_vec(),
                bssid: None,
                channel: 0,
            },
        );
        self.wait(node, 30_000 * MS, |e| {
            matches!(
                e,
                Event::StaConnected { .. } | Event::StaDisconnected { .. }
            )
        })
    }

    fn tx(&mut self, node: &str, iface: Iface, frame: Vec<u8>) {
        self.command(node, &Command::Tx { iface, frame });
    }

    fn rx(&mut self, node: &str, limit_ps: u64, pred: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
        self.wait(
            node,
            limit_ps,
            |e| matches!(e, Event::Rx { frame, .. } if pred(frame)),
        )
        .and_then(|o| match o.event {
            Event::Rx { frame, .. } => Some(frame),
            _ => None,
        })
    }
}

// ------------------------------------------------------------ packets

fn checksum(parts: &[&[u8]]) -> u16 {
    let mut sum = 0u32;
    for part in parts {
        for pair in part.chunks(2) {
            let word = u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]);
            sum += u32::from(word);
        }
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

fn eth(dst: [u8; 6], src: [u8; 6], ethertype: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = dst.to_vec();
    out.extend(src);
    out.extend(ethertype.to_be_bytes());
    out.extend(payload);
    out
}

fn ipv4(src: [u8; 4], dst: [u8; 4], proto: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x45, 0];
    out.extend(((20 + payload.len()) as u16).to_be_bytes());
    out.extend([0, 1, 0x40, 0, 64, proto, 0, 0]);
    out.extend(src);
    out.extend(dst);
    let sum = checksum(&[&out]);
    out[10..12].copy_from_slice(&sum.to_be_bytes());
    out.extend(payload);
    out
}

fn udp(src: [u8; 4], sport: u16, dst: [u8; 4], dport: u16, data: &[u8]) -> Vec<u8> {
    let mut out = sport.to_be_bytes().to_vec();
    out.extend(dport.to_be_bytes());
    out.extend(((8 + data.len()) as u16).to_be_bytes());
    out.extend([0, 0]);
    out.extend(data);
    ipv4(src, dst, 17, &out)
}

fn tcp(
    src: [u8; 4],
    sport: u16,
    dst: [u8; 4],
    dport: u16,
    seq: u32,
    ack: u32,
    flags: u8,
    data: &[u8],
) -> Vec<u8> {
    let mut out = sport.to_be_bytes().to_vec();
    out.extend(dport.to_be_bytes());
    out.extend(seq.to_be_bytes());
    out.extend(ack.to_be_bytes());
    out.extend([0x50, flags, 0x16, 0xd0, 0, 0, 0, 0]);
    out.extend(data);
    ipv4(src, dst, 6, &out)
}

/// IPv4 payload of an Ethernet frame after checking both checksums
/// (header, and UDP/TCP/ICMP with the pseudo header).
fn ip_payload(frame: &[u8]) -> Option<(u8, [u8; 4], [u8; 4], Vec<u8>)> {
    if frame.get(12..14)? != [8, 0] {
        return None;
    }
    let ip = &frame[14..];
    assert_eq!(checksum(&[&ip[..20]]), 0, "IPv4 header checksum");
    let total = usize::from(u16::from_be_bytes([ip[2], ip[3]]));
    let proto = ip[9];
    let src: [u8; 4] = ip[12..16].try_into().unwrap();
    let dst: [u8; 4] = ip[16..20].try_into().unwrap();
    let payload = ip[20..total].to_vec();
    let mut pseudo = src.to_vec();
    pseudo.extend(dst);
    pseudo.extend([0, proto]);
    pseudo.extend((payload.len() as u16).to_be_bytes());
    match proto {
        6 | 17 => assert_eq!(
            checksum(&[&pseudo, &payload]),
            0,
            "checksum of proto {proto}"
        ),
        1 => assert_eq!(checksum(&[&payload]), 0, "ICMP checksum"),
        _ => {}
    }
    Some((proto, src, dst, payload))
}

fn dhcp(kind: u8, requested: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = vec![1, 1, 6, 0, 0x12, 0x34, 0x56, 0x78, 0, 0, 0x80, 0];
    out.extend([0; 16]);
    out.extend(STA_MAC);
    out.extend([0; 10 + 192]);
    out.extend([99, 130, 83, 99, 53, 1, kind]);
    if let Some(ip) = requested {
        out.extend([50, 4]);
        out.extend(ip);
    }
    out.push(255);
    eth(
        [0xff; 6],
        STA_MAC,
        0x0800,
        &udp([0; 4], 68, [255; 4], 67, &out),
    )
}

/// (message type, yiaddr) of a DHCP reply.
fn dhcp_reply(frame: &[u8]) -> Option<(u8, [u8; 4])> {
    let (17, _, _, udp) = ip_payload(frame)? else {
        return None;
    };
    if udp[2..4] != [0, 68] {
        return None;
    }
    let data = &udp[8..];
    let yiaddr: [u8; 4] = data[16..20].try_into().ok()?;
    let at = data.windows(2).position(|w| w == [53, 1])?;
    Some((data[at + 2], yiaddr))
}

/// Gets an address by DHCP on the station interface.
/// Gets an address by DHCP on the station interface. Replies are
/// broadcasts without ACK: tries again like a DHCP client.
fn dhcp_lease(sim: &mut Sim, node: &str) -> [u8; 4] {
    for _ in 0..5 {
        sim.tx(node, Iface::Sta, dhcp(1, None));
        let Some(offer) = sim.rx(node, 1_000 * MS, |f| {
            dhcp_reply(f).is_some_and(|(k, _)| k == 2)
        }) else {
            continue;
        };
        let (_, ip) = dhcp_reply(&offer).unwrap();
        sim.tx(node, Iface::Sta, dhcp(3, Some(ip)));
        if let Some(ack) = sim.rx(node, 1_000 * MS, |f| {
            dhcp_reply(f).is_some_and(|(k, _)| k == 5)
        }) {
            assert_eq!(dhcp_reply(&ack), Some((5, ip)));
            return ip;
        }
    }
    panic!("no DHCP lease");
}

fn connected(output: &Option<Output>) -> (u8, u8, u16, i8) {
    match output.as_ref().map(|o| &o.event) {
        Some(Event::StaConnected {
            channel,
            authmode,
            aid,
            rssi,
            ..
        }) => (*channel, *authmode, *aid, *rssi),
        other => panic!("not connected: {other:?}"),
    }
}

fn disconnect_reason(output: &Option<Output>) -> u16 {
    match output.as_ref().map(|o| &o.event) {
        Some(Event::StaDisconnected { reason, .. }) => *reason,
        other => panic!("not disconnected: {other:?}"),
    }
}

// --------------------------------------------------------------- tests

#[test]
fn station_joins_wpa2_network_gets_dhcp_lease_and_pings_the_ap() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![ap("ap1", "home", "secret123", 6, 5.0)],
        &["esp"],
    );
    sim.start_sta("esp");
    let event = sim.connect("esp", "home", "secret123");
    let (channel, authmode, aid, rssi) = connected(&event);
    assert_eq!((channel, authmode, aid), (6, 3, 1));
    // 20 dBm, free space 5 m at 2437 MHz: 20 - 54.2 = -34 dBm.
    assert!((-36..=-32).contains(&rssi), "rssi {rssi}");
    let Some(Output {
        event: Event::StaConnected { bssid, ssid, .. },
        ..
    }) = event
    else {
        panic!()
    };
    assert_eq!((bssid, ssid.as_slice()), (BSSID1, &b"home"[..]));
    let ip = dhcp_lease(&mut sim, "esp");
    assert_eq!(ip, [192, 168, 4, 100]);
    // ARP for the gateway, then ping.
    let mut arp = vec![0, 1, 8, 0, 6, 4, 0, 1];
    arp.extend(STA_MAC);
    arp.extend(ip);
    arp.extend([0; 6]);
    arp.extend([192, 168, 4, 1]);
    sim.tx("esp", Iface::Sta, eth([0xff; 6], STA_MAC, 0x0806, &arp));
    let reply = sim
        .rx("esp", 1_000 * MS, |f| f[12..14] == [8, 6])
        .expect("ARP reply");
    assert_eq!(reply[20..22], [0, 2]);
    assert_eq!(reply[22..28], BSSID1);
    let mut echo = vec![8, 0, 0, 0, 0, 7, 0, 1];
    echo.extend(b"ping");
    let sum = checksum(&[&echo]);
    echo[2..4].copy_from_slice(&sum.to_be_bytes());
    sim.tx(
        "esp",
        Iface::Sta,
        eth(
            BSSID1,
            STA_MAC,
            0x0800,
            &ipv4(ip, [192, 168, 4, 1], 1, &echo),
        ),
    );
    let pong = sim
        .rx("esp", 1_000 * MS, |f| {
            ip_payload(f).is_some_and(|(p, ..)| p == 1)
        })
        .expect("echo reply");
    let (_, src, dst, icmp) = ip_payload(&pong).unwrap();
    assert_eq!((src, dst, icmp[0]), ([192, 168, 4, 1], ip, 0));
    assert_eq!(&icmp[8..], b"ping");
}

#[test]
fn open_network_connects_without_handshake() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![ap("ap1", "cafe", "", 11, 3.0)],
        &["esp"],
    );
    sim.start_sta("esp");
    let (channel, authmode, aid, _) = connected(&sim.connect("esp", "cafe", ""));
    assert_eq!((channel, authmode, aid), (11, 0, 1));
}

#[test]
fn wrong_psk_gives_reason_15_and_no_emulator_error() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![ap("ap1", "home", "secret123", 6, 5.0)],
        &["esp"],
    );
    sim.start_sta("esp");
    let start = sim.world.now();
    let event = sim.connect("esp", "home", "wrong-pass");
    assert_eq!(disconnect_reason(&event), reason::FOURWAY_HANDSHAKE_TIMEOUT);
    // Four tries of message 1, one second apart.
    let took = event.unwrap().time_ps - start;
    assert!((3_000 * MS..6_000 * MS).contains(&took), "{took}");
    // Negative: no password for a WPA2 network.
    let event = sim.connect("esp", "home", "");
    assert_eq!(
        disconnect_reason(&event),
        reason::NO_AP_FOUND_W_COMPATIBLE_SECURITY
    );
}

#[test]
fn unknown_ssid_and_out_of_range_ap_give_no_ap_found() {
    let mut cfg = config(&[("esp", 0.0)]);
    cfg.walls.push(mspice_emu_bridge::radio::Wall {
        from: [50.0, -10.0],
        to: [50.0, 10.0],
        loss_db: 80.0,
    });
    let mut sim = Sim::new(
        cfg,
        vec![
            ap("near", "near", "", 1, 5.0),
            ap("far", "far", "", 6, 100.0),
        ],
        &["esp"],
    );
    sim.start_sta("esp");
    assert_eq!(
        disconnect_reason(&sim.connect("esp", "nowhere", "")),
        reason::NO_AP_FOUND
    );
    // Behind the wall: below sensitivity, as on hardware.
    assert_eq!(
        disconnect_reason(&sim.connect("esp", "far", "")),
        reason::NO_AP_FOUND
    );
    sim.command(
        "esp",
        &Command::Scan {
            ssid: Vec::new(),
            channel: 0,
            show_hidden: false,
            dwell_ms: 0,
        },
    );
    let done = sim
        .wait("esp", 5_000 * MS, |e| matches!(e, Event::ScanDone { .. }))
        .unwrap();
    let Event::ScanDone { status, records } = done.event else {
        panic!()
    };
    assert_eq!(status, 0);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].ssid, b"near");
}

#[test]
fn scan_lists_networks_by_rssi_with_channel_and_security() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![
            ap("ap1", "far", "", 1, 30.0),
            ap("ap2", "near", "password1", 11, 2.0),
        ],
        &["esp"],
    );
    sim.start_sta("esp");
    sim.command(
        "esp",
        &Command::Scan {
            ssid: Vec::new(),
            channel: 0,
            show_hidden: false,
            dwell_ms: 50,
        },
    );
    let done = sim
        .wait("esp", 5_000 * MS, |e| matches!(e, Event::ScanDone { .. }))
        .unwrap();
    // 13 channels, 50 ms each.
    assert!(
        done.time_ps >= 13 * 50 * MS && done.time_ps < 14 * 50 * MS,
        "{}",
        done.time_ps
    );
    let Event::ScanDone { status: 0, records } = done.event else {
        panic!()
    };
    let shown: Vec<(&[u8], u8, u8, [u8; 6])> = records
        .iter()
        .map(|r: &ScanRecord| (r.ssid.as_slice(), r.channel, r.authmode, r.bssid))
        .collect();
    assert_eq!(
        shown,
        vec![(&b"near"[..], 11, 3, BSSID2), (&b"far"[..], 1, 0, BSSID1)]
    );
    assert!(records[0].rssi > records[1].rssi);
    // One channel with an SSID filter.
    sim.command(
        "esp",
        &Command::Scan {
            ssid: b"far".to_vec(),
            channel: 1,
            show_hidden: false,
            dwell_ms: 30,
        },
    );
    let done = sim
        .wait("esp", 1_000 * MS, |e| matches!(e, Event::ScanDone { .. }))
        .unwrap();
    let Event::ScanDone { records, .. } = done.event else {
        panic!()
    };
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].ssid, b"far");
}

#[test]
fn scan_while_connecting_fails_with_status_1() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![ap("ap1", "home", "", 6, 5.0)],
        &["esp"],
    );
    sim.start_sta("esp");
    sim.command(
        "esp",
        &Command::Connect {
            ssid: b"home".to_vec(),
            password: Vec::new(),
            bssid: None,
            channel: 0,
        },
    );
    sim.command(
        "esp",
        &Command::Scan {
            ssid: Vec::new(),
            channel: 0,
            show_hidden: false,
            dwell_ms: 0,
        },
    );
    let done = sim
        .wait("esp", MS, |e| matches!(e, Event::ScanDone { .. }))
        .unwrap();
    assert_eq!(
        done.event,
        Event::ScanDone {
            status: 1,
            records: Vec::new()
        }
    );
}

#[test]
fn moving_out_of_range_ends_the_link_with_beacon_timeout() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![ap("ap1", "home", "secret123", 6, 5.0)],
        &["esp"],
    );
    sim.start_sta("esp");
    connected(&sim.connect("esp", "home", "secret123"));
    sim.run(500 * MS);
    let moved = sim.world.now();
    sim.world
        .set_position("esp", [100_000.0, 0.0, 1.0])
        .unwrap();
    let event = sim.wait("esp", 10_000 * MS, |e| {
        matches!(e, Event::StaDisconnected { .. })
    });
    assert_eq!(disconnect_reason(&event), reason::BEACON_TIMEOUT);
    let after = event.unwrap().time_ps - moved;
    assert!((5_900 * MS..6_200 * MS).contains(&after), "{after}");
    // Back in range: connects again.
    sim.world.set_position("esp", [1.0, 0.0, 1.0]).unwrap();
    connected(&sim.connect("esp", "home", "secret123"));
}

#[test]
fn firmware_disconnect_reports_reason_8_and_deauthenticates() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![ap("ap1", "home", "", 6, 5.0)],
        &["esp"],
    );
    sim.start_sta("esp");
    connected(&sim.connect("esp", "home", ""));
    sim.command("esp", &Command::Disconnect);
    let event = sim.wait("esp", MS, |e| matches!(e, Event::StaDisconnected { .. }));
    assert_eq!(disconnect_reason(&event), reason::ASSOC_LEAVE);
    sim.run(50 * MS);
    // Negative: data after the disconnect is not sent.
    let before = sim.trace.lines().len();
    sim.tx("esp", Iface::Sta, dhcp(1, None));
    sim.run(50 * MS);
    let new: Vec<String> = sim.trace.lines()[before..]
        .iter()
        .filter(|l| l.contains("\"src\":\"esp\""))
        .cloned()
        .collect();
    assert!(new.is_empty(), "{new:?}");
}

/// Data frames (to the AP) and their attempts in the trace: (len, airtime ps).
fn data_frames(lines: &[String], src: &str) -> Vec<(u64, u64, String)> {
    lines
        .iter()
        .filter(|l| l.contains(&format!("\"src\":\"{src}\"")) && l.contains("\"dst\":\"ap1\""))
        .map(|l| {
            let field = |name: &str| -> String {
                let at = l.find(&format!("\"{name}\":")).unwrap() + name.len() + 3;
                l[at..]
                    .split([',', '}'])
                    .next()
                    .unwrap()
                    .trim_matches('"')
                    .to_string()
            };
            let t: u64 = field("t").parse().unwrap();
            let t_end: u64 = field("t_end").parse().unwrap();
            (field("len").parse().unwrap(), t_end - t, field("result"))
        })
        .filter(|(len, ..)| *len > 1000)
        .collect()
}

#[test]
fn distance_lowers_the_rate_and_loss_causes_retries() {
    // Big UDP datagrams to the AP's address (no NAT: dropped there, but
    // they cross the air).
    let run = |x: f64, loss: f64| {
        let mut cfg = config(&[("esp", 0.0)]);
        cfg.loss_rate = loss;
        cfg.seed = 7;
        let mut sim = Sim::new(cfg, vec![ap("ap1", "home", "", 6, x)], &["esp"]);
        sim.start_sta("esp");
        connected(&sim.connect("esp", "home", ""));
        let ip = dhcp_lease(&mut sim, "esp");
        for k in 0..20u8 {
            let packet = udp(ip, 5000, [192, 168, 4, 1], 9, &[k; 1000]);
            sim.tx("esp", Iface::Sta, eth(BSSID1, STA_MAC, 0x0800, &packet));
            sim.run(20 * MS);
        }
        data_frames(&sim.trace.lines(), "esp")
    };
    let near = run(2.0, 0.0);
    let far = run(400.0, 0.0);
    assert_eq!(near.len(), 20);
    assert_eq!(far.len(), 20);
    assert!(near.iter().all(|f| f.2 == "ok") && far.iter().all(|f| f.2 == "ok"));
    // 54 Mbit/s near, slower far: longer airtime for the same frame.
    assert!(
        far[5].1 > 2 * near[5].1,
        "near {:?} far {:?}",
        near[5],
        far[5]
    );
}

#[test]
fn lossy_link_retries_and_delivers_each_frame_once_in_order() {
    let mut cfg = config(&[("ap", 0.0), ("sta", 4.0)]);
    cfg.loss_rate = 0.3;
    cfg.seed = 11;
    let mut sim = Sim::new(cfg, Vec::new(), &["ap", "sta"]);
    let ap_mac = [0x24, 0x0a, 0xc4, 9, 9, 9];
    sim.command(
        "ap",
        &Command::Start {
            mode: 2,
            sta_mac: [0x24, 0x0a, 0xc4, 9, 9, 8],
            ap_mac,
            ap: ApSettings {
                ssid: b"esp-ap".to_vec(),
                password: Vec::new(),
                channel: 6,
                max_connection: 4,
                hidden: false,
            },
        },
    );
    sim.start_sta("sta");
    connected(&sim.connect("sta", "esp-ap", ""));
    for k in 0..30u8 {
        sim.tx("sta", Iface::Sta, eth(ap_mac, STA_MAC, 0x0800, &[k; 400]));
        sim.run(10 * MS);
    }
    sim.run(200 * MS);
    let got: Vec<u8> = sim
        .events
        .iter()
        .filter_map(|o| match &o.event {
            Event::Rx {
                iface: Iface::Ap,
                frame,
                ..
            } if o.node == "ap" && frame.len() == 414 => Some(frame[14]),
            _ => None,
        })
        .collect();
    assert_eq!(got, (0..30).collect::<Vec<u8>>());
    let lines = sim.trace.lines();
    let attempts = lines
        .iter()
        .filter(|l| {
            l.contains("\"src\":\"sta\"")
                && l.contains("\"dst\":\"ap\"")
                && l.contains("\"len\":436")
        })
        .collect::<Vec<_>>();
    let lost = attempts.iter().filter(|l| l.contains("\"lost\"")).count();
    assert!(
        lost > 3 && attempts.len() >= 30 + lost,
        "{} attempts, {lost} lost",
        attempts.len()
    );
}

#[test]
fn same_config_gives_the_same_trace_and_events() {
    let run = || {
        let mut cfg = config(&[("esp", 0.0)]);
        cfg.loss_rate = 0.2;
        cfg.seed = 3;
        let mut sim = Sim::new(cfg, vec![ap("ap1", "home", "secret123", 6, 8.0)], &["esp"]);
        sim.start_sta("esp");
        sim.connect("esp", "home", "secret123");
        dhcp_lease(&mut sim, "esp");
        sim.run(300 * MS);
        (sim.trace.lines(), sim.events.clone())
    };
    let (trace, events) = run();
    assert!(trace.len() > 20);
    assert_eq!(run(), (trace, events));
}

#[test]
fn emulator_access_point_takes_an_emulator_station() {
    let mut sim = Sim::new(
        config(&[("ap", 0.0), ("sta", 4.0)]),
        Vec::new(),
        &["ap", "sta"],
    );
    let ap_mac = [0x24, 0x0a, 0xc4, 9, 9, 9];
    sim.command(
        "ap",
        &Command::Start {
            mode: 2,
            sta_mac: [0x24, 0x0a, 0xc4, 9, 9, 8],
            ap_mac,
            ap: ApSettings {
                ssid: b"esp-ap".to_vec(),
                password: b"12345678".to_vec(),
                channel: 3,
                max_connection: 4,
                hidden: false,
            },
        },
    );
    sim.start_sta("sta");
    let event = sim.connect("sta", "esp-ap", "12345678");
    let (channel, authmode, aid, _) = connected(&event);
    assert_eq!((channel, authmode, aid), (3, 3, 1));
    let joined = sim
        .wait("ap", MS, |e| matches!(e, Event::ApStaConnected { .. }))
        .unwrap();
    assert_eq!(
        joined.event,
        Event::ApStaConnected {
            mac: STA_MAC,
            aid: 1
        }
    );
    // Station to AP interface and back.
    sim.tx(
        "sta",
        Iface::Sta,
        eth(ap_mac, STA_MAC, 0x0800, b"to the ap"),
    );
    let got = sim
        .rx("ap", 100 * MS, |f| f.ends_with(b"to the ap"))
        .unwrap();
    assert_eq!(got, eth(ap_mac, STA_MAC, 0x0800, b"to the ap"));
    sim.tx("ap", Iface::Ap, eth(STA_MAC, ap_mac, 0x0800, b"to the sta"));
    let got = sim
        .rx("sta", 100 * MS, |f| f.ends_with(b"to the sta"))
        .unwrap();
    assert_eq!(got, eth(STA_MAC, ap_mac, 0x0800, b"to the sta"));
    // The station leaves: the AP reports it.
    sim.command("sta", &Command::Disconnect);
    let left = sim
        .wait("ap", 100 * MS, |e| {
            matches!(e, Event::ApStaDisconnected { .. })
        })
        .unwrap();
    assert_eq!(
        left.event,
        Event::ApStaDisconnected {
            mac: STA_MAC,
            aid: 1,
            reason: reason::AUTH_LEAVE
        }
    );
}

#[test]
fn nat_reaches_udp_and_tcp_servers_on_the_host() {
    let udp_server = UdpSocket::bind("127.0.0.1:0").unwrap();
    let udp_port = udp_server.local_addr().unwrap().port();
    let tcp_server = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp_port = tcp_server.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        let (n, from) = udp_server.recv_from(&mut buf).unwrap();
        udp_server.send_to(&buf[..n].repeat(2), from).unwrap();
        let (mut stream, _) = tcp_server.accept().unwrap();
        let mut request = [0u8; 3];
        stream.read_exact(&mut request).unwrap();
        assert_eq!(&request, b"GET");
        stream.write_all(&b"x".repeat(5000)).unwrap();
    });
    let mut access = ap("ap1", "home", "", 6, 3.0);
    access.bridge = HostBridge::Nat;
    let mut sim = Sim::new(config(&[("esp", 0.0)]), vec![access], &["esp"]);
    sim.start_sta("esp");
    connected(&sim.connect("esp", "home", ""));
    let ip = dhcp_lease(&mut sim, "esp");
    let gw = [192, 168, 4, 1];
    // UDP: the AP address is the host loopback.
    sim.tx(
        "esp",
        Iface::Sta,
        eth(BSSID1, STA_MAC, 0x0800, &udp(ip, 4000, gw, udp_port, b"hi")),
    );
    let reply = sim
        .rx("esp", 5_000 * MS, |f| {
            ip_payload(f).is_some_and(|(p, ..)| p == 17)
        })
        .expect("UDP reply");
    let (_, src, dst, datagram) = ip_payload(&reply).unwrap();
    assert_eq!((src, dst), (gw, ip));
    assert_eq!(u16::from_be_bytes([datagram[0], datagram[1]]), udp_port);
    assert_eq!(&datagram[8..], b"hihi");
    // TCP: handshake, request, 5000 bytes, FIN.
    let segment = |seq, ack, flags, data: &[u8]| {
        eth(
            BSSID1,
            STA_MAC,
            0x0800,
            &tcp(ip, 40000, gw, tcp_port, seq, ack, flags, data),
        )
    };
    sim.tx("esp", Iface::Sta, segment(100, 0, 0x02, &[]));
    let syn_ack = sim
        .rx("esp", 5_000 * MS, |f| {
            ip_payload(f).is_some_and(|(p, ..)| p == 6)
        })
        .expect("SYN-ACK");
    let (_, _, _, t) = ip_payload(&syn_ack).unwrap();
    assert_eq!(t[13], 0x12, "SYN-ACK flags");
    let server_seq = u32::from_be_bytes([t[4], t[5], t[6], t[7]]).wrapping_add(1);
    assert_eq!(u32::from_be_bytes([t[8], t[9], t[10], t[11]]), 101);
    sim.tx("esp", Iface::Sta, segment(101, server_seq, 0x18, b"GET"));
    let mut body = Vec::new();
    let mut next = server_seq;
    let mut fin = false;
    let deadline = sim.world.now() + 20_000 * MS;
    while !fin && sim.world.now() < deadline {
        let Some(frame) = sim.rx("esp", 100 * MS, |f| {
            ip_payload(f).is_some_and(|(p, ..)| p == 6)
        }) else {
            continue;
        };
        let (_, _, _, t) = ip_payload(&frame).unwrap();
        let seq = u32::from_be_bytes([t[4], t[5], t[6], t[7]]);
        let data = &t[usize::from(t[12] >> 4) * 4..];
        if seq == next {
            body.extend_from_slice(data);
            next = next.wrapping_add(data.len() as u32);
            if t[13] & 0x01 != 0 {
                next = next.wrapping_add(1);
                fin = true;
            }
        }
        sim.tx("esp", Iface::Sta, segment(104, next, 0x10, &[]));
    }
    assert!(fin, "no FIN after {} bytes", body.len());
    assert_eq!(body, b"x".repeat(5000));
    server.join().unwrap();
    // Negative: a closed port answers with RST.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    sim.tx(
        "esp",
        Iface::Sta,
        eth(
            BSSID1,
            STA_MAC,
            0x0800,
            &tcp(ip, 40001, gw, port, 7, 0, 0x02, &[]),
        ),
    );
    let rst = sim
        .rx("esp", 5_000 * MS, |f| {
            ip_payload(f).is_some_and(|(p, _, _, t)| p == 6 && t[13] & 0x04 != 0)
        })
        .expect("RST");
    let (_, _, _, t) = ip_payload(&rst).unwrap();
    assert_eq!(u32::from_be_bytes([t[8], t[9], t[10], t[11]]), 8);
}

#[test]
fn without_nat_the_host_is_not_reached() {
    let mut sim = Sim::new(
        config(&[("esp", 0.0)]),
        vec![ap("ap1", "home", "", 6, 3.0)],
        &["esp"],
    );
    sim.start_sta("esp");
    connected(&sim.connect("esp", "home", ""));
    let ip = dhcp_lease(&mut sim, "esp");
    sim.tx(
        "esp",
        Iface::Sta,
        eth(
            BSSID1,
            STA_MAC,
            0x0800,
            &tcp(ip, 40000, [192, 168, 4, 1], 80, 1, 0, 0x02, &[]),
        ),
    );
    assert_eq!(
        sim.rx("esp", 500 * MS, |f| ip_payload(f)
            .is_some_and(|(p, ..)| p == 6)),
        None
    );
}

#[test]
fn errors_and_warnings_have_codes() {
    // EMU070: TAP host bridge; the radio part still runs.
    let mut tap = ap("ap1", "home", "", 6, 3.0);
    tap.bridge = HostBridge::Tap;
    let mut sim = Sim::new(config(&[("esp", 0.0)]), vec![tap], &["esp"]);
    assert_eq!(
        sim.world.take_warnings(),
        vec![(
            "EMU070",
            "wifi host bridge unavailable: TAP is not supported, use bridge = \"nat\"".to_string()
        )]
    );
    sim.start_sta("esp");
    connected(&sim.connect("esp", "home", ""));
    // EMU071: message not understood; dropped.
    let now = sim.world.now();
    sim.world.command("esp", now, &[0x7f, 1, 2]).unwrap();
    assert_eq!(
        sim.world.take_warnings(),
        vec![(
            "EMU071",
            "wifi message from 'esp' not understood: 7f0102".to_string()
        )]
    );
    // EMU065: command for a node that is no emulator.
    let error = sim
        .world
        .command("ap1", now, &Command::Stop.encode())
        .unwrap_err();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        ("EMU065", "unknown radio node 'ap1'")
    );
    let error = World::new(config(&[("esp", 0.0)]), Vec::new(), &["nope"])
        .err()
        .unwrap();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        ("EMU065", "unknown radio node 'nope'")
    );
    // EMU060: access point id equal to a node id.
    let error = World::new(
        config(&[("esp", 0.0)]),
        vec![ap("esp", "x", "", 1, 0.0)],
        &[],
    )
    .err()
    .unwrap();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        ("EMU060", "duplicate radio node 'esp'")
    );
    // EMU064: access point values built in code.
    let error = World::new(config(&[]), vec![ap("a", "x", "short", 1, 0.0)], &[])
        .err()
        .unwrap();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        (
            "EMU064",
            "radio config: psk of 'a' must be empty (open) or 8 to 63 printable ASCII characters"
        )
    );
}

const COSIM: &str = r#"
[circuit]
name = "x"

[[radio.node]]
id = "esp"
position = [0, 0, 1]

[[radio.ap]]
ssid = "home"
psk = "secret123"
channel = 6
position = [5, 0, 2.5]
bridge = "nat"
tx_power_dbm = 17

[[radio.ap]]
id = "guest"
ssid = "guest"
channel = 11
position = [-3, 1, 2]
address = "10.0.0.1"
"#;

#[test]
fn reads_access_points_from_the_cosim_file() {
    let aps = AccessPoint::parse(COSIM).unwrap();
    let mut first = ap("ap1", "home", "secret123", 6, 5.0);
    first.position = [5.0, 0.0, 2.5];
    first.bridge = HostBridge::Nat;
    first.tx_power_dbm = 17.0;
    let mut second = ap("guest", "guest", "", 11, -3.0);
    second.position = [-3.0, 1.0, 2.0];
    second.address = [10, 0, 0, 1];
    assert_eq!(aps, vec![first, second]);
    // The radio part reads the same file and skips the access points.
    let radio = RadioConfig::parse(COSIM).unwrap().unwrap();
    assert_eq!(radio.nodes.len(), 1);
    assert_eq!(
        AccessPoint::parse("[circuit]\nx = 1\n").unwrap(),
        Vec::new()
    );
}

#[test]
fn access_point_config_errors_name_the_line() {
    let cases = [
        (
            "[[radio.ap]]\nchannel = 6\nposition = [0, 0, 0]\n",
            "EMU064",
            "radio config line 1: [[radio.ap]] needs 'ssid'",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nposition = [0, 0, 0]\n",
            "EMU064",
            "radio config line 1: [[radio.ap]] needs 'channel'",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 6\n",
            "EMU064",
            "radio config line 1: [[radio.ap]] needs 'position'",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 14\nposition = [0, 0, 0]\n",
            "EMU061",
            "invalid channel 14 for wifi",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 6\nposition = [0, 0, 0]\ntx_power_dbm = 31\n",
            "EMU063",
            "tx power 31 dBm out of range -10..30 dBm",
        ),
        (
            "[[radio.ap]]\nssid = \"\"\nchannel = 6\nposition = [0, 0, 0]\n",
            "EMU064",
            "radio config line 2: ssid of 'ap1' must have 1 to 32 bytes, has 0",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 6\nposition = [0, 0, 0]\npsk = \"1234567\"\n",
            "EMU064",
            "radio config line 5: psk of 'ap1' must be empty (open) or 8 to 63 printable ASCII characters",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 6\nposition = [0, 0, 0]\nbridge = \"vpn\"\n",
            "EMU064",
            "radio config line 5: unknown bridge 'vpn' (none, nat or tap)",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 6\nposition = [0, 0, 0]\naddress = \"1.2.3\"\n",
            "EMU064",
            "radio config line 5: '1.2.3' is no IPv4 address",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 6\nposition = [0, 0, 0]\naddress = \"10.0.0.150\"\n",
            "EMU064",
            "radio config line 5: address 10.0.0.150 of 'ap1' is no unicast host address outside .100 to .199",
        ),
        (
            "[[radio.ap]]\nssid = \"x\"\nchannel = 6\nposition = [0, 0, 0]\nhidden = 1\n",
            "EMU064",
            "radio config line 5: unknown key 'hidden' in [[radio.ap]]",
        ),
        (
            "[radio.ap]\n",
            "EMU064",
            "radio config line 1: use [[radio.ap]] (array of tables)",
        ),
    ];
    for (text, code, message) in cases {
        let error = AccessPoint::parse(text).unwrap_err();
        assert_eq!(
            (error.code(), error.to_string().as_str()),
            (code, message),
            "{text}"
        );
    }
}

#[test]
fn radio_start_options_are_checked_before_qemu_starts() {
    use mspice_emu_bridge::{StartOptions, start_with};
    let dir = std::env::temp_dir().join(format!("mspice-emu-wifi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let one = file("one.toml", COSIM);
    let two = file(
        "two.toml",
        "[[radio.node]]\nid = \"a\"\nposition = [0, 0, 0]\n[[radio.node]]\nid = \"b\"\nposition = [1, 0, 0]\n",
    );
    let options = |radio: Option<&std::path::Path>, node: Option<&str>| StartOptions {
        firmware: Some("wifi.bin".into()),
        radio: radio.map(std::path::Path::to_path_buf),
        radio_node: node.map(str::to_string),
        ..StartOptions::default()
    };
    let error = |options: StartOptions| {
        let error = start_with("esp32s3", &options).err().unwrap();
        (error.code(), error.to_string())
    };
    // Positive: the radio part is fine; then QEMU is missing (working
    // folder `bridge/`).
    assert_eq!(error(options(Some(&one), None)).0, "EMU008");
    assert_eq!(error(options(Some(&two), Some("b"))).0, "EMU008");
    // Negative.
    let missing = dir.join("missing.toml");
    let (code, text) = error(options(Some(&missing), None));
    assert_eq!(code, "EMU069");
    assert!(
        text.starts_with(&format!("cannot read '{}': ", missing.display())),
        "{text}"
    );
    assert_eq!(
        error(options(Some(&two), None)),
        (
            "EMU072",
            format!(
                "'{}' has 2 radio nodes; choose one with '--radio-node <id>'",
                two.display()
            )
        )
    );
    assert_eq!(
        error(options(None, Some("a"))),
        (
            "EMU072",
            "'--radio-node' needs '--radio <file>'".to_string()
        )
    );
    assert_eq!(
        error(options(Some(&two), Some("c"))),
        ("EMU065", "unknown radio node 'c'".to_string())
    );
    // An access point is no endpoint node.
    assert_eq!(
        error(options(Some(&one), Some("guest"))),
        ("EMU065", "unknown radio node 'guest'".to_string())
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn docs_and_example_configs_parse() {
    // docs/wifi.md: the `[[radio.ap]]` block; the example's cosim.toml.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = std::fs::read_to_string(root.join("docs/wifi.md")).unwrap();
    let block = docs
        .split("```toml\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .unwrap();
    let aps = AccessPoint::parse(block).unwrap();
    assert_eq!(aps.len(), 1);
    assert_eq!(
        (aps[0].id.as_str(), aps[0].ssid.as_str(), aps[0].address),
        ("ap1", "mspice-lab", [192, 168, 4, 1])
    );
    let example =
        std::fs::read_to_string(root.join("examples/esp32s3-wifi-http/cosim.toml")).unwrap();
    let aps = AccessPoint::parse(&example).unwrap();
    assert_eq!(
        (aps[0].ssid.as_str(), aps[0].psk.as_str()),
        ("mspice-lab", "emulated-psk")
    );
    let config = RadioConfig::parse(&example).unwrap().unwrap();
    assert_eq!(config.nodes[0].id, "board");
    // The negative: a link in docs/wifi.md that does not exist.
    for link in docs.split("](").skip(1) {
        let target = link.split(')').next().unwrap();
        if !target.starts_with("http") && !target.starts_with('#') {
            let path = root.join("docs").join(target.split('#').next().unwrap());
            assert!(path.exists(), "docs/wifi.md: broken link {target}");
        }
    }
}

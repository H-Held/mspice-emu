// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! IPv4 side of a simulated access point (emu#025): ARP and ping for its
//! own address, a DHCP server (addresses .100 to .199 of its /24) and the
//! optional user-mode NAT to the host (`bridge = "nat"`): TCP and UDP to
//! host sockets. The access point address itself stands for the host
//! loopback 127.0.0.1, so firmware reaches a test server on the host.
//!
//! Frames in and out are Ethernet II frames. Host sockets make the NAT
//! depend on host timing: data from the host enters at the next poll.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::time::Duration;

use crate::radio::HostBridge;

const ETH_IPV4: u16 = 0x0800;
const ETH_ARP: u16 = 0x0806;
const PROTO_ICMP: u8 = 1;
const PROTO_TCP: u8 = 6;
const PROTO_UDP: u8 = 17;
/// Poll period of host sockets while a NAT flow is open.
pub const POLL_PS: u64 = 1_000_000_000;
/// TCP retransmission timeout towards the firmware.
const RTO_PS: u64 = 200_000_000_000;
/// Idle UDP flows close after this time.
const UDP_IDLE_PS: u64 = 30_000_000_000_000;
const MSS: usize = 1460;
/// Bytes read from a host socket and not yet acknowledged by the firmware.
const SEND_BUFFER: usize = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// First DHCP host number; leases .100 to .199.
const LEASE_FIRST: u8 = 100;
const LEASE_COUNT: usize = 100;
const LEASE_SECONDS: u32 = 7200;

fn checksum(parts: &[&[u8]]) -> u16 {
    let mut sum = 0u32;
    for part in parts {
        let mut chunks = part.chunks_exact(2);
        for pair in &mut chunks {
            sum += u32::from(u16::from_be_bytes([pair[0], pair[1]]));
        }
        if let [last] = chunks.remainder() {
            sum += u32::from(*last) << 8;
        }
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

fn ethernet(dst: [u8; 6], src: [u8; 6], ethertype: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = dst.to_vec();
    out.extend(src);
    out.extend(ethertype.to_be_bytes());
    out.extend(payload);
    out
}

/// IPv4 packet without options.
fn ipv4(src: [u8; 4], dst: [u8; 4], proto: u8, payload: &[u8]) -> Vec<u8> {
    let total = (20 + payload.len()) as u16;
    let mut header = vec![0x45, 0];
    header.extend(total.to_be_bytes());
    header.extend([0, 0, 0x40, 0, 64, proto, 0, 0]);
    header.extend(src);
    header.extend(dst);
    let sum = checksum(&[&header]);
    header[10..12].copy_from_slice(&sum.to_be_bytes());
    header.extend(payload);
    header
}

fn pseudo(src: [u8; 4], dst: [u8; 4], proto: u8, len: usize) -> Vec<u8> {
    let mut out = src.to_vec();
    out.extend(dst);
    out.extend([0, proto]);
    out.extend((len as u16).to_be_bytes());
    out
}

fn udp(src: [u8; 4], sport: u16, dst: [u8; 4], dport: u16, data: &[u8]) -> Vec<u8> {
    let len = 8 + data.len();
    let mut out = sport.to_be_bytes().to_vec();
    out.extend(dport.to_be_bytes());
    out.extend((len as u16).to_be_bytes());
    out.extend([0, 0]);
    out.extend(data);
    let sum = checksum(&[&pseudo(src, dst, PROTO_UDP, len), &out]);
    let sum = if sum == 0 { 0xffff } else { sum };
    out[6..8].copy_from_slice(&sum.to_be_bytes());
    ipv4(src, dst, PROTO_UDP, &out)
}

const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const PSH: u8 = 0x08;
const ACK: u8 = 0x10;

/// One TCP segment as an IPv4 packet; SYN segments carry the MSS option.
fn tcp(ends: &Ends, seq: u32, ack: u32, flags: u8, data: &[u8]) -> Vec<u8> {
    let options: &[u8] = if flags & SYN != 0 {
        &[2, 4, (MSS >> 8) as u8, MSS as u8]
    } else {
        &[]
    };
    let header_len = 20 + options.len();
    let mut out = ends.remote_port.to_be_bytes().to_vec();
    out.extend(ends.client_port.to_be_bytes());
    out.extend(seq.to_be_bytes());
    out.extend(ack.to_be_bytes());
    out.extend([((header_len / 4) as u8) << 4, flags]);
    out.extend(0xffffu16.to_be_bytes());
    out.extend([0, 0, 0, 0]);
    out.extend(options);
    out.extend(data);
    let sum = checksum(&[
        &pseudo(ends.remote_ip, ends.client_ip, PROTO_TCP, out.len()),
        &out,
    ]);
    out[16..18].copy_from_slice(&sum.to_be_bytes());
    ipv4(ends.remote_ip, ends.client_ip, PROTO_TCP, &out)
}

/// Addresses of a NAT flow as the firmware sees them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ends {
    client_ip: [u8; 4],
    client_port: u16,
    remote_ip: [u8; 4],
    remote_port: u16,
}

struct TcpFlow {
    ends: Ends,
    client_mac: [u8; 6],
    stream: TcpStream,
    /// Next byte expected from the firmware.
    rcv_nxt: u32,
    /// Oldest byte the firmware has not acknowledged; `buffer[0]`.
    snd_una: u32,
    /// Next byte to send.
    snd_nxt: u32,
    /// Window the firmware announced.
    window: u32,
    mss: usize,
    /// Bytes from the host from `snd_una` on.
    buffer: VecDeque<u8>,
    /// Bytes from the firmware the host has not taken yet.
    to_host: Vec<u8>,
    host_eof: bool,
    /// The firmware acknowledged our SYN.
    syn_acked: bool,
    /// Our FIN: its sequence number once sent.
    fin_seq: Option<u32>,
    client_fin: bool,
    last_send: u64,
    closed: bool,
}

struct UdpFlow {
    ends: Ends,
    client_mac: [u8; 6],
    socket: UdpSocket,
    last_used: u64,
}

/// IPv4 stack of one access point.
pub struct Gateway {
    mac: [u8; 6],
    ip: [u8; 4],
    nat: bool,
    leases: Vec<[u8; 6]>,
    tcp: Vec<TcpFlow>,
    udp: Vec<UdpFlow>,
    /// Warnings for stderr (`EMU070`), taken by the world.
    pub warnings: Vec<String>,
    nat_failed: bool,
}

/// Parsed IPv4 header fields.
struct Ip<'a> {
    src: [u8; 4],
    dst: [u8; 4],
    proto: u8,
    payload: &'a [u8],
}

fn parse_ipv4(packet: &[u8]) -> Option<Ip<'_>> {
    let ihl = usize::from(packet.first()? & 0x0f) * 4;
    if packet.first()? >> 4 != 4 || ihl < 20 {
        return None;
    }
    let total = usize::from(u16::from_be_bytes([*packet.get(2)?, *packet.get(3)?]));
    // Fragments are not supported.
    let fragment = u16::from_be_bytes([*packet.get(6)?, *packet.get(7)?]);
    if fragment & 0x3fff != 0 {
        return None;
    }
    Some(Ip {
        src: packet.get(12..16)?.try_into().ok()?,
        dst: packet.get(16..20)?.try_into().ok()?,
        proto: *packet.get(9)?,
        payload: packet.get(ihl..total)?,
    })
}

impl Gateway {
    /// `bridge`: `Tap` gives the `EMU070` warning and works like `None`.
    pub fn new(mac: [u8; 6], ip: [u8; 4], bridge: HostBridge) -> Self {
        let mut warnings = Vec::new();
        if bridge == HostBridge::Tap {
            warnings.push(
                "wifi host bridge unavailable: TAP is not supported, use bridge = \"nat\""
                    .to_string(),
            );
        }
        Self {
            mac,
            ip,
            nat: bridge == HostBridge::Nat,
            leases: Vec::new(),
            tcp: Vec::new(),
            udp: Vec::new(),
            warnings,
            nat_failed: false,
        }
    }

    /// Next time host sockets need a poll; `None`: no open flow.
    pub fn next_poll(&self, now: u64) -> Option<u64> {
        (!self.tcp.is_empty() || !self.udp.is_empty()).then(|| now.saturating_add(POLL_PS))
    }

    fn host(&self, index: usize) -> [u8; 4] {
        let [a, b, c, _] = self.ip;
        [a, b, c, LEASE_FIRST + index as u8]
    }

    fn in_subnet(&self, ip: [u8; 4]) -> bool {
        ip[..3] == self.ip[..3]
    }

    /// An Ethernet frame for the access point (unicast to it or
    /// broadcast). Returns the frames to send back.
    pub fn input(&mut self, now: u64, frame: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let (Some(src), Some(ethertype)) = (
            frame.get(6..12).and_then(|s| <[u8; 6]>::try_from(s).ok()),
            frame.get(12..14).map(|t| u16::from_be_bytes([t[0], t[1]])),
        ) else {
            return out;
        };
        let payload = &frame[14..];
        match ethertype {
            ETH_ARP => self.arp(src, payload, &mut out),
            ETH_IPV4 => {
                if let Some(ip) = parse_ipv4(payload) {
                    self.ip_input(now, src, &ip, &mut out);
                }
            }
            _ => {}
        }
        out
    }

    fn arp(&self, src: [u8; 6], payload: &[u8], out: &mut Vec<Vec<u8>>) {
        // Request for our address: reply.
        if payload.len() < 28 || payload[..8] != [0, 1, 8, 0, 6, 4, 0, 1] {
            return;
        }
        if payload[24..28] != self.ip {
            return;
        }
        let mut reply = vec![0, 1, 8, 0, 6, 4, 0, 2];
        reply.extend(self.mac);
        reply.extend(self.ip);
        reply.extend(&payload[8..18]);
        out.push(ethernet(src, self.mac, ETH_ARP, &reply));
    }

    fn ip_input(&mut self, now: u64, src_mac: [u8; 6], ip: &Ip<'_>, out: &mut Vec<Vec<u8>>) {
        match ip.proto {
            PROTO_ICMP if ip.dst == self.ip => {
                // Echo request: reply.
                if ip.payload.first() == Some(&8) && ip.payload.len() >= 8 {
                    let mut reply = ip.payload.to_vec();
                    reply[0] = 0;
                    reply[2..4].copy_from_slice(&[0, 0]);
                    let sum = checksum(&[&reply]);
                    reply[2..4].copy_from_slice(&sum.to_be_bytes());
                    let packet = ipv4(self.ip, ip.src, PROTO_ICMP, &reply);
                    out.push(ethernet(src_mac, self.mac, ETH_IPV4, &packet));
                }
            }
            PROTO_UDP => {
                let p = ip.payload;
                if p.len() < 8 {
                    return;
                }
                let sport = u16::from_be_bytes([p[0], p[1]]);
                let dport = u16::from_be_bytes([p[2], p[3]]);
                let len = usize::from(u16::from_be_bytes([p[4], p[5]])).clamp(8, p.len());
                let data = &p[8..len];
                if dport == 67 {
                    self.dhcp(src_mac, data, out);
                } else if self.nat && (ip.dst == self.ip || !self.in_subnet(ip.dst)) {
                    let ends = Ends {
                        client_ip: ip.src,
                        client_port: sport,
                        remote_ip: ip.dst,
                        remote_port: dport,
                    };
                    self.udp_out(now, src_mac, ends, data);
                }
            }
            PROTO_TCP if self.nat && (ip.dst == self.ip || !self.in_subnet(ip.dst)) => {
                self.tcp_input(now, src_mac, ip, out);
            }
            _ => {}
        }
    }

    /// Host address for a firmware destination: the access point address
    /// is the host loopback.
    fn host_addr(&self, ip: [u8; 4], port: u16) -> SocketAddr {
        let ip = if ip == self.ip {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::from(ip)
        };
        SocketAddr::V4(SocketAddrV4::new(ip, port))
    }

    fn nat_warning(&mut self, reason: String) {
        if !self.nat_failed {
            self.nat_failed = true;
            self.warnings
                .push(format!("wifi host bridge unavailable: {reason}"));
        }
    }

    // ------------------------------------------------------------- DHCP

    fn dhcp(&mut self, mac: [u8; 6], data: &[u8], out: &mut Vec<Vec<u8>>) {
        if data.len() < 240 || data[0] != 1 || data[236..240] != [99, 130, 83, 99] {
            return;
        }
        let mut kind = 0;
        let mut requested = None;
        let mut at = 240;
        while let Some(&code) = data.get(at) {
            if code == 255 {
                break;
            }
            if code == 0 {
                at += 1;
                continue;
            }
            let Some(&len) = data.get(at + 1) else { break };
            let Some(value) = data.get(at + 2..at + 2 + usize::from(len)) else {
                break;
            };
            match code {
                53 => kind = value.first().copied().unwrap_or(0),
                50 => requested = <[u8; 4]>::try_from(value).ok(),
                _ => {}
            }
            at += 2 + usize::from(len);
        }
        let index = match self.leases.iter().position(|m| *m == mac) {
            Some(index) => index,
            None if self.leases.len() < LEASE_COUNT => {
                self.leases.push(mac);
                self.leases.len() - 1
            }
            None => return,
        };
        let yours = self.host(index);
        let reply_kind = match kind {
            1 => 2,                                         // DISCOVER: OFFER
            3 if requested.is_none_or(|r| r == yours) => 5, // REQUEST: ACK
            3 => 6,                                         // NAK
            _ => return,
        };
        let mut reply = vec![2, 1, 6, 0];
        reply.extend(&data[4..8]); // xid
        reply.extend([0, 0, 0, 0]); // secs, flags
        reply.extend([0; 4]); // ciaddr
        reply.extend(if reply_kind == 6 { [0; 4] } else { yours });
        reply.extend(self.ip); // siaddr
        reply.extend([0; 4]); // giaddr
        reply.extend(&data[28..44]); // chaddr
        reply.extend([0; 192]);
        reply.extend([99, 130, 83, 99]);
        reply.extend([53, 1, reply_kind, 54, 4]);
        reply.extend(self.ip);
        if reply_kind != 6 {
            reply.extend([51, 4]);
            reply.extend(LEASE_SECONDS.to_be_bytes());
            reply.extend([1, 4, 255, 255, 255, 0, 3, 4]);
            reply.extend(self.ip);
        }
        reply.push(255);
        let packet = udp(self.ip, 67, [255; 4], 68, &reply);
        out.push(ethernet([0xff; 6], self.mac, ETH_IPV4, &packet));
    }

    // -------------------------------------------------------------- UDP

    fn udp_out(&mut self, now: u64, client_mac: [u8; 6], ends: Ends, data: &[u8]) {
        let target = self.host_addr(ends.remote_ip, ends.remote_port);
        if let Some(flow) = self.udp.iter_mut().find(|f| f.ends == ends) {
            flow.last_used = now;
            let _ = flow.socket.send_to(data, target);
            return;
        }
        let socket = match UdpSocket::bind("0.0.0.0:0").and_then(|s| {
            s.set_nonblocking(true)?;
            Ok(s)
        }) {
            Ok(socket) => socket,
            Err(error) => {
                self.nat_warning(format!("cannot open a UDP socket: {error}"));
                return;
            }
        };
        let _ = socket.send_to(data, target);
        self.udp.push(UdpFlow {
            ends,
            client_mac,
            socket,
            last_used: now,
        });
    }

    // -------------------------------------------------------------- TCP

    fn tcp_input(&mut self, now: u64, client_mac: [u8; 6], ip: &Ip<'_>, out: &mut Vec<Vec<u8>>) {
        let p = ip.payload;
        if p.len() < 20 {
            return;
        }
        let ends = Ends {
            client_ip: ip.src,
            client_port: u16::from_be_bytes([p[0], p[1]]),
            remote_ip: ip.dst,
            remote_port: u16::from_be_bytes([p[2], p[3]]),
        };
        let seq = u32::from_be_bytes([p[4], p[5], p[6], p[7]]);
        let ack = u32::from_be_bytes([p[8], p[9], p[10], p[11]]);
        let offset = usize::from(p[12] >> 4) * 4;
        let flags = p[13];
        let window = u32::from(u16::from_be_bytes([p[14], p[15]]));
        let data = p.get(offset.max(20)..).unwrap_or(&[]);
        let target = self.host_addr(ends.remote_ip, ends.remote_port);
        let found = self.tcp.iter().position(|f| f.ends == ends && !f.closed);
        let Some(index) = found else {
            if flags & SYN == 0 || flags & ACK != 0 {
                if flags & RST == 0 {
                    // No flow: reset.
                    let (rseq, rflags) = if flags & ACK != 0 {
                        (ack, RST)
                    } else {
                        (0, RST | ACK)
                    };
                    let rack =
                        seq.wrapping_add(data.len() as u32 + u32::from(flags & (SYN | FIN) != 0));
                    out.push(ethernet(
                        client_mac,
                        self.mac,
                        ETH_IPV4,
                        &tcp(&ends, rseq, rack, rflags, &[]),
                    ));
                }
                return;
            }
            let mss = tcp_mss(&p[20..offset.clamp(20, p.len())]).unwrap_or(536);
            match TcpStream::connect_timeout(&target, CONNECT_TIMEOUT).and_then(|s| {
                s.set_nonblocking(true)?;
                s.set_nodelay(true)?;
                Ok(s)
            }) {
                Ok(stream) => {
                    // Fixed initial sequence number: runs stay comparable.
                    let iss = 0x1000_0000u32;
                    let flow = TcpFlow {
                        ends,
                        client_mac,
                        stream,
                        rcv_nxt: seq.wrapping_add(1),
                        snd_una: iss,
                        snd_nxt: iss.wrapping_add(1),
                        window,
                        mss: mss.min(MSS),
                        buffer: VecDeque::new(),
                        to_host: Vec::new(),
                        host_eof: false,
                        syn_acked: false,
                        fin_seq: None,
                        client_fin: false,
                        last_send: now,
                        closed: false,
                    };
                    let segment = tcp(&ends, iss, flow.rcv_nxt, SYN | ACK, &[]);
                    out.push(ethernet(client_mac, self.mac, ETH_IPV4, &segment));
                    self.tcp.push(flow);
                }
                Err(_) => {
                    // Refused or unreachable: reset like a closed port.
                    let segment = tcp(&ends, 0, seq.wrapping_add(1), RST | ACK, &[]);
                    out.push(ethernet(client_mac, self.mac, ETH_IPV4, &segment));
                }
            }
            return;
        };
        let mac = self.mac;
        let Some(flow) = self.tcp.get_mut(index) else {
            return;
        };
        if flags & RST != 0 {
            flow.closed = true;
            let _ = flow.stream.shutdown(Shutdown::Both);
            return;
        }
        if flags & SYN != 0 {
            // Repeated SYN: our SYN-ACK was lost; send it again.
            let segment = tcp(&ends, flow.snd_una, flow.rcv_nxt, SYN | ACK, &[]);
            out.push(ethernet(client_mac, mac, ETH_IPV4, &segment));
            return;
        }
        flow.window = window;
        if flags & ACK != 0 {
            let acked = ack.wrapping_sub(flow.snd_una);
            let in_flight = flow.snd_nxt.wrapping_sub(flow.snd_una);
            if acked > 0 && acked <= in_flight {
                // SYN and FIN take one number each; they are not in `buffer`.
                let mut bytes = acked as usize;
                if !flow.syn_acked {
                    flow.syn_acked = true;
                    bytes -= 1;
                }
                if flow.fin_seq.is_some_and(|fin| fin.wrapping_add(1) == ack) {
                    bytes = bytes.saturating_sub(1);
                }
                let drain = bytes.min(flow.buffer.len());
                flow.buffer.drain(..drain);
                flow.snd_una = ack;
                flow.last_send = now;
            }
        }
        let mut answer = false;
        if !data.is_empty() || flags & FIN != 0 {
            answer = true;
            if seq == flow.rcv_nxt {
                flow.to_host.extend_from_slice(data);
                flow.rcv_nxt = flow.rcv_nxt.wrapping_add(data.len() as u32);
                if flags & FIN != 0 && !flow.client_fin {
                    flow.client_fin = true;
                    flow.rcv_nxt = flow.rcv_nxt.wrapping_add(1);
                }
            }
        }
        flow.flush_to_host();
        if answer {
            let segment = tcp(&ends, flow.snd_nxt, flow.rcv_nxt, ACK, &[]);
            out.push(ethernet(client_mac, mac, ETH_IPV4, &segment));
        }
        flow.send(now, mac, out);
    }

    /// Reads host sockets, sends new and repeated data. Frames for the
    /// firmware.
    pub fn poll(&mut self, now: u64) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mac = self.mac;
        for flow in &mut self.tcp {
            flow.read_host();
            flow.flush_to_host();
            if flow.snd_una != flow.snd_nxt && now.saturating_sub(flow.last_send) >= RTO_PS {
                flow.last_send = now;
                if flow.syn_acked {
                    // Go back to the oldest unacknowledged byte; FIN again
                    // after the data.
                    flow.snd_nxt = flow.snd_una;
                    flow.fin_seq = None;
                } else {
                    let segment = tcp(&flow.ends, flow.snd_una, flow.rcv_nxt, SYN | ACK, &[]);
                    out.push(ethernet(flow.client_mac, mac, ETH_IPV4, &segment));
                    continue;
                }
            }
            flow.send(now, mac, &mut out);
            let fin_acked = flow
                .fin_seq
                .is_some_and(|fin| fin.wrapping_add(1) == flow.snd_una);
            if fin_acked && flow.client_fin {
                flow.closed = true;
            }
        }
        self.tcp.retain(|flow| !flow.closed);
        let ip = self.ip;
        for flow in &mut self.udp {
            let mut buf = [0u8; 1472];
            while let Ok((n, _)) = flow.socket.recv_from(&mut buf) {
                flow.last_used = now;
                let src = if flow.ends.remote_ip == ip {
                    ip
                } else {
                    flow.ends.remote_ip
                };
                let packet = udp(
                    src,
                    flow.ends.remote_port,
                    flow.ends.client_ip,
                    flow.ends.client_port,
                    &buf[..n],
                );
                out.push(ethernet(flow.client_mac, mac, ETH_IPV4, &packet));
            }
        }
        self.udp
            .retain(|flow| now.saturating_sub(flow.last_used) < UDP_IDLE_PS);
        out
    }
}

/// MSS option of a SYN.
fn tcp_mss(options: &[u8]) -> Option<usize> {
    let mut at = 0;
    while let Some(&kind) = options.get(at) {
        match kind {
            0 => return None,
            1 => at += 1,
            2 => {
                return Some(usize::from(u16::from_be_bytes([
                    *options.get(at + 2)?,
                    *options.get(at + 3)?,
                ])));
            }
            _ => at += usize::from(*options.get(at + 1)?).max(2),
        }
    }
    None
}

impl TcpFlow {
    fn read_host(&mut self) {
        let mut buf = [0u8; 4096];
        while !self.host_eof && self.buffer.len() < SEND_BUFFER {
            match self.stream.read(&mut buf) {
                Ok(0) => self.host_eof = true,
                Ok(n) => self.buffer.extend(&buf[..n]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.host_eof = true,
            }
        }
    }

    fn flush_to_host(&mut self) {
        while !self.to_host.is_empty() {
            match self.stream.write(&self.to_host) {
                Ok(0) => break,
                Ok(n) => {
                    self.to_host.drain(..n);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        if self.client_fin && self.to_host.is_empty() {
            let _ = self.stream.shutdown(Shutdown::Write);
        }
    }

    /// New segments within the firmware's window, then our FIN.
    fn send(&mut self, now: u64, mac: [u8; 6], out: &mut Vec<Vec<u8>>) {
        if !self.syn_acked {
            return;
        }
        let window = self.window.min(8 * self.mss as u32) as usize;
        loop {
            let sent = self.snd_nxt.wrapping_sub(self.snd_una) as usize;
            let unsent = self.buffer.len().saturating_sub(sent);
            if unsent == 0 || sent >= window {
                break;
            }
            let n = unsent.min(self.mss).min(window - sent);
            let data: Vec<u8> = self.buffer.range(sent..sent + n).copied().collect();
            let segment = tcp(&self.ends, self.snd_nxt, self.rcv_nxt, ACK | PSH, &data);
            out.push(ethernet(self.client_mac, mac, ETH_IPV4, &segment));
            self.snd_nxt = self.snd_nxt.wrapping_add(n as u32);
            self.last_send = now;
        }
        let all_sent = self.snd_nxt.wrapping_sub(self.snd_una) as usize == self.buffer.len();
        if self.host_eof && all_sent && self.fin_seq.is_none() {
            let segment = tcp(&self.ends, self.snd_nxt, self.rcv_nxt, FIN | ACK, &[]);
            out.push(ethernet(self.client_mac, mac, ETH_IPV4, &segment));
            self.fin_seq = Some(self.snd_nxt);
            self.snd_nxt = self.snd_nxt.wrapping_add(1);
            self.last_send = now;
        }
    }
}

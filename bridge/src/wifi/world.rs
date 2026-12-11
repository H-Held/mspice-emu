// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Wi-Fi on the radio medium (emu#025): one discrete event simulation of
//! the 802.11 MAC of every node. Emulator nodes act on firmware commands
//! ([`Command`]) and give firmware events ([`Event`]); simulated access
//! points (`[[radio.ap]]`) run on their own with a DHCP server and the
//! optional host NAT ([`super::net`]).
//!
//! MAC model: one TX queue per node, random backoff (DIFS, slots, CW 15
//! to 1023), ACK after SIFS for unicast frames, up to 7 attempts with a
//! lower rate on retries, duplicate filter. Rate from the last RSSI of the
//! peer. No carrier sense: overlapping frames collide in the medium.
//! Management frames and beacons at 1 Mbit/s (DSSS, long preamble), data
//! at 6 to 54 Mbit/s (OFDM).
//!
//! Time: the world owns every node of the medium. `run_until(t)` moves all
//! horizons to `t`; an emulator must have run to `t` and given every
//! command before `t`. [`World::next_event`] says when the world needs the
//! emulators to stop next.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write;

use super::frame::{self, BROADCAST, Bss, ETHERTYPE_EAPOL, Frame, Kind};
use super::msg::{ApSettings, Command, Event, Iface, ScanRecord};
use super::net::Gateway;
use crate::radio::{AccessPoint, Channel, ChannelKind, Delivery, Medium, RadioConfig, RadioError};

const US: u64 = 1_000_000;
const MS: u64 = 1_000 * US;
const SIFS: u64 = 10 * US;
const SLOT: u64 = 9 * US;
const DIFS: u64 = SIFS + 2 * SLOT;
const CW_MIN: u32 = 15;
const CW_MAX: u32 = 1023;
/// Attempts per unicast frame (first try and 6 retries).
const ATTEMPTS: u8 = 7;
/// Beacon interval: 100 TU.
const BEACON_PS: u64 = 102_400 * US;
/// Station: no beacon for this long ends the link (ESP-IDF default 6 s).
const BEACON_TIMEOUT_PS: u64 = 6_000 * MS;
/// Station: wait for an authentication or association response.
const MGMT_TIMEOUT_PS: u64 = 200 * MS;
const MGMT_TRIES: u8 = 3;
/// Station: give up a 4-way handshake after this long.
const HANDSHAKE_TIMEOUT_PS: u64 = 10_000 * MS;
/// Access point: repeat message 1 of the handshake after this long; after
/// `M1_TRIES` the station is deauthenticated (reason 15).
const M1_TIMEOUT_PS: u64 = 1_000 * MS;
const M1_TRIES: u8 = 4;
/// Dwell time per channel of the scan before a connect.
const JOIN_DWELL_PS: u64 = 60 * MS;
/// Default active scan time per channel (ESP-IDF: 120 ms).
const SCAN_DWELL_MS: u16 = 120;
/// Clear channel assessment: frames heard at this level or above keep a
/// node from sending (802.11 OFDM: -82 dBm).
const CCA_DBM: f64 = -82.0;
/// Frames waiting in one TX queue at most; more are dropped.
const QUEUE_MAX: usize = 64;

/// Rates: index 0 is DSSS 1 Mbit/s, then OFDM.
const RATES_MBPS: [u64; 6] = [1, 6, 12, 24, 36, 54];
/// RSSI above sensitivity for rate index 5, 4, 3, 2, 1.
const RATE_MARGIN_DB: [f64; 5] = [30.0, 25.0, 20.0, 15.0, 10.0];

/// ESP-IDF reason codes (`wifi_err_reason_t`).
pub mod reason {
    pub const AUTH_LEAVE: u16 = 3;
    pub const ASSOC_TOOMANY: u16 = 5;
    pub const CLASS3_FRAME_FROM_NONASSOC_STA: u16 = 7;
    pub const ASSOC_LEAVE: u16 = 8;
    pub const FOURWAY_HANDSHAKE_TIMEOUT: u16 = 15;
    pub const BEACON_TIMEOUT: u16 = 200;
    pub const NO_AP_FOUND: u16 = 201;
    pub const AUTH_FAIL: u16 = 202;
    pub const ASSOC_FAIL: u16 = 203;
    pub const HANDSHAKE_TIMEOUT: u16 = 204;
    pub const NO_AP_FOUND_W_COMPATIBLE_SECURITY: u16 = 210;
    pub const AUTH_EXPIRE: u16 = 2;
}

/// `wifi_auth_mode_t`
const AUTH_OPEN: u8 = 0;
const AUTH_WPA2_PSK: u8 = 3;

/// Airtime in ps of `len` bytes at rate index `rate`.
fn airtime(rate: usize, len: usize) -> u64 {
    let bits = 8 * len as u64;
    match rate {
        0 => 192 * US + bits * US,
        _ => 20 * US + (bits * US).div_ceil(RATES_MBPS[rate.min(5)]),
    }
}

/// Rate for `Medium::send` so its airtime (`8 len / rate`, rounded up) is
/// at least `airtime(rate, len)`; and that airtime.
fn medium_rate(rate: usize, len: usize) -> (u64, u64) {
    let bits = 8 * len as u128 * 1_000_000_000_000;
    let want = u128::from(airtime(rate, len));
    let bps = (bits / want).max(1);
    let real = bits.div_ceil(bps);
    (
        u64::try_from(bps).unwrap_or(u64::MAX),
        u64::try_from(real).unwrap_or(u64::MAX),
    )
}

/// Airtime of an ACK answering a frame sent at `rate`.
fn ack_airtime(rate: usize) -> u64 {
    airtime(usize::from(rate > 0), 14)
}

/// An event for an emulator node.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub time_ps: u64,
    pub node: String,
    pub event: Event,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Timer {
    Attempt,
    AckTimeout(u64),
    SendAck([u8; 6], u8, u64),
    Beacon,
    ScanNext(u64),
    MgmtTimeout(u64),
    M1Timeout([u8; 6], u64),
    BeaconCheck(u64),
    Poll,
}

struct Tx {
    frame: Frame,
    channel: u8,
    /// Rate index for the first attempt.
    rate: usize,
    attempts: u8,
}

struct Radio {
    /// Tuned channel; 0: every channel (not started).
    channel: u8,
    queue: VecDeque<Tx>,
    /// Time of the scheduled `Attempt`.
    attempt_at: Option<u64>,
    /// Token of the frame at the head that waits for its ACK.
    waiting: Option<u64>,
    busy_until: u64,
    /// ACK this node must send: [start, end).
    ack_slot: Option<(u64, u64)>,
    seq: u16,
    cw: u32,
    /// Last RSSI per peer MAC.
    rssi: BTreeMap<[u8; 6], f64>,
    /// Last sequence number per peer (duplicate filter).
    last_seq: BTreeMap<[u8; 6], u16>,
}

impl Radio {
    fn new() -> Self {
        Self {
            channel: 0,
            queue: VecDeque::new(),
            attempt_at: None,
            waiting: None,
            busy_until: 0,
            ack_slot: None,
            seq: 0,
            cw: CW_MIN,
            rssi: BTreeMap::new(),
            last_seq: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClientState {
    Authed,
    Handshake,
    Connected,
}

struct Client {
    mac: [u8; 6],
    aid: u16,
    state: ClientState,
    anonce: [u8; 32],
    snonce: [u8; 32],
    tries: u8,
    token: u64,
}

/// Access point part of a node: a simulated access point or an emulator
/// in AP mode.
struct ApCore {
    bssid: [u8; 6],
    ssid: Vec<u8>,
    psk: Vec<u8>,
    channel: u8,
    hidden: bool,
    max_conn: usize,
    clients: Vec<Client>,
}

impl ApCore {
    fn wpa2(&self) -> bool {
        !self.psk.is_empty()
    }

    fn bss(&self) -> Bss {
        Bss {
            ssid: self.ssid.clone(),
            channel: self.channel,
            wpa2: self.wpa2(),
        }
    }

    fn client(&mut self, mac: [u8; 6]) -> Option<&mut Client> {
        self.clients.iter_mut().find(|c| c.mac == mac)
    }
}

#[derive(Clone, Debug)]
struct Target {
    bssid: [u8; 6],
    channel: u8,
    wpa2: bool,
    rssi: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinStep {
    Scanning,
    Auth,
    Assoc,
    Handshake,
}

struct Join {
    ssid: Vec<u8>,
    password: Vec<u8>,
    bssid: Option<[u8; 6]>,
    target: Option<Target>,
    step: JoinStep,
    tries: u8,
    token: u64,
    anonce: [u8; 32],
    snonce: [u8; 32],
    aid: u16,
}

struct Link {
    bssid: [u8; 6],
    ssid: Vec<u8>,
    channel: u8,
    wpa2: bool,
    last_beacon: u64,
    rssi: f64,
    token: u64,
}

enum StaPhase {
    Idle,
    Joining(Box<Join>),
    Connected(Link),
}

struct Scan {
    channels: Vec<u8>,
    index: usize,
    dwell_ps: u64,
    ssid: Vec<u8>,
    show_hidden: bool,
    found: Vec<ScanRecord>,
    for_join: bool,
    token: u64,
}

struct Emu {
    /// 0: not started; 1 station, 2 access point, 3 both.
    mode: u8,
    sta_mac: [u8; 6],
    ap_mac: [u8; 6],
    sta: StaPhase,
    scan: Option<Scan>,
    ap: Option<ApCore>,
}

enum Role {
    /// A radio node without Wi-Fi in this world (another protocol or
    /// another process): only its horizon moves.
    Idle,
    Emu(Box<Emu>),
    Ap(Box<(ApCore, Gateway)>),
}

struct NodeState {
    id: String,
    radio: Radio,
    role: Role,
    rng: u64,
    poll_at: Option<u64>,
}

impl NodeState {
    fn random(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn nonce(&mut self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for chunk in out.chunks_mut(8) {
            chunk.copy_from_slice(&self.random().to_le_bytes());
        }
        out
    }

    fn macs(&self) -> Vec<[u8; 6]> {
        match &self.role {
            Role::Idle => Vec::new(),
            Role::Emu(emu) if emu.mode != 0 => vec![emu.sta_mac, emu.ap_mac],
            Role::Emu(_) => Vec::new(),
            Role::Ap(ap) => vec![ap.0.bssid],
        }
    }
}

/// All Wi-Fi nodes on one medium.
pub struct World {
    medium: Medium,
    nodes: Vec<NodeState>,
    timers: BTreeMap<(u64, u64), (usize, Timer)>,
    timer_seq: u64,
    /// Ends of frames on the air.
    ends: BTreeSet<u64>,
    /// Frames on the air for carrier sense: (sender, channel, start, end).
    air: Vec<(usize, u8, u64, u64)>,
    now: u64,
    out: Vec<Output>,
    warnings: Vec<(&'static str, String)>,
    token: u64,
    sensitivity_dbm: f64,
}

fn rssi_i8(dbm: f64) -> i8 {
    dbm.round().clamp(-128.0, 127.0) as i8
}

fn wifi_channel(channel: u8) -> Result<Channel, RadioError> {
    Channel::wifi(i64::from(channel))
}

impl World {
    /// `config`: the medium; `aps`: simulated access points (added as
    /// nodes after the config nodes); `emulators`: ids of config nodes run
    /// by firmware. Other config nodes are idle.
    pub fn new(
        config: RadioConfig,
        aps: Vec<AccessPoint>,
        emulators: &[&str],
    ) -> Result<Self, RadioError> {
        let mut config = config;
        for ap in &aps {
            ap.validate()?;
            config.nodes.push(ap.node());
        }
        let sensitivity_dbm = config.sensitivity_dbm;
        let seed = config.seed;
        let ids: Vec<String> = config.nodes.iter().map(|n| n.id.clone()).collect();
        for id in emulators {
            if !ids[..ids.len() - aps.len()].iter().any(|n| n == id) {
                return Err(RadioError::UnknownNode { id: id.to_string() });
            }
        }
        let mut medium = Medium::new(config)?;
        let mut warnings = Vec::new();
        let mut nodes = Vec::new();
        let first_ap = ids.len() - aps.len();
        for (index, id) in ids.iter().enumerate() {
            let role = if index >= first_ap {
                let ap = &aps[index - first_ap];
                let bssid = [0x02, 0x4d, 0x53, 0x00, 0x00, (index - first_ap + 1) as u8];
                let gateway = Gateway::new(bssid, ap.address, ap.bridge);
                let core = ApCore {
                    bssid,
                    ssid: ap.ssid.as_bytes().to_vec(),
                    psk: ap.psk.as_bytes().to_vec(),
                    channel: ap.channel.number(),
                    hidden: false,
                    max_conn: 10,
                    clients: Vec::new(),
                };
                medium.tune(id, Some(ap.channel))?;
                Role::Ap(Box::new((core, gateway)))
            } else if emulators.contains(&id.as_str()) {
                Role::Emu(Box::new(Emu {
                    mode: 0,
                    sta_mac: [0; 6],
                    ap_mac: [0; 6],
                    sta: StaPhase::Idle,
                    scan: None,
                    ap: None,
                }))
            } else {
                Role::Idle
            };
            let mut radio = Radio::new();
            if let Role::Ap(ap) = &role {
                radio.channel = ap.0.channel;
            }
            nodes.push(NodeState {
                id: id.clone(),
                radio,
                role,
                rng: seed ^ (0x9e37_79b9_7f4a_7c15u64.wrapping_mul(index as u64 + 1)) | 1,
                poll_at: None,
            });
        }
        for node in &mut nodes {
            if let Role::Ap(ap) = &mut node.role {
                warnings.extend(ap.1.warnings.drain(..).map(|w| ("EMU070", w)));
            }
        }
        let mut world = Self {
            medium,
            nodes,
            timers: BTreeMap::new(),
            timer_seq: 0,
            ends: BTreeSet::new(),
            air: Vec::new(),
            now: 0,
            out: Vec::new(),
            warnings,
            token: 0,
            sensitivity_dbm,
        };
        // Beacons: every AP at its own offset in the interval.
        for index in first_ap..world.nodes.len() {
            let offset = (index - first_ap) as u64 * 1_024 * US;
            world.at(offset, index, Timer::Beacon);
        }
        Ok(world)
    }

    /// Writes the radio trace (`docs/radio.md`).
    pub fn set_trace(&mut self, writer: Box<dyn Write + Send>) {
        self.medium.set_trace(writer);
    }

    /// Moves a node (`Medium::set_position`) at the current time.
    pub fn set_position(&mut self, node: &str, position: [f64; 3]) -> Result<(), RadioError> {
        self.medium.set_position(node, position)
    }

    pub const fn now(&self) -> u64 {
        self.now
    }

    /// Warnings for stderr: (code, text), oldest first. `EMU070` host
    /// bridge, `EMU071` firmware message not understood.
    pub fn take_warnings(&mut self) -> Vec<(&'static str, String)> {
        std::mem::take(&mut self.warnings)
    }

    /// Events for emulators, in time order.
    pub fn take_events(&mut self) -> Vec<Output> {
        std::mem::take(&mut self.out)
    }

    /// Next time the world has something to do; `None`: nothing planned.
    pub fn next_event(&self) -> Option<u64> {
        let timer = self.timers.keys().next().map(|(t, _)| *t);
        let end = self.ends.iter().next().copied();
        match (timer, end) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Runs every node to `t_ps` (not before the current time).
    pub fn run_until(&mut self, t_ps: u64) -> Result<(), RadioError> {
        while let Some(next) = self.next_event() {
            if next > t_ps {
                break;
            }
            self.step(next.max(self.now))?;
        }
        if t_ps > self.now {
            self.now = t_ps;
            self.advance_all(t_ps)?;
        }
        Ok(())
    }

    /// A firmware message of emulator node `node` at `t_ps` (runs to
    /// `t_ps` first). A message that is not understood gives an `EMU071`
    /// warning and is dropped.
    pub fn command(&mut self, node: &str, t_ps: u64, bytes: &[u8]) -> Result<(), RadioError> {
        let index = self
            .nodes
            .iter()
            .position(|n| n.id == node && matches!(n.role, Role::Emu(_)))
            .ok_or_else(|| RadioError::UnknownNode {
                id: node.to_string(),
            })?;
        self.run_until(t_ps.max(self.now))?;
        let Some(command) = Command::decode(bytes) else {
            let head: String = bytes.iter().take(16).map(|b| format!("{b:02x}")).collect();
            self.warnings.push((
                "EMU071",
                format!("wifi message from '{node}' not understood: {head}"),
            ));
            return Ok(());
        };
        self.handle_command(index, command)
    }

    // ---------------------------------------------------------- engine

    fn at(&mut self, time: u64, node: usize, timer: Timer) {
        self.timer_seq += 1;
        self.timers.insert((time, self.timer_seq), (node, timer));
    }

    fn next_token(&mut self) -> u64 {
        self.token += 1;
        self.token
    }

    fn advance_all(&mut self, t: u64) -> Result<Vec<(usize, Delivery)>, RadioError> {
        let mut deliveries = Vec::new();
        for _ in 0..2 {
            for index in 0..self.nodes.len() {
                let id = self.nodes[index].id.clone();
                for delivery in self.medium.advance(&id, t)? {
                    deliveries.push((index, delivery));
                }
            }
        }
        deliveries.sort_by(|a, b| {
            a.1.end_ps
                .cmp(&b.1.end_ps)
                .then(a.0.cmp(&b.0))
                .then(a.1.seq.cmp(&b.1.seq))
        });
        Ok(deliveries)
    }

    fn step(&mut self, t: u64) -> Result<(), RadioError> {
        self.now = t;
        while self.ends.first().is_some_and(|end| *end <= t) {
            self.ends.pop_first();
        }
        self.air.retain(|a| a.3 > t);
        for (index, delivery) in self.advance_all(t)? {
            self.receive(index, &delivery)?;
        }
        while let Some((&key, _)) = self.timers.first_key_value() {
            if key.0 > t {
                break;
            }
            if let Some((node, timer)) = self.timers.remove(&key) {
                self.fire(node, timer)?;
            }
        }
        Ok(())
    }

    fn emit(&mut self, node: usize, event: Event) {
        self.out.push(Output {
            time_ps: self.now,
            node: self.nodes[node].id.clone(),
            event,
        });
    }

    fn tune(&mut self, node: usize, channel: u8) -> Result<(), RadioError> {
        let state = &mut self.nodes[node];
        if state.radio.channel == channel {
            return Ok(());
        }
        state.radio.channel = channel;
        let tuned = if channel == 0 {
            None
        } else {
            Some(wifi_channel(channel)?)
        };
        self.medium.tune(&state.id, tuned)?;
        self.kick(node);
        Ok(())
    }

    /// Queues `frame` on `channel`. Unicast frames wait for an ACK; rate
    /// from the peer's RSSI for data, 1 Mbit/s for management.
    fn queue(&mut self, node: usize, channel: u8, mut frame: Frame, front: bool) {
        let state = &mut self.nodes[node];
        if channel == 0 || state.radio.queue.len() >= QUEUE_MAX {
            return;
        }
        let rate = if frame.kind == Kind::Data {
            state.radio.rssi.get(&frame.addr1).map_or(1, |rssi| {
                let margin = rssi - self.sensitivity_dbm;
                RATE_MARGIN_DB
                    .iter()
                    .position(|m| margin >= *m)
                    .map_or(0, |k| 5 - k)
            })
        } else {
            0
        };
        state.radio.seq = (state.radio.seq + 1) & 0x0fff;
        frame.seq = state.radio.seq;
        let tx = Tx {
            frame,
            channel,
            rate,
            attempts: 0,
        };
        if front && state.radio.waiting.is_none() {
            state.radio.queue.push_front(tx);
        } else {
            state.radio.queue.push_back(tx);
        }
        self.kick(node);
    }

    /// Plans the next attempt after DIFS and a random backoff.
    fn kick(&mut self, node: usize) {
        let now = self.now;
        let state = &mut self.nodes[node];
        let radio = &state.radio;
        if radio.attempt_at.is_some() || radio.waiting.is_some() || radio.queue.is_empty() {
            return;
        }
        let cw = u64::from(radio.cw);
        let start = now.max(radio.busy_until);
        let backoff = state.random() % (cw + 1);
        let time = start + DIFS + backoff * SLOT;
        state.radio.attempt_at = Some(time);
        self.at(time, node, Timer::Attempt);
    }

    fn attempt(&mut self, node: usize) -> Result<(), RadioError> {
        let now = self.now;
        let state = &mut self.nodes[node];
        state.radio.attempt_at = None;
        if state.radio.waiting.is_some() {
            return Ok(());
        }
        let Some(head) = state.radio.queue.front() else {
            return Ok(());
        };
        if head.channel != state.radio.channel {
            // Off channel (scan): wait for the retune.
            return Ok(());
        }
        let unicast = head.frame.addr1[0] & 1 == 0;
        let rate = head.rate.saturating_sub(usize::from(head.attempts / 2));
        let mut frame = head.frame.clone();
        frame.retry = head.attempts > 0;
        frame.duration = if unicast {
            ((SIFS + ack_airtime(rate)) / US) as u16
        } else {
            0
        };
        let channel = head.channel;
        let bytes = frame.encode();
        let (bps, air) = medium_rate(rate, bytes.len());
        let mut start = now.max(state.radio.busy_until);
        if let Some((s, e)) = state.radio.ack_slot {
            if start < e && start + air > s {
                start = e;
            }
        }
        if start > now {
            state.radio.attempt_at = Some(start);
            self.at(start, node, Timer::Attempt);
            return Ok(());
        }
        // Carrier sense: another frame on an overlapping channel, heard
        // above the CCA level, defers the attempt to its end.
        let mut heard_until = None;
        for &(src, ch, s, e) in &self.air {
            if src == node || s > now || e <= now || ch.abs_diff(channel) >= 4 {
                continue;
            }
            let level = self.medium.rssi_dbm(
                &self.nodes[src].id,
                &self.nodes[node].id,
                wifi_channel(ch)?,
            )?;
            if level >= CCA_DBM {
                heard_until = heard_until.max(Some(e));
            }
        }
        if let Some(end) = heard_until {
            let state = &mut self.nodes[node];
            let backoff = state.random() % (u64::from(state.radio.cw) + 1);
            let time = end + DIFS + backoff * SLOT;
            state.radio.attempt_at = Some(time);
            self.at(time, node, Timer::Attempt);
            return Ok(());
        }
        let state = &mut self.nodes[node];
        let id = state.id.clone();
        self.medium
            .send(&id, wifi_channel(channel)?, now, &bytes, bps)?;
        let end = now + air;
        self.ends.insert(end);
        self.air.push((node, channel, now, end));
        let state = &mut self.nodes[node];
        state.radio.busy_until = end;
        if unicast {
            let token = self.next_token();
            let state = &mut self.nodes[node];
            state.radio.waiting = Some(token);
            if let Some(head) = state.radio.queue.front_mut() {
                head.attempts += 1;
            }
            self.at(
                end + SIFS + ack_airtime(rate) + SLOT,
                node,
                Timer::AckTimeout(token),
            );
        } else {
            state.radio.queue.pop_front();
            state.radio.cw = CW_MIN;
            self.kick(node);
        }
        Ok(())
    }

    fn fire(&mut self, node: usize, timer: Timer) -> Result<(), RadioError> {
        match timer {
            Timer::Attempt => self.attempt(node)?,
            Timer::AckTimeout(token) => {
                let radio = &mut self.nodes[node].radio;
                if radio.waiting != Some(token) {
                    return Ok(());
                }
                radio.waiting = None;
                let give_up = radio
                    .queue
                    .front()
                    .is_none_or(|head| head.attempts >= ATTEMPTS);
                if give_up {
                    radio.queue.pop_front();
                    radio.cw = CW_MIN;
                } else {
                    radio.cw = (radio.cw * 2 + 1).min(CW_MAX);
                }
                self.kick(node);
            }
            Timer::SendAck(ra, channel, token) => {
                let state = &mut self.nodes[node];
                if state.radio.ack_slot.is_some_and(|(s, _)| s == self.now) {
                    state.radio.ack_slot = None;
                }
                if state.radio.busy_until > self.now {
                    return Ok(());
                }
                let rate = usize::from(token > 0);
                let bytes = Frame::ack(ra).encode();
                let (bps, air) = medium_rate(rate, bytes.len());
                let id = state.id.clone();
                self.medium
                    .send(&id, wifi_channel(channel)?, self.now, &bytes, bps)?;
                let end = self.now + air;
                self.ends.insert(end);
                self.air.push((node, channel, self.now, end));
                self.nodes[node].radio.busy_until = end;
            }
            Timer::Beacon => {
                self.at(self.now + BEACON_PS, node, Timer::Beacon);
                let tsf = self.now / US;
                let beacon = match &self.nodes[node].role {
                    Role::Ap(ap) => Some((ap.0.bssid, ap.0.channel, ap.0.bss(), ap.0.hidden)),
                    Role::Emu(emu) => emu
                        .ap
                        .as_ref()
                        .map(|ap| (ap.bssid, ap.channel, ap.bss(), ap.hidden)),
                    Role::Idle => None,
                };
                if let Some((bssid, channel, bss, hidden)) = beacon {
                    let body = frame::bss_body(&bss, tsf, hidden);
                    let frame = Frame::new(Kind::Beacon, BROADCAST, bssid, bssid, body);
                    self.queue(node, channel, frame, true);
                }
            }
            Timer::ScanNext(token) => self.scan_next(node, token)?,
            Timer::MgmtTimeout(token) => self.join_timeout(node, token)?,
            Timer::M1Timeout(mac, token) => self.m1_timeout(node, mac, token),
            Timer::BeaconCheck(token) => self.beacon_check(node, token),
            Timer::Poll => {
                self.nodes[node].poll_at = None;
                let frames = match &mut self.nodes[node].role {
                    Role::Ap(ap) => ap.1.poll(self.now),
                    _ => Vec::new(),
                };
                for eth in frames {
                    self.ap_send_eth(node, &eth);
                }
                self.plan_poll(node);
            }
        }
        Ok(())
    }

    fn plan_poll(&mut self, node: usize) {
        let now = self.now;
        let next = match &mut self.nodes[node].role {
            Role::Ap(ap) => {
                self.warnings
                    .extend(ap.1.warnings.drain(..).map(|w| ("EMU070", w)));
                ap.1.next_poll(now)
            }
            _ => None,
        };
        if let Some(next) = next {
            if self.nodes[node].poll_at.is_none_or(|at| at > next) {
                self.nodes[node].poll_at = Some(next);
                self.at(next, node, Timer::Poll);
            }
        }
    }

    // --------------------------------------------------------- receive

    fn receive(&mut self, node: usize, delivery: &Delivery) -> Result<(), RadioError> {
        if delivery.channel.kind() != ChannelKind::Wifi {
            return Ok(());
        }
        let Some(frame) = Frame::decode(&delivery.bytes) else {
            return Ok(());
        };
        let macs = self.nodes[node].macs();
        let channel = delivery.channel.number();
        if frame.kind == Kind::Ack {
            let radio = &mut self.nodes[node].radio;
            if macs.contains(&frame.addr1) && radio.waiting.is_some() {
                radio.waiting = None;
                radio.queue.pop_front();
                radio.cw = CW_MIN;
                self.kick(node);
            }
            return Ok(());
        }
        let to_me = macs.contains(&frame.addr1);
        if !to_me && frame.addr1 != BROADCAST && frame.addr1[0] & 1 == 0 {
            return Ok(());
        }
        if to_me {
            // ACK after SIFS, at the rate the duration field asks for.
            let ack_rate = u64::from(frame.duration).saturating_mul(US) < SIFS + airtime(0, 14);
            let start = delivery.end_ps + SIFS;
            let end = start + ack_airtime(usize::from(ack_rate));
            self.nodes[node].radio.ack_slot = Some((start, end));
            self.at(
                start,
                node,
                Timer::SendAck(frame.addr2, channel, u64::from(ack_rate)),
            );
            let radio = &mut self.nodes[node].radio;
            radio.rssi.insert(frame.addr2, delivery.rssi_dbm);
            if frame.retry && radio.last_seq.get(&frame.addr2) == Some(&frame.seq) {
                return Ok(());
            }
            radio.last_seq.insert(frame.addr2, frame.seq);
        }
        let is_ap_of = |ap: &ApCore| frame.addr1 == ap.bssid || frame.addr1 == BROADCAST;
        let ap_here = match &self.nodes[node].role {
            Role::Ap(ap) => is_ap_of(&ap.0) && channel == ap.0.channel,
            Role::Emu(emu) => emu
                .ap
                .as_ref()
                .is_some_and(|ap| is_ap_of(ap) && channel == ap.channel),
            Role::Idle => false,
        };
        if ap_here && !(frame.kind == Kind::Data && frame.from_ds) {
            self.ap_receive(node, &frame)?;
        }
        if let Role::Emu(emu) = &self.nodes[node].role {
            if emu.mode & 1 != 0
                && (frame.addr1 == emu.sta_mac
                    || frame.addr1 == BROADCAST
                    || frame.addr1[0] & 1 == 1)
            {
                self.sta_receive(node, &frame, channel, delivery.rssi_dbm)?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------ access point

    fn ap_core(&mut self, node: usize) -> Option<&mut ApCore> {
        match &mut self.nodes[node].role {
            Role::Ap(ap) => Some(&mut ap.0),
            Role::Emu(emu) => emu.ap.as_mut(),
            Role::Idle => None,
        }
    }

    fn ap_send(&mut self, node: usize, kind: Kind, to: [u8; 6], body: Vec<u8>) {
        let Some(ap) = self.ap_core(node) else { return };
        let (bssid, channel) = (ap.bssid, ap.channel);
        let frame = Frame::new(kind, to, bssid, bssid, body);
        self.queue(node, channel, frame, false);
    }

    fn ap_receive(&mut self, node: usize, frame: &Frame) -> Result<(), RadioError> {
        let src = frame.addr2;
        match frame.kind {
            Kind::ProbeReq => {
                let wanted = frame::parse_probe_req(&frame.body);
                let Some(ap) = self.ap_core(node) else {
                    return Ok(());
                };
                let answer = if wanted.is_empty() {
                    !ap.hidden
                } else {
                    wanted == ap.ssid
                };
                if answer {
                    let body = frame::bss_body(&ap.bss(), self.now / US, false);
                    self.ap_send(node, Kind::ProbeResp, src, body);
                }
            }
            Kind::Auth => {
                if frame::parse_auth(&frame.body).map(|(seq, _)| seq) != Some(1) {
                    return Ok(());
                }
                let Some(ap) = self.ap_core(node) else {
                    return Ok(());
                };
                if ap.client(src).is_none() {
                    ap.clients.push(Client {
                        mac: src,
                        aid: 0,
                        state: ClientState::Authed,
                        anonce: [0; 32],
                        snonce: [0; 32],
                        tries: 0,
                        token: 0,
                    });
                } else if let Some(client) = ap.client(src) {
                    let was = client.state;
                    client.state = ClientState::Authed;
                    if was == ClientState::Connected {
                        let aid = client.aid;
                        self.ap_lost(node, src, aid, reason::AUTH_LEAVE);
                    }
                }
                self.ap_send(node, Kind::Auth, src, frame::auth_body(2, 0));
            }
            Kind::AssocReq => {
                let Some((ssid, rsn)) = frame::parse_assoc_req(&frame.body) else {
                    return Ok(());
                };
                let now = self.now;
                let anonce = self.nodes[node].nonce();
                let token = self.next_token();
                let Some(ap) = self.ap_core(node) else {
                    return Ok(());
                };
                let wpa2 = ap.wpa2();
                let connected = ap
                    .clients
                    .iter()
                    .filter(|c| c.state != ClientState::Authed && c.mac != src)
                    .count();
                let full = connected >= ap.max_conn;
                let used: Vec<u16> = ap.clients.iter().map(|c| c.aid).collect();
                if ap.client(src).is_none() {
                    let body = frame::reason_body(reason::CLASS3_FRAME_FROM_NONASSOC_STA);
                    self.ap_send(node, Kind::Deauth, src, body);
                    return Ok(());
                }
                let status = if ssid != ap.ssid || rsn != wpa2 {
                    1
                } else if full {
                    17
                } else {
                    0
                };
                if status != 0 {
                    self.ap_send(
                        node,
                        Kind::AssocResp,
                        src,
                        frame::assoc_resp_body(status, 0),
                    );
                    return Ok(());
                }
                let Some(ap) = self.ap_core(node) else {
                    return Ok(());
                };
                let Some(client) = ap.client(src) else {
                    return Ok(());
                };
                if client.aid == 0 {
                    client.aid = (1..).find(|aid| !used.contains(aid)).unwrap_or(1);
                }
                let aid = client.aid;
                client.anonce = anonce;
                client.tries = 1;
                client.token = token;
                client.state = if wpa2 {
                    ClientState::Handshake
                } else {
                    ClientState::Connected
                };
                self.ap_send(node, Kind::AssocResp, src, frame::assoc_resp_body(0, aid));
                if wpa2 {
                    self.send_m(node, src, 1, &anonce, &[0; 16]);
                    self.at(now + M1_TIMEOUT_PS, node, Timer::M1Timeout(src, token));
                } else {
                    self.ap_joined(node, src, aid);
                }
            }
            Kind::Deauth => {
                let reason = frame::parse_reason(&frame.body).unwrap_or(1);
                let Some(ap) = self.ap_core(node) else {
                    return Ok(());
                };
                if let Some(pos) = ap.clients.iter().position(|c| c.mac == src) {
                    let client = ap.clients.remove(pos);
                    if client.state == ClientState::Connected {
                        self.ap_lost(node, src, client.aid, reason);
                    }
                }
            }
            Kind::Data if frame.to_ds => self.ap_data(node, frame)?,
            _ => {}
        }
        Ok(())
    }

    /// EAPOL-Key message `number` from the access point to `to`.
    fn send_m(&mut self, node: usize, to: [u8; 6], number: u8, nonce: &[u8; 32], mic: &[u8; 16]) {
        let Some(ap) = self.ap_core(node) else { return };
        let (bssid, channel) = (ap.bssid, ap.channel);
        let body = frame::data_body(ETHERTYPE_EAPOL, &frame::eapol_key(number, nonce, mic));
        let mut frame = Frame::new(Kind::Data, to, bssid, bssid, body);
        frame.from_ds = true;
        self.queue(node, channel, frame, false);
    }

    fn ap_joined(&mut self, node: usize, mac: [u8; 6], aid: u16) {
        if matches!(self.nodes[node].role, Role::Emu(_)) {
            self.emit(node, Event::ApStaConnected { mac, aid });
        }
    }

    fn ap_lost(&mut self, node: usize, mac: [u8; 6], aid: u16, reason: u16) {
        if matches!(self.nodes[node].role, Role::Emu(_)) {
            self.emit(node, Event::ApStaDisconnected { mac, aid, reason });
        }
    }

    fn m1_timeout(&mut self, node: usize, mac: [u8; 6], token: u64) {
        let now = self.now;
        let Some(ap) = self.ap_core(node) else { return };
        let Some(client) = ap.client(mac) else { return };
        if client.token != token || client.state != ClientState::Handshake {
            return;
        }
        if client.tries >= M1_TRIES {
            if let Some(pos) = ap.clients.iter().position(|c| c.mac == mac) {
                ap.clients.remove(pos);
            }
            let body = frame::reason_body(reason::FOURWAY_HANDSHAKE_TIMEOUT);
            self.ap_send(node, Kind::Deauth, mac, body);
            return;
        }
        client.tries += 1;
        let anonce = client.anonce;
        self.send_m(node, mac, 1, &anonce, &[0; 16]);
        self.at(now + M1_TIMEOUT_PS, node, Timer::M1Timeout(mac, token));
    }

    fn ap_data(&mut self, node: usize, frame: &Frame) -> Result<(), RadioError> {
        let src = frame.addr2;
        let dst = frame.addr3;
        let Some((ethertype, payload)) = frame::parse_data(&frame.body) else {
            return Ok(());
        };
        let Some(ap) = self.ap_core(node) else {
            return Ok(());
        };
        let (ssid, psk, bssid) = (ap.ssid.clone(), ap.psk.clone(), ap.bssid);
        let Some(client) = ap.client(src) else {
            let body = frame::reason_body(reason::CLASS3_FRAME_FROM_NONASSOC_STA);
            self.ap_send(node, Kind::Deauth, src, body);
            return Ok(());
        };
        if ethertype == ETHERTYPE_EAPOL {
            let Some((number, nonce, mic)) = frame::parse_eapol_key(payload) else {
                return Ok(());
            };
            if client.state != ClientState::Handshake {
                return Ok(());
            }
            match number {
                2 => {
                    let expect = frame::mic(&ssid, &psk, &client.anonce, &nonce, 2);
                    if expect != mic {
                        // Wrong passphrase: ignored; M1 again after the timeout.
                        return Ok(());
                    }
                    client.snonce = nonce;
                    let m3 = frame::mic(&ssid, &psk, &client.anonce, &nonce, 3);
                    let anonce = client.anonce;
                    self.send_m(node, src, 3, &anonce, &m3);
                }
                4 => {
                    let expect = frame::mic(&ssid, &psk, &client.anonce, &client.snonce, 4);
                    if expect == mic {
                        client.state = ClientState::Connected;
                        client.token = 0;
                        let aid = client.aid;
                        self.ap_joined(node, src, aid);
                    }
                }
                _ => {}
            }
            return Ok(());
        }
        if client.state != ClientState::Connected {
            return Ok(());
        }
        let mut eth = dst.to_vec();
        eth.extend(src);
        eth.extend(ethertype.to_be_bytes());
        eth.extend(payload);
        let group = dst[0] & 1 == 1;
        if group || dst != bssid {
            // Relay to the other clients.
            let others = self
                .ap_core(node)
                .map(|ap| {
                    ap.clients
                        .iter()
                        .any(|c| c.mac == dst && c.state == ClientState::Connected)
                })
                .unwrap_or(false);
            if group || others {
                self.ap_send_eth(node, &eth);
            }
        }
        if group || dst == bssid {
            self.ap_up(node, &eth);
        }
        Ok(())
    }

    /// Ethernet frame for the access point itself.
    fn ap_up(&mut self, node: usize, eth: &[u8]) {
        let now = self.now;
        match &mut self.nodes[node].role {
            Role::Ap(ap) => {
                let replies = ap.1.input(now, eth);
                for reply in replies {
                    self.ap_send_eth(node, &reply);
                }
                self.plan_poll(node);
            }
            Role::Emu(_) => {
                let rssi = self.nodes[node]
                    .radio
                    .rssi
                    .get(&[eth[6], eth[7], eth[8], eth[9], eth[10], eth[11]])
                    .copied()
                    .unwrap_or(-128.0);
                self.emit(
                    node,
                    Event::Rx {
                        iface: Iface::Ap,
                        rssi: rssi_i8(rssi),
                        frame: eth.to_vec(),
                    },
                );
            }
            Role::Idle => {}
        }
    }

    /// Ethernet frame from the access point to its clients (from-DS data).
    fn ap_send_eth(&mut self, node: usize, eth: &[u8]) {
        if eth.len() < 14 {
            return;
        }
        let mut dst = [0u8; 6];
        dst.copy_from_slice(&eth[..6]);
        let mut src = [0u8; 6];
        src.copy_from_slice(&eth[6..12]);
        let ethertype = u16::from_be_bytes([eth[12], eth[13]]);
        let Some(ap) = self.ap_core(node) else { return };
        let group = dst[0] & 1 == 1;
        if !group
            && !ap
                .clients
                .iter()
                .any(|c| c.mac == dst && c.state == ClientState::Connected)
        {
            return;
        }
        let (bssid, channel) = (ap.bssid, ap.channel);
        let body = frame::data_body(ethertype, &eth[14..]);
        let mut frame = Frame::new(Kind::Data, dst, bssid, src, body);
        frame.from_ds = true;
        self.queue(node, channel, frame, false);
    }

    // ----------------------------------------------------------- station

    fn emu(&mut self, node: usize) -> Option<&mut Emu> {
        match &mut self.nodes[node].role {
            Role::Emu(emu) => Some(emu),
            _ => None,
        }
    }

    /// Channel the radio returns to: the link, else the AP mode channel.
    fn home_channel(&self, node: usize) -> u8 {
        match &self.nodes[node].role {
            Role::Emu(emu) => match (&emu.sta, &emu.ap) {
                (StaPhase::Connected(link), _) => link.channel,
                (StaPhase::Joining(join), _) if join.step != JoinStep::Scanning => {
                    join.target.as_ref().map_or(0, |t| t.channel)
                }
                (_, Some(ap)) => ap.channel,
                _ => 0,
            },
            Role::Ap(ap) => ap.0.channel,
            Role::Idle => 0,
        }
    }

    fn handle_command(&mut self, node: usize, command: Command) -> Result<(), RadioError> {
        match command {
            Command::Start {
                mode,
                sta_mac,
                ap_mac,
                ap,
            } => self.start(node, mode, sta_mac, ap_mac, &ap)?,
            Command::Stop => self.stop(node)?,
            Command::Connect {
                ssid,
                password,
                bssid,
                channel,
            } => self.connect(node, ssid, password, bssid, channel)?,
            Command::Disconnect => self.disconnect(node, true)?,
            Command::Scan {
                ssid,
                channel,
                show_hidden,
                dwell_ms,
            } => {
                let joining = self.emu(node).is_some_and(|emu| {
                    matches!(emu.sta, StaPhase::Joining(_))
                        || emu.scan.is_some()
                        || emu.mode & 1 == 0
                });
                if joining {
                    self.emit(
                        node,
                        Event::ScanDone {
                            status: 1,
                            records: Vec::new(),
                        },
                    );
                    return Ok(());
                }
                let dwell = if dwell_ms == 0 {
                    SCAN_DWELL_MS
                } else {
                    dwell_ms
                };
                self.start_scan(
                    node,
                    ssid,
                    channel,
                    show_hidden,
                    u64::from(dwell) * MS,
                    false,
                )?;
            }
            Command::Tx { iface, frame } => self.tx(node, iface, &frame),
            Command::DeauthSta { aid } => {
                let Some(ap) = self.ap_core(node) else {
                    return Ok(());
                };
                let gone: Vec<(([u8; 6], u16), bool)> = ap
                    .clients
                    .iter()
                    .filter(|c| aid == 0 || c.aid == aid)
                    .map(|c| ((c.mac, c.aid), c.state == ClientState::Connected))
                    .collect();
                ap.clients.retain(|c| !(aid == 0 || c.aid == aid));
                for ((mac, aid), connected) in gone {
                    self.ap_send(
                        node,
                        Kind::Deauth,
                        mac,
                        frame::reason_body(reason::AUTH_LEAVE),
                    );
                    if connected {
                        self.ap_lost(node, mac, aid, reason::AUTH_LEAVE);
                    }
                }
            }
        }
        Ok(())
    }

    fn start(
        &mut self,
        node: usize,
        mode: u8,
        sta_mac: [u8; 6],
        ap_mac: [u8; 6],
        settings: &ApSettings,
    ) -> Result<(), RadioError> {
        self.stop(node)?;
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        emu.mode = mode & 3;
        emu.sta_mac = sta_mac;
        emu.ap_mac = ap_mac;
        if mode & 2 != 0 {
            let channel = if (1..=13).contains(&settings.channel) {
                settings.channel
            } else {
                1
            };
            emu.ap = Some(ApCore {
                bssid: ap_mac,
                ssid: settings.ssid.clone(),
                psk: settings.password.clone(),
                channel,
                hidden: settings.hidden,
                max_conn: usize::from(settings.max_connection.clamp(1, 10)),
                clients: Vec::new(),
            });
            let now = self.now;
            self.at(now, node, Timer::Beacon);
        }
        let home = self.home_channel(node);
        self.tune(node, home)?;
        Ok(())
    }

    fn stop(&mut self, node: usize) -> Result<(), RadioError> {
        self.disconnect(node, false)?;
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        emu.scan = None;
        let clients: Vec<[u8; 6]> = emu
            .ap
            .take()
            .map(|ap| ap.clients.iter().map(|c| c.mac).collect())
            .unwrap_or_default();
        let ap_mac = emu.ap_mac;
        emu.mode = 0;
        let channel = self.nodes[node].radio.channel;
        for mac in clients {
            let frame = Frame::new(
                Kind::Deauth,
                mac,
                ap_mac,
                ap_mac,
                frame::reason_body(reason::AUTH_LEAVE),
            );
            self.queue(node, channel, frame, false);
        }
        // Beacons of the old AP mode stop: the timer finds no AP.
        self.timers
            .retain(|_, (n, timer)| !(*n == node && *timer == Timer::Beacon));
        Ok(())
    }

    fn connect(
        &mut self,
        node: usize,
        ssid: Vec<u8>,
        password: Vec<u8>,
        bssid: Option<[u8; 6]>,
        channel: u8,
    ) -> Result<(), RadioError> {
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        if emu.mode & 1 == 0 {
            return Ok(());
        }
        if matches!(emu.sta, StaPhase::Connected(_)) {
            self.disconnect(node, false)?;
        }
        let token = self.next_token();
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        emu.scan = None;
        emu.sta = StaPhase::Joining(Box::new(Join {
            ssid: ssid.clone(),
            password,
            bssid,
            target: None,
            step: JoinStep::Scanning,
            tries: 0,
            token,
            anonce: [0; 32],
            snonce: [0; 32],
            aid: 0,
        }));
        self.start_scan(node, ssid, channel, true, JOIN_DWELL_PS, true)
    }

    /// Leaves the network. `report`: the firmware asked (event with reason
    /// 8, `ASSOC_LEAVE`).
    fn disconnect(&mut self, node: usize, report: bool) -> Result<(), RadioError> {
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        let sta_mac = emu.sta_mac;
        let phase = std::mem::replace(&mut emu.sta, StaPhase::Idle);
        if emu.scan.as_ref().is_some_and(|scan| scan.for_join) {
            emu.scan = None;
        }
        let (bssid, ssid, channel) = match &phase {
            StaPhase::Connected(link) => (link.bssid, link.ssid.clone(), link.channel),
            StaPhase::Joining(join) => (
                join.target.as_ref().map_or([0; 6], |t| t.bssid),
                join.ssid.clone(),
                join.target.as_ref().map_or(0, |t| t.channel),
            ),
            StaPhase::Idle => {
                return Ok(());
            }
        };
        self.drop_sta_frames(node);
        if channel != 0 && bssid != [0; 6] {
            let frame = Frame::new(
                Kind::Deauth,
                bssid,
                sta_mac,
                bssid,
                frame::reason_body(reason::AUTH_LEAVE),
            );
            self.queue(node, channel, frame, false);
        }
        if report {
            self.emit(
                node,
                Event::StaDisconnected {
                    bssid,
                    ssid,
                    reason: reason::ASSOC_LEAVE,
                    rssi: -128,
                },
            );
        }
        let home = self.home_channel(node);
        if home != 0 {
            self.tune(node, home)?;
        }
        Ok(())
    }

    /// Station frames (to-DS data, management) still queued are dropped.
    fn drop_sta_frames(&mut self, node: usize) {
        let radio = &mut self.nodes[node].radio;
        let waiting = radio.waiting.is_some();
        let mut first = true;
        radio.queue.retain(|tx| {
            let keep = (first && waiting)
                || tx.frame.from_ds
                || tx.frame.kind == Kind::Beacon
                || tx.frame.kind == Kind::ProbeResp;
            first = false;
            keep
        });
    }

    fn start_scan(
        &mut self,
        node: usize,
        ssid: Vec<u8>,
        channel: u8,
        show_hidden: bool,
        dwell_ps: u64,
        for_join: bool,
    ) -> Result<(), RadioError> {
        let token = self.next_token();
        let channels = if (1..=13).contains(&channel) {
            vec![channel]
        } else {
            (1..=13).collect()
        };
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        emu.scan = Some(Scan {
            channels,
            index: 0,
            dwell_ps,
            ssid,
            show_hidden,
            found: Vec::new(),
            for_join,
            token,
        });
        self.scan_channel(node)
    }

    /// Tunes to the current scan channel, sends a probe request, waits.
    fn scan_channel(&mut self, node: usize) -> Result<(), RadioError> {
        let now = self.now;
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        let sta_mac = emu.sta_mac;
        let Some(scan) = &emu.scan else { return Ok(()) };
        let Some(&channel) = scan.channels.get(scan.index) else {
            return Ok(());
        };
        let (ssid, dwell, token) = (scan.ssid.clone(), scan.dwell_ps, scan.token);
        self.tune(node, channel)?;
        let frame = Frame::new(
            Kind::ProbeReq,
            BROADCAST,
            sta_mac,
            BROADCAST,
            frame::probe_req_body(&ssid),
        );
        self.queue(node, channel, frame, true);
        self.at(now + dwell, node, Timer::ScanNext(token));
        Ok(())
    }

    fn scan_next(&mut self, node: usize, token: u64) -> Result<(), RadioError> {
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        let Some(scan) = &mut emu.scan else {
            return Ok(());
        };
        if scan.token != token {
            return Ok(());
        }
        // A connect stops at the first channel with a match.
        let done_join = scan.for_join && !scan.found.is_empty();
        scan.index += 1;
        if scan.index < scan.channels.len() && !done_join {
            return self.scan_channel(node);
        }
        let Some(scan) = emu.scan.take() else {
            return Ok(());
        };
        // Leftover probe requests of the scan are dropped.
        let radio = &mut self.nodes[node].radio;
        let waiting = radio.waiting.is_some();
        radio
            .queue
            .retain(|tx| tx.frame.kind != Kind::ProbeReq || waiting);
        let mut found = scan.found;
        found.sort_by(|a, b| b.rssi.cmp(&a.rssi).then(a.bssid.cmp(&b.bssid)));
        if scan.for_join {
            self.join_found(node, found)
        } else {
            let home = self.home_channel(node);
            self.tune(node, home)?;
            self.emit(
                node,
                Event::ScanDone {
                    status: 0,
                    records: found,
                },
            );
            Ok(())
        }
    }

    fn join_found(&mut self, node: usize, found: Vec<ScanRecord>) -> Result<(), RadioError> {
        let now = self.now;
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        let sta_mac = emu.sta_mac;
        let StaPhase::Joining(join) = &mut emu.sta else {
            return Ok(());
        };
        let matches: Vec<&ScanRecord> = found
            .iter()
            .filter(|r| join.bssid.is_none_or(|b| b == r.bssid))
            .collect();
        let usable = matches
            .iter()
            .find(|r| r.authmode == AUTH_OPEN || !join.password.is_empty());
        let Some(record) = usable else {
            let reason = if matches.is_empty() {
                reason::NO_AP_FOUND
            } else {
                reason::NO_AP_FOUND_W_COMPATIBLE_SECURITY
            };
            let ssid = join.ssid.clone();
            emu.sta = StaPhase::Idle;
            self.emit(
                node,
                Event::StaDisconnected {
                    bssid: [0; 6],
                    ssid,
                    reason,
                    rssi: -128,
                },
            );
            let home = self.home_channel(node);
            return self.tune(node, home);
        };
        join.target = Some(Target {
            bssid: record.bssid,
            channel: record.channel,
            wpa2: record.authmode == AUTH_WPA2_PSK,
            rssi: f64::from(record.rssi),
        });
        join.step = JoinStep::Auth;
        join.tries = 1;
        let (bssid, channel, token) = (record.bssid, record.channel, join.token);
        self.tune(node, channel)?;
        let frame = Frame::new(Kind::Auth, bssid, sta_mac, bssid, frame::auth_body(1, 0));
        self.queue(node, channel, frame, false);
        self.at(now + MGMT_TIMEOUT_PS, node, Timer::MgmtTimeout(token));
        Ok(())
    }

    fn join_failed(&mut self, node: usize, reason: u16) -> Result<(), RadioError> {
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        let StaPhase::Joining(join) = std::mem::replace(&mut emu.sta, StaPhase::Idle) else {
            return Ok(());
        };
        let bssid = join.target.as_ref().map_or([0; 6], |t| t.bssid);
        let rssi = join.target.as_ref().map_or(-128, |t| rssi_i8(t.rssi));
        self.drop_sta_frames(node);
        self.emit(
            node,
            Event::StaDisconnected {
                bssid,
                ssid: join.ssid,
                reason,
                rssi,
            },
        );
        let home = self.home_channel(node);
        self.tune(node, home)
    }

    fn join_timeout(&mut self, node: usize, token: u64) -> Result<(), RadioError> {
        let now = self.now;
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        let sta_mac = emu.sta_mac;
        let StaPhase::Joining(join) = &mut emu.sta else {
            return Ok(());
        };
        if join.token != token {
            return Ok(());
        }
        let Some(target) = join.target.clone() else {
            return Ok(());
        };
        let reason = match join.step {
            JoinStep::Scanning => return Ok(()),
            JoinStep::Auth => reason::AUTH_EXPIRE,
            JoinStep::Assoc => reason::ASSOC_FAIL,
            JoinStep::Handshake => reason::HANDSHAKE_TIMEOUT,
        };
        if join.step == JoinStep::Handshake || join.tries >= MGMT_TRIES {
            return self.join_failed(node, reason);
        }
        join.tries += 1;
        let frame = match join.step {
            JoinStep::Auth => Frame::new(
                Kind::Auth,
                target.bssid,
                sta_mac,
                target.bssid,
                frame::auth_body(1, 0),
            ),
            _ => Frame::new(
                Kind::AssocReq,
                target.bssid,
                sta_mac,
                target.bssid,
                frame::assoc_req_body(&join.ssid, target.wpa2),
            ),
        };
        self.queue(node, target.channel, frame, false);
        self.at(now + MGMT_TIMEOUT_PS, node, Timer::MgmtTimeout(token));
        Ok(())
    }

    fn beacon_check(&mut self, node: usize, token: u64) {
        let now = self.now;
        let Some(emu) = self.emu(node) else { return };
        let StaPhase::Connected(link) = &emu.sta else {
            return;
        };
        if link.token != token {
            return;
        }
        let due = link.last_beacon + BEACON_TIMEOUT_PS;
        if due > now {
            self.at(due, node, Timer::BeaconCheck(token));
            return;
        }
        let (bssid, ssid, rssi) = (link.bssid, link.ssid.clone(), rssi_i8(link.rssi));
        emu.sta = StaPhase::Idle;
        self.drop_sta_frames(node);
        self.emit(
            node,
            Event::StaDisconnected {
                bssid,
                ssid,
                reason: reason::BEACON_TIMEOUT,
                rssi,
            },
        );
    }

    fn sta_receive(
        &mut self,
        node: usize,
        frame: &Frame,
        channel: u8,
        rssi: f64,
    ) -> Result<(), RadioError> {
        let now = self.now;
        let fresh = self.next_token();
        let Some(emu) = self.emu(node) else {
            return Ok(());
        };
        let sta_mac = emu.sta_mac;
        // Scan results: beacons and probe responses on the scan channel.
        if matches!(frame.kind, Kind::Beacon | Kind::ProbeResp) {
            if let (Some(scan), Some(bss)) = (&mut emu.scan, frame::parse_bss(&frame.body)) {
                let on_channel =
                    scan.channels.get(scan.index) == Some(&channel) && bss.channel == channel;
                let hidden = bss.ssid.is_empty();
                let wanted = if scan.ssid.is_empty() {
                    !hidden || scan.show_hidden
                } else {
                    bss.ssid == scan.ssid
                };
                if on_channel && wanted {
                    let record = ScanRecord {
                        bssid: frame.addr2,
                        ssid: bss.ssid.clone(),
                        channel,
                        rssi: rssi_i8(rssi),
                        authmode: if bss.wpa2 { AUTH_WPA2_PSK } else { AUTH_OPEN },
                    };
                    match scan.found.iter_mut().find(|r| r.bssid == record.bssid) {
                        Some(old) if old.ssid.is_empty() || record.rssi > old.rssi => {
                            *old = ScanRecord {
                                ssid: if record.ssid.is_empty() {
                                    old.ssid.clone()
                                } else {
                                    record.ssid.clone()
                                },
                                ..record
                            };
                        }
                        Some(_) => {}
                        None => scan.found.push(record),
                    }
                }
            }
            if let StaPhase::Connected(link) = &mut emu.sta {
                if frame.addr2 == link.bssid && frame.kind == Kind::Beacon {
                    link.last_beacon = now;
                    link.rssi = rssi;
                }
            }
            return Ok(());
        }
        match &mut emu.sta {
            StaPhase::Idle => {}
            StaPhase::Joining(join) => {
                let Some(target) = join.target.clone() else {
                    return Ok(());
                };
                if frame.addr2 != target.bssid {
                    return Ok(());
                }
                match frame.kind {
                    Kind::Auth if join.step == JoinStep::Auth => {
                        let Some((2, status)) = frame::parse_auth(&frame.body) else {
                            return Ok(());
                        };
                        if status != 0 {
                            return self.join_failed(node, reason::AUTH_FAIL);
                        }
                        join.step = JoinStep::Assoc;
                        join.tries = 1;
                        join.token = fresh;
                        let token = fresh;
                        let body = frame::assoc_req_body(&join.ssid, target.wpa2);
                        let frame =
                            Frame::new(Kind::AssocReq, target.bssid, sta_mac, target.bssid, body);
                        self.queue(node, target.channel, frame, false);
                        self.at(now + MGMT_TIMEOUT_PS, node, Timer::MgmtTimeout(token));
                    }
                    Kind::AssocResp if join.step == JoinStep::Assoc => {
                        let Some((status, aid)) = frame::parse_assoc_resp(&frame.body) else {
                            return Ok(());
                        };
                        if status != 0 {
                            let reason = if status == 17 {
                                reason::ASSOC_TOOMANY
                            } else {
                                reason::ASSOC_FAIL
                            };
                            return self.join_failed(node, reason);
                        }
                        join.aid = aid;
                        if target.wpa2 {
                            join.step = JoinStep::Handshake;
                            join.token = fresh;
                            let token = fresh;
                            self.at(now + HANDSHAKE_TIMEOUT_PS, node, Timer::MgmtTimeout(token));
                        } else {
                            self.sta_connected(node, rssi);
                        }
                    }
                    Kind::Data if frame.from_ds && join.step == JoinStep::Handshake => {
                        let Some((ETHERTYPE_EAPOL, payload)) = frame::parse_data(&frame.body)
                        else {
                            return Ok(());
                        };
                        let Some((number, nonce, mic)) = frame::parse_eapol_key(payload) else {
                            return Ok(());
                        };
                        match number {
                            1 => {
                                join.anonce = nonce;
                                let snonce = self.nodes[node].nonce();
                                let Some(emu) = self.emu(node) else {
                                    return Ok(());
                                };
                                let StaPhase::Joining(join) = &mut emu.sta else {
                                    return Ok(());
                                };
                                join.snonce = snonce;
                                let mic = frame::mic(
                                    &join.ssid,
                                    &join.password,
                                    &join.anonce,
                                    &snonce,
                                    2,
                                );
                                self.sta_eapol(node, &target, 2, &snonce, &mic);
                            }
                            3 => {
                                let expect = frame::mic(
                                    &join.ssid,
                                    &join.password,
                                    &join.anonce,
                                    &join.snonce,
                                    3,
                                );
                                if expect != mic || nonce != join.anonce {
                                    return Ok(());
                                }
                                let m4 = frame::mic(
                                    &join.ssid,
                                    &join.password,
                                    &join.anonce,
                                    &join.snonce,
                                    4,
                                );
                                self.sta_eapol(node, &target, 4, &[0; 32], &m4);
                                self.sta_connected(node, rssi);
                            }
                            _ => {}
                        }
                    }
                    Kind::Deauth => {
                        let reason = frame::parse_reason(&frame.body).unwrap_or(1);
                        return self.join_failed(node, reason);
                    }
                    _ => {}
                }
            }
            StaPhase::Connected(link) => {
                if frame.addr2 != link.bssid {
                    return Ok(());
                }
                match frame.kind {
                    Kind::Deauth => {
                        let reason = frame::parse_reason(&frame.body).unwrap_or(1);
                        let (bssid, ssid) = (link.bssid, link.ssid.clone());
                        emu.sta = StaPhase::Idle;
                        self.drop_sta_frames(node);
                        self.emit(
                            node,
                            Event::StaDisconnected {
                                bssid,
                                ssid,
                                reason,
                                rssi: rssi_i8(rssi),
                            },
                        );
                        let home = self.home_channel(node);
                        self.tune(node, home)?;
                    }
                    Kind::Data if frame.from_ds => {
                        link.rssi = rssi;
                        let Some((ethertype, payload)) = frame::parse_data(&frame.body) else {
                            return Ok(());
                        };
                        if ethertype == ETHERTYPE_EAPOL {
                            return Ok(());
                        }
                        let mut eth = frame.addr1.to_vec();
                        eth.extend(frame.addr3);
                        eth.extend(ethertype.to_be_bytes());
                        eth.extend(payload);
                        // Own broadcasts relayed back by the AP are not received.
                        if frame.addr3 != sta_mac {
                            self.emit(
                                node,
                                Event::Rx {
                                    iface: Iface::Sta,
                                    rssi: rssi_i8(rssi),
                                    frame: eth,
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn sta_eapol(
        &mut self,
        node: usize,
        target: &Target,
        number: u8,
        nonce: &[u8; 32],
        mic: &[u8; 16],
    ) {
        let Some(emu) = self.emu(node) else { return };
        let sta_mac = emu.sta_mac;
        let body = frame::data_body(ETHERTYPE_EAPOL, &frame::eapol_key(number, nonce, mic));
        let mut frame = Frame::new(Kind::Data, target.bssid, sta_mac, target.bssid, body);
        frame.to_ds = true;
        self.queue(node, target.channel, frame, false);
    }

    fn sta_connected(&mut self, node: usize, rssi: f64) {
        let now = self.now;
        let token = self.next_token();
        let Some(emu) = self.emu(node) else { return };
        let StaPhase::Joining(join) = std::mem::replace(&mut emu.sta, StaPhase::Idle) else {
            return;
        };
        let Some(target) = join.target else { return };
        emu.sta = StaPhase::Connected(Link {
            bssid: target.bssid,
            ssid: join.ssid.clone(),
            channel: target.channel,
            wpa2: target.wpa2,
            last_beacon: now,
            rssi,
            token,
        });
        self.at(now + BEACON_TIMEOUT_PS, node, Timer::BeaconCheck(token));
        self.emit(
            node,
            Event::StaConnected {
                bssid: target.bssid,
                ssid: join.ssid,
                channel: target.channel,
                authmode: if target.wpa2 {
                    AUTH_WPA2_PSK
                } else {
                    AUTH_OPEN
                },
                aid: join.aid,
                rssi: rssi_i8(rssi),
            },
        );
    }

    fn tx(&mut self, node: usize, iface: Iface, eth: &[u8]) {
        match iface {
            Iface::Ap => {
                if self.ap_core(node).is_some() {
                    self.ap_send_eth(node, eth);
                }
            }
            Iface::Sta => {
                let Some(emu) = self.emu(node) else { return };
                let StaPhase::Connected(link) = &emu.sta else {
                    return;
                };
                let (bssid, channel) = (link.bssid, link.channel);
                let _ = link.wpa2;
                let mut dst = [0u8; 6];
                dst.copy_from_slice(&eth[..6]);
                let ethertype = u16::from_be_bytes([eth[12], eth[13]]);
                let mut src = [0u8; 6];
                src.copy_from_slice(&eth[6..12]);
                let body = frame::data_body(ethertype, &eth[14..]);
                let mut frame = Frame::new(Kind::Data, bssid, src, dst, body);
                frame.to_ds = true;
                self.queue(node, channel, frame, false);
            }
        }
    }
}

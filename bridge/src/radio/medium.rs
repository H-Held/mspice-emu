// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! The shared medium: frames, time, results, trace.
//!
//! Time rule (R4): every node has a horizon, the time up to which it has
//! run. A node sends frames only at or after its horizon. A frame's result
//! is final when every horizon has reached its end: then no node can still
//! send an overlapping frame. A receiver gets a final frame at its next
//! `advance`, never before its own horizon has reached the frame end.
//!
//! Call order between nodes (emu#032): results, trace and deliveries depend
//! only on each node's own calls and times. Only `seq` follows the global
//! `send` call order.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write;

use super::RadioError;
use super::config::{Interferer, InterfererKind, RadioConfig};
use super::physics::{
    Channel, band_fraction, crosses, dbm_to_mw, distance_m, mw_to_db, noise_dbm, path_loss_db,
};

/// Result of one frame at one receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameResult {
    Ok,
    /// Below sensitivity, or random loss.
    Lost,
    /// SINR too low because of other frames, or the receiver was sending.
    Collision,
    /// SINR too low because of external interferers.
    Interference,
}

impl FrameResult {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Lost => "lost",
            Self::Collision => "collision",
            Self::Interference => "interference",
        }
    }
}

/// A frame received without error.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivery {
    /// Frame number, from 1 in `send` call order over all nodes.
    pub seq: u64,
    pub src: String,
    pub dst: String,
    pub channel: Channel,
    /// Start of the frame on the air.
    pub start_ps: u64,
    /// End of the frame; the receiver has it from this time on.
    pub end_ps: u64,
    pub bytes: Vec<u8>,
    pub rssi_dbm: f64,
}

type Receive = Box<dyn FnMut(&Delivery) + Send>;

struct NodeState {
    horizon: u64,
    /// Tuning from a time on, oldest first; `None`: hears every channel.
    /// Entries before every frame still needed are dropped in `settle`.
    tuning: Vec<(u64, Option<Channel>)>,
    /// End of the last frame sent.
    busy_until: u64,
    /// Frames sent so far.
    sent: u64,
    /// Horizon at `close`: frames that start later are not heard.
    closed_at: Option<u64>,
    /// `close` has returned: later results are traced, not queued.
    drained: bool,
    queue: VecDeque<Delivery>,
    receive: Option<Receive>,
}

struct Frame {
    seq: u64,
    src: usize,
    /// Frame number at its sender, from 1: with `src` independent of the
    /// call order between nodes.
    index: u64,
    channel: Channel,
    start: u64,
    end: u64,
    bytes: Vec<u8>,
    done: bool,
}

/// Simulated 2.4 GHz medium for the nodes of one `RadioConfig`.
pub struct Medium {
    config: RadioConfig,
    nodes: Vec<NodeState>,
    /// Sent frames still needed: not final, or overlapping a frame that is
    /// not final. Ordered by `seq`.
    frames: Vec<Frame>,
    next_seq: u64,
    trace: Option<Box<dyn Write + Send>>,
    /// Trace lines not yet written whole, from the first cut line on
    /// (emu#034): kept over an `EMU068` for the next `settle`.
    backlog: String,
    /// Bytes of `backlog` the current writer has taken (part of its first
    /// line).
    backlog_sent: usize,
}

impl Medium {
    /// Checks the config (`RadioConfig::validate`). All horizons start at 0.
    pub fn new(config: RadioConfig) -> Result<Self, RadioError> {
        config.validate()?;
        let nodes = config
            .nodes
            .iter()
            .map(|_| NodeState {
                horizon: 0,
                tuning: vec![(0, None)],
                busy_until: 0,
                sent: 0,
                closed_at: None,
                drained: false,
                queue: VecDeque::new(),
                receive: None,
            })
            .collect();
        Ok(Self {
            config,
            nodes,
            frames: Vec::new(),
            next_seq: 1,
            trace: None,
            backlog: String::new(),
            backlog_sent: 0,
        })
    }

    pub const fn config(&self) -> &RadioConfig {
        &self.config
    }

    /// Writes one JSON line per frame and receiver (format: `docs/radio.md`).
    /// Lines left by an `EMU068` of the old writer go whole to this one at
    /// the next `advance`.
    pub fn set_trace(&mut self, writer: Box<dyn Write + Send>) {
        self.trace = Some(writer);
        self.backlog_sent = 0;
    }

    /// Called for every delivery to `node`, in `advance` order.
    pub fn set_receive(&mut self, node: &str, receive: Receive) -> Result<(), RadioError> {
        let index = self.index(node)?;
        if let Some(state) = self.nodes.get_mut(index) {
            state.receive = Some(receive);
        }
        Ok(())
    }

    /// Receive only on `channel`; `None`: every channel (default). Applies
    /// from the node's horizon on; a frame needs the channel for its whole
    /// time on the air.
    pub fn tune(&mut self, node: &str, channel: Option<Channel>) -> Result<(), RadioError> {
        let index = self.open_index(node)?;
        if let Some(state) = self.nodes.get_mut(index) {
            let horizon = state.horizon;
            match state.tuning.last_mut() {
                Some(last) if last.0 == horizon => last.1 = channel,
                Some(last) if last.1 == channel => {}
                _ => state.tuning.push((horizon, channel)),
            }
        }
        Ok(())
    }

    pub fn horizon(&self, node: &str) -> Result<u64, RadioError> {
        let index = self.index(node)?;
        Ok(self.nodes.get(index).map_or(0, |state| state.horizon))
    }

    /// RSSI in dBm of a frame from `src` at `dst` on `channel`: TX power,
    /// both antenna gains, path loss, walls. No noise or interference.
    pub fn rssi_dbm(&self, src: &str, dst: &str, channel: Channel) -> Result<f64, RadioError> {
        let src = self.index(src)?;
        let dst = self.index(dst)?;
        Ok(self.link_dbm(src, dst, channel))
    }

    /// Moves `node` to `position` (emu#025). Applies to every frame not
    /// final yet: call it when all horizons have passed the frames that
    /// shall keep the old position. Position limit as in the config
    /// (`EMU064`).
    pub fn set_position(&mut self, node: &str, position: [f64; 3]) -> Result<(), RadioError> {
        let index = self.index(node)?;
        let mut moved = self.config.clone();
        if let Some(n) = moved.nodes.get_mut(index) {
            n.position = position;
        }
        moved.validate()?;
        self.config = moved;
        Ok(())
    }

    /// Puts a frame on the air at `t_ps`. Airtime: `8 * len / rate_bps`,
    /// rounded up to whole ps. Returns the frame's `seq`.
    pub fn send(
        &mut self,
        node: &str,
        channel: Channel,
        t_ps: u64,
        bytes: &[u8],
        rate_bps: u64,
    ) -> Result<u64, RadioError> {
        let src = self.open_index(node)?;
        let (horizon, busy_until) = self
            .nodes
            .get(src)
            .map_or((0, 0), |state| (state.horizon, state.busy_until));
        let frame_error = |reason: String| RadioError::Frame {
            text: format!("frame from '{node}' at {t_ps} ps: {reason}"),
        };
        if t_ps < horizon {
            return Err(RadioError::Time {
                text: format!(
                    "frame from '{node}' at {t_ps} ps lies before its horizon {horizon} ps"
                ),
            });
        }
        if bytes.is_empty() {
            return Err(frame_error("no bytes".to_string()));
        }
        if rate_bps == 0 {
            return Err(frame_error("rate 0 bit/s".to_string()));
        }
        if t_ps < busy_until {
            return Err(frame_error(format!(
                "starts before its previous frame ends at {busy_until} ps"
            )));
        }
        let bits = (bytes.len() as u128) * 8 * 1_000_000_000_000;
        let airtime = bits.div_ceil(u128::from(rate_bps));
        let end = u64::try_from(u128::from(t_ps) + airtime)
            .map_err(|_| frame_error("ends after the largest time".to_string()))?;
        let mut index = 0;
        if let Some(state) = self.nodes.get_mut(src) {
            state.busy_until = end;
            state.sent += 1;
            index = state.sent;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.frames.push(Frame {
            seq,
            src,
            index,
            channel,
            start: t_ps,
            end,
            bytes: bytes.to_vec(),
            done: false,
        });
        Ok(seq)
    }

    /// `node` has run up to `until_ps`. Settles every frame that all nodes
    /// have passed and returns the frames `node` received, oldest first.
    pub fn advance(&mut self, node: &str, until_ps: u64) -> Result<Vec<Delivery>, RadioError> {
        let index = self.open_index(node)?;
        self.advance_index(index, node, until_ps)
    }

    fn advance_index(
        &mut self,
        index: usize,
        node: &str,
        until_ps: u64,
    ) -> Result<Vec<Delivery>, RadioError> {
        let horizon = self.nodes.get(index).map_or(0, |state| state.horizon);
        if until_ps < horizon {
            return Err(RadioError::Time {
                text: format!("advance of '{node}' to {until_ps} ps goes back from {horizon} ps"),
            });
        }
        if let Some(state) = self.nodes.get_mut(index) {
            state.horizon = until_ps;
        }
        self.settle()?;
        Ok(self.drain(index))
    }

    /// `node` sends nothing more (its horizon becomes the largest time).
    /// Returns the frames it still received. It hears no frame that starts
    /// after its horizon at the close; results final after the close are
    /// traced but dropped. A second `close` returns an empty list.
    /// `send`, `advance` and `tune` of a closed node: `EMU066`.
    pub fn close(&mut self, node: &str) -> Result<Vec<Delivery>, RadioError> {
        let index = self.index(node)?;
        let Some(state) = self.nodes.get_mut(index) else {
            return Ok(Vec::new());
        };
        if state.closed_at.is_some() {
            return Ok(Vec::new());
        }
        state.closed_at = Some(state.horizon);
        let deliveries = self.advance_index(index, node, u64::MAX)?;
        if let Some(state) = self.nodes.get_mut(index) {
            state.drained = true;
        }
        Ok(deliveries)
    }

    /// Index of a node that is not closed.
    fn open_index(&self, node: &str) -> Result<usize, RadioError> {
        let index = self.index(node)?;
        if self
            .nodes
            .get(index)
            .is_some_and(|state| state.closed_at.is_some())
        {
            return Err(RadioError::Time {
                text: format!("radio node '{node}' is closed"),
            });
        }
        Ok(index)
    }

    fn index(&self, node: &str) -> Result<usize, RadioError> {
        self.config
            .nodes
            .iter()
            .position(|n| n.id == node)
            .ok_or_else(|| RadioError::UnknownNode {
                id: node.to_string(),
            })
    }

    fn drain(&mut self, index: usize) -> Vec<Delivery> {
        let Some(state) = self.nodes.get_mut(index) else {
            return Vec::new();
        };
        let deliveries: Vec<Delivery> = state.queue.drain(..).collect();
        if let Some(receive) = state.receive.as_mut() {
            for delivery in &deliveries {
                receive(delivery);
            }
        }
        deliveries
    }

    /// Final results for every frame that ends at or before the lowest
    /// horizon, in (end, sender) order; trace lines; queues. A sender has
    /// at most one frame per end time, so the order does not depend on
    /// `seq`.
    fn settle(&mut self) -> Result<(), RadioError> {
        let safe = self
            .nodes
            .iter()
            .map(|s| s.horizon)
            .min()
            .unwrap_or(u64::MAX);
        let mut ready: Vec<usize> = (0..self.frames.len())
            .filter(|&i| self.frames.get(i).is_some_and(|f| !f.done && f.end <= safe))
            .collect();
        ready.sort_by_key(|&i| self.frames.get(i).map(|f| (f.end, f.src)));
        let mut trace = String::new();
        let mut received = Vec::new();
        for &i in &ready {
            for dst in 0..self.nodes.len() {
                let Some(result) = self.result(i, dst) else {
                    continue;
                };
                if let Some(frame) = self.frames.get(i)
                    && let Some(delivery) = self.record(frame, dst, result, &mut trace)
                {
                    received.push((dst, delivery));
                }
            }
            if let Some(frame) = self.frames.get_mut(i) {
                frame.done = true;
            }
        }
        for (dst, delivery) in received {
            if let Some(state) = self.nodes.get_mut(dst)
                && !state.drained
            {
                state.queue.push_back(delivery);
            }
        }
        // Frames sent later start at or after `safe`.
        let bound = self
            .frames
            .iter()
            .filter(|f| !f.done)
            .map(|f| f.start)
            .min()
            .unwrap_or(safe)
            .min(safe);
        self.frames.retain(|f| !f.done || f.end > bound);
        // Every frame still to settle starts at or after `bound`.
        for state in &mut self.nodes {
            let current = state
                .tuning
                .iter()
                .rposition(|&(from, _)| from <= bound)
                .unwrap_or(0);
            state.tuning.drain(..current);
        }
        self.backlog.push_str(&trace);
        self.write_trace()
    }

    /// Writes the backlog. On an error the lines not taken whole stay for
    /// the next call; a line the writer took in part continues there, or
    /// goes whole to a new writer (`set_trace`).
    fn write_trace(&mut self) -> Result<(), RadioError> {
        let Some(writer) = self.trace.as_mut() else {
            return Ok(());
        };
        if self.backlog.is_empty() {
            return Ok(());
        }
        let mut failed = None;
        while let Some(rest) = self.backlog.as_bytes().get(self.backlog_sent..)
            && !rest.is_empty()
        {
            match writer.write(rest) {
                Ok(0) => {
                    failed = Some(std::io::Error::from(std::io::ErrorKind::WriteZero));
                    break;
                }
                Ok(n) => self.backlog_sent += n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            }
        }
        let error = |error: std::io::Error| RadioError::Trace {
            reason: error.to_string(),
        };
        if let Some(failed) = failed {
            // Drop the lines the writer took whole.
            let done = self
                .backlog
                .get(..self.backlog_sent)
                .and_then(|taken| taken.rfind('\n'))
                .map_or(0, |end| end + 1);
            self.backlog.drain(..done);
            self.backlog_sent -= done;
            return Err(error(failed));
        }
        self.backlog.clear();
        self.backlog_sent = 0;
        writer.flush().map_err(error)
    }

    /// Trace line and, if ok, delivery of frame `frame` at node `dst`.
    fn record(
        &self,
        frame: &Frame,
        dst: usize,
        result: (FrameResult, f64),
        trace: &mut String,
    ) -> Option<Delivery> {
        let (result, rssi) = result;
        let src_id = self
            .config
            .nodes
            .get(frame.src)
            .map_or("", |n| n.id.as_str());
        let dst_id = self.config.nodes.get(dst).map_or("", |n| n.id.as_str());
        if self.trace.is_some() {
            let _ = writeln!(
                trace,
                "{{\"seq\":{},\"t\":{},\"t_end\":{},\"src\":{},\"dst\":{},\"kind\":\"{}\",\"channel\":{},\"len\":{},\"rssi\":{:.2},\"result\":\"{}\"}}",
                frame.seq,
                frame.start,
                frame.end,
                json_string(src_id),
                json_string(dst_id),
                frame.channel.kind(),
                frame.channel.number(),
                frame.bytes.len(),
                rssi,
                result.as_str()
            );
        }
        (result == FrameResult::Ok).then(|| Delivery {
            seq: frame.seq,
            src: src_id.to_string(),
            dst: dst_id.to_string(),
            channel: frame.channel,
            start_ps: frame.start,
            end_ps: frame.end,
            bytes: frame.bytes.clone(),
            rssi_dbm: rssi,
        })
    }

    /// `None`: `dst` does not hear the frame (sender, or tuned elsewhere).
    fn result(&self, i: usize, dst: usize) -> Option<(FrameResult, f64)> {
        let frame = self.frames.get(i)?;
        if frame.src == dst {
            return None;
        }
        let state = self.nodes.get(dst)?;
        if !hears(&state.tuning, frame) || state.closed_at.is_some_and(|t| frame.start > t) {
            return None;
        }
        let rssi = self.link_dbm(frame.src, dst, frame.channel);
        let overlapping = || {
            self.frames
                .iter()
                .filter(move |g| g.seq != frame.seq && g.start < frame.end && g.end > frame.start)
        };
        if overlapping().any(|g| g.src == dst) {
            return Some((FrameResult::Collision, rssi));
        }
        let sensitivity = self
            .config
            .nodes
            .get(dst)
            .and_then(|n| n.sensitivity_dbm)
            .unwrap_or(self.config.sensitivity_dbm);
        if rssi < sensitivity {
            return Some((FrameResult::Lost, rssi));
        }
        let (centre, width) = (frame.channel.centre_mhz(), frame.channel.bandwidth_mhz());
        let signal = dbm_to_mw(rssi);
        let noise = dbm_to_mw(noise_dbm(width, self.config.noise_figure_db));
        let frames_mw: f64 = overlapping()
            .map(|g| {
                let fraction = band_fraction(
                    g.channel.centre_mhz(),
                    g.channel.bandwidth_mhz(),
                    centre,
                    width,
                );
                dbm_to_mw(self.link_dbm(g.src, dst, g.channel)) * fraction
            })
            .sum();
        let external_mw: f64 = self
            .config
            .interferers
            .iter()
            .map(|x| self.interferer_mw(x, dst, frame, centre, width))
            .sum();
        let threshold = self.config.sinr_threshold_db;
        if mw_to_db(signal / (noise + frames_mw + external_mw)) < threshold {
            let result = if mw_to_db(signal / (noise + frames_mw)) < threshold {
                FrameResult::Collision
            } else {
                FrameResult::Interference
            };
            return Some((result, rssi));
        }
        if self.config.loss_rate > 0.0
            && unit_random(self.config.seed, frame.src, frame.index, dst) < self.config.loss_rate
        {
            return Some((FrameResult::Lost, rssi));
        }
        Some((FrameResult::Ok, rssi))
    }

    fn walls_db(&self, a: [f64; 3], b: [f64; 3]) -> f64 {
        self.config
            .walls
            .iter()
            .filter(|w| crosses([a[0], a[1]], [b[0], b[1]], w.from, w.to))
            .map(|w| w.loss_db)
            .sum()
    }

    fn link_dbm(&self, src: usize, dst: usize, channel: Channel) -> f64 {
        let (Some(s), Some(d)) = (self.config.nodes.get(src), self.config.nodes.get(dst)) else {
            return f64::NEG_INFINITY;
        };
        let distance = distance_m(s.position, d.position);
        s.tx_power_dbm + s.antenna_gain_dbi + d.antenna_gain_dbi
            - path_loss_db(
                distance,
                channel.centre_mhz(),
                self.config.path_loss_exponent,
            )
            - self.walls_db(s.position, d.position)
    }

    /// Power of an interferer in the receiver band during the frame, mW;
    /// 0 if it is off during the whole frame.
    fn interferer_mw(
        &self,
        x: &Interferer,
        dst: usize,
        frame: &Frame,
        centre: f64,
        width: f64,
    ) -> f64 {
        let Some(d) = self.config.nodes.get(dst) else {
            return 0.0;
        };
        let (freq, fraction) = match &x.kind {
            InterfererKind::Router {
                channel,
                duty,
                period_ps,
            } => {
                let on = duty_on_ps(*duty, *period_ps);
                if !active(frame.start, frame.end, *period_ps, on) {
                    return 0.0;
                }
                let fraction =
                    band_fraction(channel.centre_mhz(), channel.bandwidth_mhz(), centre, width);
                (channel.centre_mhz(), fraction)
            }
            InterfererKind::Microwave {
                mains_hz,
                sweep_mhz,
            } => {
                let Some(freq) =
                    microwave_hit(frame.start, frame.end, *mains_hz, *sweep_mhz, centre, width)
                else {
                    return 0.0;
                };
                (freq, 1.0)
            }
        };
        if fraction <= 0.0 {
            return 0.0;
        }
        let distance = distance_m(x.position, d.position);
        let dbm = x.power_dbm + d.antenna_gain_dbi
            - path_loss_db(distance, freq, self.config.path_loss_exponent)
            - self.walls_db(x.position, d.position);
        dbm_to_mw(dbm) * fraction
    }
}

/// Whether a node with this tuning history listens on the frame's channel
/// during the whole frame.
fn hears(tuning: &[(u64, Option<Channel>)], frame: &Frame) -> bool {
    tuning.iter().enumerate().all(|(k, &(from, channel))| {
        let until = tuning.get(k + 1).map_or(u64::MAX, |next| next.0);
        let during_frame = from < frame.end && until > frame.start;
        !during_frame || channel.is_none_or(|c| c == frame.channel)
    })
}

fn duty_on_ps(duty: f64, period_ps: u64) -> u64 {
    // Rounded to whole ps; duty is 0..=1, so the result is 0..=period.
    let on = (duty * period_ps as f64).round();
    if on <= 0.0 {
        0
    } else if on >= period_ps as f64 {
        period_ps
    } else {
        on as u64
    }
}

/// Whether `[start, end)` meets an on time `[k P, k P + on)`.
fn active(start: u64, end: u64, period: u64, on: u64) -> bool {
    if on == 0 || period == 0 {
        return false;
    }
    if on >= period || end - start >= period {
        return true;
    }
    let k = start / period;
    [k, k + 1].iter().any(|&k| {
        let a = u128::from(k) * u128::from(period);
        a.max(u128::from(start)) < (a + u128::from(on)).min(u128::from(end))
    })
}

/// Frequency of the microwave carrier while it is in the band
/// `centre +- width / 2` during `[start, end)`; `None` if it never is.
/// Open band as for frames (`band_fraction`): a carrier that only touches
/// an edge does not count (emu#036).
fn microwave_hit(
    start: u64,
    end: u64,
    mains_hz: u64,
    (lo, hi): (f64, f64),
    centre: f64,
    width: f64,
) -> Option<f64> {
    let (band_lo, band_hi) = (centre - width / 2.0, centre + width / 2.0);
    let period = 1_000_000_000_000u64.checked_div(mains_hz)?;
    let on = period / 2;
    let sweep = |tau: u64| lo + (hi - lo) * (tau as f64) / (on as f64);
    let overlap = |a: f64, b: f64| {
        let (c_lo, c_hi) = (a.min(b), a.max(b));
        (c_lo < band_hi && c_hi > band_lo).then_some(c_lo.max(band_lo))
    };
    if on == 0 {
        return None;
    }
    if end - start >= period {
        return overlap(lo, hi);
    }
    let k = start / period;
    [k, k + 1].iter().find_map(|&k| {
        let base = u128::from(k) * u128::from(period);
        let a = base.max(u128::from(start));
        let b = (base + u128::from(on)).min(u128::from(end));
        if a >= b {
            return None;
        }
        let tau_a = u64::try_from(a - base).ok()?;
        let tau_b = u64::try_from(b - base).ok()?;
        overlap(sweep(tau_a), sweep(tau_b))
    })
}

/// Uniform in [0, 1), from seed, sender, its frame number and receiver
/// only: the same run gives the same losses, whatever the call order
/// between nodes (SplitMix64). Not `seq`: that follows the call order.
fn unit_random(seed: u64, src: usize, index: u64, dst: usize) -> f64 {
    let mut x = seed
        ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (dst as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (src as u64 + 1).wrapping_mul(0x1656_67B1_9E37_79F9);
    for _ in 0..2 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x = z ^ (z >> 31);
    }
    (x >> 11) as f64 / (1u64 << 53) as f64
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

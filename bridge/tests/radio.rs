// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Radio medium (emu#024): synthetic nodes, no firmware.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use mspice_emu_bridge::radio::{
    Channel, ChannelKind, Delivery, Interferer, InterfererKind, Medium, Node, RadioConfig,
    RadioError, Wall,
};

/// 1 ms in ps.
const MS: u64 = 1_000_000_000;
/// 20 bytes at 1 Mbit/s: 160 us.
const FRAME: [u8; 20] = [0x5a; 20];
const RATE: u64 = 1_000_000;

/// Free-space loss by Friis, written out independently of the medium.
fn friis_db(distance_m: f64, freq_hz: f64) -> f64 {
    let wavelength = 299_792_458.0 / freq_hz;
    20.0 * (4.0 * std::f64::consts::PI * distance_m / wavelength).log10()
}

/// Trace sink shared with the test.
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Sink {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
    fn lines(&self) -> Vec<String> {
        self.text().lines().map(str::to_string).collect()
    }
}

fn config(nodes: &[(&str, [f64; 3])]) -> RadioConfig {
    RadioConfig {
        nodes: nodes.iter().map(|(id, p)| Node::new(id, *p)).collect(),
        ..RadioConfig::default()
    }
}

fn medium(config: RadioConfig) -> (Medium, Sink) {
    let mut medium = Medium::new(config).unwrap();
    let sink = Sink::default();
    medium.set_trace(Box::new(sink.clone()));
    (medium, sink)
}

/// Advances every node to `t`, in config order; returns the deliveries.
fn advance_all(medium: &mut Medium, t: u64) -> Vec<Delivery> {
    let ids: Vec<String> = medium.config().nodes.iter().map(|n| n.id.clone()).collect();
    ids.iter()
        .flat_map(|id| medium.advance(id, t).unwrap())
        .collect()
}

/// `result` field of the trace line for frame `seq` at `dst`.
fn result_of(sink: &Sink, seq: u64, dst: &str) -> String {
    let prefix = format!("{{\"seq\":{seq},");
    let dst = format!("\"dst\":\"{dst}\"");
    let line = sink
        .lines()
        .into_iter()
        .find(|l| l.starts_with(&prefix) && l.contains(&dst))
        .unwrap_or_else(|| panic!("no trace line for {seq} at {dst}: {}", sink.text()));
    let start = line.find("\"result\":\"").unwrap() + 10;
    line[start..line.len() - 2].to_string()
}

fn wifi(n: i64) -> Channel {
    Channel::wifi(n).unwrap()
}

// ---------------------------------------------------------------- R1, R2

#[test]
fn c1_free_space_rssi_at_10_m() {
    let (mut medium, sink) = medium(config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]));
    let seq = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    let got = advance_all(&mut medium, MS);
    let expected = 20.0 - friis_db(10.0, 2.437e9);
    assert!((expected - -40.185).abs() < 0.001, "{expected}");
    assert_eq!(got.len(), 1);
    let delivery = &got[0];
    assert!((delivery.rssi_dbm - expected).abs() <= 0.5, "{delivery:?}");
    assert_eq!(
        (delivery.seq, delivery.src.as_str(), delivery.dst.as_str()),
        (seq, "n1", "n2")
    );
    assert_eq!((delivery.start_ps, delivery.end_ps), (0, 160_000_000));
    assert_eq!(delivery.bytes, FRAME);
    assert_eq!(result_of(&sink, seq, "n2"), "ok");
}

#[test]
fn c2_frame_at_10_km_is_lost() {
    let (mut medium, sink) = medium(config(&[("n1", [0.0; 3]), ("n2", [10_000.0, 0.0, 0.0])]));
    let seq = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    assert_eq!(advance_all(&mut medium, MS), []);
    assert_eq!(result_of(&sink, seq, "n2"), "lost");
}

#[test]
fn c3_wall_lowers_rssi_by_its_loss() {
    let mut cfg = config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]);
    let open = Medium::new(cfg.clone())
        .unwrap()
        .rssi_dbm("n1", "n2", wifi(6))
        .unwrap();
    cfg.walls.push(Wall {
        from: [5.0, -5.0],
        to: [5.0, 5.0],
        loss_db: 10.0,
    });
    let walled = Medium::new(cfg)
        .unwrap()
        .rssi_dbm("n1", "n2", wifi(6))
        .unwrap();
    assert!(((open - walled) - 10.0).abs() <= 0.1, "{open} {walled}");
}

#[test]
fn wall_beside_the_path_does_not_count() {
    let mut cfg = config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]);
    let open = Medium::new(cfg.clone())
        .unwrap()
        .rssi_dbm("n1", "n2", wifi(6))
        .unwrap();
    cfg.walls.push(Wall {
        from: [5.0, 1.0],
        to: [5.0, 5.0],
        loss_db: 10.0,
    });
    // Along the path, not through it.
    cfg.walls.push(Wall {
        from: [1.0, 0.0],
        to: [9.0, 0.0],
        loss_db: 10.0,
    });
    let walled = Medium::new(cfg)
        .unwrap()
        .rssi_dbm("n1", "n2", wifi(6))
        .unwrap();
    assert_eq!(open, walled);
}

#[test]
fn path_loss_exponent_and_gains_change_rssi() {
    let mut cfg = config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]);
    cfg.path_loss_exponent = 3.0;
    cfg.nodes[0].antenna_gain_dbi = 2.0;
    cfg.nodes[1].antenna_gain_dbi = 3.0;
    cfg.nodes[0].tx_power_dbm = 10.0;
    let rssi = Medium::new(cfg)
        .unwrap()
        .rssi_dbm("n1", "n2", wifi(6))
        .unwrap();
    // Free space at 1 m plus 30 dB per decade.
    let expected = 10.0 + 2.0 + 3.0 - friis_db(1.0, 2.437e9) - 30.0;
    assert!((rssi - expected).abs() < 1e-9, "{rssi} {expected}");
}

#[test]
fn node_sensitivity_overrides_the_default() {
    let mut cfg = config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]);
    cfg.nodes[1].sensitivity_dbm = Some(-30.0);
    let (mut medium, sink) = medium(cfg);
    let seq = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    assert_eq!(advance_all(&mut medium, MS), []);
    assert_eq!(result_of(&sink, seq, "n2"), "lost");
}

#[test]
fn channel_centre_frequencies() {
    let cases = [
        (Channel::wifi(1), 2412.0, 20.0),
        (Channel::wifi(13), 2472.0, 20.0),
        (Channel::ble(0), 2404.0, 2.0),
        (Channel::ble(10), 2424.0, 2.0),
        (Channel::ble(11), 2428.0, 2.0),
        (Channel::ble(36), 2478.0, 2.0),
        (Channel::ble(37), 2402.0, 2.0),
        (Channel::ble(38), 2426.0, 2.0),
        (Channel::ble(39), 2480.0, 2.0),
    ];
    for (channel, centre, width) in cases {
        let channel = channel.unwrap();
        assert_eq!(
            (channel.centre_mhz(), channel.bandwidth_mhz()),
            (centre, width),
            "{channel}"
        );
    }
    assert_eq!(Channel::ble(5).unwrap().kind(), ChannelKind::Ble);
}

// ---------------------------------------------------------------- R3

/// n1 and n2 5 m left and right of the receiver n3.
fn three_nodes() -> RadioConfig {
    config(&[
        ("n1", [-5.0, 0.0, 0.0]),
        ("n2", [5.0, 0.0, 0.0]),
        ("n3", [0.0, 0.0, 0.0]),
    ])
}

#[test]
fn c4_overlapping_frames_same_channel_collide() {
    let (mut medium, sink) = medium(three_nodes());
    let a = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    let b = medium
        .send("n2", wifi(6), 50_000_000, &FRAME, RATE)
        .unwrap();
    assert_eq!(advance_all(&mut medium, MS), []);
    assert_eq!(result_of(&sink, a, "n3"), "collision");
    assert_eq!(result_of(&sink, b, "n3"), "collision");
    // Each sender was sending itself (half duplex).
    assert_eq!(result_of(&sink, a, "n2"), "collision");
}

#[test]
fn c5_frames_on_channels_1_and_11_both_arrive() {
    let (mut medium, sink) = medium(three_nodes());
    medium.tune("n1", Some(wifi(1))).unwrap();
    medium.tune("n2", Some(wifi(11))).unwrap();
    let a = medium.send("n1", wifi(1), 0, &FRAME, RATE).unwrap();
    let b = medium.send("n2", wifi(11), 0, &FRAME, RATE).unwrap();
    let got = advance_all(&mut medium, MS);
    assert_eq!(result_of(&sink, a, "n3"), "ok");
    assert_eq!(result_of(&sink, b, "n3"), "ok");
    assert_eq!(
        got.iter()
            .map(|d| (d.seq, d.dst.as_str()))
            .collect::<Vec<_>>(),
        [(a, "n3"), (b, "n3")]
    );
    // Tuned nodes do not hear the other channel: no trace line.
    assert_eq!(sink.lines().len(), 2, "{}", sink.text());
}

#[test]
fn adjacent_channel_frames_collide() {
    let (mut medium, sink) = medium(three_nodes());
    let a = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    let b = medium.send("n2", wifi(7), 0, &FRAME, RATE).unwrap();
    advance_all(&mut medium, MS);
    assert_eq!(result_of(&sink, a, "n3"), "collision");
    assert_eq!(result_of(&sink, b, "n3"), "collision");
}

#[test]
fn stronger_frame_survives_a_weak_overlap() {
    let mut cfg = three_nodes();
    cfg.nodes[1].position = [100.0, 0.0, 0.0];
    let (mut medium, sink) = medium(cfg);
    let a = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    let b = medium.send("n2", wifi(6), 0, &FRAME, RATE).unwrap();
    advance_all(&mut medium, MS);
    // 26 dB stronger: above the 10 dB SINR threshold.
    assert_eq!(result_of(&sink, a, "n3"), "ok");
    assert_eq!(result_of(&sink, b, "n3"), "collision");
}

fn router(channel: i64, duty: f64) -> Interferer {
    Interferer {
        position: [10.0, 1.0, 0.0],
        power_dbm: 20.0,
        kind: InterfererKind::Router {
            channel: wifi(channel),
            duty,
            period_ps: MS,
        },
    }
}

fn interfered(interferer: Interferer, channel: i64, t: u64) -> String {
    let mut cfg = config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]);
    cfg.interferers.push(interferer);
    let (mut medium, sink) = medium(cfg);
    let seq = medium.send("n1", wifi(channel), t, &FRAME, RATE).unwrap();
    advance_all(&mut medium, t + MS);
    result_of(&sink, seq, "n2")
}

#[test]
fn c6_router_at_full_duty_disturbs_its_channel() {
    assert_eq!(interfered(router(6, 1.0), 6, 0), "interference");
    assert_eq!(interfered(router(6, 1.0), 6, 7 * MS), "interference");
}

#[test]
fn router_on_another_channel_or_off_does_not_disturb() {
    assert_eq!(interfered(router(1, 1.0), 11, 0), "ok");
    assert_eq!(interfered(router(6, 0.0), 6, 0), "ok");
}

#[test]
fn router_duty_cycle_follows_time() {
    // On for the first 0.5 ms of every 1 ms.
    assert_eq!(interfered(router(6, 0.5), 6, 0), "interference");
    assert_eq!(interfered(router(6, 0.5), 6, MS / 2), "ok");
    assert_eq!(interfered(router(6, 0.5), 6, 3 * MS + 600_000_000), "ok");
    // Starts in the off time, ends in the next on time.
    assert_eq!(
        interfered(router(6, 0.5), 6, MS - 100_000_000),
        "interference"
    );
}

fn microwave() -> Interferer {
    Interferer {
        position: [10.0, 1.0, 0.0],
        power_dbm: 20.0,
        kind: InterfererKind::Microwave {
            mains_hz: 50,
            sweep_mhz: (2440.0, 2480.0),
        },
    }
}

#[test]
fn microwave_disturbs_while_its_sweep_is_in_the_band() {
    // 20 ms mains period, on for 10 ms, 4 MHz per ms. Channel 11
    // (2452..2472 MHz) is hit from 3 ms to 8 ms.
    assert_eq!(interfered(microwave(), 11, 5 * MS), "interference");
    assert_eq!(interfered(microwave(), 11, 25 * MS), "interference");
}

#[test]
fn microwave_off_or_out_of_band_does_not_disturb() {
    // Off half of the mains period.
    assert_eq!(interfered(microwave(), 11, 15 * MS), "ok");
    // Sweep still below channel 11.
    assert_eq!(interfered(microwave(), 11, MS), "ok");
    // Channel 1 (2402..2422 MHz) is never hit.
    assert_eq!(interfered(microwave(), 1, 5 * MS), "ok");
}

#[test]
fn loss_rate_one_loses_every_frame() {
    let mut cfg = config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]);
    cfg.loss_rate = 1.0;
    let (mut medium, sink) = medium(cfg);
    let seq = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    assert_eq!(advance_all(&mut medium, MS), []);
    assert_eq!(result_of(&sink, seq, "n2"), "lost");
}

// ---------------------------------------------------------------- R4

/// 200 frames from three nodes with 30 % random loss.
fn busy_run(seed: u64) -> String {
    let mut cfg = three_nodes();
    cfg.seed = seed;
    cfg.loss_rate = 0.3;
    cfg.interferers.push(router(6, 0.3));
    let (mut medium, sink) = medium(cfg);
    for step in 0..100u64 {
        let t = step * MS;
        medium.send("n1", wifi(6), t, &FRAME, RATE).unwrap();
        if step % 3 == 0 {
            medium
                .send("n2", wifi(6), t + 100_000_000, &FRAME, RATE)
                .unwrap();
        } else {
            medium
                .send("n2", wifi(1), t + 300_000_000, &FRAME, RATE)
                .unwrap();
        }
        advance_all(&mut medium, t + MS);
    }
    sink.text()
}

#[test]
fn c7_same_seed_gives_identical_traces() {
    let first = busy_run(7);
    assert_eq!(first, busy_run(7));
    assert_eq!(first.lines().count(), 400);
    for result in ["ok", "lost", "collision", "interference"] {
        assert!(
            first.contains(&format!("\"result\":\"{result}\"")),
            "{result}"
        );
    }
}

#[test]
fn other_seed_gives_other_losses() {
    assert_ne!(busy_run(7), busy_run(8));
}

#[test]
fn c8_frame_waits_for_the_receivers_next_advance() {
    let (mut medium, _sink) = medium(config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]));
    let received = Arc::new(Mutex::new(Vec::new()));
    let log = received.clone();
    medium
        .set_receive(
            "n2",
            Box::new(move |d: &Delivery| log.lock().unwrap().push(d.seq)),
        )
        .unwrap();
    // n2 has run to 0 ps; the frame lies beyond its horizon.
    let seq = medium.send("n1", wifi(6), 5 * MS, &FRAME, RATE).unwrap();
    assert_eq!(medium.advance("n1", 10 * MS).unwrap(), []);
    // n2 up to the middle of the frame: not yet.
    assert_eq!(medium.advance("n2", 5 * MS + 1).unwrap(), []);
    assert!(received.lock().unwrap().is_empty());
    // Frame end passed by both: delivered now, not before.
    let got = medium.advance("n2", 6 * MS).unwrap();
    assert_eq!(got.iter().map(|d| d.seq).collect::<Vec<_>>(), [seq]);
    assert_eq!(*received.lock().unwrap(), [seq]);
    assert_eq!(medium.horizon("n2").unwrap(), 6 * MS);
}

#[test]
fn lagging_node_holds_back_every_result() {
    let (mut medium, sink) = medium(three_nodes());
    medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    medium.advance("n1", MS).unwrap();
    // n2 could still send an overlapping frame.
    assert_eq!(medium.advance("n3", MS).unwrap(), []);
    assert_eq!(sink.text(), "");
    // n2 closes: results are final.
    assert_eq!(medium.close("n2").unwrap().len(), 1);
    assert_eq!(medium.advance("n3", MS).unwrap().len(), 1);
}

// ---------------------------------------------------------------- R5

#[test]
fn c9_trace_has_one_line_per_frame_with_all_fields() {
    let (mut medium, sink) = medium(config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]));
    medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    medium
        .send(
            "n2",
            Channel::ble(37).unwrap(),
            2 * MS,
            &[1, 2, 3],
            2_000_000,
        )
        .unwrap();
    advance_all(&mut medium, 3 * MS);
    assert_eq!(
        sink.lines(),
        [
            "{\"seq\":1,\"t\":0,\"t_end\":160000000,\"src\":\"n1\",\"dst\":\"n2\",\"kind\":\"wifi\",\"channel\":6,\"len\":20,\"rssi\":-40.18,\"result\":\"ok\"}",
            "{\"seq\":2,\"t\":2000000000,\"t_end\":2012000000,\"src\":\"n2\",\"dst\":\"n1\",\"kind\":\"ble\",\"channel\":37,\"len\":3,\"rssi\":-40.06,\"result\":\"ok\"}",
        ]
    );
}

#[test]
fn trace_write_error_is_reported() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut medium = Medium::new(config(&[("n1", [0.0; 3]), ("n2", [1.0, 0.0, 0.0])])).unwrap();
    medium.set_trace(Box::new(Broken));
    medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    medium.advance("n1", MS).unwrap();
    let error = medium.advance("n2", MS).unwrap_err();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        ("EMU068", "cannot write radio trace: disk full")
    );
}

// ---------------------------------------------------------------- errors

fn assert_radio_error(error: RadioError, code: &str, text: &str) {
    assert_eq!((error.code(), error.to_string().as_str()), (code, text));
}

#[test]
fn c10_duplicate_node_id() {
    let error = Medium::new(config(&[("n1", [0.0; 3]), ("n1", [1.0, 0.0, 0.0])]))
        .err()
        .unwrap();
    assert_radio_error(error, "EMU060", "duplicate radio node 'n1'");
}

#[test]
fn c11_invalid_channels() {
    assert_radio_error(
        Channel::wifi(14).unwrap_err(),
        "EMU061",
        "invalid channel 14 for wifi",
    );
    assert_radio_error(
        Channel::wifi(0).unwrap_err(),
        "EMU061",
        "invalid channel 0 for wifi",
    );
    assert_radio_error(
        Channel::ble(40).unwrap_err(),
        "EMU061",
        "invalid channel 40 for ble",
    );
    assert_radio_error(
        Channel::ble(-1).unwrap_err(),
        "EMU061",
        "invalid channel -1 for ble",
    );
}

#[test]
fn c12_tx_power_out_of_range() {
    let mut cfg = config(&[("n1", [0.0; 3])]);
    cfg.nodes[0].tx_power_dbm = 40.0;
    assert_radio_error(
        Medium::new(cfg.clone()).err().unwrap(),
        "EMU063",
        "tx power 40 dBm out of range -10..30 dBm",
    );
    cfg.nodes[0].tx_power_dbm = -10.5;
    assert_radio_error(
        Medium::new(cfg).err().unwrap(),
        "EMU063",
        "tx power -10.5 dBm out of range -10..30 dBm",
    );
}

#[test]
fn tx_power_limits_are_accepted() {
    for power in [-10.0, 30.0] {
        let mut cfg = config(&[("n1", [0.0; 3])]);
        cfg.nodes[0].tx_power_dbm = power;
        assert!(Medium::new(cfg).is_ok(), "{power}");
    }
}

#[test]
fn unknown_node() {
    let (mut medium, _) = medium(config(&[("n1", [0.0; 3])]));
    assert_radio_error(
        medium.send("n9", wifi(6), 0, &FRAME, RATE).unwrap_err(),
        "EMU065",
        "unknown radio node 'n9'",
    );
    assert_radio_error(
        medium.advance("n9", 0).unwrap_err(),
        "EMU065",
        "unknown radio node 'n9'",
    );
}

#[test]
fn frames_and_advance_before_the_horizon_are_rejected() {
    let (mut medium, sink) = medium(config(&[("n1", [0.0; 3]), ("n2", [1.0, 0.0, 0.0])]));
    medium.advance("n1", 10).unwrap();
    assert_radio_error(
        medium.send("n1", wifi(6), 9, &FRAME, RATE).unwrap_err(),
        "EMU066",
        "frame from 'n1' at 9 ps lies before its horizon 10 ps",
    );
    assert_radio_error(
        medium.advance("n1", 9).unwrap_err(),
        "EMU066",
        "advance of 'n1' to 9 ps goes back from 10 ps",
    );
    // Nothing changed.
    assert_eq!(medium.horizon("n1").unwrap(), 10);
    advance_all(&mut medium, MS);
    assert_eq!(sink.text(), "");
}

#[test]
fn invalid_frames_are_rejected() {
    let (mut medium, _) = medium(config(&[("n1", [0.0; 3]), ("n2", [1.0, 0.0, 0.0])]));
    assert_radio_error(
        medium.send("n1", wifi(6), 0, &[], RATE).unwrap_err(),
        "EMU067",
        "frame from 'n1' at 0 ps: no bytes",
    );
    assert_radio_error(
        medium.send("n1", wifi(6), 0, &FRAME, 0).unwrap_err(),
        "EMU067",
        "frame from 'n1' at 0 ps: rate 0 bit/s",
    );
    medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    assert_radio_error(
        medium.send("n1", wifi(6), 1000, &FRAME, RATE).unwrap_err(),
        "EMU067",
        "frame from 'n1' at 1000 ps: starts before its previous frame ends at 160000000 ps",
    );
    assert_radio_error(
        medium
            .send("n2", wifi(6), u64::MAX - 1, &FRAME, RATE)
            .unwrap_err(),
        "EMU067",
        "frame from 'n2' at 18446744073709551614 ps: ends after the largest time",
    );
    // Back to back is fine.
    medium
        .send("n1", wifi(6), 160_000_000, &FRAME, RATE)
        .unwrap();
}

// ---------------------------------------------------------------- R6 config

const FULL: &str = r#"
# Co-simulation file: other tables are skipped.
[[endpoint]]
name = "esp1"
address = "tcp:127.0.0.1:5000"
pins = [
  [1, 2],
]

[radio]
seed = 42
path_loss_exponent = 2.5
sensitivity_dbm = -92.5
sinr_threshold_db = 8
noise_figure_db = 5
loss_rate = 0.01

[[radio.node]]
id = "esp1"   # endpoint name
position = [0, 0, 1.5]
tx_power_dbm = 19.5
antenna_gain_dbi = 2

[[radio.node]]
id = "esp2"
position = [12.0, 3.0, 1_000.5]
sensitivity_dbm = -85

[[radio.wall]]
from = [6, -5]
to = [6, 5]
loss_db = 12

[[radio.interferer]]
kind = "router"
position = [3, 3, 2]
power_dbm = 20
channel = 6
duty = 0.4
period_us = 2000

[[radio.interferer]]
kind = "microwave"
position = [10, 0, 1]
power_dbm = 15

[other]
radio = "not ours"
"#;

#[test]
fn parses_a_full_radio_config() {
    let cfg = RadioConfig::parse(FULL).unwrap().unwrap();
    let expected = RadioConfig {
        seed: 42,
        path_loss_exponent: 2.5,
        sensitivity_dbm: -92.5,
        sinr_threshold_db: 8.0,
        noise_figure_db: 5.0,
        loss_rate: 0.01,
        nodes: vec![
            Node {
                id: "esp1".to_string(),
                position: [0.0, 0.0, 1.5],
                tx_power_dbm: 19.5,
                antenna_gain_dbi: 2.0,
                sensitivity_dbm: None,
            },
            Node {
                id: "esp2".to_string(),
                position: [12.0, 3.0, 1000.5],
                tx_power_dbm: 20.0,
                antenna_gain_dbi: 0.0,
                sensitivity_dbm: Some(-85.0),
            },
        ],
        walls: vec![Wall {
            from: [6.0, -5.0],
            to: [6.0, 5.0],
            loss_db: 12.0,
        }],
        interferers: vec![
            Interferer {
                position: [3.0, 3.0, 2.0],
                power_dbm: 20.0,
                kind: InterfererKind::Router {
                    channel: wifi(6),
                    duty: 0.4,
                    period_ps: 2 * MS,
                },
            },
            Interferer {
                position: [10.0, 0.0, 1.0],
                power_dbm: 15.0,
                kind: InterfererKind::Microwave {
                    mains_hz: 50,
                    sweep_mhz: (2440.0, 2480.0),
                },
            },
        ],
    };
    assert_eq!(cfg, expected);
}

#[test]
fn file_without_radio_gives_none() {
    assert_eq!(
        RadioConfig::parse("[[endpoint]]\nname = \"a\"\n").unwrap(),
        None
    );
    assert_eq!(RadioConfig::parse("").unwrap(), None);
    // `[radio]` alone: defaults, no nodes.
    assert_eq!(
        RadioConfig::parse("[radio]\n").unwrap(),
        Some(RadioConfig::default())
    );
}

#[test]
fn config_errors_name_line_and_reason() {
    // TC-035-1: the value errors at the end name their line since emu#035 R4
    // (before: `radio config: <reason>`).
    let antenna = "[[radio.node]]\nid = \"n1\"\nposition = [0, 0, 0]\nantenna_gain_dbi = 21\n";
    let cases = [
        (
            "[radio]\nseed = 1.5\n",
            "radio config line 2: 'seed' must be an integer",
        ),
        (
            "[radio]\nspeed = 1\n",
            "radio config line 2: unknown key 'speed' in [radio]",
        ),
        (
            "[radio]\nseed = 1\nseed = 2\n",
            "radio config line 3: duplicate key 'seed'",
        ),
        (
            "[radio]\nloss_rate = fast\n",
            "radio config line 2: 'fast' is not a number",
        ),
        (
            "[radio]\nloss_rate = nan\n",
            "radio config line 2: 'nan' is not a number",
        ),
        (
            "[radio]\nloss_rate = 1__0\n",
            "radio config line 2: '1__0' is not a number",
        ),
        (
            "[radio]\nloss_rate = true\n",
            "radio config line 2: 'loss_rate' must be a number",
        ),
        (
            "[radio]\nseed\n",
            "radio config line 2: expected 'key = value', found 'seed'",
        ),
        (
            "[radio]\n[radio]\n",
            "radio config line 2: table [radio] defined twice",
        ),
        (
            "[radio.node]\n",
            "radio config line 1: use [[radio.node]] (array of tables)",
        ),
        // TC-025-1: was `[[radio.ap]]`, a known table since emu#025 R2.
        (
            "[[radio.sta]]\n",
            "radio config line 1: unknown table [[radio.sta]]",
        ),
        (
            "[[radio.node]]\nposition = [0, 0, 0]\n",
            "radio config line 1: [[radio.node]] needs 'id'",
        ),
        (
            "[[radio.node]]\nid = \"n1\n",
            "radio config line 2: string without closing '\"'",
        ),
        (
            "[[radio.node]]\nid = \"n\\x\"\n",
            "radio config line 2: unsupported escape '\\x'",
        ),
        (
            "[[radio.node]]\nid = n1\n",
            "radio config line 2: 'n1' is not a number",
        ),
        (
            "[[radio.node]]\nid = \"n1\"\nposition = [0, 0]\n",
            "radio config line 3: 'position' must be an array of 3 numbers",
        ),
        (
            "[[radio.node]]\nid = \"n1\"\nposition = [0, 0,\n",
            "radio config line 3: array must end on the same line: '[0, 0,'",
        ),
        (
            "[[radio.wall]]\nfrom = [0, 0]\nto = [1, 0]\n",
            "radio config line 1: [[radio.wall]] needs 'loss_db'",
        ),
        (
            "[[radio.interferer]]\nkind = \"tv\"\nposition = [0, 0, 0]\npower_dbm = 0\n",
            "radio config line 1: unknown interferer kind 'tv' (router or microwave)",
        ),
        (
            "[[radio.interferer]]\nkind = \"microwave\"\nposition = [0, 0, 0]\npower_dbm = 0\nchannel = 6\n",
            "radio config line 5: unknown key 'channel' in [[radio.interferer]]",
        ),
        (
            "[radio]\nloss_rate = 1.5\n",
            "radio config line 2: loss_rate 1.5 out of range 0..1",
        ),
        (
            "[radio]\npath_loss_exponent = 0\n",
            "radio config line 2: path_loss_exponent 0 out of range 1..6",
        ),
        (
            "[radio]\nseed = -1\n",
            "radio config line 2: seed -1 out of range 0..9223372036854775807",
        ),
        (
            "[[radio.node]]\nid = \"\"\nposition = [0, 0, 0]\n",
            "radio config line 2: node id must not be empty",
        ),
        (
            antenna,
            "radio config line 4: antenna_gain_dbi 21 out of range -20..20",
        ),
        (
            "[[radio.interferer]]\nkind = \"router\"\nposition = [0, 0, 0]\npower_dbm = 0\nchannel = 6\nduty = 2\n",
            "radio config line 6: duty 2 out of range 0..1",
        ),
        (
            "[[radio.interferer]]\nkind = \"router\"\nposition = [0, 0, 0]\npower_dbm = 0\nchannel = 6\nperiod_us = 0\n",
            "radio config line 6: period_us must be at least 1",
        ),
        (
            "[[radio.interferer]]\nkind = \"microwave\"\nposition = [0, 0, 0]\npower_dbm = 0\nmains_hz = 0\n",
            "radio config line 5: mains_hz 0 out of range 1..1000",
        ),
        (
            "[[radio.interferer]]\nkind = \"microwave\"\nposition = [0, 0, 0]\npower_dbm = 0\nsweep_mhz = [2480, 2440]\n",
            "radio config line 5: sweep_mhz 2480 is above 2440",
        ),
    ];
    for (text, message) in cases {
        let error = RadioConfig::parse(text).unwrap_err();
        assert_eq!(
            (error.code(), error.to_string().as_str()),
            ("EMU064", message),
            "{text}"
        );
    }
}

#[test]
fn config_errors_with_own_codes() {
    let node = |id: &str, extra: &str| {
        format!("[[radio.node]]\nid = \"{id}\"\nposition = [0, 0, 0]\n{extra}")
    };
    let cases = [
        (
            format!("{}{}", node("n1", ""), node("n1", "")),
            "EMU060",
            "duplicate radio node 'n1'",
        ),
        (
            "[[radio.interferer]]\nkind = \"router\"\nposition = [0, 0, 0]\npower_dbm = 20\nchannel = 14\n"
                .to_string(),
            "EMU061",
            "invalid channel 14 for wifi",
        ),
        (
            "[[radio.wall]]\nfrom = [0, 0]\nto = [1, 0]\nloss_db = 3\n[[radio.wall]]\nfrom = [2, 2]\nto = [2, 2]\nloss_db = 3\n"
                .to_string(),
            "EMU062",
            "wall 2 has zero length",
        ),
        (
            node("n1", "tx_power_dbm = 40\n"),
            "EMU063",
            "tx power 40 dBm out of range -10..30 dBm",
        ),
        (
            "[[radio.interferer]]\nkind = \"microwave\"\nposition = [0, 0, 0]\npower_dbm = 31\n"
                .to_string(),
            "EMU063",
            "tx power 31 dBm out of range -10..30 dBm",
        ),
    ];
    for (text, code, message) in cases {
        let error = RadioConfig::parse(&text).unwrap_err();
        assert_eq!(
            (error.code(), error.to_string().as_str()),
            (code, message),
            "{text}"
        );
    }
}

// ---------------------------------------------------------------- emu#032 tune time

/// emu#032 repro: a sends on Wi-Fi 1 at 0 (ends 160 us). b runs to 1 ms and
/// tunes to Wi-Fi `tune_to` there. `a_first`: a advances before b.
fn tune_after_the_frame(a_first: bool, tune_to: i64) -> (Vec<Delivery>, String) {
    let (mut medium, sink) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
    medium.send("a", wifi(1), 0, &FRAME, RATE).unwrap();
    let mut got = Vec::new();
    if a_first {
        medium.advance("a", MS).unwrap();
        got.extend(medium.advance("b", MS).unwrap());
        medium.tune("b", Some(wifi(tune_to))).unwrap();
    } else {
        got.extend(medium.advance("b", MS).unwrap());
        medium.tune("b", Some(wifi(tune_to))).unwrap();
        medium.advance("a", MS).unwrap();
    }
    got.extend(medium.advance("b", 2 * MS).unwrap());
    (got, sink.text())
}

#[test]
fn tune_after_the_frame_does_not_change_it_in_any_call_order() {
    for a_first in [true, false] {
        let (got, trace) = tune_after_the_frame(a_first, 6);
        assert_eq!(
            got.iter()
                .map(|d| (d.seq, d.dst.as_str()))
                .collect::<Vec<_>>(),
            [(1, "b")],
            "a_first {a_first}"
        );
        assert_eq!(trace.lines().count(), 1, "a_first {a_first}: {trace}");
        assert!(trace.contains("\"result\":\"ok\""), "{trace}");
    }
    assert_eq!(
        tune_after_the_frame(true, 6).1,
        tune_after_the_frame(false, 6).1
    );
}

#[test]
fn tune_before_the_frame_hides_it_in_any_call_order() {
    for a_first in [true, false] {
        let (mut medium, sink) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
        medium.tune("b", Some(wifi(6))).unwrap();
        medium.send("a", wifi(1), 0, &FRAME, RATE).unwrap();
        let got = if a_first {
            medium.advance("a", MS).unwrap();
            medium.advance("b", MS).unwrap()
        } else {
            let got = medium.advance("b", MS).unwrap();
            medium.advance("a", MS).unwrap();
            [got, medium.advance("b", 2 * MS).unwrap()].concat()
        };
        assert_eq!(got, [], "a_first {a_first}");
        assert_eq!(sink.text(), "", "a_first {a_first}");
    }
}

/// b tunes from `before` to `after` at 80 us, inside a frame on Wi-Fi 1
/// from 0 to 160 us. Returns whether b got the frame.
fn tune_inside_the_frame(before: Option<i64>, after: Option<i64>) -> bool {
    let (mut medium, sink) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
    medium.tune("b", before.map(wifi)).unwrap();
    medium.send("a", wifi(1), 0, &FRAME, RATE).unwrap();
    medium.advance("b", 80_000_000).unwrap();
    medium.tune("b", after.map(wifi)).unwrap();
    medium.advance("a", MS).unwrap();
    let got = medium.advance("b", MS).unwrap();
    assert_eq!(sink.lines().len(), got.len(), "{}", sink.text());
    got.len() == 1
}

#[test]
fn tune_inside_a_frame_needs_the_channel_for_the_whole_frame() {
    // Listens on the frame channel before and after the change.
    assert!(tune_inside_the_frame(None, Some(1)));
    assert!(tune_inside_the_frame(Some(1), None));
    // Another channel before or after the change: not heard.
    assert!(!tune_inside_the_frame(None, Some(6)));
    assert!(!tune_inside_the_frame(Some(1), Some(6)));
    assert!(!tune_inside_the_frame(Some(6), Some(1)));
    assert!(!tune_inside_the_frame(Some(6), None));
}

#[test]
fn tune_none_listens_to_every_channel_again_from_the_horizon() {
    let (mut medium, sink) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
    medium.tune("b", Some(wifi(6))).unwrap();
    medium.send("a", wifi(1), 0, &FRAME, RATE).unwrap();
    medium.advance("b", MS).unwrap();
    medium.tune("b", None).unwrap();
    medium.send("a", wifi(1), MS, &FRAME, RATE).unwrap();
    medium.advance("a", 2 * MS).unwrap();
    let got = medium.advance("b", 2 * MS).unwrap();
    // Only the second frame: the first was on the air while b was tuned to 6.
    assert_eq!(got.iter().map(|d| d.seq).collect::<Vec<_>>(), [2]);
    assert_eq!(sink.lines().len(), 1, "{}", sink.text());
}

#[test]
fn tune_of_an_unknown_node_is_emu065() {
    let (mut medium, _) = medium(config(&[("a", [0.0; 3])]));
    assert_radio_error(
        medium.tune("x", Some(wifi(6))).unwrap_err(),
        "EMU065",
        "unknown radio node 'x'",
    );
    assert_radio_error(
        medium.tune("x", None).unwrap_err(),
        "EMU065",
        "unknown radio node 'x'",
    );
}

/// n1 and n2 send at the same time with 50 % loss; `n2_first`: n2 calls
/// `send` first. Returns the trace and the deliveries without `seq`, and
/// the `seq` of the n1 frame.
fn same_time_frames(seed: u64, n2_first: bool) -> (Vec<String>, Vec<Delivery>, u64) {
    let mut cfg = three_nodes();
    cfg.nodes[1].position = [100.0, 0.0, 0.0];
    cfg.seed = seed;
    cfg.loss_rate = 0.5;
    let (mut medium, sink) = medium(cfg);
    let (a, _) = if n2_first {
        let b = medium.send("n2", wifi(1), 0, &FRAME, RATE).unwrap();
        (medium.send("n1", wifi(11), 0, &FRAME, RATE).unwrap(), b)
    } else {
        let a = medium.send("n1", wifi(11), 0, &FRAME, RATE).unwrap();
        (a, medium.send("n2", wifi(1), 0, &FRAME, RATE).unwrap())
    };
    let got = advance_all(&mut medium, MS)
        .into_iter()
        .map(|d| Delivery { seq: 0, ..d })
        .collect();
    let lines = sink
        .lines()
        .iter()
        .map(|l| {
            let rest = &l[l.find(",\"t\":").unwrap()..];
            format!("{{\"seq\":_{rest}")
        })
        .collect();
    (lines, got, a)
}

#[test]
fn call_order_between_nodes_changes_only_the_seq_numbers() {
    for seed in 0..32 {
        let (lines_a, got_a, seq_a) = same_time_frames(seed, false);
        let (lines_b, got_b, seq_b) = same_time_frames(seed, true);
        assert_eq!(lines_a, lines_b, "seed {seed}");
        assert_eq!(got_a, got_b, "seed {seed}");
        // Documented: `seq` follows the `send` call order.
        assert_eq!((seq_a, seq_b), (1, 2));
        // Trace order: frame end, then sender in config order.
        assert!(lines_a[0].contains("\"src\":\"n1\""), "{lines_a:?}");
    }
}

// ---------------------------------------------------------------- emu#033 closed node

#[test]
fn closed_node_gets_no_frames_that_start_after_its_close() {
    let (mut medium, sink) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
    medium.advance("b", MS).unwrap();
    assert_eq!(medium.close("b").unwrap(), []);
    // After the close time (1 ms). A frame that starts exactly at it is
    // still heard: `lagging_node_holds_back_every_result`.
    for k in 2..=4 {
        medium.send("a", wifi(6), k * MS, &FRAME, RATE).unwrap();
    }
    assert_eq!(medium.advance("a", 10 * MS).unwrap(), []);
    assert_eq!(sink.text(), "");
    // Second close: nothing queued, no error.
    assert_eq!(medium.close("b").unwrap(), []);
}

#[test]
fn close_returns_a_frame_that_ended_before_the_close() {
    let (mut medium, sink) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
    let seq = medium.send("a", wifi(6), 0, &FRAME, RATE).unwrap();
    // b runs past the frame end; a lags, so the frame is not final yet.
    assert_eq!(medium.advance("b", MS).unwrap(), []);
    medium.advance("a", MS).unwrap();
    let got = medium.close("b").unwrap();
    assert_eq!(got.iter().map(|d| d.seq).collect::<Vec<_>>(), [seq]);
    assert_eq!(result_of(&sink, seq, "b"), "ok");
}

#[test]
fn frame_final_after_the_close_is_traced_but_not_queued() {
    let (mut medium, sink) = medium(three_nodes());
    // n1 sends at 0; n3 closes at 1 ms while n2 still lags at 0.
    let seq = medium.send("n1", wifi(6), 0, &FRAME, RATE).unwrap();
    medium.advance("n1", MS).unwrap();
    medium.advance("n3", MS).unwrap();
    assert_eq!(medium.close("n3").unwrap(), []);
    medium.advance("n2", MS).unwrap();
    assert_eq!(result_of(&sink, seq, "n3"), "ok");
    // Dropped, not kept for a later close.
    assert_eq!(medium.close("n3").unwrap(), []);
}

#[test]
fn calls_of_a_closed_node_are_emu066() {
    let (mut medium, _) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
    medium.close("b").unwrap();
    assert_radio_error(
        medium.send("b", wifi(6), 0, &FRAME, RATE).unwrap_err(),
        "EMU066",
        "radio node 'b' is closed",
    );
    assert_radio_error(
        medium.advance("b", MS).unwrap_err(),
        "EMU066",
        "radio node 'b' is closed",
    );
    assert_radio_error(
        medium.tune("b", Some(wifi(6))).unwrap_err(),
        "EMU066",
        "radio node 'b' is closed",
    );
    // Unknown names stay EMU065; the open node is not affected.
    assert_radio_error(
        medium.close("x").unwrap_err(),
        "EMU065",
        "unknown radio node 'x'",
    );
    medium.send("a", wifi(6), 0, &FRAME, RATE).unwrap();
    assert_eq!(medium.advance("a", MS).unwrap(), []);
}

// ---------------------------------------------------------------- emu#034 trace

#[test]
fn positions_beyond_the_limit_are_emu064() {
    let far = config(&[("a", [1e200, 0.0, 0.0]), ("b", [-1e200, 0.0, 0.0])]);
    assert_radio_error(
        Medium::new(far).err().unwrap(),
        "EMU064",
        "radio config: position 1e200 m out of range -1000000..1000000 m",
    );
    let mut cfg = config(&[("a", [0.0; 3])]);
    cfg.walls.push(Wall {
        from: [0.0, 0.0],
        to: [0.0, -1_000_000.5],
        loss_db: 3.0,
    });
    assert_radio_error(
        Medium::new(cfg).err().unwrap(),
        "EMU064",
        "radio config: position -1000000.5 m out of range -1000000..1000000 m",
    );
    let mut cfg = config(&[("a", [0.0; 3])]);
    cfg.interferers.push(Interferer {
        position: [0.0, 2e6, 0.0],
        ..router(6, 1.0)
    });
    assert_radio_error(
        Medium::new(cfg).err().unwrap(),
        "EMU064",
        "radio config: position 2000000 m out of range -1000000..1000000 m",
    );
    // Config text names the line.
    let cases = [
        (
            "[[radio.node]]\nid = \"a\"\nposition = [1e200, 0, 0]\n",
            "radio config line 3: position 1e200 m out of range -1000000..1000000 m",
        ),
        (
            "[[radio.wall]]\nfrom = [0, 0]\nto = [-2e6, 0]\nloss_db = 3\n",
            "radio config line 3: position -2000000 m out of range -1000000..1000000 m",
        ),
        (
            "[[radio.interferer]]\nkind = \"router\"\nposition = [0, 0, 1e7]\npower_dbm = 0\nchannel = 6\n",
            "radio config line 3: position 10000000 m out of range -1000000..1000000 m",
        ),
    ];
    for (text, message) in cases {
        assert_radio_error(RadioConfig::parse(text).unwrap_err(), "EMU064", message);
    }
}

/// `rssi` field of a trace line as a number.
fn rssi_of(line: &str) -> f64 {
    let start = line.find("\"rssi\":").unwrap() + 7;
    let end = start + line[start..].find(',').unwrap();
    line[start..end].parse().unwrap()
}

#[test]
fn positions_at_the_limit_give_a_number_as_rssi() {
    let far = 1_000_000.0;
    let (mut medium, sink) = medium(config(&[("a", [far; 3]), ("b", [-far; 3])]));
    medium.send("a", wifi(6), 0, &FRAME, RATE).unwrap();
    advance_all(&mut medium, MS);
    let lines = sink.lines();
    assert_eq!(lines.len(), 1, "{}", sink.text());
    let rssi = rssi_of(&lines[0]);
    assert!(rssi.is_finite() && rssi < -100.0, "{}", lines[0]);
    assert!(lines[0].ends_with("\"result\":\"lost\"}"), "{}", lines[0]);
}

/// Trace writer that fails while `broken` is set; accepts at most `chunk`
/// bytes per call.
#[derive(Clone)]
struct Flaky {
    sink: Sink,
    broken: Arc<Mutex<bool>>,
    chunk: usize,
}

impl Write for Flaky {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if *self.broken.lock().unwrap() {
            return Err(io::Error::other("disk full"));
        }
        let n = bytes.len().min(self.chunk);
        self.sink.write(&bytes[..n])
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// a sends at 0 and 1 ms to b; the trace has two lines.
fn two_frames(writer: Box<dyn Write + Send>) -> Medium {
    let mut medium = Medium::new(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])])).unwrap();
    medium.set_trace(writer);
    medium.send("a", wifi(6), 0, &FRAME, RATE).unwrap();
    medium.send("a", wifi(6), MS, &FRAME, RATE).unwrap();
    medium
}

const LINE_1: &str = "{\"seq\":1,\"t\":0,\"t_end\":160000000,\"src\":\"a\",\"dst\":\"b\",\"kind\":\"wifi\",\"channel\":6,\"len\":20,\"rssi\":-40.18,\"result\":\"ok\"}";
const LINE_2: &str = "{\"seq\":2,\"t\":1000000000,\"t_end\":1160000000,\"src\":\"a\",\"dst\":\"b\",\"kind\":\"wifi\",\"channel\":6,\"len\":20,\"rssi\":-40.18,\"result\":\"ok\"}";

#[test]
fn trace_lines_after_a_write_error_go_to_the_same_writer_later() {
    let flaky = Flaky {
        sink: Sink::default(),
        broken: Arc::new(Mutex::new(true)),
        chunk: usize::MAX,
    };
    let mut medium = two_frames(Box::new(flaky.clone()));
    medium.advance("a", 5 * MS).unwrap();
    assert_radio_error(
        medium.advance("b", 5 * MS).unwrap_err(),
        "EMU068",
        "cannot write radio trace: disk full",
    );
    assert_eq!(flaky.sink.text(), "");
    *flaky.broken.lock().unwrap() = false;
    // The deliveries were kept too.
    assert_eq!(medium.advance("b", 5 * MS).unwrap().len(), 2);
    assert_eq!(flaky.sink.lines(), [LINE_1, LINE_2]);
}

#[test]
fn trace_lines_after_a_write_error_go_whole_to_a_new_writer() {
    // Takes 30 bytes per call; the second call fails: line 1 is cut.
    let first = Flaky {
        sink: Sink::default(),
        broken: Arc::new(Mutex::new(false)),
        chunk: 30,
    };
    let sink = first.sink.clone();
    let mut medium = two_frames(Box::new(FailSecond {
        inner: first,
        calls: 0,
    }));
    medium.advance("a", 5 * MS).unwrap();
    assert_radio_error(
        medium.advance("b", 5 * MS).unwrap_err(),
        "EMU068",
        "cannot write radio trace: disk full",
    );
    assert_eq!(sink.text().len(), 30);
    let next = Sink::default();
    medium.set_trace(Box::new(next.clone()));
    medium.advance("b", 6 * MS).unwrap();
    assert_eq!(next.lines(), [LINE_1, LINE_2]);
}

/// Passes the first `write` on, fails every later one.
struct FailSecond {
    inner: Flaky,
    calls: usize,
}

impl Write for FailSecond {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.calls > 1 {
            return Err(io::Error::other("disk full"));
        }
        self.inner.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn frame_without_any_receiver_gives_no_trace_line() {
    // One node only.
    let (mut medium, sink) = medium(config(&[("a", [0.0; 3])]));
    medium.send("a", wifi(6), 0, &FRAME, RATE).unwrap();
    assert_eq!(advance_all(&mut medium, MS), []);
    assert_eq!(sink.text(), "");
    // Every other node tuned elsewhere.
    let (mut medium, sink) = medium_pair_tuned_to(11);
    medium.send("a", wifi(1), 0, &FRAME, RATE).unwrap();
    assert_eq!(advance_all(&mut medium, MS), []);
    assert_eq!(sink.text(), "");
    // Control: tuned to the frame's channel, one line.
    let (mut medium, sink) = medium_pair_tuned_to(1);
    medium.send("a", wifi(1), 0, &FRAME, RATE).unwrap();
    assert_eq!(advance_all(&mut medium, MS).len(), 1);
    assert_eq!(sink.lines().len(), 1);
}

fn medium_pair_tuned_to(channel: i64) -> (Medium, Sink) {
    let (mut medium, sink) = medium(config(&[("a", [0.0; 3]), ("b", [10.0, 0.0, 0.0])]));
    medium.tune("b", Some(wifi(channel))).unwrap();
    (medium, sink)
}

// ---------------------------------------------------------------- emu#035 config reader

fn assert_config_error(text: &str, message: &str) {
    let error = RadioConfig::parse(text).unwrap_err();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        ("EMU064", message),
        "{text}"
    );
}

#[test]
fn leading_bom_is_skipped() {
    assert_config_error(
        "\u{feff}[radio]\nloss_rate = 5\n",
        "radio config line 2: loss_rate 5 out of range 0..1",
    );
    let cfg = RadioConfig::parse("\u{feff}[radio]\nseed = 3\n")
        .unwrap()
        .unwrap();
    assert_eq!(cfg.seed, 3);
    // A BOM later in the text is not skipped.
    assert_config_error(
        "[radio]\n\u{feff}seed = 3\n",
        "radio config line 2: invalid key '\u{feff}seed'",
    );
}

#[test]
fn numbers_that_are_not_toml_are_emu064() {
    for bad in [
        "1e_0", "-_0", ".5", "1.", "01", "-01.5", "1e", "1._5", "0x10", "+",
    ] {
        assert_config_error(
            &format!("[radio]\nloss_rate = {bad}\n"),
            &format!("radio config line 2: '{bad}' is not a number"),
        );
    }
    assert_config_error(
        "[[radio.node]]\nid = \"a\"\nposition = [0, .5, 0]\n",
        "radio config line 3: '.5' is not a number",
    );
}

#[test]
fn toml_numbers_are_read_as_before() {
    let text = "[radio]\nseed = 1_000\npath_loss_exponent = 3e0\nsensitivity_dbm = -0.5e2\n\
                sinr_threshold_db = +1_0.2_5\nnoise_figure_db = 0\nloss_rate = 0.0\n\
                [[radio.node]]\nid = \"a\"\nposition = [-0, 1E3, 6.5e-1]\n";
    let cfg = RadioConfig::parse(text).unwrap().unwrap();
    assert_eq!(cfg.seed, 1000);
    assert_eq!(
        (
            cfg.path_loss_exponent,
            cfg.sensitivity_dbm,
            cfg.sinr_threshold_db,
            cfg.noise_figure_db,
            cfg.loss_rate
        ),
        (3.0, -50.0, 10.25, 0.0, 0.0)
    );
    assert_eq!(cfg.nodes[0].position, [0.0, 1000.0, 0.65]);
}

#[test]
fn integers_out_of_range_say_so() {
    assert_config_error(
        "[radio]\nseed = 9223372036854775808\n",
        "radio config line 2: integer 9223372036854775808 out of range -9223372036854775808..9223372036854775807",
    );
    assert_config_error(
        "[radio]\nloss_rate = -9_223_372_036_854_775_809\n",
        "radio config line 2: integer -9_223_372_036_854_775_809 out of range -9223372036854775808..9223372036854775807",
    );
    // Largest i64 is an integer.
    assert_config_error(
        "[radio]\nseed = 9223372036854775807\nloss_rate = 2\n",
        "radio config line 3: loss_rate 2 out of range 0..1",
    );
}

#[test]
fn radio_key_at_root_is_emu064() {
    let message = "radio config line 1: 'radio' as a key is not supported; use [radio] tables";
    assert_config_error("radio = { seed = 1 }\n", message);
    assert_config_error("radio.seed = 1\n", message);
    assert_config_error("radio .seed = 1\n", message);
    assert_config_error(
        "title = \"x\"\nradio = { seed = 1 }\n[radio]\n",
        "radio config line 2: 'radio' as a key is not supported; use [radio] tables",
    );
    // Keys named radio inside other tables stay skipped; so do similar keys.
    assert_eq!(
        RadioConfig::parse("radios = 1\n[other]\nradio = { seed = 1 }\nradio.seed = 2\n").unwrap(),
        None
    );
}

#[test]
fn value_errors_name_their_line() {
    let cases = [
        (
            "[radio]\nseed = -1\n",
            "radio config line 2: seed -1 out of range 0..9223372036854775807",
        ),
        (
            "[[radio.interferer]]\nkind = \"router\"\nposition = [0, 0, 0]\npower_dbm = 0\nchannel = 6\nperiod_us = 99999999999999\n",
            "radio config line 6: period_us 99999999999999 out of range 1..18446744073709",
        ),
        (
            "[[radio.interferer]]\nkind = \"microwave\"\nposition = [0, 0, 0]\npower_dbm = 0\nmains_hz = -5\n",
            "radio config line 5: mains_hz -5 out of range 1..1000",
        ),
        (
            "[[radio.node]]\nid = \"a\"\nposition = [0, 0, 0]\n[[radio.node]]\nid = \"b\"\nposition = [0, 0, 0]\nsensitivity_dbm = -121\n",
            "radio config line 7: sensitivity_dbm -121 out of range -120..0",
        ),
        (
            "[[radio.wall]]\nfrom = [0, 0]\nto = [1, 0]\n\nloss_db = 201\n",
            "radio config line 5: loss_db 201 out of range 0..200",
        ),
    ];
    for (text, message) in cases {
        assert_config_error(text, message);
    }
    // The API has no lines.
    let mut cfg = config(&[("a", [0.0; 3])]);
    cfg.loss_rate = 2.0;
    assert_radio_error(
        Medium::new(cfg).err().unwrap(),
        "EMU064",
        "radio config: loss_rate 2 out of range 0..1",
    );
}

#[test]
fn any_radio_table_gives_some() {
    for text in [
        "[[radio.node]]\nid = \"a\"\nposition = [0, 0, 0]\n",
        "[[radio.wall]]\nfrom = [0, 0]\nto = [1, 0]\nloss_db = 1\n",
        "[[radio.interferer]]\nkind = \"microwave\"\nposition = [0, 0, 0]\npower_dbm = 0\n",
    ] {
        assert!(RadioConfig::parse(text).unwrap().is_some(), "{text}");
    }
}

// ---------------------------------------------------------------- emu#036 band edge

/// Result at n2 of a BLE 39 frame (2479..2481 MHz) from 0 to 160 us with a
/// 30 dBm microwave sweeping `sweep_mhz` (50 Hz: 0.9 MHz per ms for a 9 MHz
/// sweep, so the carrier moves less than 0.15 MHz during the frame).
fn ble39_with_microwave(sweep_mhz: (f64, f64)) -> String {
    let mut cfg = config(&[("n1", [0.0; 3]), ("n2", [10.0, 0.0, 0.0])]);
    cfg.interferers.push(Interferer {
        position: [10.0, 1.0, 0.0],
        power_dbm: 30.0,
        kind: InterfererKind::Microwave {
            mains_hz: 50,
            sweep_mhz,
        },
    });
    let (mut medium, sink) = medium(cfg);
    let seq = medium
        .send("n1", Channel::ble(39).unwrap(), 0, &FRAME, RATE)
        .unwrap();
    advance_all(&mut medium, MS);
    result_of(&sink, seq, "n2")
}

#[test]
fn microwave_touching_the_band_edge_does_not_count() {
    // Starts exactly on the upper edge, sweeps away.
    assert_eq!(ble39_with_microwave((2481.0, 2490.0)), "ok");
    // Fixed carrier on either edge.
    assert_eq!(ble39_with_microwave((2481.0, 2481.0)), "ok");
    assert_eq!(ble39_with_microwave((2479.0, 2479.0)), "ok");
}

#[test]
fn microwave_inside_the_band_for_any_time_counts() {
    assert_eq!(ble39_with_microwave((2480.0, 2490.0)), "interference");
    assert_eq!(ble39_with_microwave((2480.9, 2490.0)), "interference");
    // Fixed carrier inside the band.
    assert_eq!(ble39_with_microwave((2480.0, 2480.0)), "interference");
    assert_eq!(ble39_with_microwave((2479.1, 2479.1)), "interference");
}

#[test]
fn frames_touching_the_band_edge_do_not_count() {
    // Same rule for frames: Wi-Fi 1 (2402..2422) and Wi-Fi 5 (2422..2442)
    // only touch at 2422 MHz; with nothing else they would collide.
    let (mut medium, sink) = medium(three_nodes());
    let a = medium.send("n1", wifi(1), 0, &FRAME, RATE).unwrap();
    let b = medium.send("n2", wifi(5), 0, &FRAME, RATE).unwrap();
    advance_all(&mut medium, MS);
    assert_eq!(result_of(&sink, a, "n3"), "ok");
    assert_eq!(result_of(&sink, b, "n3"), "ok");
}

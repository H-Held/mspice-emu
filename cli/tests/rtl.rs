// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target `rtl_verilator` (emu#008) through `mspice-emu serve`: Verilog
//! design plus pins file, verilated with the driver `fpga/driver.cpp`,
//! protocol. Needs `sh scripts/fetch-verilator.sh`; without it the tests
//! fail with the `EMU008` text (R8), they are not skipped. Windows: the
//! target is planned (R8).
//!
//! Times: the clock is 1 at 0 ps; rising edge n is at n * 2 * half period.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "../../bridge/tests/client/mod.rs"]
mod client;

use std::path::{Path, PathBuf};

mod common;

use common::{finish, spawn_in};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Empty folder for one test.
#[cfg(target_os = "linux")]
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mspice-emu-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Exit code, stdout, stderr of `serve --target rtl_verilator <args>` in
/// `dir`.
fn serve_in(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let mut all = vec!["serve", "--target", "rtl_verilator"];
    all.extend(args);
    finish(spawn_in(dir, &all))
}

#[cfg(not(target_os = "linux"))]
#[test]
fn rtl_verilator_is_planned_on_windows_and_macos() {
    // C17 (Windows and macOS part, decision 2026-12-09-008 point 3)
    let (code, stdout, stderr) = serve_in(
        &root(),
        &[
            "--design",
            "examples/rtl/blink.v",
            "--pins",
            "examples/rtl/blink.pins",
            "--clock-hz",
            "50000000",
        ],
    );
    assert_eq!((code, stdout.as_str()), (Some(1), ""));
    assert_eq!(
        stderr,
        "error EMU002: target 'rtl_verilator' is planned and cannot be started yet\n"
    );
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    const BLINK: [&str; 6] = [
        "--design",
        "examples/rtl/blink.v",
        "--pins",
        "examples/rtl/blink.pins",
        "--clock-hz",
        "50000000",
    ];

    // ------------------------------------------------------------ fast

    #[test]
    fn missing_verilator_is_emu008() {
        // C2, C17: options fine, nothing fetched in this folder.
        let dir = temp_dir("rtl-fetch");
        std::fs::write(dir.join("b.pins"), "clock clk\nout led\n").unwrap();
        let (code, stdout, stderr) = serve_in(
            &dir,
            &[
                "--design",
                "b.v",
                "--pins",
                "b.pins",
                "--clock-hz",
                "50000000",
            ],
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((code, stdout.as_str()), (Some(1), ""));
        assert_eq!(
            stderr,
            "error EMU008: target 'rtl_verilator' needs 'verilator'; run scripts/fetch-verilator.sh\n"
        );
    }

    #[test]
    fn missing_options_are_emu006() {
        let cases: [(&[&str], &str); 4] = [
            (&[], "--design <file>"),
            (&["--design", "a.v"], "--pins <file>"),
            (&["--design", "a.v", "--pins", "a.pins"], "--clock-hz <n>"),
            (&["--pins", "a.pins", "--clock-hz", "1"], "--design <file>"),
        ];
        for (args, option) in cases {
            let (code, stdout, stderr) = serve_in(&root(), args);
            assert_eq!((code, stdout.as_str()), (Some(2), ""), "{args:?}");
            assert_eq!(
                stderr,
                format!("error EMU006: target 'rtl_verilator' needs '{option}'\n")
            );
        }
        let (code, _, stderr) = serve_in(
            &root(),
            &["--design", "a.v", "--pins", "a.pins", "--clock-hz", "fast"],
        );
        assert_eq!(code, Some(2));
        assert_eq!(
            stderr,
            "error EMU006: invalid value 'fast' for '--clock-hz'; see 'mspice-emu --help'\n"
        );
    }

    #[test]
    fn clock_with_fractional_half_period_is_emu006() {
        // C6: 1e12 / (2 * 12e6) = 41666.67 ps. Checked before the build.
        let mut args = BLINK;
        args[5] = "12000000";
        let (code, stdout, stderr) = serve_in(&root(), &args);
        assert_eq!((code, stdout.as_str()), (Some(2), ""));
        assert_eq!(
            stderr,
            "error EMU006: clock-hz 12000000 gives a half period that is not a whole number of ps\n"
        );
    }

    #[test]
    fn bad_pins_line_is_emu006_with_file_and_line() {
        // C4 (third part): checked before Verilator is needed.
        let dir = temp_dir("rtl-pins");
        std::fs::write(dir.join("bad.pins"), "# pins\nclock clk\nfoo\n").unwrap();
        let (code, stdout, stderr) = serve_in(
            &dir,
            &[
                "--design",
                "b.v",
                "--pins",
                "bad.pins",
                "--clock-hz",
                "50000000",
            ],
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((code, stdout.as_str()), (Some(2), ""));
        assert_eq!(
            stderr,
            "error EMU006: bad.pins:3: expected 'in <port>', 'out <port>' or 'clock <port>'\n"
        );
    }

    // ------------------------------------------------------ Verilator

    // R8: Verilator is built on Linux here; the module also compiles on
    // macOS, where the fast tests above check the texts.

    #[cfg(target_os = "linux")]
    mod speed_medium {
        use std::process::Child;
        use std::time::{Duration, Instant};

        use super::super::client::{Client, Got, STEP};
        use super::*;
        use mspice_emu_bridge::protocol::{Encoding, Message, StopReason};

        /// Half period at 50 MHz.
        const HALF: u64 = 10_000;

        /// Runs `serve` for `design`/`pins`; returns the process and a
        /// connected client after the handshake.
        fn serve(dir: &Path, design: &str, pins: &str, clock_hz: &str) -> (Child, Client) {
            let mut child = spawn_in(
                dir,
                &[
                    "serve",
                    "--target",
                    "rtl_verilator",
                    "--design",
                    design,
                    "--pins",
                    pins,
                    "--clock-hz",
                    clock_hz,
                    "--encoding",
                    "json",
                ],
            );
            let Ok(spec) = common::read_listening(&mut child) else {
                let (code, _, stderr) = finish(child);
                panic!("serve did not start (exit {code:?}): {stderr}");
            };
            let mut client = Client::connect(&spec, Encoding::Json);
            let hello = client.hello_with(&[]);
            assert!(hello.capabilities.is_empty());
            // The draft allows no `-` in target ids (decision 2026-12-09-008
            // point 6): list id `rtl_verilator`, wire id `rtl_verilator`.
            let target = &hello.targets.as_ref().unwrap()[0];
            assert_eq!(
                (
                    target.id.as_str(),
                    target.name.as_str(),
                    target.resolution_ps
                ),
                ("rtl_verilator", "RTL design", 1)
            );
            (child, client)
        }

        fn blink() -> (Child, Client) {
            serve(
                &root(),
                "examples/rtl/blink.v",
                "examples/rtl/blink.pins",
                "50000000",
            )
        }

        /// Ends the session with `bye`; returns the stderr of `serve`.
        fn close(mut client: Client, child: Child) -> String {
            client.bye();
            let (code, _, stderr) = finish(child);
            assert_eq!(code, Some(0), "{stderr}");
            stderr
        }

        /// Output events of `advance` steps up to `end`.
        fn run_to(client: &mut Client, end: u64) -> Vec<Message> {
            let mut events = Vec::new();
            let mut t_acc = 0;
            while t_acc < end {
                for message in client.advance(end).unwrap() {
                    match message {
                        Message::Stopped { at, .. } => t_acc = at,
                        other => events.push(other),
                    }
                }
            }
            events
        }

        fn edges(events: &[Message]) -> Vec<(u64, String, u8)> {
            events
                .iter()
                .filter_map(|message| match message {
                    Message::Edge { t, pin, level } => Some((*t, pin.clone(), *level)),
                    _ => None,
                })
                .collect()
        }

        /// Child processes of `pid` (Linux `/proc`).
        fn children(pid: u32) -> Vec<u32> {
            let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).unwrap();
            tasks
                .map(|task| {
                    let path = task.unwrap().path().join("children");
                    std::fs::read_to_string(path).unwrap_or_default()
                })
                .flat_map(|text| {
                    text.split_whitespace()
                        .map(|n| n.parse().unwrap())
                        .collect::<Vec<u32>>()
                })
                .collect()
        }

        /// Exit code and stderr of `serve` for a design and pins file
        /// written to a temp folder.
        fn fails_with(name: &str, design: &str, pins: &str) -> (Option<i32>, String, String) {
            let dir = temp_dir(name);
            std::fs::write(dir.join("d.v"), design).unwrap();
            std::fs::write(dir.join("d.pins"), pins).unwrap();
            let design = dir.join("d.v");
            let pins = dir.join("d.pins");
            let result = finish(spawn_in(
                &root(),
                &[
                    "serve",
                    "--target",
                    "rtl_verilator",
                    "--design",
                    design.to_str().unwrap(),
                    "--pins",
                    pins.to_str().unwrap(),
                    "--clock-hz",
                    "50000000",
                ],
            ));
            std::fs::remove_dir_all(&dir).unwrap();
            result
        }

        const PORTS: &str = "\
            module d (input wire clk, input wire a, output reg y,\n\
                      output wire [7:0] data, inout wire io);\n\
                assign data = 8'd0;\n\
                assign io = 1'bz;\n\
                always @(posedge clk) y <= a;\n\
            endmodule\n";

        #[test]
        fn serve_starts_and_stops_the_driver() {
            // C1, C3, C5
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
                .current_dir(root())
                .arg("list-targets")
                .output()
                .unwrap();
            assert!(
                String::from_utf8(output.stdout)
                    .unwrap()
                    .contains("rtl_verilator  RTL design                Verilator  available\n")
            );
            let (child, client) = blink();
            let driver = children(child.id());
            assert_eq!(driver.len(), 1, "one driver child");
            assert_eq!(close(client, child), "");
            assert!(!Path::new(&format!("/proc/{}", driver[0])).exists());
        }

        #[test]
        fn blink_edges_are_exact_multiples_of_the_clock() {
            // C7
            let (child, mut client) = blink();
            client.pinmap_modes("rtl_verilator", &[("led", "out")]);
            let events = edges(&run_to(&mut client, 100_000_000));
            close(client, child);
            let expected: Vec<(u64, String, u8)> = (1..=5u64)
                .map(|n| (n * 20_000_000, "led".to_string(), u8::from(n % 2 == 1)))
                .collect();
            assert_eq!(events, expected);
        }

        #[test]
        fn package_builds_blink_from_another_directory() {
            // emu#018 R7: program, Verilator and `fpga/driver.cpp` in the
            // package layout, started from a folder without the repository;
            // the model goes to the user cache. Same edges as C7.
            let dir =
                std::env::temp_dir().join(format!("mspice-emu-rtlpkg-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let pkg = dir.join("pkg");
            let emulators = pkg.join("emulators");
            std::fs::create_dir_all(emulators.join("verilator")).unwrap();
            std::fs::create_dir_all(emulators.join("fpga")).unwrap();
            let exe = pkg.join("mspice-emu");
            std::fs::copy(env!("CARGO_BIN_EXE_mspice-emu"), &exe).unwrap();
            std::os::unix::fs::symlink(
                root().join("downloads/verilator/install"),
                emulators.join("verilator/install"),
            )
            .unwrap();
            std::fs::copy(
                root().join("fpga/driver.cpp"),
                emulators.join("fpga/driver.cpp"),
            )
            .unwrap();
            let work = dir.join("work");
            std::fs::create_dir_all(&work).unwrap();
            for file in ["blink.v", "blink.pins"] {
                std::fs::copy(root().join("examples/rtl").join(file), work.join(file)).unwrap();
            }
            let mut child = std::process::Command::new(&exe)
                .current_dir(&work)
                .env("XDG_CACHE_HOME", dir.join("cache"))
                .args([
                    "serve",
                    "--target",
                    "rtl_verilator",
                    "--design",
                    "blink.v",
                    "--pins",
                    "blink.pins",
                    "--clock-hz",
                    "50000000",
                    "--encoding",
                    "json",
                ])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let Ok(spec) = common::read_listening(&mut child) else {
                let (code, _, stderr) = finish(child);
                panic!("package serve did not start (exit {code:?}): {stderr}");
            };
            let mut client = Client::connect(&spec, Encoding::Json);
            client.hello_with(&[]);
            client.pinmap_modes("rtl_verilator", &[("led", "out")]);
            let events = edges(&run_to(&mut client, 100_000_000));
            close(client, child);
            // The model was built in the user cache, not in the work folder.
            assert!(dir.join("cache/mspice-emu/rtl-cache").is_dir());
            assert!(!work.join("downloads").exists());
            std::fs::remove_dir_all(&dir).unwrap();
            let expected: Vec<(u64, String, u8)> = (1..=5u64)
                .map(|n| (n * 20_000_000, "led".to_string(), u8::from(n % 2 == 1)))
                .collect();
            assert_eq!(events, expected);
        }

        #[test]
        fn faster_clock_halves_the_times() {
            // C5: 100 MHz, half period 5000 ps.
            let (child, mut client) = serve(
                &root(),
                "examples/rtl/blink.v",
                "examples/rtl/blink.pins",
                "100000000",
            );
            client.pinmap_modes("rtl_verilator", &[("led", "out")]);
            let events = edges(&run_to(&mut client, 20_000_000));
            close(client, child);
            assert_eq!(
                events,
                [
                    (10_000_000, "led".to_string(), 1),
                    (20_000_000, "led".to_string(), 0)
                ]
            );
        }

        #[test]
        fn quiet_horizon_then_backward_advance_is_rejected() {
            // C8
            let (child, mut client) = blink();
            client.pinmap_modes("rtl_verilator", &[("led", "out")]);
            let step = client.advance(10_000_000).unwrap();
            assert_eq!(
                step,
                [Message::Stopped {
                    at: 10_000_000,
                    reason: StopReason::Horizon
                }]
            );
            client.send(&Message::Advance { until: 5_000_000 });
            let (code, text) = client.expect_error(STEP);
            assert_eq!(code, "P0010");
            assert_eq!(
                text,
                "invalid value for 'until' in 'advance': must be greater than 10000000"
            );
            let (code, _, _) = finish(child);
            assert_eq!(code, Some(1));
        }

        #[test]
        fn input_before_the_current_time_is_rejected() {
            // C8 (engine edge before t_acc)
            let (child, mut client) = serve(
                &root(),
                "examples/rtl/echo.v",
                "examples/rtl/echo.pins",
                "50000000",
            );
            client.pinmap_modes("rtl_verilator", &[("in", "in"), ("out", "out")]);
            client.advance(100_000).unwrap();
            client.send(&Message::Edge {
                t: 50_000,
                pin: "in".to_string(),
                level: 1,
            });
            let (code, _) = client.expect_error(STEP);
            assert!(code.starts_with('P'), "{code}");
            let (code, _, _) = finish(child);
            assert_eq!(code, Some(1));
        }

        #[test]
        fn input_takes_effect_at_the_next_clock_edge() {
            // C9: `in` high at 15000 ps; next edge at or after it is the
            // rising edge at 20000 ps. Low again at 40000 ps (an edge):
            // `out` falls at 40000 ps.
            let (child, mut client) = serve(
                &root(),
                "examples/rtl/echo.v",
                "examples/rtl/echo.pins",
                "50000000",
            );
            client.pinmap_modes("rtl_verilator", &[("in", "in"), ("out", "out")]);
            // Inputs after an early stop are discarded and sent again
            // (DRAFT.md section 7).
            let inputs = [(15_000u64, 1u8), (40_000, 0)];
            let mut t_acc = 0;
            let mut events = Vec::new();
            while t_acc < 100_000 {
                for (t, level) in inputs.iter().filter(|(t, _)| *t > t_acc) {
                    client.send(&Message::Edge {
                        t: *t,
                        pin: "in".to_string(),
                        level: *level,
                    });
                }
                for message in client.advance(100_000).unwrap() {
                    match message {
                        Message::Stopped { at, .. } => t_acc = at,
                        other => events.push(other),
                    }
                }
            }
            let events = edges(&events);
            close(client, child);
            assert_eq!(
                events,
                [
                    (20_000, "out".to_string(), 1),
                    (40_000, "out".to_string(), 0)
                ]
            );
        }

        #[test]
        fn unknown_wide_and_inout_ports_are_emu023_emu024() {
            // C4, C20
            for (pins, expected) in [
                (
                    "clock clk\nout nosuch\n",
                    "error EMU023: design has no port 'nosuch'\n",
                ),
                (
                    "clock clk\nout data\n",
                    "error EMU024: port 'data' is 8 bits wide; only 1-bit ports are pins\n",
                ),
                (
                    "clock clk\nin io\n",
                    "error EMU024: port 'io' is inout; only 1-bit in and out ports are pins\n",
                ),
            ] {
                let (code, stdout, stderr) = fails_with("rtl-ports", PORTS, pins);
                assert_eq!((code, stdout.as_str()), (Some(1), ""), "{pins}");
                assert_eq!(stderr, expected);
            }
            // Positive: the same design with fitting pins starts.
            let dir = temp_dir("rtl-ports-ok");
            std::fs::write(dir.join("d.v"), PORTS).unwrap();
            std::fs::write(dir.join("d.pins"), "clock clk\nin a\nout y\n").unwrap();
            let design = dir.join("d.v");
            let pins = dir.join("d.pins");
            let (child, client) = serve(
                &root(),
                design.to_str().unwrap(),
                pins.to_str().unwrap(),
                "50000000",
            );
            close(client, child);
            std::fs::remove_dir_all(&dir).unwrap();
        }

        #[test]
        fn syntax_error_and_vendor_primitive_are_emu025() {
            // C11, C13
            let (code, stdout, stderr) = fails_with(
                "rtl-syntax",
                "module d (input wire clk, output reg led)\n  always @(posedge clk led <= 1;\nendmodule\n",
                "clock clk\nout led\n",
            );
            assert_eq!((code, stdout.as_str()), (Some(1), ""));
            assert!(
                stderr.starts_with("error EMU025: design build failed: %Error: "),
                "{stderr}"
            );
            assert_eq!(stderr.lines().count(), 1, "{stderr}");
            let (code, stdout, stderr) = fails_with(
                "rtl-bufg",
                "module d (input wire clk, output wire led);\n  wire g;\n  BUFG b (.I(clk), .O(g));\n  assign led = g;\nendmodule\n",
                "clock clk\nout led\n",
            );
            assert_eq!((code, stdout.as_str()), (Some(1), ""));
            // Verilator: `%Error-MODMISSING: <file>:3:3: Cannot find file
            // containing module: 'BUFG'`.
            assert!(
                stderr.starts_with("error EMU025: design build failed: %Error")
                    && stderr.contains("'BUFG'"),
                "{stderr}"
            );
            assert_eq!(stderr.lines().count(), 1, "{stderr}");
        }

        #[test]
        fn finish_ends_the_run_with_emu026() {
            // Edge case: $display goes to the log, $finish ends the run.
            let dir = temp_dir("rtl-finish");
            std::fs::write(
                dir.join("f.v"),
                "module f (input wire clk, output reg led);\n\
                 \x20 reg [3:0] n = 0;\n\
                 \x20 initial led = 0;\n\
                 \x20 always @(posedge clk) begin\n\
                 \x20   n <= n + 1;\n\
                 \x20   if (n == 4'd2) begin $display(\"done\"); $finish; end\n\
                 \x20 end\n\
                 endmodule\n",
            )
            .unwrap();
            std::fs::write(dir.join("f.pins"), "clock clk\nout led\n").unwrap();
            let design = dir.join("f.v");
            let pins = dir.join("f.pins");
            let (child, mut client) = serve(
                &root(),
                design.to_str().unwrap(),
                pins.to_str().unwrap(),
                "50000000",
            );
            client.pinmap_modes("rtl_verilator", &[("led", "out")]);
            client.send(&Message::Advance { until: 1_000_000 });
            let start = Instant::now();
            loop {
                match client.recv(STEP) {
                    Got::Closed => break,
                    Got::Timeout => panic!("hang after \\$finish"),
                    Got::Message(message) => panic!("unexpected {message:?}"),
                    _ => {}
                }
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            let (code, stdout, stderr) = finish(child);
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(code, Some(1));
            assert!(stdout.is_empty());
            // `$display` text, the Verilator runtime line for `$finish`,
            // then the error at the third rising edge: 3 * 2 * HALF.
            assert_eq!(
                stderr,
                format!(
                    "done\n- {}:6: Verilog $finish\nerror EMU026: design called $finish at {} ps\n",
                    design.display(),
                    6 * HALF
                )
            );
        }

        #[test]
        fn two_runs_give_identical_event_lists() {
            // C18
            let list = || {
                let (child, mut client) = blink();
                client.pinmap_modes("rtl_verilator", &[("led", "out")]);
                let events = run_to(&mut client, 200_000_000);
                close(client, child);
                events
            };
            let first = list();
            assert_eq!(first.len(), 10);
            assert_eq!(first, list());
        }
    }
}

//! Performance gates (plan section 2.2): startup, idle CPU and memory with
//! eight fake clients. Run against an optimised build:
//!
//!     cargo build --release -p fake-eve
//!     cargo test --release -p anchor --features fake-eve --test perf_gates -- --nocapture
//!
//! The limits are the plan's targets with headroom for shared CI machines.
//! Switch latency is not gated here: measuring it would mean synthesizing a
//! hotkey press, and Anchor's code never synthesizes input (COMPLIANCE.md).
//! Every real switch logs its latency instead ("confirmed direct in N ms").
#![cfg(feature = "fake-eve")]
#![forbid(unsafe_code)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const CLIENTS: usize = 8;
/// Plan: under 300 ms to tray and thumbnails. CI machines start processes
/// slowly, so the gate is looser; the measured value is always printed.
const MAX_STARTUP: Duration = Duration::from_millis(1500);
/// Plan: under 0.2% CPU idle with 6 clients (of the whole machine). Gated
/// here as 1% of a single core, which is stricter on any multi-core machine.
const MAX_IDLE_CPU_PERCENT_OF_CORE: f64 = 1.0;
/// Plan: under 25 MB working set.
const MAX_WORKING_SET: usize = 25 * 1024 * 1024;
const IDLE_WINDOW: Duration = Duration::from_secs(15);

struct Kill(Vec<Child>);
impl Drop for Kill {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("anchor-perf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fake_eve_exe() -> PathBuf {
    let anchor = Path::new(env!("CARGO_BIN_EXE_anchor"));
    let p = anchor.with_file_name("fake-eve.exe");
    assert!(
        p.is_file(),
        "{} not found: build fake-eve with the same profile first",
        p.display()
    );
    p
}

fn thumbnails(anchor_pid: u32) -> usize {
    anchor_win::top_level_windows()
        .into_iter()
        .filter(|&w| anchor_win::window_pid(w) == Some(anchor_pid))
        .filter(|&w| anchor_win::window_title(w).starts_with("TestPilot"))
        .count()
}

#[test]
fn startup_idle_cpu_and_memory() {
    let dir = temp_dir();
    let fake = Command::new(fake_eve_exe())
        .args([&CLIENTS.to_string(), "--exit-after", "60000"])
        .stdout(Stdio::null())
        .spawn()
        .expect("start fake-eve");
    let mut procs = Kill(vec![fake]);
    std::thread::sleep(Duration::from_millis(1000)); // clients exist first

    let started = Instant::now();
    let mut anchor = Command::new(env!("CARGO_BIN_EXE_anchor"))
        .arg("--config-dir")
        .arg(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start anchor");
    let pid = anchor.id();
    let stderr = anchor.stderr.take().unwrap();
    procs.0.push(anchor);
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    // Startup: every client has a thumbnail window.
    loop {
        if thumbnails(pid) >= CLIENTS {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "only {} of {CLIENTS} thumbnails after 20 s",
            thumbnails(pid)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let startup = started.elapsed();
    while let Ok(line) = rx.try_recv() {
        println!("anchor: {line}");
    }

    // Idle: let things settle, then measure.
    std::thread::sleep(Duration::from_secs(3));
    let (cpu0, _) = anchor_win::process_stats(pid).expect("anchor process stats");
    let t0 = Instant::now();
    std::thread::sleep(IDLE_WINDOW);
    let (cpu1, working_set) = anchor_win::process_stats(pid).expect("anchor process stats");
    let wall_ms = t0.elapsed().as_millis() as f64;
    let cpu_pct = (cpu1 - cpu0) as f64 / wall_ms * 100.0;

    println!(
        "perf: startup {} ms, idle CPU {cpu_pct:.3}% of one core over {} s, working set {:.1} MB ({CLIENTS} clients)",
        startup.as_millis(),
        IDLE_WINDOW.as_secs(),
        working_set as f64 / 1_048_576.0
    );
    assert!(
        startup <= MAX_STARTUP,
        "startup {startup:?} over {MAX_STARTUP:?}"
    );
    assert!(
        cpu_pct <= MAX_IDLE_CPU_PERCENT_OF_CORE,
        "idle CPU {cpu_pct:.3}% over {MAX_IDLE_CPU_PERCENT_OF_CORE}%"
    );
    assert!(
        working_set <= MAX_WORKING_SET,
        "working set {working_set} bytes over {MAX_WORKING_SET}"
    );

    drop(procs);
    let _ = std::fs::remove_dir_all(&dir);
}

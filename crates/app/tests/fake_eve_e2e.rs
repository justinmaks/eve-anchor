//! End-to-end: the real anchor.exe (test build) against fake-eve.exe.
//!
//!     cargo build -p fake-eve
//!     cargo test -p anchor --features fake-eve --test fake_eve_e2e
//!
//! Covers detection (startup scan + window events), renames, saved thumbnail
//! placement (F7), settings hot-reload (valid and invalid), and clean
//! removal when the clients close. Uses its own temporary config folder, so
//! it never touches your real settings, and a separate single-instance name,
//! so it runs even while your own Anchor is open.
#![cfg(feature = "fake-eve")]
#![forbid(unsafe_code)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use anchor_config::{LAYOUT_FILE, Layout, SETTINGS_FILE};
use anchor_core::place::Placement;

/// Kills the child processes even if an assertion fails.
struct Kill(Vec<Child>);
impl Drop for Kill {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

struct Log {
    rx: Receiver<String>,
    seen: Vec<String>,
}

impl Log {
    /// Wait until `count` lines (in total) contain `needle`.
    fn expect(&mut self, needle: &str, count: usize, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            if self.seen.iter().filter(|l| l.contains(needle)).count() >= count {
                return;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(line) => {
                    println!("anchor: {line}");
                    self.seen.push(line);
                }
                Err(_) => panic!(
                    "timed out waiting for {count}x {needle:?}; log so far:\n{}",
                    self.seen.join("\n")
                ),
            }
        }
    }
}

fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("anchor-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fake_eve_exe() -> PathBuf {
    let anchor = Path::new(env!("CARGO_BIN_EXE_anchor"));
    let p = anchor.with_file_name("fake-eve.exe");
    assert!(
        p.is_file(),
        "{} not found: run `cargo build -p fake-eve` first",
        p.display()
    );
    p
}

/// Anchor's thumbnail window labelled `label`, if any.
fn thumb_rect(anchor_pid: u32, label: &str) -> Option<anchor_win::Rect> {
    anchor_win::top_level_windows()
        .into_iter()
        .filter(|&w| anchor_win::window_pid(w) == Some(anchor_pid))
        .find(|&w| anchor_win::window_title(w) == label)
        .and_then(anchor_win::window_rect)
}

#[test]
fn anchor_tracks_fake_clients() {
    // Same DPI mode as Anchor, so window rects are compared in physical px.
    anchor_win::enable_per_monitor_dpi_v2();
    let dir = temp_dir();

    // A saved placement for TestPilot2 on the primary monitor.
    let primary = anchor_win::monitors()
        .into_iter()
        .find(|m| m.primary)
        .expect("a primary monitor");
    let mut layout = Layout::default();
    layout.default.thumbs.insert(
        "TestPilot2".into(),
        Placement {
            monitor: primary.name.clone(),
            x: 200,
            y: 200,
            w: 320,
            h: 180,
        },
    );
    std::fs::write(dir.join(LAYOUT_FILE), layout.to_toml()).unwrap();

    let fake = Command::new(fake_eve_exe())
        .args(["2", "--rename-after", "3000", "--exit-after", "14000"])
        .stdout(Stdio::null())
        .spawn()
        .expect("start fake-eve");
    let mut procs = Kill(vec![fake]);
    std::thread::sleep(Duration::from_millis(700)); // windows exist before Anchor's startup scan

    let mut anchor = Command::new(env!("CARGO_BIN_EXE_anchor"))
        .arg("--config-dir")
        .arg(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start anchor");
    let anchor_pid = anchor.id();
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
    let mut log = Log {
        rx,
        seen: Vec::new(),
    };
    let t = Duration::from_secs(10);

    // Detection, first run.
    log.expect("TEST BUILD", 1, t);
    log.expect("created default settings", 1, t);
    log.expect("client added", 2, t);
    log.expect("TestPilot1", 1, t);
    log.expect("TestPilot2", 1, t);
    assert!(dir.join(SETTINGS_FILE).is_file());

    // Saved placement restored (F7).
    let expected = anchor_win::Rect {
        x: primary.bounds.x + 200,
        y: primary.bounds.y + 200,
        w: 320,
        h: 180,
    };
    let deadline = Instant::now() + t;
    loop {
        let got = thumb_rect(anchor_pid, "TestPilot2");
        if got == Some(expected) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "TestPilot2 thumbnail at {got:?}, expected {expected:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    // Rename via window events.
    log.expect("-> SwapPilot1", 1, t);

    // Hot reload: a valid change is applied...
    std::fs::write(
        dir.join(SETTINGS_FILE),
        "schema_version = 1\n\n[general]\nhide_active_thumb = true\n",
    )
    .unwrap();
    log.expect("settings reloaded", 1, t);
    // ...and a broken one is rejected with a clear message.
    std::fs::write(
        dir.join(SETTINGS_FILE),
        "schema_version = 1\n\n[general]\nhide_activ_thumb = true\n",
    )
    .unwrap();
    log.expect("settings NOT applied", 1, t);
    log.expect("hide_activ_thumb", 1, t);

    // Clients closing removes them.
    log.expect("client gone", 2, Duration::from_secs(20));

    // The user's layout file was not rewritten by Anchor (nothing was dragged).
    assert_eq!(
        std::fs::read_to_string(dir.join(LAYOUT_FILE)).unwrap(),
        layout.to_toml()
    );

    drop(procs);
    let _ = std::fs::remove_dir_all(&dir);
}

//! fake-eve: opens N windows titled "EVE - TestPilot1..N".
//!
//! Click a window to step it through a character swap:
//! "EVE - TestPilotN" -> "EVE" (login screen) -> "EVE - SwapPilotN" -> back.
//! Anchor only treats these as clients when built with `--features fake-eve`.
//!
//!     cargo run -p fake-eve -- 4
//!
//! For automated tests (driven by timers, so no input of any kind is sent):
//!     fake-eve 2 --rename-after 1500 --exit-after 8000
//! renames client 1 to "EVE - SwapPilot1" after 1.5 s and closes all
//! windows after 8 s.
#![forbid(unsafe_code)]

use std::collections::HashMap;

use anchor_win::{Frame, Handler, Hwnd, Rect, Rgb, TextArea, WindowKind, WindowMessage};

const COLORS: [Rgb; 6] = [
    Rgb(0x8E, 0x24, 0x24),
    Rgb(0x1F, 0x5F, 0x8B),
    Rgb(0x2E, 0x7D, 0x32),
    Rgb(0x6A, 0x1B, 0x9A),
    Rgb(0xEF, 0x6C, 0x00),
    Rgb(0x00, 0x69, 0x5C),
];

#[derive(Debug)]
struct Client {
    index: usize,
    stage: u8,
}

impl Client {
    fn title(&self) -> String {
        match self.stage {
            0 => format!("EVE - TestPilot{}", self.index),
            1 => "EVE".to_owned(),
            _ => format!("EVE - SwapPilot{}", self.index),
        }
    }
}

const TIMER_RENAME: usize = 1;
const TIMER_EXIT: usize = 2;

#[derive(Debug, Default)]
struct Harness {
    clients: HashMap<Hwnd, Client>,
}

impl Harness {
    fn set_stage(&mut self, hwnd: Hwnd, stage: u8) {
        let Some(c) = self.clients.get_mut(&hwnd) else {
            return;
        };
        c.stage = stage;
        let title = c.title();
        println!("{hwnd:?} renamed to {title:?}");
        anchor_win::set_title(hwnd, &title);
        anchor_win::invalidate(hwnd);
    }
}

impl Handler for Harness {
    fn on_message(&mut self, hwnd: Hwnd, msg: WindowMessage) -> Option<isize> {
        match msg {
            WindowMessage::Paint => {
                let c = self.clients.get(&hwnd)?;
                let title = c.title();
                anchor_win::paint_frame(
                    hwnd,
                    &Frame {
                        border: Rgb(0, 0, 0),
                        border_px: 0,
                        inner: COLORS[(c.index - 1) % COLORS.len()],
                        text: &title,
                        text_color: Rgb(0xFF, 0xFF, 0xFF),
                        font: "Segoe UI",
                        font_px: anchor_win::window_dpi(hwnd) as i32 * 36 / 96,
                        text_area: TextArea::Center,
                    },
                );
                Some(0)
            }
            WindowMessage::LButtonUp { .. } => {
                let stage = (self.clients.get(&hwnd)?.stage + 1) % 3;
                self.set_stage(hwnd, stage);
                Some(0)
            }
            WindowMessage::Timer { id } => {
                anchor_win::kill_timer(hwnd, id);
                match id {
                    TIMER_RENAME => self.set_stage(hwnd, 2),
                    TIMER_EXIT => {
                        let all: Vec<Hwnd> = self.clients.keys().copied().collect();
                        for h in all {
                            anchor_win::destroy_window(h);
                        }
                    }
                    _ => {}
                }
                Some(0)
            }
            WindowMessage::Destroy => {
                self.clients.remove(&hwnd);
                if self.clients.is_empty() {
                    anchor_win::post_quit(0);
                }
                None
            }
            _ => None,
        }
    }
}

const USAGE: &str = "usage: fake-eve [COUNT 1-10] [--rename-after MS] [--exit-after MS]";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn main() {
    let mut n = 3usize;
    let (mut rename_after, mut exit_after) = (None::<u32>, None::<u32>);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut ms = || {
            args.next()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or_else(|| usage())
        };
        match a.as_str() {
            "--rename-after" => rename_after = Some(ms()),
            "--exit-after" => exit_after = Some(ms()),
            _ => match a.parse() {
                Ok(v) if (1..=10).contains(&v) => n = v,
                _ => usage(),
            },
        }
    }
    anchor_win::enable_per_monitor_dpi_v2();
    let mut harness = Harness::default();
    for index in 1..=n {
        let c = Client { index, stage: 0 };
        let i = index as i32;
        let rect = Rect {
            x: 60 + i * 40,
            y: 60 + i * 40,
            w: 960,
            h: 540,
        };
        match anchor_win::create_window(WindowKind::App, &c.title(), rect) {
            Ok(h) => {
                println!("{h:?} {}", c.title());
                harness.clients.insert(h, c);
                anchor_win::show_no_activate(h);
            }
            Err(e) => {
                eprintln!("failed to create window: {e}");
                std::process::exit(1);
            }
        }
    }
    let first = harness
        .clients
        .iter()
        .find(|(_, c)| c.index == 1)
        .map(|(h, _)| *h);
    if let Some(first) = first {
        if let Some(ms) = rename_after {
            anchor_win::set_timer(first, TIMER_RENAME, ms);
        }
        if let Some(ms) = exit_after {
            anchor_win::set_timer(first, TIMER_EXIT, ms);
        }
    }
    anchor_win::install_handler(Box::new(harness));
    std::process::exit(anchor_win::run_message_loop());
}

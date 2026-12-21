//! Wiring. Decision logic lives in anchor-core, file formats in
//! anchor-config, Win32 in anchor-win; this module connects them.

use std::collections::HashMap;
use std::fs;
use std::time::Instant;

use anchor_config::{DEFAULT_PROFILE, DEFAULT_SETTINGS, Layout, Settings, write_atomic};
use anchor_core::geom::{scale, slot_position};
use anchor_core::place::{
    Placement, Zone, resolve, snap_position, snap_size, to_placement, zone_at,
};
use anchor_core::{
    ClientEvent, ClientId, ClientRegistry, ClientTitle, Direction, Hotkey, next_in_cycle,
    parse_title,
};
use anchor_win::{
    AudioSessions, CursorKind, DirWatch, FocusOutcome, Handler, HotkeyRegistration, Hwnd, MenuItem,
    Rect, Thumbnail, TrayEvent, TrayIcon, WinEvent, WinEventHooks, WinEventKind, WindowKind,
    WindowMessage,
};

use crate::log;
use crate::paths::Paths;
use crate::settings_ui::{SettingsOutcome, SettingsWindow};
use crate::thumbs::{self, MAX_SIZE, MIN_SIZE, Thumb, from_core, to_core};

const EVE_PROCESS: &str = "exefile.exe";
#[cfg(feature = "fake-eve")]
const FAKE_EVE_PROCESS: &str = "fake-eve.exe";

const MARGIN: i32 = 12;
const EDGE: i32 = 8;

const TIMER_CONFIRM: usize = 1;
const TIMER_RELOAD: usize = 2;
const CONFIRM_MS: u32 = 1000;
const RELOAD_DEBOUNCE_MS: u32 = 300;
const WATCH_TOKEN: u32 = 1;
const HOTKEY_BASE: i32 = 100;

// Menu command ids.
const CMD_SWITCH: u32 = 1;
const CMD_MINIMIZE: u32 = 2;
const CMD_RESET_POS: u32 = 3;
const CMD_SAVE_CLIENT: u32 = 4;
const CMD_RESTORE_CLIENT: u32 = 5;
const CMD_SET_MAIN_SLOT: u32 = 6;
const CMD_OPEN_SETTINGS: u32 = 10;
const CMD_RELOAD: u32 = 11;
const CMD_OPEN_LOGS: u32 = 12;
const CMD_EDIT_FILE: u32 = 13;
const CMD_SAVE_ALL_CLIENTS: u32 = 20;
const CMD_RESTORE_ALL_CLIENTS: u32 = 21;
const CMD_EXIT: u32 = 99;
const CMD_PROFILE_BASE: u32 = 500;
const CMD_CLIENT_BASE: u32 = 1000;

fn is_eve_process(name: &str) -> bool {
    #[cfg(feature = "fake-eve")]
    if name.eq_ignore_ascii_case(FAKE_EVE_PROCESS) {
        return true;
    }
    name.eq_ignore_ascii_case(EVE_PROCESS)
}

/// Process check first, title second (plan 3.3): a title alone proves nothing.
fn is_eve_window(h: Hwnd) -> bool {
    anchor_win::is_top_level_app_window(h)
        && anchor_win::window_pid(h)
            .and_then(anchor_win::process_image_name)
            .is_some_and(|n| is_eve_process(&n))
}

fn label(title: &ClientTitle) -> &str {
    title.character().unwrap_or("(login screen)")
}

fn h(id: ClientId) -> Hwnd {
    Hwnd(id.0)
}

/// Next client after `current` in `ids`, wrapping around (or the first one
/// if `current` is not in the list).
fn step_ids(ids: &[ClientId], current: Option<ClientId>, dir: Direction) -> Option<ClientId> {
    if ids.is_empty() {
        return None;
    }
    let n = ids.len();
    let i = match current.and_then(|c| ids.iter().position(|&x| x == c)) {
        None => return Some(ids[0]),
        Some(i) => i,
    };
    Some(match dir {
        Direction::Forward => ids[(i + 1) % n],
        Direction::Back => ids[(i + n - 1) % n],
    })
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// `--list`: print EVE clients and exit.
pub fn print_clients() {
    let mut found = 0;
    for w in anchor_win::top_level_windows() {
        let title = anchor_win::window_title(w);
        if let Some(parsed) = parse_title(&title)
            && is_eve_window(w)
        {
            found += 1;
            println!("{w:?}  {}", label(&parsed));
        }
    }
    if found == 0 {
        println!("No EVE clients found. (Is EVE running in windowed or fixed-window mode?)");
    }
}

#[derive(Debug, Clone)]
enum Action {
    Focus(String),
    Cycle {
        group: String,
        dir: Direction,
    },
    /// Switch to this profile, or back to Default if it is already active.
    Profile(String),
}

#[derive(Debug)]
struct PendingSwitch {
    target: ClientId,
    started: Instant,
    via: &'static str,
    fallback: bool,
}

#[derive(Debug)]
struct Drag {
    host: Hwnd,
    zone: Zone,
    cursor0: (i32, i32),
    rect0: Rect,
    moved: bool,
}

/// F10: the enlarged preview shown while hovering a thumbnail.
#[derive(Debug)]
struct Zoom {
    over: Hwnd,
    window: Hwnd,
    _dwm: Thumbnail,
}

impl Drop for Zoom {
    fn drop(&mut self) {
        // The DWM thumbnail field is dropped after this, which is harmless:
        // unregistering a thumbnail of a destroyed window is a no-op.
        anchor_win::destroy_window(self.window);
    }
}

#[derive(Debug)]
pub struct App {
    main: Hwnd,
    paths: Paths,
    settings: Settings,
    /// Text of the settings file as last read, to ignore no-op change events.
    settings_text: Option<String>,
    layout: Layout,
    /// Active profile; `None` = Default.
    profile: Option<String>,
    registry: ClientRegistry,
    thumbs: HashMap<ClientId, Thumb>,
    host_to_client: HashMap<Hwnd, ClientId>,
    drag: Option<Drag>,
    zoom: Option<Zoom>,
    /// Thumbnail whose hover/leave we are tracking.
    tracking: Option<Hwnd>,
    slots_used: usize,
    hotkeys: Vec<HotkeyRegistration>,
    actions: HashMap<i32, Action>,
    hotkey_failures: Vec<String>,
    tray: Option<TrayIcon>,
    settings_window: Option<SettingsWindow>,
    pending: Option<PendingSwitch>,
    /// An EVE client (or Anchor itself) is the foreground window.
    eve_in_front: bool,
    monitors: Vec<anchor_core::place::Monitor>,
    /// F20: Windows audio sessions; `None` if the audio API is unavailable.
    audio: Option<AudioSessions>,
    /// Anchor has changed an EVE client's mixer volume (so it restores them).
    audio_touched: bool,
    _watch: Option<DirWatch>,
    _hooks: WinEventHooks,
}

fn load_layout(paths: &Paths) -> Layout {
    let Ok(text) = fs::read_to_string(&paths.layout) else {
        return Layout::default();
    };
    match Layout::parse(&text) {
        Ok(l) => l,
        Err(e) => {
            // Keep the user's data: set the broken file aside, never delete it.
            let aside = paths.layout.with_extension("toml.broken");
            let _ = fs::rename(&paths.layout, &aside);
            log!(
                "layout.toml could not be read and was moved to {}:\n{e}",
                aside.display()
            );
            Layout::default()
        }
    }
}

impl App {
    pub fn start(paths: Paths, open_settings: bool) -> Result<Self, String> {
        fs::create_dir_all(&paths.dir)
            .map_err(|e| format!("cannot create {}: {e}", paths.dir.display()))?;
        let first_run = !paths.settings.exists();
        if first_run {
            write_atomic(&paths.settings, DEFAULT_SETTINGS)
                .map_err(|e| format!("cannot write {}: {e}", paths.settings.display()))?;
            log!("created default settings at {}", paths.settings.display());
        }
        let text = fs::read_to_string(&paths.settings).ok();
        let (settings, settings_error) = match text.as_deref().map(Settings::parse) {
            Some(Ok(s)) => (s, None),
            Some(Err(e)) => {
                log!("settings NOT applied, using defaults until fixed:\n{e}");
                (Settings::default(), Some(e))
            }
            None => (Settings::default(), None),
        };
        let layout = load_layout(&paths);

        let main = anchor_win::create_window(WindowKind::Hidden, "Anchor", Rect::default())
            .map_err(|e| format!("main window: {e}"))?;
        let hooks = WinEventHooks::install().map_err(|e| format!("window event hooks: {e}"))?;
        let tray = TrayIcon::add(main, "Anchor")
            .map_err(|e| log!("tray icon unavailable: {e}"))
            .ok();
        let watch = DirWatch::new(&paths.dir, WATCH_TOKEN)
            .map_err(|e| log!("settings hot-reload unavailable: {e}"))
            .ok();

        let mut app = App {
            main,
            paths,
            settings,
            settings_text: text,
            layout,
            profile: None,
            registry: ClientRegistry::new(),
            thumbs: HashMap::new(),
            host_to_client: HashMap::new(),
            drag: None,
            zoom: None,
            tracking: None,
            slots_used: 0,
            hotkeys: Vec::new(),
            actions: HashMap::new(),
            hotkey_failures: Vec::new(),
            tray,
            settings_window: None,
            pending: None,
            eve_in_front: false,
            monitors: thumbs::monitors(),
            audio: AudioSessions::new()
                .map_err(|e| log!("background audio control unavailable: {e}"))
                .ok(),
            audio_touched: false,
            _watch: watch,
            _hooks: hooks,
        };
        app.profile = app.valid_profile(app.layout.active_profile.clone());
        if let Some(p) = &app.profile {
            log!("profile: {p}");
        }
        app.register_hotkeys();

        // One full scan at startup, then purely event driven.
        for w in anchor_win::top_level_windows() {
            app.check_window(w);
        }
        app.on_foreground(anchor_win::foreground_window());
        app.update_tip();
        log!("tracking {} EVE client(s)", app.registry.len());

        if let Some(e) = settings_error {
            app.notify_settings_error(&e);
        } else if first_run {
            app.notify(
                "Anchor is running",
                "Find it in the notification area. Right-click the icon for settings.",
                false,
            );
        }
        app.notify_hotkey_failures();
        if open_settings {
            app.open_settings();
        }
        Ok(app)
    }

    // ----- notifications -------------------------------------------------

    fn notify(&self, title: &str, text: &str, warning: bool) {
        if let Some(t) = &self.tray {
            t.notify(title, text, warning);
        }
    }

    fn notify_settings_error(&self, e: &anchor_config::Errors) {
        let first = e.0.first().map(ToString::to_string).unwrap_or_default();
        let more = if e.0.len() > 1 {
            format!(" (+{} more, see log)", e.0.len() - 1)
        } else {
            String::new()
        };
        self.notify("Settings not applied", &format!("{first}{more}"), true);
    }

    fn notify_hotkey_failures(&self) {
        if !self.hotkey_failures.is_empty() {
            self.notify(
                "Some hotkeys are taken",
                &format!(
                    "Used by another program: {}",
                    self.hotkey_failures.join(", ")
                ),
                true,
            );
        }
    }

    fn update_tip(&mut self) {
        let n = self.registry.len();
        let mut tip = format!("Anchor: {n} EVE client{}", plural(n));
        if let Some(p) = &self.profile {
            tip.push_str(&format!(" | profile {p}"));
        }
        if let Some(t) = &mut self.tray {
            t.set_tip(&tip);
        }
    }

    // ----- settings ------------------------------------------------------

    /// A profile name that exists in the settings (canonical spelling), or
    /// `None` for Default.
    fn valid_profile(&self, p: Option<String>) -> Option<String> {
        let p = p?;
        match self.settings.profile(&p) {
            Some(found) => Some(found.name.clone()),
            None => {
                if !p.eq_ignore_ascii_case(DEFAULT_PROFILE) {
                    log!("profile {p:?} no longer exists; using Default");
                }
                None
            }
        }
    }

    /// (Re-)register every hotkey from the settings and the active profile.
    /// Failures (combination owned by another program) are kept for the
    /// notification and the settings window.
    fn register_hotkeys(&mut self) {
        self.hotkeys.clear(); // unregisters the old set (Drop)
        self.actions.clear();
        let mut wanted: Vec<(Hotkey, Action, String)> = Vec::new();
        for c in &self.settings.characters {
            if let Some(hk) = c.hotkey {
                wanted.push((
                    hk,
                    Action::Focus(c.name.clone()),
                    format!("switch to {}", c.name),
                ));
            }
        }
        let profile = self.profile.as_deref();
        for g in &self.settings.groups {
            if !self.settings.group_active(profile, &g.name) {
                continue;
            }
            for (hk, dir, what) in [
                (g.next, Direction::Forward, "next"),
                (g.prev, Direction::Back, "previous"),
            ] {
                if let Some(hk) = hk {
                    let action = Action::Cycle {
                        group: g.name.clone(),
                        dir,
                    };
                    wanted.push((hk, action, format!("{what} in {}", g.name)));
                }
            }
        }
        for p in &self.settings.profiles {
            if let Some(hk) = p.hotkey {
                wanted.push((
                    hk,
                    Action::Profile(p.name.clone()),
                    format!("profile {}", p.name),
                ));
            }
        }
        let mut failures = Vec::new();
        for (i, (hk, action, what)) in wanted.into_iter().enumerate() {
            let id = HOTKEY_BASE + i as i32;
            match HotkeyRegistration::register(self.main, id, hk.modifiers.0, hk.vk) {
                Ok(r) => {
                    log!("hotkey {hk}: {what}");
                    self.hotkeys.push(r);
                    self.actions.insert(id, action);
                }
                Err(e) => {
                    log!(
                        "hotkey {hk} ({what}) NOT registered, already used by another program: {e}"
                    );
                    failures.push(format!("{hk} ({what})"));
                }
            }
        }
        if self.actions.is_empty() && failures.is_empty() {
            log!("no hotkeys configured; click thumbnails to switch");
        }
        self.hotkey_failures = failures;
    }

    /// Use new settings (from the file or the settings window).
    fn apply_settings(&mut self, s: Settings) {
        self.settings = s;
        self.profile = self.valid_profile(self.profile.clone());
        self.register_hotkeys();
        self.hide_zoom();
        self.refresh_visibility();
        self.invalidate_all();
        self.update_tip();
        self.apply_audio();
        log!("settings applied");
        self.notify_hotkey_failures();
    }

    fn reload_settings(&mut self) {
        let text = match fs::read_to_string(&self.paths.settings) {
            Ok(t) => t,
            Err(e) => {
                log!("settings file unreadable ({e}); keeping current settings");
                return;
            }
        };
        if self.settings_text.as_deref() == Some(text.as_str()) {
            return; // our own write, or a save without changes
        }
        self.settings_text = Some(text.clone());
        match Settings::parse(&text) {
            Ok(s) => {
                log!("settings reloaded");
                self.apply_settings(s);
            }
            Err(e) => {
                log!("settings NOT applied, keeping previous settings:\n{e}");
                self.notify_settings_error(&e);
            }
        }
    }

    fn save_layout(&mut self) {
        self.layout.active_profile = self.profile.clone();
        if let Err(e) = write_atomic(&self.paths.layout, &self.layout.to_toml()) {
            log!("could not save layout: {e}");
        }
    }

    // ----- profiles (F12) -------------------------------------------------

    fn profile_label(&self) -> &str {
        self.profile.as_deref().unwrap_or(DEFAULT_PROFILE)
    }

    fn switch_profile(&mut self, to: Option<String>) {
        let to = self.valid_profile(to);
        if to == self.profile {
            return;
        }
        self.profile = to;
        log!("profile: {}", self.profile_label());
        self.save_layout();
        self.register_hotkeys();
        // Thumbnails go to this profile's positions (or the Default ones).
        self.place_all_thumbs();
        // Client windows go to this profile's saved positions, if it has any.
        let moved = self.restore_all_clients(false);
        self.update_tip();
        let detail = if moved > 0 {
            format!("{moved} client window{} moved", plural(moved))
        } else {
            "Thumbnail layout and hotkeys switched".to_owned()
        };
        self.notify(
            &format!("Profile: {}", self.profile_label()),
            &detail,
            false,
        );
        self.notify_hotkey_failures();
    }

    fn place_all_thumbs(&mut self) {
        let profile = self.profile.as_deref();
        for (id, t) in &mut self.thumbs {
            if let Some(name) = self.registry.title(*id).and_then(ClientTitle::character)
                && let Some(p) = self.layout.thumb(profile, name)
            {
                let (r, fallback) = resolve(p, &self.monitors);
                anchor_win::set_window_rect(t.host, from_core(r));
                t.fallback = fallback;
                anchor_win::invalidate(t.host);
            }
        }
    }

    // ----- client window layouts (F11) ------------------------------------

    /// Where `name`'s client window belongs: anchor.toml `client_rect` first,
    /// then this profile's saved position, then the Default profile's.
    fn client_target(&self, name: &str, include_default: bool) -> Option<Placement> {
        if let Some(r) = self
            .settings
            .character(name)
            .and_then(|c| c.client_rect.clone())
        {
            return Some(r);
        }
        let profile = self.profile.as_deref();
        let own = self.layout.get(profile).and_then(|l| l.clients.get(name));
        let fallback = if include_default || profile.is_none() {
            self.layout.default.clients.get(name)
        } else {
            None
        };
        own.or(fallback).cloned()
    }

    /// Move one client to its saved window position. Returns whether it moved.
    fn restore_client(&self, id: ClientId, include_default: bool) -> bool {
        let Some(name) = self.registry.title(id).and_then(ClientTitle::character) else {
            return false;
        };
        let Some(target) = self.client_target(name, include_default) else {
            return false;
        };
        if anchor_win::is_iconic(h(id)) {
            // Applied when the client is next restored (switch_to).
            return false;
        }
        let (r, fallback) = resolve(&target, &self.monitors);
        anchor_win::place_client_window(h(id), from_core(r));
        if fallback {
            log!(
                "{name}: saved monitor {} not found, placed on the primary monitor",
                target.monitor
            );
        }
        true
    }

    fn restore_all_clients(&self, include_default: bool) -> usize {
        self.registry
            .ids()
            .into_iter()
            .filter(|&id| self.restore_client(id, include_default))
            .count()
    }

    /// Remember where a client window is now. Returns the character name.
    fn save_client(&mut self, id: ClientId) -> Result<String, String> {
        let name = self
            .registry
            .title(id)
            .and_then(ClientTitle::character)
            .ok_or("a client on the login screen")?
            .to_owned();
        if anchor_win::is_iconic(h(id)) {
            return Err(format!("{name} is minimized; restore it first"));
        }
        let r = anchor_win::window_rect(h(id)).ok_or("window is gone")?;
        let p = to_placement(to_core(r), &self.monitors);
        log!(
            "saved window position of {name} ({}): {} {},{} {}x{}",
            self.profile_label(),
            p.monitor,
            p.x,
            p.y,
            p.w,
            p.h
        );
        let profile = self.profile.clone();
        self.layout
            .get_mut(profile.as_deref())
            .clients
            .insert(name.clone(), p);
        Ok(name)
    }

    fn save_all_clients(&mut self) {
        let mut saved = Vec::new();
        let mut skipped = Vec::new();
        for id in self.registry.ids() {
            match self.save_client(id) {
                Ok(n) => saved.push(n),
                Err(e) => skipped.push(e),
            }
        }
        self.save_layout();
        let mut text = format!(
            "Saved {} window position{} for profile {}.",
            saved.len(),
            plural(saved.len()),
            self.profile_label()
        );
        if !skipped.is_empty() {
            text.push_str(&format!(" Skipped: {}", skipped.join("; ")));
        }
        self.notify("Window positions saved", &text, !skipped.is_empty());
    }

    /// F19: remember where this client window is as the main slot of the
    /// active profile.
    fn set_main_slot(&mut self, id: ClientId) {
        if anchor_win::is_iconic(h(id)) {
            self.notify(
                "Main slot not set",
                "That client is minimized; restore it first.",
                true,
            );
            return;
        }
        let Some(r) = anchor_win::window_rect(h(id)) else {
            return;
        };
        let p = to_placement(to_core(r), &self.monitors);
        log!(
            "main slot ({}): {} {},{} {}x{}",
            self.profile_label(),
            p.monitor,
            p.x,
            p.y,
            p.w,
            p.h
        );
        let profile = self.profile.clone();
        self.layout.get_mut(profile.as_deref()).main_slot = Some(p);
        self.save_layout();
        let hint = if self.settings.general.main_slot {
            "The client you switch to will be moved here."
        } else {
            "Turn on main-slot mode in Settings (General) to use it."
        };
        self.notify(
            &format!("Main slot set (profile {})", self.profile_label()),
            hint,
            false,
        );
    }

    // ----- clients and thumbnails ---------------------------------------

    /// Re-evaluate one top-level window after a create/show/rename event.
    fn check_window(&mut self, w: Hwnd) {
        let id = ClientId(w.0);
        let title = anchor_win::window_title(w);
        if !self.registry.contains(id) {
            // Cheap title test first so unrelated renames cost almost nothing.
            if parse_title(&title).is_none() || !is_eve_window(w) {
                return;
            }
        }
        if let Some(ev) = self.registry.observe(id, &title) {
            self.apply(ev);
        }
    }

    fn apply(&mut self, ev: ClientEvent) {
        match ev {
            ClientEvent::Added { id, title } => {
                log!("client added   {:?} {}", h(id), label(&title));
                self.add_thumb(id, &title);
                if self.settings.general.restore_layout_on_login {
                    self.restore_client(id, true);
                }
                self.update_tip();
                self.apply_audio();
            }
            ClientEvent::Renamed { id, from, to } => {
                log!(
                    "client renamed {:?} {} -> {}",
                    h(id),
                    label(&from),
                    label(&to)
                );
                if let Some(t) = self.thumbs.get(&id) {
                    anchor_win::set_title(t.host, label(&to));
                }
                // A client that logs in another character moves to that
                // character's saved thumbnail position.
                if let Some(name) = to.character()
                    && let Some(p) = self.layout.thumb(self.profile.as_deref(), name)
                    && let Some(t) = self.thumbs.get_mut(&id)
                {
                    let (r, fallback) = resolve(p, &self.monitors);
                    anchor_win::set_window_rect(t.host, from_core(r));
                    t.fallback = fallback;
                }
                if to.character().is_some() && self.settings.general.restore_layout_on_login {
                    self.restore_client(id, true);
                }
                if let Some(t) = self.thumbs.get(&id) {
                    anchor_win::invalidate(t.host);
                }
                // A client usually opens its audio session around login.
                self.apply_audio();
            }
            ClientEvent::Gone { id } => {
                log!("client gone    {:?}", h(id));
                if self.pending.as_ref().is_some_and(|p| p.target == id) {
                    self.pending = None;
                }
                if let Some(t) = self.thumbs.remove(&id) {
                    self.host_to_client.remove(&t.host);
                    if self.drag.as_ref().is_some_and(|d| d.host == t.host) {
                        self.drag = None;
                        anchor_win::release_capture();
                    }
                    if self.zoom.as_ref().is_some_and(|z| z.over == t.host) {
                        self.zoom = None;
                    }
                    if self.tracking == Some(t.host) {
                        self.tracking = None;
                    }
                    let host = t.host;
                    drop(t.dwm); // unregister before the host window goes
                    anchor_win::destroy_window(host);
                }
                self.update_tip();
            }
            ClientEvent::ForegroundChanged { from, to } => {
                if let Some(to) = to
                    && let Some(title) = self.registry.title(to)
                {
                    log!("active client: {}", label(title));
                }
                for id in [from, to].into_iter().flatten() {
                    if let Some(t) = self.thumbs.get(&id) {
                        anchor_win::invalidate(t.host);
                    }
                }
                self.apply_audio();
            }
        }
    }

    // ----- background audio (F20) ----------------------------------------

    /// Mixer volume: full for the active EVE client, `background_volume`
    /// for the others. At 100 Anchor leaves audio alone (and puts back what
    /// it changed). Only EVE clients' sessions are touched.
    fn apply_audio(&mut self) {
        let Some(audio) = &self.audio else { return };
        let pct = self.settings.audio.background_volume;
        if pct >= 100 && !self.audio_touched {
            return;
        }
        let active = self
            .registry
            .foreground()
            .and_then(|id| anchor_win::window_pid(h(id)));
        let eve: Vec<u32> = self
            .registry
            .ids()
            .into_iter()
            .filter_map(|id| anchor_win::window_pid(h(id)))
            .collect();
        let background = f32::from(pct) / 100.0;
        for s in audio.sessions() {
            if !eve.contains(&s.pid()) {
                continue;
            }
            let want = if pct >= 100 || Some(s.pid()) == active {
                1.0
            } else {
                background
            };
            if s.volume().is_none_or(|v| (v - want).abs() > 0.005) && !s.set_volume(want) {
                log!("could not set the volume of EVE process {}", s.pid());
            }
        }
        self.audio_touched = pct < 100;
    }

    /// Put every EVE client back to full mixer volume (on exit).
    fn restore_audio(&mut self) {
        if self.audio_touched {
            self.settings.audio.background_volume = 100;
            self.apply_audio();
        }
    }

    fn default_rect(&mut self) -> Rect {
        let dpi = anchor_win::system_dpi();
        let (w, h) = self.settings.thumbnails.default_size;
        let size = (scale(w, dpi), scale(h, dpi));
        let area = anchor_win::work_area();
        let (x, y) = slot_position(self.slots_used, size, scale(MARGIN, dpi), area.w);
        self.slots_used += 1;
        Rect {
            x: area.x + x,
            y: area.y + y,
            w: size.0,
            h: size.1,
        }
    }

    fn add_thumb(&mut self, id: ClientId, title: &ClientTitle) {
        let saved = title
            .character()
            .and_then(|n| self.layout.thumb(self.profile.as_deref(), n));
        let (rect, fallback) = match saved {
            Some(p) => {
                let (r, fb) = resolve(p, &self.monitors);
                (from_core(r), fb)
            }
            None => (self.default_rect(), false),
        };
        let host = match anchor_win::create_window(WindowKind::Thumbnail, label(title), rect) {
            Ok(w) => w,
            Err(e) => {
                log!("could not create thumbnail window: {e}");
                return;
            }
        };
        let dwm = match Thumbnail::register(host, h(id)) {
            Ok(t) => t,
            Err(e) => {
                log!("could not register DWM thumbnail for {:?}: {e}", h(id));
                anchor_win::destroy_window(host);
                return;
            }
        };
        self.host_to_client.insert(host, id);
        self.thumbs.insert(
            id,
            Thumb {
                host,
                dwm,
                fallback,
                shown: false,
            },
        );
        self.refresh_visibility();
        anchor_win::invalidate(host);
    }

    /// F9: which thumbnails should be visible right now.
    fn should_show(&self, id: ClientId) -> bool {
        let g = &self.settings.general;
        let dragging = self
            .drag
            .as_ref()
            .is_some_and(|d| self.host_to_client.get(&d.host) == Some(&id));
        if dragging {
            return true;
        }
        if g.hide_when_eve_not_focused && !self.eve_in_front {
            return false;
        }
        !(g.hide_active_thumb && self.registry.foreground() == Some(id))
    }

    fn refresh_visibility(&mut self) {
        let ids: Vec<ClientId> = self.thumbs.keys().copied().collect();
        for id in ids {
            let show = self.should_show(id);
            let Some(t) = self.thumbs.get_mut(&id) else {
                continue;
            };
            if t.shown == show {
                continue;
            }
            t.shown = show;
            let host = t.host;
            if show {
                anchor_win::show_no_activate(host);
                anchor_win::invalidate(host);
            } else {
                anchor_win::hide_window(host);
                if self.zoom.as_ref().is_some_and(|z| z.over == host) {
                    self.hide_zoom();
                }
            }
        }
    }

    fn invalidate_all(&self) {
        for t in self.thumbs.values() {
            anchor_win::invalidate(t.host);
        }
    }

    fn on_foreground(&mut self, fg: Hwnd) {
        let id = ClientId(fg.0);
        self.eve_in_front = self.registry.contains(id)
            || anchor_win::window_pid(fg) == Some(anchor_win::current_process_id());
        if let Some(e) = self.registry.set_foreground(id) {
            self.apply(e);
        }
        if let Some(p) = &self.pending
            && p.target == id
        {
            let ms = p.started.elapsed().as_secs_f64() * 1000.0;
            let name = self.registry.title(id).map(label).unwrap_or("?");
            let how = if p.fallback { "via fallback" } else { "direct" };
            log!(
                "switch via {} -> {name}: confirmed {how} in {ms:.1} ms",
                p.via
            );
            self.pending = None;
            anchor_win::kill_timer(self.main, TIMER_CONFIRM);
        }
        self.refresh_visibility();
    }

    fn on_display_change(&mut self) {
        self.monitors = thumbs::monitors();
        log!("displays changed: {} monitor(s)", self.monitors.len());
        self.hide_zoom();
        self.place_all_thumbs();
    }

    // ----- zoom on hover (F10) -------------------------------------------

    fn hide_zoom(&mut self) {
        self.zoom = None;
    }

    fn show_zoom(&mut self, host: Hwnd) {
        let factor = self.settings.thumbnails.zoom_on_hover;
        if factor <= 0.0 || self.drag.is_some() {
            return;
        }
        let Some(&id) = self.host_to_client.get(&host) else {
            return;
        };
        let Some(r) = anchor_win::window_rect(host) else {
            return;
        };
        let (sw, sh) = anchor_win::client_size(h(id)).unwrap_or((16, 9));
        if sw <= 0 || sh <= 0 {
            return;
        }
        // Whole client at `factor` times the thumbnail width, keeping the
        // client's aspect ratio, centred on the thumbnail and kept on screen.
        let area = anchor_win::work_area_for(r);
        let mut w = (f64::from(r.w) * factor) as i32;
        let mut hh = (i64::from(w) * i64::from(sh) / i64::from(sw)) as i32;
        if w > area.w || hh > area.h {
            let k = (f64::from(area.w) / f64::from(w)).min(f64::from(area.h) / f64::from(hh));
            w = (f64::from(w) * k) as i32;
            hh = (f64::from(hh) * k) as i32;
        }
        let x = (r.x + r.w / 2 - w / 2).clamp(area.x, area.x + area.w - w);
        let y = (r.y + r.h / 2 - hh / 2).clamp(area.y, area.y + area.h - hh);
        let rect = Rect { x, y, w, h: hh };
        self.hide_zoom();
        let Ok(window) = anchor_win::create_window(WindowKind::Zoom, "Anchor zoom", rect) else {
            return;
        };
        let Ok(dwm) = Thumbnail::register(window, h(id)) else {
            anchor_win::destroy_window(window);
            return;
        };
        let _ = dwm.show(Rect {
            x: 0,
            y: 0,
            w,
            h: hh,
        });
        anchor_win::show_no_activate(window);
        self.zoom = Some(Zoom {
            over: host,
            window,
            _dwm: dwm,
        });
    }

    // ----- switching -----------------------------------------------------

    /// Switch to a client in response to the user's own click or hotkey.
    fn switch_to(&mut self, id: ClientId, via: &'static str) {
        let started = Instant::now();
        let target = h(id);
        let restore = self.settings.general.restore_minimized;
        let was_minimized = anchor_win::is_iconic(target);
        let outcome = anchor_win::focus_window(target, restore);
        let name = self.registry.title(id).map(label).unwrap_or("?").to_owned();

        // F22/F11: put a restored client at its saved window position.
        if was_minimized
            && restore
            && let Some(rect) = self.client_target(&name, true)
        {
            let (r, fallback) = resolve(&rect, &self.monitors);
            anchor_win::place_client_window(target, from_core(r));
            if fallback {
                log!(
                    "{name}: saved monitor {} not found, restored on the primary monitor",
                    rect.monitor
                );
            }
        }

        // F19: the client you switch to goes into the main slot.
        if self.settings.general.main_slot && outcome != FocusOutcome::Refused {
            match self.layout.main_slot(self.profile.as_deref()) {
                Some(slot) => {
                    let (r, _) = resolve(slot, &self.monitors);
                    let r = from_core(r);
                    if anchor_win::window_rect(target) != Some(r) {
                        anchor_win::place_client_window(target, r);
                    }
                }
                None => log!(
                    "main slot is on but not set yet: right-click a thumbnail, \"Use this window as the main slot\""
                ),
            }
        }

        // F13: the other clients are minimized (they stop rendering).
        if self.settings.general.minimize_inactive && outcome != FocusOutcome::Refused {
            for other in self.registry.ids() {
                if other != id && !anchor_win::is_iconic(h(other)) {
                    anchor_win::minimize_window(h(other));
                }
            }
        }

        match outcome {
            FocusOutcome::AlreadyForeground => log!("switch via {via} -> {name}: already in front"),
            FocusOutcome::Refused => {
                log!("switch via {via} -> {name}: FAILED (Windows refused the foreground change)")
            }
            FocusOutcome::Requested | FocusOutcome::RequestedViaFallback => {
                self.pending = Some(PendingSwitch {
                    target: id,
                    started,
                    via,
                    fallback: outcome == FocusOutcome::RequestedViaFallback,
                });
                anchor_win::set_timer(self.main, TIMER_CONFIRM, CONFIRM_MS);
            }
        }
    }

    fn run_action(&mut self, action: Action) {
        match action {
            Action::Focus(name) => match self.registry.by_character(&name) {
                Some(id) => self.switch_to(id, "hotkey"),
                None => log!("hotkey for {name}: not logged in"),
            },
            Action::Cycle { group, dir } => {
                let Some(g) = self.settings.groups.iter().find(|g| g.name == group) else {
                    return;
                };
                // Empty members = every client in detection order; clients
                // at the login screen only if F15's skip is off.
                if g.members.is_empty() && !self.settings.general.cycle_skip_logged_out {
                    let ids = self.registry.ids();
                    let next = step_ids(&ids, self.registry.foreground(), dir);
                    match next {
                        Some(id) => self.switch_to(id, "cycle"),
                        None => log!("cycle {group}: no client is running"),
                    }
                    return;
                }
                let order: Vec<String> = if g.members.is_empty() {
                    self.registry
                        .ids()
                        .into_iter()
                        .filter_map(|id| self.registry.title(id)?.character().map(str::to_owned))
                        .collect()
                } else {
                    g.members.clone()
                };
                let current = self
                    .registry
                    .foreground()
                    .and_then(|id| self.registry.title(id)?.character().map(str::to_owned));
                let next = next_in_cycle(&order, current.as_ref(), dir, |n| {
                    self.registry.by_character(n).is_some()
                });
                match next.and_then(|n| self.registry.by_character(&n)) {
                    Some(id) => self.switch_to(id, "cycle"),
                    None => log!("cycle {group}: no member is logged in"),
                }
            }
            Action::Profile(name) => {
                let back_to_default = self
                    .profile
                    .as_deref()
                    .is_some_and(|p| p.eq_ignore_ascii_case(&name));
                self.switch_profile((!back_to_default).then_some(name));
            }
        }
    }

    // ----- mouse: drag, resize, menus ------------------------------------

    fn zone_under_cursor(&self, host: Hwnd) -> Zone {
        let Some(r) = anchor_win::window_rect(host) else {
            return Zone::Move;
        };
        let (cx, cy) = anchor_win::cursor_pos();
        let edge = scale(EDGE, anchor_win::window_dpi(host));
        zone_at(cx - r.x, cy - r.y, r.w, r.h, edge)
    }

    fn drag_to_cursor(&mut self) {
        let Some(d) = self.drag.as_mut() else { return };
        let (cx, cy) = anchor_win::cursor_pos();
        let (dx, dy) = (cx - d.cursor0.0, cy - d.cursor0.1);
        if !d.moved && dx.abs().max(dy.abs()) < anchor_win::drag_threshold() {
            return;
        }
        d.moved = true;
        let t = &self.settings.thumbnails;
        let host = d.host;
        match d.zone {
            Zone::Move => {
                let moving = to_core(Rect {
                    x: d.rect0.x + dx,
                    y: d.rect0.y + dy,
                    ..d.rect0
                });
                let others: Vec<_> = self
                    .thumbs
                    .values()
                    .filter(|o| o.host != host && o.shown)
                    .filter_map(|o| anchor_win::window_rect(o.host).map(to_core))
                    .collect();
                let (x, y) = snap_position(moving, &others, t.snap_grid, t.snap_distance);
                anchor_win::move_window(host, x, y);
            }
            zone => {
                let (mut w, mut hh) = (d.rect0.w, d.rect0.h);
                if matches!(zone, Zone::ResizeRight | Zone::ResizeCorner) {
                    w += dx;
                }
                if matches!(zone, Zone::ResizeBottom | Zone::ResizeCorner) {
                    hh += dy;
                }
                let (w, hh) = snap_size(w, hh, t.snap_grid, MIN_SIZE, MAX_SIZE);
                anchor_win::set_window_rect(
                    host,
                    Rect {
                        w,
                        h: hh,
                        ..d.rect0
                    },
                );
                anchor_win::invalidate(host);
            }
        }
    }

    fn end_drag(&mut self, host: Hwnd) {
        let Some(d) = self.drag.take().filter(|d| d.host == host) else {
            return;
        };
        anchor_win::release_capture();
        let Some(&id) = self.host_to_client.get(&host) else {
            return;
        };
        if !d.moved {
            self.switch_to(id, "click");
            return;
        }
        // F7: remember where this character's thumbnail lives (per profile).
        if let Some(name) = self
            .registry
            .title(id)
            .and_then(ClientTitle::character)
            .map(str::to_owned)
            && let Some(r) = anchor_win::window_rect(host)
        {
            let profile = self.profile.clone();
            self.layout
                .get_mut(profile.as_deref())
                .thumbs
                .insert(name, to_placement(to_core(r), &self.monitors));
            self.save_layout();
            if let Some(t) = self.thumbs.get_mut(&id) {
                t.fallback = false;
            }
        }
        self.refresh_visibility();
    }

    fn thumb_menu(&mut self, host: Hwnd) {
        let Some(&id) = self.host_to_client.get(&host) else {
            return;
        };
        self.hide_zoom();
        let title = self.registry.title(id).cloned();
        let name = title.as_ref().map(label).unwrap_or("?").to_owned();
        let character = title
            .as_ref()
            .and_then(ClientTitle::character)
            .map(str::to_owned);
        let profile = self.profile.clone();
        let saved_thumb = character.as_deref().is_some_and(|n| {
            self.layout
                .get(profile.as_deref())
                .is_some_and(|l| l.thumbs.contains_key(n))
        });
        let has_client_pos = character
            .as_deref()
            .is_some_and(|n| self.client_target(n, true).is_some());
        let mut items = vec![
            MenuItem::item(CMD_SWITCH, format!("Switch to {name}")),
            MenuItem::item(CMD_MINIMIZE, format!("Minimize {name}")),
            MenuItem::Separator,
        ];
        if character.is_some() {
            items.push(MenuItem::item(
                CMD_SAVE_CLIENT,
                "Save this window's position",
            ));
            if has_client_pos {
                items.push(MenuItem::item(
                    CMD_RESTORE_CLIENT,
                    "Move window to saved position",
                ));
            }
        }
        items.push(MenuItem::item(
            CMD_SET_MAIN_SLOT,
            "Use this window as the main slot",
        ));
        if saved_thumb {
            items.push(MenuItem::item(CMD_RESET_POS, "Forget thumbnail position"));
        }
        items.push(MenuItem::Separator);
        items.push(MenuItem::item(CMD_OPEN_SETTINGS, "Settings..."));
        let cmd = anchor_win::popup_menu(self.main, &items, anchor_win::cursor_pos());
        self.invalidate_all(); // frames may not have repainted during the menu
        match cmd {
            Some(CMD_SWITCH) => self.switch_to(id, "menu"),
            Some(CMD_MINIMIZE) => anchor_win::minimize_window(h(id)),
            Some(CMD_SAVE_CLIENT) => match self.save_client(id) {
                Ok(n) => {
                    self.save_layout();
                    self.notify(
                        "Window position saved",
                        &format!("{n} (profile {})", self.profile_label()),
                        false,
                    );
                }
                Err(e) => self.notify("Window position not saved", &e, true),
            },
            Some(CMD_RESTORE_CLIENT) => {
                self.restore_client(id, true);
            }
            Some(CMD_SET_MAIN_SLOT) => self.set_main_slot(id),
            Some(CMD_RESET_POS) => {
                if let Some(n) = &character {
                    self.layout.get_mut(profile.as_deref()).thumbs.remove(n);
                    self.save_layout();
                }
                let r = self.default_rect();
                anchor_win::set_window_rect(host, r);
            }
            Some(CMD_OPEN_SETTINGS) => self.open_settings(),
            _ => {}
        }
    }

    fn tray_menu(&mut self, at: (i32, i32)) {
        self.hide_zoom();
        let ids = self.registry.ids();
        let n = ids.len();
        let mut items = vec![
            MenuItem::disabled(format!(
                "Anchor {}: {n} EVE client{}",
                env!("CARGO_PKG_VERSION"),
                plural(n)
            )),
            MenuItem::Separator,
        ];
        for (i, id) in ids.iter().enumerate() {
            let name = self.registry.title(*id).map(label).unwrap_or("?");
            items.push(MenuItem::item(
                CMD_CLIENT_BASE + i as u32,
                format!("Switch to {name}"),
            ));
        }
        if n > 0 {
            items.push(MenuItem::Separator);
        }
        // Profiles (F12): Default plus the configured ones; the active one
        // is checked.
        let mut profiles: Vec<Option<String>> = vec![None];
        profiles.extend(self.settings.profiles.iter().map(|p| Some(p.name.clone())));
        if profiles.len() > 1 {
            for (i, p) in profiles.iter().enumerate() {
                items.push(MenuItem::Item {
                    id: CMD_PROFILE_BASE + i as u32,
                    text: format!("Profile: {}", p.as_deref().unwrap_or(DEFAULT_PROFILE)),
                    enabled: true,
                    checked: *p == self.profile,
                });
            }
            items.push(MenuItem::Separator);
        }
        items.extend([
            MenuItem::item(CMD_SAVE_ALL_CLIENTS, "Save all window positions"),
            MenuItem::Item {
                id: CMD_RESTORE_ALL_CLIENTS,
                text: "Move windows to saved positions".into(),
                enabled: n > 0,
                checked: false,
            },
            MenuItem::Separator,
            MenuItem::item(CMD_OPEN_SETTINGS, "Settings..."),
            MenuItem::item(CMD_EDIT_FILE, "Edit settings file"),
            MenuItem::item(CMD_RELOAD, "Reload settings file"),
            MenuItem::item(CMD_OPEN_LOGS, "Open log folder"),
            MenuItem::Separator,
            MenuItem::item(CMD_EXIT, "Exit Anchor"),
        ]);
        let cmd = anchor_win::popup_menu(self.main, &items, at);
        self.invalidate_all();
        match cmd {
            Some(CMD_OPEN_SETTINGS) => self.open_settings(),
            Some(CMD_EDIT_FILE) => {
                if !anchor_win::open_in_notepad(&self.paths.settings) {
                    log!("could not open {}", self.paths.settings.display());
                }
            }
            Some(CMD_RELOAD) => {
                self.settings_text = None; // force a re-read
                self.reload_settings();
            }
            Some(CMD_OPEN_LOGS) => {
                anchor_win::open_folder(&self.paths.logs);
            }
            Some(CMD_SAVE_ALL_CLIENTS) => self.save_all_clients(),
            Some(CMD_RESTORE_ALL_CLIENTS) => {
                let moved = self.restore_all_clients(true);
                log!("moved {moved} client window(s) to saved positions");
            }
            Some(CMD_EXIT) => self.exit(),
            Some(c) if (CMD_PROFILE_BASE..CMD_CLIENT_BASE).contains(&c) => {
                if let Some(p) = profiles.get((c - CMD_PROFILE_BASE) as usize) {
                    self.switch_profile(p.clone());
                }
            }
            Some(c) if c >= CMD_CLIENT_BASE => {
                if let Some(&id) = ids.get((c - CMD_CLIENT_BASE) as usize)
                    && self.registry.contains(id)
                {
                    self.switch_to(id, "tray");
                }
            }
            _ => {}
        }
    }

    fn logged_in_names(&self) -> Vec<String> {
        self.registry
            .ids()
            .into_iter()
            .filter_map(|id| self.registry.title(id)?.character().map(str::to_owned))
            .collect()
    }

    fn open_settings(&mut self) {
        if let Some(w) = &self.settings_window {
            w.bring_to_front();
            return;
        }
        match SettingsWindow::open(
            self.main,
            &self.settings,
            self.logged_in_names(),
            &self.hotkey_failures,
        ) {
            Ok(w) => self.settings_window = Some(w),
            Err(e) => {
                log!("could not open the settings window ({e}); opening the file instead");
                anchor_win::open_in_notepad(&self.paths.settings);
            }
        }
    }

    fn on_settings_command(&mut self, id: u16, code: u16) {
        let names = self.logged_in_names();
        // The draft is applied to the file as it is now, so edits made in
        // a text editor meanwhile are kept.
        let base = fs::read_to_string(&self.paths.settings)
            .ok()
            .or_else(|| self.settings_text.clone())
            .unwrap_or_else(|| DEFAULT_SETTINGS.to_owned());
        let Some(w) = self.settings_window.as_mut() else {
            return;
        };
        match w.on_command(id, code, &names, &base) {
            SettingsOutcome::Continue => {}
            SettingsOutcome::Close => self.settings_window = None,
            SettingsOutcome::Save { text, settings } => {
                if let Err(e) = write_atomic(&self.paths.settings, &text) {
                    if let Some(w) = self.settings_window.as_mut() {
                        w.show_status(&format!("Could not save: {e}"));
                    }
                    return;
                }
                log!("settings saved from the settings window");
                self.settings_text = Some(text);
                self.apply_settings(*settings);
                let failures = self.hotkey_failures.clone();
                if let Some(w) = self.settings_window.as_mut() {
                    w.saved(&failures);
                }
            }
        }
    }

    fn exit(&mut self) {
        log!("exit requested");
        self.restore_audio();
        self.settings_window = None;
        self.hide_zoom();
        self.tray = None; // remove the tray icon now (destructors may not run at exit)
        for (_, t) in self.thumbs.drain() {
            let host = t.host;
            drop(t.dwm);
            anchor_win::destroy_window(host);
        }
        anchor_win::post_quit(0);
    }
}

impl Handler for App {
    fn on_message(&mut self, hwnd: Hwnd, msg: WindowMessage) -> Option<isize> {
        if self
            .settings_window
            .as_ref()
            .is_some_and(|w| w.hwnd() == hwnd)
        {
            return match msg {
                WindowMessage::Command { id, code } => {
                    self.on_settings_command(id, code);
                    Some(1)
                }
                WindowMessage::Close => {
                    self.on_settings_command(anchor_win::IDCANCEL, 0);
                    Some(1)
                }
                _ => None,
            };
        }
        let is_thumb = self.host_to_client.contains_key(&hwnd);
        match msg {
            WindowMessage::Paint if is_thumb => {
                let id = self.host_to_client[&hwnd];
                let t = self.thumbs.get(&id)?;
                let title = self.registry.title(id)?;
                let mut text = label(title).to_owned();
                if anchor_win::is_iconic(h(id)) {
                    text.push_str("  (minimized)");
                }
                let active = self.registry.foreground() == Some(id);
                thumbs::paint(&self.settings, t, h(id), &text, active);
                Some(0)
            }
            WindowMessage::Hotkey { id } if hwnd == self.main => {
                if let Some(a) = self.actions.get(&id).cloned() {
                    self.run_action(a);
                }
                Some(0)
            }
            WindowMessage::Timer { id } if hwnd == self.main => {
                anchor_win::kill_timer(self.main, id);
                match id {
                    TIMER_CONFIRM => {
                        if let Some(p) = self.pending.take() {
                            let name = self.registry.title(p.target).map(label).unwrap_or("?");
                            log!(
                                "switch via {} -> {name}: NOT confirmed after {CONFIRM_MS} ms",
                                p.via
                            );
                        }
                    }
                    TIMER_RELOAD => self.reload_settings(),
                    _ => {}
                }
                Some(0)
            }
            WindowMessage::Tray { event, x, y } if hwnd == self.main => {
                if matches!(event, TrayEvent::ContextMenu | TrayEvent::Select) {
                    self.tray_menu((x, y));
                }
                Some(0)
            }
            WindowMessage::TaskbarCreated => {
                if let Some(t) = &self.tray {
                    let _ = t.register();
                }
                Some(0)
            }
            WindowMessage::DisplayChange => {
                if hwnd == self.main {
                    self.on_display_change();
                }
                None
            }
            WindowMessage::SetCursor if is_thumb => {
                let zone = self
                    .drag
                    .as_ref()
                    .map_or_else(|| self.zone_under_cursor(hwnd), |d| d.zone);
                anchor_win::set_cursor(match zone {
                    Zone::Move => CursorKind::Arrow,
                    Zone::ResizeRight => CursorKind::SizeWE,
                    Zone::ResizeBottom => CursorKind::SizeNS,
                    Zone::ResizeCorner => CursorKind::SizeNWSE,
                });
                Some(1)
            }
            WindowMessage::LButtonDown { .. } if is_thumb => {
                self.hide_zoom();
                let rect0 = anchor_win::window_rect(hwnd)?;
                self.drag = Some(Drag {
                    host: hwnd,
                    zone: self.zone_under_cursor(hwnd),
                    cursor0: anchor_win::cursor_pos(),
                    rect0,
                    moved: false,
                });
                anchor_win::set_capture(hwnd);
                Some(0)
            }
            WindowMessage::MouseMove { .. } if is_thumb => {
                if self.drag.as_ref().is_some_and(|d| d.host == hwnd) {
                    self.drag_to_cursor();
                } else if self.tracking != Some(hwnd) {
                    anchor_win::track_mouse(hwnd);
                    self.tracking = Some(hwnd);
                }
                Some(0)
            }
            WindowMessage::MouseHover if is_thumb => {
                self.show_zoom(hwnd);
                Some(0)
            }
            WindowMessage::MouseLeave if is_thumb => {
                if self.tracking == Some(hwnd) {
                    self.tracking = None;
                }
                if self.zoom.as_ref().is_some_and(|z| z.over == hwnd) {
                    self.hide_zoom();
                }
                Some(0)
            }
            WindowMessage::LButtonUp { .. } if is_thumb => {
                self.end_drag(hwnd);
                Some(0)
            }
            WindowMessage::CaptureLost => {
                if self.drag.as_ref().is_some_and(|d| d.host == hwnd) {
                    // Capture taken away mid-drag: keep what was done so far.
                    let moved = self.drag.as_ref().is_some_and(|d| d.moved);
                    if moved {
                        self.end_drag(hwnd);
                    } else {
                        self.drag = None;
                    }
                }
                Some(0)
            }
            WindowMessage::RButtonUp { .. } if is_thumb => {
                self.thumb_menu(hwnd);
                Some(0)
            }
            WindowMessage::DpiChanged { suggested, .. } if is_thumb => {
                anchor_win::set_window_rect(hwnd, suggested);
                anchor_win::invalidate(hwnd);
                Some(0)
            }
            // Thumbnails are only closed by Anchor itself.
            WindowMessage::Close if is_thumb => Some(0),
            // e.g. `taskkill` without /F, or Windows shutting down: exit cleanly.
            WindowMessage::Close if hwnd == self.main => {
                self.exit();
                Some(0)
            }
            _ => None,
        }
    }

    fn on_win_event(&mut self, ev: WinEvent) {
        let id = ClientId(ev.hwnd.0);
        match ev.kind {
            WinEventKind::Created | WinEventKind::Shown | WinEventKind::NameChanged => {
                self.check_window(ev.hwnd)
            }
            WinEventKind::Destroyed => {
                if let Some(e) = self.registry.remove(id) {
                    self.apply(e);
                }
            }
            WinEventKind::Hidden => {
                if self.registry.contains(id)
                    && !anchor_win::is_top_level_app_window(ev.hwnd)
                    && let Some(e) = self.registry.remove(id)
                {
                    self.apply(e);
                }
            }
            WinEventKind::Foreground => self.on_foreground(ev.hwnd),
            WinEventKind::MinimizeStart | WinEventKind::MinimizeEnd => {
                if let Some(t) = self.thumbs.get(&id) {
                    anchor_win::invalidate(t.host);
                }
            }
        }
    }

    fn on_signal(&mut self, token: u32) {
        if token == WATCH_TOKEN {
            // Editors save in several steps; wait for things to settle.
            anchor_win::set_timer(self.main, TIMER_RELOAD, RELOAD_DEBOUNCE_MS);
        }
    }
}

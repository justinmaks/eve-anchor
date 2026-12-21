//! M1 wiring. Decision logic lives in anchor-core, file formats in
//! anchor-config, Win32 in anchor-win; this module connects them.

use std::collections::HashMap;
use std::fs;
use std::time::Instant;

use anchor_config::{DEFAULT_SETTINGS, Layout, Settings, write_atomic};
use anchor_core::geom::{scale, slot_position};
use anchor_core::place::{Zone, resolve, snap_position, snap_size, to_placement, zone_at};
use anchor_core::{
    ClientEvent, ClientId, ClientRegistry, ClientTitle, Direction, Hotkey, next_in_cycle,
    parse_title,
};
use anchor_win::{
    CursorKind, DirWatch, FocusOutcome, Handler, HotkeyRegistration, Hwnd, MenuItem, Rect,
    Thumbnail, TrayEvent, TrayIcon, WinEvent, WinEventHooks, WinEventKind, WindowKind,
    WindowMessage,
};

use crate::log;
use crate::paths::Paths;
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
const CMD_OPEN_SETTINGS: u32 = 10;
const CMD_RELOAD: u32 = 11;
const CMD_OPEN_LOGS: u32 = 12;
const CMD_EXIT: u32 = 99;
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
    Cycle { group: String, dir: Direction },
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

#[derive(Debug)]
pub struct App {
    main: Hwnd,
    paths: Paths,
    settings: Settings,
    /// Text of the settings file as last read, to ignore no-op change events.
    settings_text: Option<String>,
    layout: Layout,
    registry: ClientRegistry,
    thumbs: HashMap<ClientId, Thumb>,
    host_to_client: HashMap<Hwnd, ClientId>,
    drag: Option<Drag>,
    slots_used: usize,
    hotkeys: Vec<HotkeyRegistration>,
    actions: HashMap<i32, Action>,
    tray: Option<TrayIcon>,
    pending: Option<PendingSwitch>,
    /// An EVE client (or Anchor itself) is the foreground window.
    eve_in_front: bool,
    monitors: Vec<anchor_core::place::Monitor>,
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
    pub fn start(paths: Paths) -> Result<Self, String> {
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
            registry: ClientRegistry::new(),
            thumbs: HashMap::new(),
            host_to_client: HashMap::new(),
            drag: None,
            slots_used: 0,
            hotkeys: Vec::new(),
            actions: HashMap::new(),
            tray,
            pending: None,
            eve_in_front: false,
            monitors: thumbs::monitors(),
            _watch: watch,
            _hooks: hooks,
        };
        let failures = app.register_hotkeys();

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
                "Find it in the notification area. Right-click the icon to open your settings.",
                false,
            );
        }
        app.notify_hotkey_failures(&failures);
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

    fn notify_hotkey_failures(&self, failures: &[String]) {
        if !failures.is_empty() {
            self.notify(
                "Some hotkeys are taken",
                &format!("Used by another program: {}", failures.join(", ")),
                true,
            );
        }
    }

    fn update_tip(&mut self) {
        let n = self.registry.len();
        let tip = format!("Anchor: {n} EVE client{}", if n == 1 { "" } else { "s" });
        if let Some(t) = &mut self.tray {
            t.set_tip(&tip);
        }
    }

    // ----- settings ------------------------------------------------------

    /// (Re-)register every hotkey from the settings. Returns the ones that
    /// another program already owns.
    fn register_hotkeys(&mut self) -> Vec<String> {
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
        for g in &self.settings.groups {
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
            log!("no hotkeys configured (add them in anchor.toml); click thumbnails to switch");
        }
        failures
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
            return; // our own layout write, or a save without changes
        }
        self.settings_text = Some(text.clone());
        match Settings::parse(&text) {
            Ok(s) => {
                self.settings = s;
                let failures = self.register_hotkeys();
                self.refresh_visibility();
                self.invalidate_all();
                log!("settings reloaded");
                self.notify_hotkey_failures(&failures);
            }
            Err(e) => {
                log!("settings NOT applied, keeping previous settings:\n{e}");
                self.notify_settings_error(&e);
            }
        }
    }

    fn save_layout(&self) {
        if let Err(e) = write_atomic(&self.paths.layout, &self.layout.to_toml()) {
            log!("could not save layout: {e}");
        }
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
                self.update_tip();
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
                    && let Some(p) = self.layout.thumbs.get(name)
                    && let Some(t) = self.thumbs.get_mut(&id)
                {
                    let (r, fallback) = resolve(p, &self.monitors);
                    anchor_win::set_window_rect(t.host, from_core(r));
                    t.fallback = fallback;
                }
                if let Some(t) = self.thumbs.get(&id) {
                    anchor_win::invalidate(t.host);
                }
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
            }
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
        let saved = title.character().and_then(|n| self.layout.thumbs.get(n));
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
            if let Some(t) = self.thumbs.get_mut(&id)
                && t.shown != show
            {
                t.shown = show;
                if show {
                    anchor_win::show_no_activate(t.host);
                    anchor_win::invalidate(t.host);
                } else {
                    anchor_win::hide_window(t.host);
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
        for (id, t) in &mut self.thumbs {
            if let Some(name) = self.registry.title(*id).and_then(ClientTitle::character)
                && let Some(p) = self.layout.thumbs.get(name)
            {
                let (r, fallback) = resolve(p, &self.monitors);
                anchor_win::set_window_rect(t.host, from_core(r));
                t.fallback = fallback;
            }
        }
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

        // F22: put a restored client at its saved rect, if one is configured.
        if was_minimized
            && restore
            && let Some(rect) = self
                .settings
                .character(&name)
                .and_then(|c| c.client_rect.as_ref())
        {
            let (r, fallback) = resolve(rect, &self.monitors);
            anchor_win::place_client_window(target, from_core(r));
            if fallback {
                log!(
                    "{name}: saved monitor {} not found, restored on the primary monitor",
                    rect.monitor
                );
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
                // Empty members = every logged-in client, in detection order.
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
        // F7: remember where this character's thumbnail lives.
        if let Some(name) = self
            .registry
            .title(id)
            .and_then(ClientTitle::character)
            .map(str::to_owned)
            && let Some(r) = anchor_win::window_rect(host)
        {
            self.layout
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
        let title = self.registry.title(id).cloned();
        let name = title.as_ref().map(label).unwrap_or("?").to_owned();
        let saved = title
            .as_ref()
            .and_then(ClientTitle::character)
            .is_some_and(|n| self.layout.thumbs.contains_key(n));
        let mut items = vec![
            MenuItem::item(CMD_SWITCH, format!("Switch to {name}")),
            MenuItem::item(CMD_MINIMIZE, format!("Minimize {name}")),
            MenuItem::Separator,
        ];
        if saved {
            items.push(MenuItem::item(CMD_RESET_POS, "Forget saved position"));
        }
        items.push(MenuItem::item(CMD_OPEN_SETTINGS, "Open settings file"));
        let cmd = anchor_win::popup_menu(self.main, &items, anchor_win::cursor_pos());
        self.invalidate_all(); // frames may not have repainted during the menu
        match cmd {
            Some(CMD_SWITCH) => self.switch_to(id, "menu"),
            Some(CMD_MINIMIZE) => anchor_win::minimize_window(h(id)),
            Some(CMD_RESET_POS) => {
                if let Some(n) = title.as_ref().and_then(ClientTitle::character) {
                    self.layout.thumbs.remove(n);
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
        let ids = self.registry.ids();
        let n = ids.len();
        let mut items = vec![
            MenuItem::disabled(format!(
                "Anchor {}: {n} EVE client{}",
                env!("CARGO_PKG_VERSION"),
                if n == 1 { "" } else { "s" }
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
        items.extend([
            MenuItem::item(CMD_OPEN_SETTINGS, "Open settings file"),
            MenuItem::item(CMD_RELOAD, "Reload settings"),
            MenuItem::item(CMD_OPEN_LOGS, "Open log folder"),
            MenuItem::Separator,
            MenuItem::item(CMD_EXIT, "Exit Anchor"),
        ]);
        let cmd = anchor_win::popup_menu(self.main, &items, at);
        self.invalidate_all();
        match cmd {
            Some(CMD_OPEN_SETTINGS) => self.open_settings(),
            Some(CMD_RELOAD) => {
                self.settings_text = None; // force a re-read
                self.reload_settings();
            }
            Some(CMD_OPEN_LOGS) => {
                anchor_win::open_folder(&self.paths.logs);
            }
            Some(CMD_EXIT) => self.exit(),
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

    fn open_settings(&self) {
        if !anchor_win::open_in_notepad(&self.paths.settings) {
            log!("could not open {}", self.paths.settings.display());
        }
    }

    fn exit(&mut self) {
        log!("exit requested");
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
            WindowMessage::MouseMove { .. }
                if self.drag.as_ref().is_some_and(|d| d.host == hwnd) =>
            {
                self.drag_to_cursor();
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

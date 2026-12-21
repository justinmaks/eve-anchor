//! The settings window (M2). Five pages; Save validates everything with the
//! same rules as the file, writes anchor.toml (keeping the user's comments)
//! and applies it at once. Close discards unsaved changes.

use anchor_config::{
    Color, Draft, DraftCharacter, DraftGroup, DraftProfile, LabelAnchor, Settings, render,
};
use anchor_win::{Control, ControlKind as K, DialogSpec, Hwnd, IDCANCEL, IDOK};

const BN_CLICKED: u16 = 0;

// Navigation and common controls.
const NAV: [u16; 5] = [1001, 1002, 1003, 1004, 1005];
const NAV_TEXT: [&str; 5] = [
    "General",
    "Thumbnails",
    "Characters",
    "Cycle groups",
    "Profiles",
];
const PAGE_TITLE: u16 = 1010;
const STATUS: u16 = 1011;

// General.
const G_RESTORE: u16 = 1101;
const G_HIDE_ACTIVE: u16 = 1102;
const G_HIDE_NOT_FOCUSED: u16 = 1103;
const G_LAYOUT_ON_LOGIN: u16 = 1104;
const G_MINIMIZE_INACTIVE: u16 = 1105;
const G_MAIN_SLOT: u16 = 1106;
const G_SKIP_LOGGED_OUT: u16 = 1107;
const G_BG_VOLUME: u16 = 1108;

// Thumbnails.
const T_W: u16 = 1201;
const T_H: u16 = 1202;
const T_GRID: u16 = 1203;
const T_SNAP: u16 = 1204;
const T_ZOOM: u16 = 1205;
const T_FONT: u16 = 1206;
const T_FONT_SIZE: u16 = 1207;
const T_LABEL_COLOR: u16 = 1208;
const T_LABEL_PICK: u16 = 1209;
const T_ACTIVE_COLOR: u16 = 1210;
const T_ACTIVE_PICK: u16 = 1211;
const T_ACTIVE_WIDTH: u16 = 1212;
const T_INACTIVE_COLOR: u16 = 1213;
const T_INACTIVE_PICK: u16 = 1214;
const T_INACTIVE_WIDTH: u16 = 1215;
const T_ANCHOR: u16 = 1220; // ..1225, in LabelAnchor::ALL order

// Lists: (prev, page label, next) and the first id of each column.
const C_PREV: u16 = 1301;
const C_PAGE: u16 = 1302;
const C_NEXT: u16 = 1303;
const C_ADD: u16 = 1304;
const C_NAME: u16 = 1310;
const C_HOTKEY: u16 = 1330;
const C_ROWS: usize = 10;

const GR_PREV: u16 = 1401;
const GR_PAGE: u16 = 1402;
const GR_NEXT: u16 = 1403;
const GR_NAME: u16 = 1410;
const GR_NEXT_KEY: u16 = 1420;
const GR_PREV_KEY: u16 = 1430;
const GR_MEMBERS: u16 = 1440;
const GR_ROWS: usize = 8;

const P_PREV: u16 = 1501;
const P_PAGE: u16 = 1502;
const P_NEXT: u16 = 1503;
const P_NAME: u16 = 1510;
const P_HOTKEY: u16 = 1520;
const P_GROUPS: u16 = 1530;
const P_ROWS: usize = 8;

const PAGE_HELP: [&str; 5] = [
    "Window positions: tray menu (Save all window positions) or a thumbnail's right-click \
     menu, which also sets the main slot. Each profile keeps its own. Minimized clients \
     stop rendering, so their thumbnails freeze.",
    "Sizes are in pixels at 100% display scale. Colours look like #3FA9F5; use Pick... \
     to choose one. Zoom shows a larger live preview while the mouse rests on a thumbnail.",
    "Hotkeys look like Ctrl+Alt+1 or F13. Letters and digits need Ctrl, Alt, Shift or Win. \
     Clear a name to remove that character.",
    "Next/Previous step through the members in order, skipping characters that are not \
     logged in. Separate members with commas; leave empty for every logged-in client.",
    "A profile picks which cycle groups are active and has its own thumbnail and window \
     positions; leave groups empty for all. Switch from the tray menu or the hotkey \
     (pressed again: back to Default).",
];

pub enum SettingsOutcome {
    Continue,
    Close,
    Save {
        text: String,
        settings: Box<Settings>,
    },
}

#[derive(Debug)]
pub struct SettingsWindow {
    hwnd: Hwnd,
    page: usize,
    /// Controls belonging to each page, for showing/hiding.
    page_controls: Vec<(usize, u16)>,
    chars: Vec<DraftCharacter>,
    char_page: usize,
    groups: Vec<DraftGroup>,
    group_page: usize,
    profiles: Vec<DraftProfile>,
    profile_page: usize,
    custom_colors: [u32; 16],
    failures_note: String,
}

struct Builder {
    controls: Vec<Control>,
    pages: Vec<(usize, u16)>,
    next_label: u16,
}

impl Builder {
    fn add(&mut self, page: Option<usize>, kind: K, id: u16, text: &str, r: (i16, i16, i16, i16)) {
        let id = if id == 0 {
            self.next_label += 1;
            self.next_label
        } else {
            id
        };
        self.controls.push(Control {
            kind,
            id,
            text: text.to_owned(),
            rect: r,
        });
        if let Some(p) = page {
            self.pages.push((p, id));
        }
    }
    fn label(&mut self, page: usize, text: &str, x: i16, y: i16, w: i16) {
        self.add(Some(page), K::Label, 0, text, (x, y + 2, w, 10));
    }
    fn edit(&mut self, page: usize, id: u16, x: i16, y: i16, w: i16) {
        self.add(Some(page), K::Edit, id, "", (x, y, w, 12));
    }
    fn button(&mut self, page: usize, id: u16, text: &str, x: i16, y: i16, w: i16) {
        self.add(Some(page), K::Button, id, text, (x, y, w, 13));
    }
}

const X0: i16 = 85; // content area left
const XF: i16 = 200; // field column on the form pages

fn build() -> (DialogSpec, Vec<(usize, u16)>) {
    let mut b = Builder {
        controls: Vec::new(),
        pages: Vec::new(),
        next_label: 3000,
    };
    for (i, (id, text)) in NAV.iter().zip(NAV_TEXT).enumerate() {
        b.add(None, K::Button, *id, text, (7, 7 + 18 * i as i16, 70, 16));
    }
    b.add(None, K::Label, PAGE_TITLE, "", (X0, 8, 300, 10));
    b.add(None, K::Label, STATUS, "", (7, 202, 290, 42));
    b.add(None, K::DefaultButton, IDOK, "Save", (303, 228, 44, 15));
    b.add(None, K::Button, IDCANCEL, "Close", (351, 228, 44, 15));

    // General.
    let checks = [
        (G_RESTORE, "Restore a minimized client when switching to it"),
        (
            G_HIDE_ACTIVE,
            "Hide the thumbnail of the client you are playing",
        ),
        (
            G_HIDE_NOT_FOCUSED,
            "Hide all thumbnails while EVE is not in front",
        ),
        (
            G_LAYOUT_ON_LOGIN,
            "Move clients to their saved window positions when they log in",
        ),
        (
            G_MINIMIZE_INACTIVE,
            "Minimize the other clients when switching",
        ),
        (
            G_MAIN_SLOT,
            "Main slot: move the client you switch to into the main slot",
        ),
        (
            G_SKIP_LOGGED_OUT,
            "Cycle groups without members skip clients at the login screen",
        ),
    ];
    for (i, (id, text)) in checks.into_iter().enumerate() {
        b.add(
            Some(0),
            K::Check,
            id,
            text,
            (X0, 26 + 16 * i as i16, 300, 12),
        );
    }
    b.label(
        0,
        "Volume of clients not in front (%, 0 = muted, 100 = leave alone):",
        X0,
        26 + 16 * 7 + 4,
        230,
    );
    b.edit(0, G_BG_VOLUME, X0 + 234, 26 + 16 * 7 + 4, 30);

    // Thumbnails.
    let p = 1;
    let row = |i: i16| 26 + 16 * i;
    b.label(p, "Default size (width x height):", X0, row(0), 110);
    b.edit(p, T_W, XF, row(0), 36);
    b.label(p, "x", XF + 40, row(0), 8);
    b.edit(p, T_H, XF + 50, row(0), 36);
    b.label(p, "Snap to grid (pixels, 0 = off):", X0, row(1), 110);
    b.edit(p, T_GRID, XF, row(1), 36);
    b.label(p, "Snap to other thumbnails (pixels):", X0, row(2), 112);
    b.edit(p, T_SNAP, XF, row(2), 36);
    b.label(p, "Zoom on hover (0 = off, 1.25 to 4):", X0, row(3), 112);
    b.edit(p, T_ZOOM, XF, row(3), 36);
    b.label(p, "Label font and size (points):", X0, row(4), 110);
    b.edit(p, T_FONT, XF, row(4), 90);
    b.edit(p, T_FONT_SIZE, XF + 94, row(4), 26);
    b.label(p, "Label colour:", X0, row(5), 110);
    b.edit(p, T_LABEL_COLOR, XF, row(5), 50);
    b.button(p, T_LABEL_PICK, "Pick...", XF + 54, row(5), 36);
    b.label(p, "Active border colour and width:", X0, row(6), 112);
    b.edit(p, T_ACTIVE_COLOR, XF, row(6), 50);
    b.button(p, T_ACTIVE_PICK, "Pick...", XF + 54, row(6), 36);
    b.edit(p, T_ACTIVE_WIDTH, XF + 94, row(6), 26);
    b.label(p, "Other borders colour and width:", X0, row(7), 112);
    b.edit(p, T_INACTIVE_COLOR, XF, row(7), 50);
    b.button(p, T_INACTIVE_PICK, "Pick...", XF + 54, row(7), 36);
    b.edit(p, T_INACTIVE_WIDTH, XF + 94, row(7), 26);
    b.label(p, "Label position:", X0, row(8), 110);
    let anchor_text = [
        "Top left",
        "Top centre",
        "Top right",
        "Bottom left",
        "Bottom centre",
        "Bottom right",
    ];
    for (i, text) in anchor_text.iter().enumerate() {
        let (col, line) = ((i % 3) as i16, (i / 3) as i16);
        b.add(
            Some(p),
            K::Radio(i == 0),
            T_ANCHOR + i as u16,
            text,
            (XF + col * 62, row(8) + 2 + line * 13, 60, 11),
        );
    }

    // Characters.
    let p = 2;
    b.label(p, "Character name", X0, 22, 140);
    b.label(p, "Hotkey", X0 + 150, 22, 100);
    for i in 0..C_ROWS as u16 {
        let y = 35 + 14 * i as i16;
        b.edit(p, C_NAME + i, X0, y, 145);
        b.edit(p, C_HOTKEY + i, X0 + 150, y, 90);
    }
    list_pager(&mut b, p, C_PREV, C_PAGE, C_NEXT);
    b.button(p, C_ADD, "Add logged-in characters", X0 + 190, 178, 118);

    // Cycle groups.
    let p = 3;
    b.label(p, "Group", X0, 22, 70);
    b.label(p, "Next key", X0 + 74, 22, 55);
    b.label(p, "Previous key", X0 + 132, 22, 55);
    b.label(p, "Members (comma separated)", X0 + 190, 22, 118);
    for i in 0..GR_ROWS as u16 {
        let y = 35 + 17 * i as i16;
        b.edit(p, GR_NAME + i, X0, y, 70);
        b.edit(p, GR_NEXT_KEY + i, X0 + 74, y, 55);
        b.edit(p, GR_PREV_KEY + i, X0 + 132, y, 55);
        b.edit(p, GR_MEMBERS + i, X0 + 190, y, 118);
    }
    list_pager(&mut b, p, GR_PREV, GR_PAGE, GR_NEXT);

    // Profiles.
    let p = 4;
    b.label(p, "Profile", X0, 22, 80);
    b.label(p, "Hotkey", X0 + 84, 22, 70);
    b.label(p, "Active groups (comma separated)", X0 + 158, 22, 150);
    for i in 0..P_ROWS as u16 {
        let y = 35 + 17 * i as i16;
        b.edit(p, P_NAME + i, X0, y, 80);
        b.edit(p, P_HOTKEY + i, X0 + 84, y, 70);
        b.edit(p, P_GROUPS + i, X0 + 158, y, 150);
    }
    list_pager(&mut b, p, P_PREV, P_PAGE, P_NEXT);

    let spec = DialogSpec {
        title: "Anchor settings".into(),
        size: (402, 250),
        font: "Segoe UI".into(),
        font_points: 9,
        controls: b.controls,
    };
    (spec, b.pages)
}

fn list_pager(b: &mut Builder, page: usize, prev: u16, label: u16, next: u16) {
    b.button(page, prev, "<", X0, 178, 18);
    b.add(Some(page), K::Label, label, "", (X0 + 22, 180, 70, 10));
    b.button(page, next, ">", X0 + 96, 178, 18);
}

fn page_count(len: usize, rows: usize) -> usize {
    len / rows + 1
}

fn split_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Make a settings error readable: "characters[2].hotkey: ..." becomes
/// "Characters, row 3, hotkey: ...". `rows` maps list indices back to the
/// row numbers shown in the window. Returns (page, text).
fn friendly(
    path: &str,
    message: &str,
    rows: &[(&str, usize, &[usize], usize)],
) -> (Option<usize>, String) {
    for (key, page, map, _) in rows {
        if let Some(rest) = path.strip_prefix(&format!("{key}["))
            && let Some((idx, field)) = rest.split_once(']')
            && let Ok(i) = idx.parse::<usize>()
        {
            let row = map.get(i).map_or(i + 1, |r| r + 1);
            let field = field.trim_start_matches('.').replace('_', " ");
            let what = NAV_TEXT[*page];
            let field = if field.is_empty() {
                String::new()
            } else {
                format!(", {field}")
            };
            return (Some(*page), format!("{what}, row {row}{field}: {message}"));
        }
    }
    let page = if path.starts_with("general") || path.starts_with("audio") {
        Some(0)
    } else if path.starts_with("thumbnails") {
        Some(1)
    } else {
        None
    };
    let field = path.rsplit('.').next().unwrap_or(path).replace('_', " ");
    (page, format!("{field}: {message}"))
}

impl SettingsWindow {
    pub fn open(
        owner: Hwnd,
        settings: &Settings,
        logged_in: Vec<String>,
        hotkey_failures: &[String],
    ) -> Result<Self, String> {
        let (spec, page_controls) = build();
        let hwnd = anchor_win::create_dialog(owner, &spec).map_err(|e| e.to_string())?;
        let d = Draft::from_settings(settings);
        let failures_note = if hotkey_failures.is_empty() {
            String::new()
        } else {
            format!(
                "Taken by another program, so not active: {}.",
                hotkey_failures.join(", ")
            )
        };
        let mut w = SettingsWindow {
            hwnd,
            page: 0,
            page_controls,
            chars: d.characters.clone(),
            char_page: 0,
            groups: d.groups.clone(),
            group_page: 0,
            profiles: d.profiles.clone(),
            profile_page: 0,
            custom_colors: [0x00FF_FFFF; 16],
            failures_note,
        };
        w.fill_form(&d);
        // A first-time user: offer the logged-in characters straight away.
        if w.chars.is_empty() && !logged_in.is_empty() {
            w.chars = logged_in
                .into_iter()
                .map(|name| DraftCharacter {
                    name,
                    ..Default::default()
                })
                .collect();
        }
        w.show_rows();
        w.show_page(0);
        anchor_win::show_dialog(hwnd);
        Ok(w)
    }

    pub fn hwnd(&self) -> Hwnd {
        self.hwnd
    }

    pub fn bring_to_front(&self) {
        anchor_win::show_dialog(self.hwnd);
    }

    pub fn show_status(&self, text: &str) {
        anchor_win::set_text(self.hwnd, STATUS, text);
    }

    /// After the app wrote and applied the settings.
    pub fn saved(&self, hotkey_failures: &[String]) {
        if hotkey_failures.is_empty() {
            self.show_status("Saved and applied.");
        } else {
            self.show_status(&format!(
                "Saved and applied. These hotkeys are taken by another program, so they \
                 are not active: {}.",
                hotkey_failures.join(", ")
            ));
        }
    }

    fn fill_form(&self, d: &Draft) {
        let h = self.hwnd;
        let g = &d.general;
        anchor_win::set_checked(h, G_RESTORE, g.restore_minimized);
        anchor_win::set_checked(h, G_HIDE_ACTIVE, g.hide_active_thumb);
        anchor_win::set_checked(h, G_HIDE_NOT_FOCUSED, g.hide_when_eve_not_focused);
        anchor_win::set_checked(h, G_LAYOUT_ON_LOGIN, g.restore_layout_on_login);
        anchor_win::set_checked(h, G_MINIMIZE_INACTIVE, g.minimize_inactive);
        anchor_win::set_checked(h, G_MAIN_SLOT, g.main_slot);
        anchor_win::set_checked(h, G_SKIP_LOGGED_OUT, g.cycle_skip_logged_out);
        let set = |id, v: String| anchor_win::set_text(h, id, &v);
        set(G_BG_VOLUME, d.background_volume.to_string());
        set(T_W, d.default_size.0.to_string());
        set(T_H, d.default_size.1.to_string());
        set(T_GRID, d.snap_grid.to_string());
        set(T_SNAP, d.snap_distance.to_string());
        set(T_ZOOM, d.zoom_on_hover.to_string());
        set(T_FONT, d.label_font.clone());
        set(T_FONT_SIZE, d.label_size.to_string());
        set(T_LABEL_COLOR, d.label_color.clone());
        set(T_ACTIVE_COLOR, d.border_active.0.clone());
        set(T_ACTIVE_WIDTH, d.border_active.1.to_string());
        set(T_INACTIVE_COLOR, d.border_inactive.0.clone());
        set(T_INACTIVE_WIDTH, d.border_inactive.1.to_string());
        for (i, a) in LabelAnchor::ALL.iter().enumerate() {
            anchor_win::set_checked(h, T_ANCHOR + i as u16, a.as_str() == d.label_anchor);
        }
    }

    fn show_page(&mut self, page: usize) {
        self.page = page;
        for &(p, id) in &self.page_controls {
            anchor_win::show_control(self.hwnd, id, p == page);
        }
        for (i, id) in NAV.iter().enumerate() {
            anchor_win::enable_control(self.hwnd, *id, i != page);
        }
        anchor_win::set_text(self.hwnd, PAGE_TITLE, NAV_TEXT[page]);
        let mut status = PAGE_HELP[page].to_owned();
        if !self.failures_note.is_empty() && matches!(page, 2..=4) {
            status = format!("{} {status}", self.failures_note);
        }
        self.show_status(&status);
    }

    // ----- list pages --------------------------------------------------

    /// Copy what is in the visible rows back into the lists.
    fn harvest(&mut self) {
        let h = self.hwnd;
        let text = |id: u16| anchor_win::get_text(h, id).trim().to_owned();
        for i in 0..C_ROWS {
            let idx = self.char_page * C_ROWS + i;
            let (name, hotkey) = (text(C_NAME + i as u16), text(C_HOTKEY + i as u16));
            if idx >= self.chars.len() {
                if name.is_empty() && hotkey.is_empty() {
                    continue;
                }
                self.chars.resize_with(idx + 1, Default::default);
            }
            let c = &mut self.chars[idx];
            c.name = name;
            c.hotkey = hotkey;
        }
        while self
            .chars
            .last()
            .is_some_and(|c| c.name.is_empty() && c.hotkey.is_empty())
        {
            self.chars.pop();
        }

        for i in 0..GR_ROWS {
            let idx = self.group_page * GR_ROWS + i;
            let i = i as u16;
            let row = DraftGroup {
                name: text(GR_NAME + i),
                next: text(GR_NEXT_KEY + i),
                prev: text(GR_PREV_KEY + i),
                members: split_list(&text(GR_MEMBERS + i)),
            };
            if idx >= self.groups.len() {
                if row == DraftGroup::default() {
                    continue;
                }
                self.groups.resize_with(idx + 1, Default::default);
            }
            self.groups[idx] = row;
        }
        while self.groups.last() == Some(&DraftGroup::default()) {
            self.groups.pop();
        }

        for i in 0..P_ROWS {
            let idx = self.profile_page * P_ROWS + i;
            let i = i as u16;
            let row = DraftProfile {
                name: text(P_NAME + i),
                hotkey: text(P_HOTKEY + i),
                groups: split_list(&text(P_GROUPS + i)),
            };
            if idx >= self.profiles.len() {
                if row == DraftProfile::default() {
                    continue;
                }
                self.profiles.resize_with(idx + 1, Default::default);
            }
            self.profiles[idx] = row;
        }
        while self.profiles.last() == Some(&DraftProfile::default()) {
            self.profiles.pop();
        }
    }

    /// Show the current page of each list.
    fn show_rows(&mut self) {
        let h = self.hwnd;
        let set = |id: u16, s: &str| anchor_win::set_text(h, id, s);

        self.char_page = self.char_page.min(page_count(self.chars.len(), C_ROWS) - 1);
        for i in 0..C_ROWS {
            let c = self.chars.get(self.char_page * C_ROWS + i);
            set(C_NAME + i as u16, c.map_or("", |c| &c.name));
            set(C_HOTKEY + i as u16, c.map_or("", |c| &c.hotkey));
        }
        self.pager(
            C_PREV,
            C_PAGE,
            C_NEXT,
            self.char_page,
            self.chars.len(),
            C_ROWS,
        );

        self.group_page = self
            .group_page
            .min(page_count(self.groups.len(), GR_ROWS) - 1);
        for i in 0..GR_ROWS {
            let g = self.groups.get(self.group_page * GR_ROWS + i);
            let i = i as u16;
            set(GR_NAME + i, g.map_or("", |g| &g.name));
            set(GR_NEXT_KEY + i, g.map_or("", |g| &g.next));
            set(GR_PREV_KEY + i, g.map_or("", |g| &g.prev));
            set(
                GR_MEMBERS + i,
                &g.map(|g| g.members.join(", ")).unwrap_or_default(),
            );
        }
        self.pager(
            GR_PREV,
            GR_PAGE,
            GR_NEXT,
            self.group_page,
            self.groups.len(),
            GR_ROWS,
        );

        self.profile_page = self
            .profile_page
            .min(page_count(self.profiles.len(), P_ROWS) - 1);
        for i in 0..P_ROWS {
            let p = self.profiles.get(self.profile_page * P_ROWS + i);
            let i = i as u16;
            set(P_NAME + i, p.map_or("", |p| &p.name));
            set(P_HOTKEY + i, p.map_or("", |p| &p.hotkey));
            set(
                P_GROUPS + i,
                &p.map(|p| p.groups.join(", ")).unwrap_or_default(),
            );
        }
        self.pager(
            P_PREV,
            P_PAGE,
            P_NEXT,
            self.profile_page,
            self.profiles.len(),
            P_ROWS,
        );
    }

    fn pager(&self, prev: u16, label: u16, next: u16, page: usize, len: usize, rows: usize) {
        let pages = page_count(len, rows);
        anchor_win::set_text(self.hwnd, label, &format!("Page {} of {pages}", page + 1));
        anchor_win::enable_control(self.hwnd, prev, page > 0);
        anchor_win::enable_control(self.hwnd, next, page + 1 < pages);
    }

    // ----- commands ----------------------------------------------------

    fn pick_color(&mut self, edit: u16) {
        let current = Color::parse(anchor_win::get_text(self.hwnd, edit).trim())
            .unwrap_or(Color(0xFF, 0xFF, 0xFF));
        if let Some((r, g, b)) = anchor_win::choose_color(
            self.hwnd,
            (current.0, current.1, current.2),
            &mut self.custom_colors,
        ) {
            anchor_win::set_text(self.hwnd, edit, &Color(r, g, b).to_string());
        }
    }

    /// `base` is the current anchor.toml text: the draft is applied to it.
    pub fn on_command(
        &mut self,
        id: u16,
        code: u16,
        logged_in: &[String],
        base: &str,
    ) -> SettingsOutcome {
        if code != BN_CLICKED {
            return SettingsOutcome::Continue; // typing in a box, focus changes, ...
        }
        match id {
            // The app drops this window, which closes the dialog (Drop).
            IDCANCEL => return SettingsOutcome::Close,
            IDOK => return self.save(base),
            _ => {}
        }
        if let Some(p) = NAV.iter().position(|&n| n == id) {
            self.harvest();
            self.show_rows();
            self.show_page(p);
            return SettingsOutcome::Continue;
        }
        if [C_PREV, C_NEXT, GR_PREV, GR_NEXT, P_PREV, P_NEXT].contains(&id) {
            // Harvest with the old page numbers before moving.
            self.harvest();
            let (page, delta) = match id {
                C_PREV => (&mut self.char_page, -1),
                C_NEXT => (&mut self.char_page, 1),
                GR_PREV => (&mut self.group_page, -1),
                GR_NEXT => (&mut self.group_page, 1),
                P_PREV => (&mut self.profile_page, -1),
                _ => (&mut self.profile_page, 1),
            };
            *page = page.saturating_add_signed(delta);
            self.show_rows();
            return SettingsOutcome::Continue;
        }
        match id {
            C_ADD => {
                self.harvest();
                let mut added = 0;
                for n in logged_in {
                    if !self.chars.iter().any(|c| c.name.eq_ignore_ascii_case(n)) {
                        self.chars.push(DraftCharacter {
                            name: n.clone(),
                            ..Default::default()
                        });
                        added += 1;
                    }
                }
                self.char_page = page_count(self.chars.len(), C_ROWS) - 1;
                self.show_rows();
                self.show_status(&match added {
                    0 => "Every logged-in character is already listed.".to_owned(),
                    n => format!("Added {n} character{}.", if n == 1 { "" } else { "s" }),
                });
            }
            T_LABEL_PICK => self.pick_color(T_LABEL_COLOR),
            T_ACTIVE_PICK => self.pick_color(T_ACTIVE_COLOR),
            T_INACTIVE_PICK => self.pick_color(T_INACTIVE_COLOR),
            _ => {}
        }
        SettingsOutcome::Continue
    }

    fn fail(&mut self, page: Option<usize>, text: &str) -> SettingsOutcome {
        if let Some(p) = page
            && p != self.page
        {
            self.show_page(p);
        }
        self.show_status(&format!("Not saved. {text}"));
        SettingsOutcome::Continue
    }

    fn save(&mut self, base: &str) -> SettingsOutcome {
        self.harvest();
        self.show_rows();
        let h = self.hwnd;
        let text = |id: u16| anchor_win::get_text(h, id).trim().to_owned();
        let int = |id: u16, what: &str| -> Result<i64, String> {
            text(id)
                .parse::<i64>()
                .map_err(|_| format!("{what} must be a whole number."))
        };
        let numbers = (|| -> Result<_, String> {
            Ok((
                (int(T_W, "Thumbnail width")?, int(T_H, "Thumbnail height")?),
                int(T_GRID, "Snap to grid")?,
                int(T_SNAP, "Snap to other thumbnails")?,
                text(T_ZOOM)
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| "Zoom must be a number like 2 or 2.5.".to_owned())?,
                int(T_FONT_SIZE, "Label size")?,
                int(T_ACTIVE_WIDTH, "Active border width")?,
                int(T_INACTIVE_WIDTH, "Other borders width")?,
            ))
        })();
        let (default_size, snap_grid, snap_distance, zoom, label_size, active_w, inactive_w) =
            match numbers {
                Ok(n) => n,
                Err(e) => return self.fail(Some(1), &e),
            };
        let background_volume = match int(G_BG_VOLUME, "Background volume") {
            Ok(v) => v,
            Err(e) => return self.fail(Some(0), &e),
        };
        let anchor = (0..6)
            .find(|i| anchor_win::is_checked(h, T_ANCHOR + i))
            .map_or(LabelAnchor::TopLeft, |i| LabelAnchor::ALL[i as usize]);

        // Rows without a name are dropped; remember which row each kept
        // entry came from, for error messages.
        let mut char_rows = Vec::new();
        let mut characters = Vec::new();
        for (i, c) in self.chars.iter().enumerate() {
            if c.name.is_empty() {
                if !c.hotkey.is_empty() {
                    return self.fail(
                        Some(2),
                        &format!("Characters, row {}: has a hotkey but no name.", i + 1),
                    );
                }
                continue;
            }
            char_rows.push(i);
            characters.push(c.clone());
        }
        let mut group_rows = Vec::new();
        let mut groups = Vec::new();
        for (i, g) in self.groups.iter().enumerate() {
            if g.name.is_empty() {
                if *g != DraftGroup::default() {
                    return self.fail(
                        Some(3),
                        &format!("Cycle groups, row {}: needs a name.", i + 1),
                    );
                }
                continue;
            }
            group_rows.push(i);
            groups.push(g.clone());
        }
        let mut profile_rows = Vec::new();
        let mut profiles = Vec::new();
        for (i, p) in self.profiles.iter().enumerate() {
            if p.name.is_empty() {
                if *p != DraftProfile::default() {
                    return self.fail(Some(4), &format!("Profiles, row {}: needs a name.", i + 1));
                }
                continue;
            }
            profile_rows.push(i);
            profiles.push(p.clone());
        }

        let draft = Draft {
            general: anchor_config::General {
                restore_minimized: anchor_win::is_checked(h, G_RESTORE),
                hide_active_thumb: anchor_win::is_checked(h, G_HIDE_ACTIVE),
                hide_when_eve_not_focused: anchor_win::is_checked(h, G_HIDE_NOT_FOCUSED),
                restore_layout_on_login: anchor_win::is_checked(h, G_LAYOUT_ON_LOGIN),
                minimize_inactive: anchor_win::is_checked(h, G_MINIMIZE_INACTIVE),
                main_slot: anchor_win::is_checked(h, G_MAIN_SLOT),
                cycle_skip_logged_out: anchor_win::is_checked(h, G_SKIP_LOGGED_OUT),
            },
            background_volume,
            default_size,
            snap_grid,
            snap_distance,
            zoom_on_hover: zoom,
            border_active: (text(T_ACTIVE_COLOR), active_w),
            border_inactive: (text(T_INACTIVE_COLOR), inactive_w),
            label_font: text(T_FONT),
            label_size,
            label_color: text(T_LABEL_COLOR),
            label_anchor: anchor.as_str().to_owned(),
            characters,
            groups,
            profiles,
        };
        let out = render(base, &draft);
        match Settings::parse(&out) {
            Ok(s) => SettingsOutcome::Save {
                text: out,
                settings: Box::new(s),
            },
            Err(e) => {
                let rows: [(&str, usize, &[usize], usize); 3] = [
                    ("characters", 2, &char_rows, C_ROWS),
                    ("groups", 3, &group_rows, GR_ROWS),
                    ("profiles", 4, &profile_rows, P_ROWS),
                ];
                let mut page = None;
                let mut lines = Vec::new();
                for err in e.0.iter().take(3) {
                    let (p, t) = friendly(&err.path, &err.message, &rows);
                    page = page.or(p);
                    lines.push(t);
                }
                if e.0.len() > 3 {
                    lines.push(format!("(and {} more)", e.0.len() - 3));
                }
                self.fail(page, &lines.join("\n"))
            }
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        anchor_win::close_dialog(self.hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_name_the_row_the_user_sees() {
        let rows: [(&str, usize, &[usize], usize); 1] = [("characters", 2, &[0, 4], C_ROWS)];
        let (page, text) = friendly("characters[1].hotkey", "\"Q\": needs a modifier", &rows);
        assert_eq!(page, Some(2));
        assert_eq!(text, "Characters, row 5, hotkey: \"Q\": needs a modifier");
        let (page, text) = friendly("thumbnails.snap_grid", "999 is out of range", &rows);
        assert_eq!(page, Some(1));
        assert_eq!(text, "snap grid: 999 is out of range");
    }

    #[test]
    fn lists_split_and_page() {
        assert_eq!(split_list(" A, B ,,C "), ["A", "B", "C"]);
        assert_eq!(page_count(0, 10), 1);
        assert_eq!(page_count(10, 10), 2);
        assert_eq!(page_count(9, 10), 1);
    }
}

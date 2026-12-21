//! Anchor's settings window: a modeless dialog built from an in-memory
//! template (no resource compiler) and driven with the dialog helper
//! functions (`SetDlgItemTextW`, `CheckDlgButton`, ...). Every function here
//! takes the dialog's own handle, so they only ever touch Anchor's dialog.
//!
//! Positions and sizes are in dialog units, which Windows scales with the
//! font and the monitor DPI.

use std::cell::RefCell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
use windows::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, CheckDlgButton, IsDlgButtonChecked,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateDialogIndirectParamW, DLGTEMPLATE, DestroyWindow, GetDlgItem, GetWindowTextLengthW,
    GetWindowTextW, IsDialogMessageW, MSG, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, SetDlgItemTextW,
    SetForegroundWindow, ShowWindow, WM_CLOSE, WM_COMMAND, WM_INITDIALOG,
};
use windows::core::{HSTRING, PCWSTR};

use crate::Hwnd;

pub const IDOK: u16 = 1;
pub const IDCANCEL: u16 = 2;

// Styles, as plain numbers (the windows crate types them inconsistently).
const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_GROUP: u32 = 0x0002_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const DS_SETFONT: u32 = 0x40;
const DS_CENTER: u32 = 0x0800;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const WS_EX_CLIENTEDGE: u32 = 0x0200;
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
const BS_PUSHBUTTON: u32 = 0x0;
const BS_DEFPUSHBUTTON: u32 = 0x1;
const BS_AUTOCHECKBOX: u32 = 0x3;
const BS_GROUPBOX: u32 = 0x7;
const BS_AUTORADIOBUTTON: u32 = 0x9;
const ES_AUTOHSCROLL: u32 = 0x80;
const SS_NOPREFIX: u32 = 0x80;
const ATOM_BUTTON: u16 = 0x0080;
const ATOM_EDIT: u16 = 0x0081;
const ATOM_STATIC: u16 = 0x0082;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    /// Plain text (wraps if taller than one line).
    Label,
    /// Single-line text box.
    Edit,
    Check,
    /// `true` starts a new radio group.
    Radio(bool),
    Button,
    /// The button Enter presses.
    DefaultButton,
    GroupBox,
}

#[derive(Debug, Clone)]
pub struct Control {
    pub kind: ControlKind,
    pub id: u16,
    pub text: String,
    /// x, y, width, height in dialog units.
    pub rect: (i16, i16, i16, i16),
}

#[derive(Debug, Clone)]
pub struct DialogSpec {
    pub title: String,
    /// Width and height in dialog units.
    pub size: (i16, i16),
    pub font: String,
    pub font_points: u16,
    pub controls: Vec<Control>,
}

thread_local! {
    /// Open dialogs, for keyboard navigation in the message loop.
    static DIALOGS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// Called by the message loop: lets Tab, Enter and Esc work in dialogs.
pub(crate) fn dialog_message(msg: &MSG) -> bool {
    DIALOGS.with(|d| {
        d.borrow().iter().any(|&h| {
            // SAFETY: `h` is one of our live dialogs; `msg` came from
            // PeekMessageW on this thread.
            unsafe { IsDialogMessageW(HWND(h as *mut _), msg).as_bool() }
        })
    })
}

fn push_str(buf: &mut Vec<u16>, s: &str) {
    buf.extend(s.encode_utf16());
    buf.push(0);
}

fn align4(buf: &mut Vec<u16>) {
    if buf.len() % 2 == 1 {
        buf.push(0);
    }
}

fn push_u32(buf: &mut Vec<u16>, v: u32) {
    buf.push(v as u16);
    buf.push((v >> 16) as u16);
}

/// Serialise a DLGTEMPLATE with DS_SETFONT and its items.
fn build_template(spec: &DialogSpec) -> Vec<u16> {
    let mut b: Vec<u16> = Vec::new();
    push_u32(
        &mut b,
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | DS_SETFONT | DS_CENTER,
    );
    push_u32(&mut b, WS_EX_APPWINDOW | WS_EX_CONTROLPARENT);
    b.push(spec.controls.len() as u16);
    for v in [0, 0, spec.size.0, spec.size.1] {
        b.push(v as u16);
    }
    b.push(0); // no menu
    b.push(0); // default class
    push_str(&mut b, &spec.title);
    b.push(spec.font_points);
    push_str(&mut b, &spec.font);
    for c in &spec.controls {
        align4(&mut b);
        let base = WS_CHILD | WS_VISIBLE;
        let (style, ex, atom) = match c.kind {
            ControlKind::Label => (base | SS_NOPREFIX, 0, ATOM_STATIC),
            ControlKind::Edit => (
                base | WS_TABSTOP | ES_AUTOHSCROLL,
                WS_EX_CLIENTEDGE,
                ATOM_EDIT,
            ),
            ControlKind::Check => (base | WS_TABSTOP | BS_AUTOCHECKBOX, 0, ATOM_BUTTON),
            ControlKind::Radio(first) => (
                base | BS_AUTORADIOBUTTON | if first { WS_GROUP | WS_TABSTOP } else { 0 },
                0,
                ATOM_BUTTON,
            ),
            ControlKind::Button => (base | WS_TABSTOP | BS_PUSHBUTTON, 0, ATOM_BUTTON),
            ControlKind::DefaultButton => (base | WS_TABSTOP | BS_DEFPUSHBUTTON, 0, ATOM_BUTTON),
            ControlKind::GroupBox => (base | BS_GROUPBOX, 0, ATOM_BUTTON),
        };
        push_u32(&mut b, style);
        push_u32(&mut b, ex);
        for v in [c.rect.0, c.rect.1, c.rect.2, c.rect.3] {
            b.push(v as u16);
        }
        b.push(c.id);
        b.push(0xFFFF);
        b.push(atom);
        push_str(&mut b, &c.text);
        b.push(0); // no creation data
    }
    b
}

extern "system" fn dlgproc(hwnd: HWND, msg: u32, wparam: WPARAM, _lparam: LPARAM) -> isize {
    use crate::dispatch::{WindowMessage, deliver};
    let m = match msg {
        WM_INITDIALOG => return 1,
        WM_COMMAND => WindowMessage::Command {
            id: (wparam.0 & 0xFFFF) as u16,
            code: ((wparam.0 >> 16) & 0xFFFF) as u16,
        },
        WM_CLOSE => WindowMessage::Close,
        _ => return 0,
    };
    // Unhandled (or the app is busy, e.g. a nested notification while it
    // fills in the fields): FALSE lets the dialog manager do its default.
    deliver(Hwnd::from_raw(hwnd), m).map_or(0, |_| 1)
}

/// Create the dialog (hidden) owned by `owner`. Fill it in, then call
/// [`show_dialog`].
pub fn create_dialog(owner: Hwnd, spec: &DialogSpec) -> crate::Result<Hwnd> {
    let words = build_template(spec);
    // DLGTEMPLATE must be DWORD aligned: copy into u32 storage.
    let mut storage = vec![0u32; words.len().div_ceil(2)];
    for (i, w) in words.iter().enumerate() {
        let shift = (i % 2) * 16;
        storage[i / 2] |= u32::from(*w) << shift;
    }
    // SAFETY: `storage` holds a well-formed, DWORD-aligned DLGTEMPLATE (built
    // above) that outlives the call (the system copies it while creating the
    // dialog). The dialog procedure only touches thread-local state.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        CreateDialogIndirectParamW(
            Some(instance.into()),
            storage.as_ptr() as *const DLGTEMPLATE,
            Some(owner.raw()),
            Some(dlgproc),
            LPARAM(0),
        )?
    };
    DIALOGS.with(|d| d.borrow_mut().push(hwnd.0 as isize));
    Ok(Hwnd::from_raw(hwnd))
}

pub fn show_dialog(dlg: Hwnd) {
    // SAFETY: our own dialog; the user just asked for it, so it may come to
    // the front.
    unsafe {
        let _ = ShowWindow(dlg.raw(), SW_SHOWNORMAL);
        let _ = SetForegroundWindow(dlg.raw());
    }
}

pub fn close_dialog(dlg: Hwnd) {
    DIALOGS.with(|d| d.borrow_mut().retain(|&h| h != dlg.0));
    // SAFETY: destroying our own dialog; harmless if already gone.
    unsafe {
        let _ = DestroyWindow(dlg.raw());
    }
}

pub fn set_text(dlg: Hwnd, id: u16, text: &str) {
    let s = HSTRING::from(text);
    // SAFETY: our own dialog; the string outlives the call.
    unsafe {
        let _ = SetDlgItemTextW(dlg.raw(), id.into(), PCWSTR(s.as_ptr()));
    }
}

pub fn get_text(dlg: Hwnd, id: u16) -> String {
    // SAFETY: our own dialog; the buffer is sized from the text length.
    unsafe {
        let Ok(ctl) = GetDlgItem(Some(dlg.raw()), id.into()) else {
            return String::new();
        };
        let len = GetWindowTextLengthW(ctl).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(ctl, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..n.min(len)])
    }
}

pub fn set_checked(dlg: Hwnd, id: u16, on: bool) {
    // SAFETY: our own dialog's check box or radio button.
    unsafe {
        let _ = CheckDlgButton(
            dlg.raw(),
            id.into(),
            if on { BST_CHECKED } else { BST_UNCHECKED },
        );
    }
}

pub fn is_checked(dlg: Hwnd, id: u16) -> bool {
    // SAFETY: read-only query of our own dialog's control.
    unsafe { IsDlgButtonChecked(dlg.raw(), id.into()) == BST_CHECKED.0 }
}

pub fn show_control(dlg: Hwnd, id: u16, visible: bool) {
    // SAFETY: our own dialog's control.
    unsafe {
        if let Ok(c) = GetDlgItem(Some(dlg.raw()), id.into()) {
            let _ = ShowWindow(c, if visible { SW_SHOW } else { SW_HIDE });
        }
    }
}

pub fn enable_control(dlg: Hwnd, id: u16, enabled: bool) {
    // SAFETY: our own dialog's control.
    unsafe {
        if let Ok(c) = GetDlgItem(Some(dlg.raw()), id.into()) {
            let _ = EnableWindow(c, enabled);
        }
    }
}

pub fn focus_control(dlg: Hwnd, id: u16) {
    // SAFETY: our own dialog's control.
    unsafe {
        if let Ok(c) = GetDlgItem(Some(dlg.raw()), id.into()) {
            let _ = SetFocus(Some(c));
        }
    }
}

/// The standard Windows colour picker. Returns the chosen colour, if any.
/// `custom` keeps the user's custom colours between uses.
pub fn choose_color(
    owner: Hwnd,
    initial: (u8, u8, u8),
    custom: &mut [u32; 16],
) -> Option<(u8, u8, u8)> {
    let mut custom_refs: [COLORREF; 16] = custom.map(COLORREF);
    let mut cc = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner.raw(),
        rgbResult: COLORREF(
            u32::from(initial.0) | (u32::from(initial.1) << 8) | (u32::from(initial.2) << 16),
        ),
        lpCustColors: custom_refs.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    // SAFETY: `cc` and the custom colour array outlive this modal call.
    let ok = unsafe { ChooseColorW(&mut cc).as_bool() };
    *custom = custom_refs.map(|c| c.0);
    ok.then(|| {
        let c = cc.rgbResult.0;
        (c as u8, (c >> 8) as u8, (c >> 16) as u8)
    })
}

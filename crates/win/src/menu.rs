//! Right-click popup menus (thumbnails and tray).

use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, MENU_ITEM_FLAGS, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenuEx,
};
use windows::core::{HSTRING, PCWSTR};

use crate::Hwnd;

#[derive(Debug, Clone)]
pub enum MenuItem {
    Item {
        id: u32,
        text: String,
        enabled: bool,
        checked: bool,
    },
    Separator,
}

impl MenuItem {
    pub fn item(id: u32, text: impl Into<String>) -> Self {
        MenuItem::Item {
            id,
            text: text.into(),
            enabled: true,
            checked: false,
        }
    }
    pub fn disabled(text: impl Into<String>) -> Self {
        MenuItem::Item {
            id: 0,
            text: text.into(),
            enabled: false,
            checked: false,
        }
    }
}

/// Show a menu at screen point `at` and return the chosen id, if any.
///
/// `owner` must be one of Anchor's top-level windows: it is made foreground
/// for the menu's lifetime, which is what lets the menu close when you click
/// elsewhere (documented TrackPopupMenu requirement).
pub fn popup_menu(owner: Hwnd, items: &[MenuItem], at: (i32, i32)) -> Option<u32> {
    // SAFETY: the menu is created, used and destroyed within this function;
    // the strings outlive each AppendMenuW call.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for it in items {
            match it {
                MenuItem::Separator => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
                MenuItem::Item {
                    id,
                    text,
                    enabled,
                    checked,
                } => {
                    let mut flags: MENU_ITEM_FLAGS = MF_STRING;
                    if !enabled {
                        flags |= MF_GRAYED;
                    }
                    if *checked {
                        flags |= MF_CHECKED;
                    }
                    // `&` starts a menu mnemonic; double it so names show as-is.
                    let text = HSTRING::from(text.replace('&', "&&"));
                    let _ = AppendMenuW(menu, flags, *id as usize, PCWSTR(text.as_ptr()));
                }
            }
        }
        let _ = SetForegroundWindow(owner.raw());
        let cmd = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON).0,
            at.0,
            at.1,
            owner.raw(),
            None,
        );
        let _ = DestroyMenu(menu);
        (cmd.0 != 0).then_some(cmd.0 as u32)
    }
}

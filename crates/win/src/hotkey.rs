//! Global hotkeys via RegisterHotKey (plan section 3.6): no hooks, cheap, and
//! antivirus-friendly. Unregistered on drop.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};

use crate::Hwnd;

#[derive(Debug)]
pub struct HotkeyRegistration {
    hwnd: Hwnd,
    id: i32,
}

impl HotkeyRegistration {
    /// `modifiers` uses Win32 MOD_* bits; `vk` is a virtual-key code.
    /// Fails if another program already owns the combination.
    pub fn register(hwnd: Hwnd, id: i32, modifiers: u32, vk: u32) -> crate::Result<Self> {
        // SAFETY: registers a hotkey that posts WM_HOTKEY to our own window.
        // MOD_NOREPEAT: holding the key does not auto-repeat the action.
        unsafe {
            RegisterHotKey(
                Some(hwnd.raw()),
                id,
                HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT,
                vk,
            )?;
        }
        Ok(HotkeyRegistration { hwnd, id })
    }
}

impl Drop for HotkeyRegistration {
    fn drop(&mut self) {
        // SAFETY: undoes the registration made in `register`.
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd.raw()), self.id);
        }
    }
}

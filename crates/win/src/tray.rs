//! Notification-area (tray) icon (F8). The icon image is drawn in code so the
//! build needs no resource compiler.

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, HGDIOBJ,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON,
};

use crate::Hwnd;
use crate::dispatch::WM_TRAY;

/// Anchor's tray icon. Removed on drop.
#[derive(Debug)]
pub struct TrayIcon {
    hwnd: Hwnd,
    icon: isize,
    tip: String,
}

fn copy_into(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16()) {
        *d = c;
        n += 1;
    }
    let end = n.min(dst.len() - 1);
    dst[end] = 0;
}

impl TrayIcon {
    /// Add an icon owned by `hwnd`; clicks arrive as `WindowMessage::Tray`.
    pub fn add(hwnd: Hwnd, tip: &str) -> crate::Result<Self> {
        let icon = make_icon()?;
        let t = TrayIcon {
            hwnd,
            icon: icon.0 as isize,
            tip: tip.to_owned(),
        };
        t.register()?;
        Ok(t)
    }

    fn base(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd.raw(),
            uID: 1,
            ..Default::default()
        }
    }

    /// (Re-)add the icon, e.g. after Explorer restarts (TaskbarCreated).
    pub fn register(&self) -> crate::Result<()> {
        let mut d = self.base();
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = HICON(self.icon as *mut _);
        copy_into(&mut d.szTip, &self.tip);
        // SAFETY: `d` is fully initialised; the shell copies what it needs.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.base());
            Shell_NotifyIconW(NIM_ADD, &d).ok()?;
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
        Ok(())
    }

    pub fn set_tip(&mut self, tip: &str) {
        self.tip = tip.to_owned();
        let mut d = self.base();
        d.uFlags = NIF_TIP | NIF_SHOWTIP;
        copy_into(&mut d.szTip, tip);
        // SAFETY: as in `register`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    /// Windows notification ("balloon") from the tray icon.
    pub fn notify(&self, title: &str, text: &str, warning: bool) {
        let mut d = self.base();
        d.uFlags = NIF_INFO;
        copy_into(&mut d.szInfoTitle, title);
        copy_into(&mut d.szInfo, text);
        d.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
        // SAFETY: as in `register`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        // SAFETY: removes our own icon and frees the HICON created in `add`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.base());
            let _ = DestroyIcon(HICON(self.icon as *mut _));
        }
    }
}

/// ARGB pixels (row-major, top-down) of a simple anchor on a blue disc.
pub(crate) fn icon_pixels(size: usize) -> Vec<u32> {
    const SS: usize = 4; // supersampling per axis, for smooth edges
    let inside_white = |u: f32, v: f32| -> bool {
        let ring = ((u * u + (v + 0.55) * (v + 0.55)).sqrt() - 0.14).abs() < 0.07;
        let shaft = u.abs() < 0.08 && v > -0.42 && v < 0.62;
        let bar = (v + 0.22).abs() < 0.07 && u.abs() < 0.36;
        let arc_r = (u * u + (v - 0.05) * (v - 0.05)).sqrt();
        let arc = (arc_r - 0.55).abs() < 0.08 && v > 0.12;
        ring || shaft || bar || arc
    };
    let mut out = vec![0u32; size * size];
    for py in 0..size {
        for px in 0..size {
            let (mut disc, mut white) = (0u32, 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = ((px * SS + sx) as f32 + 0.5) / (size * SS) as f32 * 2.0 - 1.0;
                    let v = ((py * SS + sy) as f32 + 0.5) / (size * SS) as f32 * 2.0 - 1.0;
                    if u * u + v * v <= 1.0 {
                        disc += 1;
                        if inside_white(u, v) {
                            white += 1;
                        }
                    }
                }
            }
            let n = (SS * SS) as u32;
            if disc == 0 {
                continue;
            }
            let alpha = disc * 255 / n;
            let mix = |blue: u32, wht: u32| (blue * (disc - white) + wht * white) / disc;
            let (r, g, b) = (mix(0x3F, 0xFF), mix(0xA9, 0xFF), mix(0xF5, 0xFF));
            out[py * size + px] = (alpha << 24) | (r << 16) | (g << 8) | b;
        }
    }
    out
}

fn make_icon() -> crate::Result<HICON> {
    // SAFETY: no preconditions.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize;
    let pixels = icon_pixels(size);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
    // SAFETY: creates a 32-bpp DIB of `size`x`size`; on success `bits` points
    // to exactly size*size u32s, which we fill once. Both bitmaps are deleted
    // after CreateIconIndirect copies them.
    unsafe {
        let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(color.0));
            return Err(crate::Error::from_thread());
        }
        core::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        icon
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_transparent_corners_and_opaque_centre() {
        let p = super::icon_pixels(32);
        assert_eq!(p.len(), 32 * 32);
        assert_eq!(p[0] >> 24, 0, "corner is transparent");
        assert_eq!(p[16 * 32 + 16] >> 24, 255, "centre is opaque");
    }
}

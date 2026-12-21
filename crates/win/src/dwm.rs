//! DWM live thumbnails (F2). The compositor scales the client's own surface
//! on the GPU; Anchor never captures or reads pixels.
//!
//! Rule R3: this wrapper deliberately has **no way** to set a source
//! rectangle. A thumbnail always shows the whole client area.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};

use crate::Hwnd;
use crate::window::Rect;

/// A registered DWM thumbnail. Unregistered on drop.
#[derive(Debug)]
pub struct Thumbnail {
    id: isize,
    source: Hwnd,
}

impl Thumbnail {
    /// Show `source` (another app's window) inside `dest` (our window).
    pub fn register(dest: Hwnd, source: Hwnd) -> crate::Result<Self> {
        // SAFETY: both handles are plain values; DWM validates them and
        // returns an error for dead or invalid windows.
        let id = unsafe { DwmRegisterThumbnail(dest.raw(), source.raw())? };
        Ok(Thumbnail { id, source })
    }

    pub fn source(&self) -> Hwnd {
        self.source
    }

    /// Place the full source client area into `dest` (client coordinates of
    /// the host window). DWM scales; the caller picks an aspect-correct rect.
    pub fn show(&self, dest: Rect) -> crate::Result<()> {
        self.update(dest, true)
    }

    pub fn hide(&self) -> crate::Result<()> {
        self.update(Rect::default(), false)
    }

    fn update(&self, dest: Rect, visible: bool) -> crate::Result<()> {
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_VISIBLE
                | DWM_TNP_SOURCECLIENTAREAONLY
                | DWM_TNP_OPACITY,
            rcDestination: RECT {
                left: dest.x,
                top: dest.y,
                right: dest.x + dest.w,
                bottom: dest.y + dest.h,
            },
            opacity: 255,
            fVisible: visible.into(),
            fSourceClientAreaOnly: true.into(),
            ..Default::default()
        };
        // SAFETY: `props` is fully initialised and lives across the call.
        unsafe { DwmUpdateThumbnailProperties(self.id, &props) }
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        // SAFETY: id came from DwmRegisterThumbnail and is released once.
        unsafe {
            let _ = DwmUnregisterThumbnail(self.id);
        }
    }
}

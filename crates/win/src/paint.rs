//! GDI painting for Anchor's own windows: a border, a dark inner area and a
//! text label. The DWM thumbnail is composited on top of the inner area, so
//! the label is drawn in a strip the thumbnail does not cover.

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FF_DONTCARE, FW_SEMIBOLD, FillRect, HGDIOBJ,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{HSTRING, PCWSTR};

use crate::Hwnd;

/// sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    fn colorref(self) -> COLORREF {
        COLORREF(u32::from(self.0) | (u32::from(self.1) << 8) | (u32::from(self.2) << 16))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextArea {
    /// Single line in a strip of `height` px at the top or bottom.
    Strip {
        top: bool,
        height: i32,
        align: TextAlign,
    },
    /// Centered in the whole inner area.
    Center,
}

#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    pub border: Rgb,
    pub border_px: i32,
    pub inner: Rgb,
    pub text: &'a str,
    pub text_color: Rgb,
    /// Font face name (falls back to the system font if not installed).
    pub font: &'a str,
    /// Font height in pixels.
    pub font_px: i32,
    pub text_area: TextArea,
}

/// Handle WM_PAINT for `h` by drawing `frame`.
pub fn paint_frame(h: Hwnd, frame: &Frame<'_>) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: standard BeginPaint/EndPaint pairing on our own window inside
    // WM_PAINT. Every GDI object created here is selected out and deleted
    // before EndPaint.
    unsafe {
        let hdc = BeginPaint(h.raw(), &mut ps);
        if hdc.is_invalid() {
            return;
        }
        let mut client = RECT::default();
        let _ = GetClientRect(h.raw(), &mut client);

        let border = CreateSolidBrush(frame.border.colorref());
        FillRect(hdc, &client, border);
        let _ = DeleteObject(HGDIOBJ(border.0));

        let b = frame.border_px.max(0);
        let inner_rect = RECT {
            left: client.left + b,
            top: client.top + b,
            right: client.right - b,
            bottom: client.bottom - b,
        };
        let inner = CreateSolidBrush(frame.inner.colorref());
        FillRect(hdc, &inner_rect, inner);
        let _ = DeleteObject(HGDIOBJ(inner.0));

        if !frame.text.is_empty() {
            let face = HSTRING::from(frame.font);
            let font = CreateFontW(
                -frame.font_px.max(6),
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                FF_DONTCARE.0 as u32,
                PCWSTR(face.as_ptr()),
            );
            let old = SelectObject(hdc, HGDIOBJ(font.0));
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, frame.text_color.colorref());
            let mut text: Vec<u16> = frame.text.encode_utf16().collect();
            let (mut rect, fmt) = match frame.text_area {
                TextArea::Strip { top, height, align } => (
                    RECT {
                        left: inner_rect.left + 4,
                        top: if top {
                            inner_rect.top
                        } else {
                            inner_rect.bottom - height
                        },
                        right: inner_rect.right - 4,
                        bottom: if top {
                            inner_rect.top + height
                        } else {
                            inner_rect.bottom
                        },
                    },
                    match align {
                        TextAlign::Left => DT_LEFT,
                        TextAlign::Center => DT_CENTER,
                        TextAlign::Right => DT_RIGHT,
                    } | DT_VCENTER
                        | DT_SINGLELINE
                        | DT_END_ELLIPSIS
                        | DT_NOPREFIX,
                ),
                TextArea::Center => (
                    inner_rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                ),
            };
            DrawTextW(hdc, &mut text, &mut rect, fmt);
            SelectObject(hdc, old);
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        let _ = EndPaint(h.raw(), &ps);
    }
}

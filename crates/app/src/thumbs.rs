//! One thumbnail window per client: painting and geometry (F2, F4).

use anchor_config::{Color, LabelAnchor, Settings};
use anchor_core::geom::{fit_aspect, scale};
use anchor_core::place::{Monitor, Rect as CRect};
use anchor_win::{Frame, Hwnd, Rect, Rgb, TextAlign, TextArea, Thumbnail};

/// Thumbnails smaller than this are unusable; larger than this is silly.
pub const MIN_SIZE: (i32, i32) = (96, 54);
pub const MAX_SIZE: (i32, i32) = (3840, 2160);

#[derive(Debug)]
pub struct Thumb {
    pub host: Hwnd,
    pub dwm: Thumbnail,
    /// Position came from a fallback (saved monitor missing): do not save it
    /// back over the user's layout unless they move it.
    pub fallback: bool,
    pub shown: bool,
}

pub fn rgb(c: Color) -> Rgb {
    Rgb(c.0, c.1, c.2)
}

pub fn to_core(r: Rect) -> CRect {
    CRect {
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
    }
}

pub fn from_core(r: CRect) -> Rect {
    Rect {
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
    }
}

pub fn monitors() -> Vec<Monitor> {
    anchor_win::monitors()
        .into_iter()
        .map(|m| Monitor {
            name: m.name,
            bounds: to_core(m.bounds),
            work: to_core(m.work),
            primary: m.primary,
        })
        .collect()
}

struct Metrics {
    border: i32,
    font_px: i32,
    strip: i32,
}

fn metrics(settings: &Settings, host: Hwnd, active: bool) -> Metrics {
    let dpi = anchor_win::window_dpi(host);
    let t = &settings.thumbnails;
    let border = if active {
        t.border_active.width
    } else {
        t.border_inactive.width
    };
    let font_px = (t.label.size * dpi as i32 + 36) / 72; // points -> pixels
    Metrics {
        border: scale(border, dpi),
        font_px,
        strip: font_px + scale(6, dpi),
    }
}

/// Paint the frame and place the DWM thumbnail (whole client area, aspect
/// correct) in the part the label strip does not use.
pub fn paint(settings: &Settings, t: &Thumb, client: Hwnd, label: &str, active: bool) {
    let m = metrics(settings, t.host, active);
    let th = &settings.thumbnails;
    let anchor = th.label.anchor;
    let align = match anchor {
        LabelAnchor::TopLeft | LabelAnchor::BottomLeft => TextAlign::Left,
        LabelAnchor::TopCenter | LabelAnchor::BottomCenter => TextAlign::Center,
        LabelAnchor::TopRight | LabelAnchor::BottomRight => TextAlign::Right,
    };
    let border = if active {
        th.border_active
    } else {
        th.border_inactive
    };
    anchor_win::paint_frame(
        t.host,
        &Frame {
            border: rgb(border.color),
            border_px: m.border,
            inner: Rgb(0, 0, 0),
            text: label,
            text_color: rgb(th.label.color),
            font: &th.label.font,
            font_px: m.font_px,
            text_area: TextArea::Strip {
                top: anchor.is_top(),
                height: m.strip,
                align,
            },
        },
    );
    if let Some((w, h)) = anchor_win::client_size(t.host) {
        let area = (w - 2 * m.border, h - 2 * m.border - m.strip);
        let src = anchor_win::client_size(client).unwrap_or((16, 9));
        let (x, y, fw, fh) = fit_aspect(area, src);
        let top = if anchor.is_top() {
            m.border + m.strip
        } else {
            m.border
        };
        let dest = Rect {
            x: m.border + x,
            y: top + y,
            w: fw,
            h: fh,
        };
        let _ = t.dwm.show(dest);
    }
}

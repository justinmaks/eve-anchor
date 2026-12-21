//! Monitor-relative placement, fallback when a monitor is missing, snapping
//! and resize zones (F2, F7, F22; compatibility matrix "monitor unplugged").
//!
//! All values are physical pixels. Saved positions are relative to the
//! top-left of a named monitor (e.g. `\\.\DISPLAY2`), so they survive
//! monitors being rearranged.

/// Absolute rectangle in virtual-screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    fn overlap_area(&self, o: &Rect) -> i64 {
        let w = (self.right().min(o.right()) - self.x.max(o.x)).max(0) as i64;
        let h = (self.bottom().min(o.bottom()) - self.y.max(o.y)).max(0) as i64;
        w * h
    }
}

/// A saved position: offset from a named monitor's top-left, plus size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub monitor: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Device name, e.g. `\\.\DISPLAY1`.
    pub name: String,
    pub bounds: Rect,
    /// Bounds minus taskbar.
    pub work: Rect,
    pub primary: bool,
}

fn primary(monitors: &[Monitor]) -> Option<&Monitor> {
    monitors.iter().find(|m| m.primary).or(monitors.first())
}

/// Keep `r` inside `area`, shrinking it only if it is bigger than the area.
pub fn clamp_into(r: Rect, area: Rect) -> Rect {
    let w = r.w.min(area.w).max(1);
    let h = r.h.min(area.h).max(1);
    let x = r.x.clamp(area.x, area.right() - w);
    let y = r.y.clamp(area.y, area.bottom() - h);
    Rect { x, y, w, h }
}

/// Where a saved placement goes now. Returns the absolute rect and whether a
/// fallback was used (monitor missing): in that case the caller must **not**
/// save the fallback position over the user's layout.
pub fn resolve(p: &Placement, monitors: &[Monitor]) -> (Rect, bool) {
    let found = monitors
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(&p.monitor));
    let (mon, fallback) = match found {
        Some(m) => (m, false),
        None => match primary(monitors) {
            Some(m) => (m, true),
            None => {
                return (
                    Rect {
                        x: p.x,
                        y: p.y,
                        w: p.w,
                        h: p.h,
                    },
                    true,
                );
            }
        },
    };
    let abs = Rect {
        x: mon.bounds.x + p.x,
        y: mon.bounds.y + p.y,
        w: p.w,
        h: p.h,
    };
    // Resolution may have changed since saving: keep it fully visible.
    let area = if fallback { mon.work } else { mon.bounds };
    (clamp_into(abs, area), fallback)
}

/// Express an absolute rect relative to the monitor it overlaps most.
pub fn to_placement(r: Rect, monitors: &[Monitor]) -> Placement {
    let best = monitors
        .iter()
        .max_by_key(|m| m.bounds.overlap_area(&r))
        .filter(|m| m.bounds.overlap_area(&r) > 0)
        .or_else(|| primary(monitors));
    match best {
        Some(m) => Placement {
            monitor: m.name.clone(),
            x: r.x - m.bounds.x,
            y: r.y - m.bounds.y,
            w: r.w,
            h: r.h,
        },
        None => Placement {
            monitor: String::new(),
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        },
    }
}

fn snap_axis(pos: i32, size: i32, edges: &[(i32, i32)], grid: i32, distance: i32) -> i32 {
    // Candidates from other rects: abut either side, or align either edge.
    let mut best: Option<(i32, i32)> = None; // (distance, new pos)
    if distance > 0 {
        for &(start, end) in edges {
            for cand in [end, start - size, start, end - size] {
                let d = (cand - pos).abs();
                if d <= distance && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, cand));
                }
            }
        }
    }
    match best {
        Some((_, p)) => p,
        None if grid > 1 => ((pos as f64 / grid as f64).round() as i32) * grid,
        None => pos,
    }
}

/// Snap a thumbnail being dragged to the edges of `others` (within
/// `distance` px), otherwise to a `grid`. 0 disables either.
pub fn snap_position(moving: Rect, others: &[Rect], grid: i32, distance: i32) -> (i32, i32) {
    // Only consider rects that are near on the other axis, so edges far away
    // do not attract.
    let near_x: Vec<(i32, i32)> = others
        .iter()
        .filter(|o| o.y < moving.bottom() + distance && o.bottom() > moving.y - distance)
        .map(|o| (o.x, o.right()))
        .collect();
    let near_y: Vec<(i32, i32)> = others
        .iter()
        .filter(|o| o.x < moving.right() + distance && o.right() > moving.x - distance)
        .map(|o| (o.y, o.bottom()))
        .collect();
    (
        snap_axis(moving.x, moving.w, &near_x, grid, distance),
        snap_axis(moving.y, moving.h, &near_y, grid, distance),
    )
}

/// Snap a size to the grid (0/1 = off) and clamp to sane bounds.
pub fn snap_size(w: i32, h: i32, grid: i32, min: (i32, i32), max: (i32, i32)) -> (i32, i32) {
    let snap = |v: i32| {
        if grid > 1 {
            ((v as f64 / grid as f64).round() as i32) * grid
        } else {
            v
        }
    };
    (snap(w).clamp(min.0, max.0), snap(h).clamp(min.1, max.1))
}

/// Which part of a thumbnail the pointer is on, for move vs resize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Move,
    ResizeRight,
    ResizeBottom,
    ResizeCorner,
}

/// `(x, y)` in client coordinates of a `w`x`h` window; `edge` = grab width.
pub fn zone_at(x: i32, y: i32, w: i32, h: i32, edge: i32) -> Zone {
    let right = x >= w - edge;
    let bottom = y >= h - edge;
    match (right, bottom) {
        (true, true) => Zone::ResizeCorner,
        (true, false) => Zone::ResizeRight,
        (false, true) => Zone::ResizeBottom,
        (false, false) => Zone::Move,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    fn mons() -> Vec<Monitor> {
        vec![
            Monitor {
                name: r"\\.\DISPLAY1".into(),
                bounds: r(0, 0, 2560, 1440),
                work: r(0, 0, 2560, 1400),
                primary: true,
            },
            Monitor {
                name: r"\\.\DISPLAY2".into(),
                bounds: r(2560, 0, 1920, 1080),
                work: r(2560, 0, 1920, 1040),
                primary: false,
            },
        ]
    }

    fn p(mon: &str, x: i32, y: i32) -> Placement {
        Placement {
            monitor: mon.into(),
            x,
            y,
            w: 384,
            h: 216,
        }
    }

    #[test]
    fn resolves_relative_to_named_monitor() {
        assert_eq!(
            resolve(&p(r"\\.\DISPLAY2", 20, 40), &mons()),
            (r(2580, 40, 384, 216), false)
        );
        // Case-insensitive device names.
        assert!(!resolve(&p(r"\\.\display2", 0, 0), &mons()).1);
    }

    #[test]
    fn missing_monitor_falls_back_to_primary_work_area() {
        let (rect, fallback) = resolve(&p(r"\\.\DISPLAY3", 3000, 3000), &mons());
        assert!(fallback);
        assert_eq!(rect, r(2560 - 384, 1400 - 216, 384, 216));
    }

    #[test]
    fn offscreen_after_resolution_change_is_pulled_back() {
        let (rect, fallback) = resolve(&p(r"\\.\DISPLAY2", 1900, 1000), &mons());
        assert!(!fallback);
        assert_eq!(rect, r(2560 + 1920 - 384, 1080 - 216, 384, 216));
    }

    #[test]
    fn placement_round_trips_on_monitor_with_most_overlap() {
        let pl = to_placement(r(2600, 100, 384, 216), &mons());
        assert_eq!(pl, p(r"\\.\DISPLAY2", 40, 100));
        assert_eq!(resolve(&pl, &mons()).0, r(2600, 100, 384, 216));
        // Straddling: mostly on DISPLAY1.
        assert_eq!(
            to_placement(r(2300, 0, 384, 216), &mons()).monitor,
            r"\\.\DISPLAY1"
        );
        assert_eq!(
            to_placement(r(2400, 0, 384, 216), &mons()).monitor,
            r"\\.\DISPLAY2"
        );
        // Fully off every monitor: primary.
        assert_eq!(
            to_placement(r(-5000, 0, 10, 10), &mons()).monitor,
            r"\\.\DISPLAY1"
        );
    }

    #[test]
    fn snaps_to_neighbour_edges_before_grid() {
        let other = r(100, 100, 200, 100); // right edge 300
        // Moving rect 5px right of the neighbour's right edge: abuts it.
        assert_eq!(
            snap_position(r(305, 103, 50, 50), &[other], 8, 12),
            (300, 100)
        );
        // Far from everything: grid.
        assert_eq!(
            snap_position(r(1003, 1005, 50, 50), &[other], 8, 12),
            (1000, 1008)
        );
        // Snapping off entirely.
        assert_eq!(
            snap_position(r(1003, 1005, 50, 50), &[other], 0, 0),
            (1003, 1005)
        );
    }

    #[test]
    fn far_rects_on_other_axis_do_not_attract() {
        let other = r(100, 5000, 200, 100);
        assert_eq!(
            snap_position(r(305, 100, 50, 50), &[other], 0, 12),
            (305, 100)
        );
    }

    #[test]
    fn size_snapping_and_limits() {
        assert_eq!(snap_size(387, 213, 8, (64, 36), (4096, 4096)), (384, 216));
        assert_eq!(snap_size(10, 10, 8, (64, 36), (4096, 4096)), (64, 36));
        assert_eq!(snap_size(387, 213, 0, (64, 36), (4096, 4096)), (387, 213));
    }

    #[test]
    fn zones() {
        assert_eq!(zone_at(10, 10, 384, 216, 8), Zone::Move);
        assert_eq!(zone_at(380, 10, 384, 216, 8), Zone::ResizeRight);
        assert_eq!(zone_at(10, 210, 384, 216, 8), Zone::ResizeBottom);
        assert_eq!(zone_at(380, 210, 384, 216, 8), Zone::ResizeCorner);
    }
}

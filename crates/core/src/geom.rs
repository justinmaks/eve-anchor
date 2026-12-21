//! Layout and DPI math.

/// Scale a 96-DPI length to `dpi`, rounding to nearest.
pub fn scale(px: i32, dpi: u32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi } as i64;
    ((px as i64 * dpi + 48) / 96) as i32
}

/// Largest rect with the aspect ratio of `source` that fits centered inside
/// `container`. Returns `(x, y, w, h)` relative to the container. Degenerate
/// sizes fall back to filling the container.
pub fn fit_aspect(container: (i32, i32), source: (i32, i32)) -> (i32, i32, i32, i32) {
    let (cw, ch) = (container.0.max(0), container.1.max(0));
    let (sw, sh) = source;
    if sw <= 0 || sh <= 0 || cw == 0 || ch == 0 {
        return (0, 0, cw, ch);
    }
    // Compare cw/ch with sw/sh without floating point.
    let (w, h) = if (cw as i64) * (sh as i64) > (ch as i64) * (sw as i64) {
        // Container is wider: height-limited.
        (((ch as i64 * sw as i64) / sh as i64) as i32, ch)
    } else {
        (cw, ((cw as i64 * sh as i64) / sw as i64) as i32)
    };
    ((cw - w) / 2, (ch - h) / 2, w, h)
}

/// Default slot for the `index`-th thumbnail: rows left to right inside a
/// work area of width `area_w`, starting at `margin`. Returns `(x, y)`
/// relative to the work area origin.
pub fn slot_position(index: usize, thumb: (i32, i32), margin: i32, area_w: i32) -> (i32, i32) {
    let step_x = thumb.0 + margin;
    let step_y = thumb.1 + margin;
    let per_row = ((area_w - margin).max(step_x) / step_x).max(1) as usize;
    let col = (index % per_row) as i32;
    let row = (index / per_row) as i32;
    (margin + col * step_x, margin + row * step_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_dpi() {
        assert_eq!(scale(384, 96), 384);
        assert_eq!(scale(384, 144), 576);
        assert_eq!(scale(3, 120), 4); // 3.75 rounds to 4
        assert_eq!(scale(10, 0), 10);
    }

    #[test]
    fn fits_wide_and_tall_sources() {
        // 16:9 source in a 16:9 box fills it.
        assert_eq!(fit_aspect((384, 216), (1920, 1080)), (0, 0, 384, 216));
        // 4:3 source in a 16:9 box is pillarboxed.
        assert_eq!(fit_aspect((384, 216), (1024, 768)), (48, 0, 288, 216));
        // 21:9 source in a 16:9 box is letterboxed.
        let (x, y, w, h) = fit_aspect((384, 216), (2560, 1080));
        assert_eq!((x, w), (0, 384));
        assert!(y > 0 && h < 216);
    }

    #[test]
    fn degenerate_inputs_fill() {
        assert_eq!(fit_aspect((100, 50), (0, 0)), (0, 0, 100, 50));
        assert_eq!(fit_aspect((-5, 50), (10, 10)), (0, 0, 0, 50));
    }

    #[test]
    fn slots_wrap_rows() {
        assert_eq!(slot_position(0, (100, 50), 10, 1000), (10, 10));
        assert_eq!(slot_position(1, (100, 50), 10, 1000), (120, 10));
        // 1000 wide fits 8 per row (990 / 110 = 9 -> 9 slots: 10..1000)
        let per_row = (1000 - 10) / 110;
        assert_eq!(
            slot_position(per_row as usize, (100, 50), 10, 1000),
            (10, 70)
        );
        // Tiny work area still yields one per row.
        assert_eq!(slot_position(3, (100, 50), 10, 50), (10, 10 + 3 * 60));
    }
}

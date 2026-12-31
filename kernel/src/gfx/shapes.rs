use super::color;
use super::{Canvas, Color, Rect};

pub fn fill_rect<C: Canvas>(fb: &mut C, x: i32, y: i32, w: i32, h: i32, c: Color) {
    if w <= 0 || h <= 0 { return; }
    let (cx0, cy0, cx1, cy1) = fb.bounds();
    let x0 = x.max(cx0);
    let y0 = y.max(cy0);
    let x1 = (x + w).min(cx1);
    let y1 = (y + h).min(cy1);
    if x1 <= x0 { return; }
    for py in y0..y1 {
        fb.fill_row(x0 as usize, py as usize, (x1 - x0) as usize, c);
    }
}

pub fn fill_rounded_rect_vgrad<C: Canvas>(fb: &mut C, x: i32, y: i32, w: i32, h: i32, r: i32, top: Color, bottom: Color) {
    if w <= 0 || h <= 0 { return; }
    let r = r.max(0).min(w / 2).min(h / 2);
    let (cx0, cy0, cx1, cy1) = fb.bounds();
    let x0 = x.max(cx0);
    let y0 = y.max(cy0);
    let x1 = (x + w).min(cx1);
    let y1 = (y + h).min(cy1);

    for py in y0..y1 {
        let ly = py - y;
        let c = Color::lerp(top, bottom, ((ly * 255) / (h - 1).max(1)) as u8);
        let (run_start, run_end) = if ly >= r && ly < h - r {
            (x0, x1)
        } else {
            let inset = corner_inset(ly, h, r);
            ((x + inset).max(x0), (x + w - inset).min(x1))
        };
        for px in x0..run_start {
            let cov = rounded_coverage(px - x, ly, w, h, r);
            if cov == 0 { continue; }
            fb.blend_pixel(px as usize, py as usize, c.fade(cov));
        }
        if run_end > run_start {
            fb.fill_row(run_start as usize, py as usize, (run_end - run_start) as usize, c);
        }
        for px in run_end.max(run_start)..x1 {
            let cov = rounded_coverage(px - x, ly, w, h, r);
            if cov == 0 { continue; }
            fb.blend_pixel(px as usize, py as usize, c.fade(cov));
        }
    }
}

pub fn corner_inset(ly: i32, h: i32, r: i32) -> i32 {
    if r <= 0 {
        return 0;
    }
    let cy = if ly < r {
        r
    } else if ly >= h - r {
        h - r
    } else {
        return 0;
    };

    let dy = (ly - cy).abs().max(1) as i64;
    let rr = r as i64;
    let mut inset = 0;
    while inset < r {
        let dx = rr - inset as i64;
        if dx * dx + dy * dy <= rr * rr {
            break;
        }
        inset += 1;
    }
    while inset < r && circle_coverage(inset, ly, r, cy, r) != 255 {
        inset += 1;
    }
    inset
}

pub fn vertical_gradient<C: Canvas>(fb: &mut C, top: Color, mid: Color, bottom: Color) {
    let h = fb.height().max(1);
    let (cx0, cy0, cx1, cy1) = fb.bounds();
    if cx1 <= cx0 { return; }
    for y in cy0.max(0)..cy1 {
        let p = (y as usize * 510) / h;
        let row = if p <= 255 {
            Color::lerp(top, mid, p as u8)
        } else {
            Color::lerp(mid, bottom, (p - 255) as u8)
        };
        fb.fill_row(cx0 as usize, y as usize, (cx1 - cx0) as usize, row);
    }
}

pub fn fill_rounded_rect<C: Canvas>(fb: &mut C, x: i32, y: i32, w: i32, h: i32, r: i32, c: Color) {
    if w <= 0 || h <= 0 { return; }
    let r = r.max(0).min(w / 2).min(h / 2);
    let (cx0, cy0, cx1, cy1) = fb.bounds();
    let x0 = x.max(cx0);
    let y0 = y.max(cy0);
    let x1 = (x + w).min(cx1);
    let y1 = (y + h).min(cy1);

    for py in y0..y1 {
        let ly = py - y;
        let (run_start, run_end) = if ly >= r && ly < h - r {
            (x0, x1)
        } else {
            let inset = corner_inset(ly, h, r);
            ((x + inset).max(x0), (x + w - inset).min(x1))
        };
        for px in x0..run_start {
            let cov = rounded_coverage(px - x, py - y, w, h, r);
            if cov == 0 { continue; }
            fb.blend_pixel(px as usize, py as usize, c.fade(cov));
        }
        if run_end > run_start {
            fb.fill_row(run_start as usize, py as usize, (run_end - run_start) as usize, c);
        }
        for px in run_end.max(run_start)..x1 {
            let cov = rounded_coverage(px - x, py - y, w, h, r);
            if cov == 0 { continue; }
            fb.blend_pixel(px as usize, py as usize, c.fade(cov));
        }
    }
}

pub fn rounded_coverage(lx: i32, ly: i32, w: i32, h: i32, r: i32) -> u8 {
    let in_x_band = lx >= r && lx < w - r;
    let in_y_band = ly >= r && ly < h - r;
    if in_x_band || in_y_band { return 255; }

    let cx = if lx < r { r } else { w - r };
    let cy = if ly < r { r } else { h - r };
    circle_coverage(lx, ly, cx, cy, r)
}

pub fn stroke_circle<C: Canvas>(fb: &mut C, cx: i32, cy: i32, r: i32, thickness: i32, c: Color) {
    if r <= 0 || thickness <= 0 { return; }
    let inner = (r - thickness / 2).max(0) as i64;
    let outer = (r + (thickness + 1) / 2) as i64;
    let inner_sq = inner * inner;
    let outer_sq = outer * outer;
    let outer_i = outer as i32;
    let (bx0, by0, bx1, by1) = fb.bounds();
    for py in (cy - outer_i - 1).max(by0)..(cy + outer_i + 1).min(by1) {
        let dy = (py - cy) as i64;
        let reach = (outer + 1) * (outer + 1) - dy * dy;
        if reach < 0 { continue; }
        let half = reach.isqrt() as i32;
        let hollow = inner_sq - 2 * inner - 2 - dy * dy;
        let hole = if inner > 1 && hollow >= 0 { hollow.isqrt() as i32 } else { -1 };
        for (from, to) in [(cx - half, cx - hole), (cx + hole.max(0) + 1, cx + half + 1)] {
            for px in from.max(bx0)..to.min(bx1) {
                let cov = ring_coverage(px, py, cx, cy, inner, outer, inner_sq, outer_sq);
                if cov > 0 {
                    fb.blend_pixel(px as usize, py as usize, c.fade(cov));
                }
            }
        }
    }
}

fn ring_coverage(px: i32, py: i32, cx: i32, cy: i32, inner: i64, outer: i64, inner_sq: i64, outer_sq: i64) -> u8 {
    const SAMPLES: i32 = 4;
    const STEP: i32 = 256 / SAMPLES;
    let dx_c = (px - cx) as i64;
    let dy_c = (py - cy) as i64;
    let coarse = dx_c * dx_c + dy_c * dy_c;
    if coarse > outer_sq + 2 * outer + 1 { return 0; }
    if inner > 1 && coarse + 2 * inner + 1 < inner_sq { return 0; }

    let mut hit = 0u32;
    let inner_s = inner_sq * 65536;
    let outer_s = outer_sq * 65536;
    for sy in 0..SAMPLES {
        for sx in 0..SAMPLES {
            let dx = dx_c * 256 + sx as i64 * STEP as i64 + STEP as i64 / 2;
            let dy = dy_c * 256 + sy as i64 * STEP as i64 + STEP as i64 / 2;
            let d_sq = dx * dx + dy * dy;
            if d_sq >= inner_s && d_sq < outer_s { hit += 1; }
        }
    }
    ((hit * 255) / (SAMPLES * SAMPLES) as u32) as u8
}

pub fn fill_ellipse<C: Canvas>(fb: &mut C, cx: i32, cy: i32, rx: i32, ry: i32, c: Color) {
    if rx <= 0 || ry <= 0 || c.a == 0 { return; }
    let (rx, ry) = (rx as i64, ry as i64);
    let (rx2, ry2) = (rx * rx, ry * ry);
    let denom = rx2 * ry2;
    let soft = 2 * rx * ry * (rx + ry);
    let (_, by0, _, by1) = fb.bounds();
    for py in (cy - ry as i32 - 1).max(by0)..(cy + ry as i32 + 1).min(by1) {
        let dy = (py - cy) as i64;
        let reach = denom + soft - dy * dy * rx2;
        if reach < 0 { continue; }
        let half = ((reach / ry2).isqrt() as i32).min(rx as i32 + 1);
        let core = denom - soft - dy * dy * rx2 - 1;
        let solid = if core < 0 { (0, 0) } else {
            let half = (core / ry2).isqrt() as i32;
            (cx - half, cx + half + 1)
        };
        edged_row(fb, py, (cx - half, cx + half + 1), solid, c, |px| ellipse_coverage(px, py, cx, cy, rx, ry, denom));
    }
}

fn ellipse_coverage(px: i32, py: i32, cx: i32, cy: i32, rx: i64, ry: i64, denom: i64) -> u8 {
    const SAMPLES: i32 = 4;
    const STEP: i32 = 256 / SAMPLES;
    let dx_c = (px - cx) as i64;
    let dy_c = (py - cy) as i64;
    let dxc2 = dx_c * dx_c * ry * ry;
    let dyc2 = dy_c * dy_c * rx * rx;
    let coarse = dxc2 + dyc2;

    let outer_lim = denom + 2 * rx * ry * (rx + ry);
    if coarse > outer_lim { return 0; }
    let inner_lim = denom.saturating_sub(2 * rx * ry * (rx + ry));
    if coarse < inner_lim { return 255; }

    let mut hit = 0u32;
    let total = (SAMPLES * SAMPLES) as u32;
    for sy in 0..SAMPLES {
        for sx in 0..SAMPLES {
            let dx = (px - cx) as i64 * 256 + sx as i64 * STEP as i64 + STEP as i64 / 2;
            let dy = (py - cy) as i64 * 256 + sy as i64 * STEP as i64 + STEP as i64 / 2;
            let lhs = dx * dx * ry * ry + dy * dy * rx * rx;
            let rhs = denom * 256 * 256;
            if lhs < rhs { hit += 1; }
        }
    }
    ((hit * 255) / total) as u8
}

pub fn fill_circle<C: Canvas>(fb: &mut C, cx: i32, cy: i32, r: i32, c: Color) {
    if r <= 0 || c.a == 0 { return; }
    let r256 = r as i64 * 256;
    let outer = r256 + HALF_DIAGONAL;
    let inner = (r256 - HALF_DIAGONAL).max(0);
    let (_, by0, _, by1) = fb.bounds();
    for py in (cy - r - 1).max(by0)..(cy + r + 1).min(by1) {
        let dy = (py - cy) as i64 * 256 + 128;
        let reach = outer * outer - dy * dy;
        if reach <= 0 { continue; }
        let half = reach.isqrt();
        let from = cx + (-half - 128).div_euclid(256) as i32;
        let to = cx + (half - 128).div_euclid(256) as i32 + 1;
        let core = inner * inner - dy * dy;
        let (solid_from, solid_to) = if core < 0 {
            (to, to)
        } else {
            let half = core.isqrt();
            (cx - (half + 128).div_euclid(256) as i32, cx + (half - 128).div_euclid(256) as i32 + 1)
        };
        edged_row(fb, py, (from, to), (solid_from, solid_to), c, |px| circle_coverage(px, py, cx, cy, r));
    }
}

fn edged_row<C: Canvas>(
    fb: &mut C,
    py: i32,
    (from, to): (i32, i32),
    (solid_from, solid_to): (i32, i32),
    c: Color,
    coverage: impl Fn(i32) -> u8,
) {
    let (bx0, _, bx1, _) = fb.bounds();
    let (from, to) = (from.max(bx0), to.min(bx1));
    let (solid_from, solid_to) = if solid_to > solid_from {
        (solid_from.clamp(from, to.max(from)), solid_to.clamp(from, to.max(from)))
    } else {
        (to, to)
    };
    for px in from..solid_from {
        let cov = coverage(px);
        if cov > 0 {
            fb.blend_pixel(px as usize, py as usize, c.fade(cov));
        }
    }
    if solid_to > solid_from {
        fb.fill_row(solid_from as usize, py as usize, (solid_to - solid_from) as usize, c);
    }
    for px in solid_to.max(solid_from)..to {
        let cov = coverage(px);
        if cov > 0 {
            fb.blend_pixel(px as usize, py as usize, c.fade(cov));
        }
    }
}

const HALF_DIAGONAL: i64 = 181;

fn circle_coverage(px: i32, py: i32, cx: i32, cy: i32, r: i32) -> u8 {
    const SAMPLES: i32 = 4;
    const STEP: i64 = 256 / SAMPLES as i64;

    let r256 = r as i64 * 256;
    let dx = (px - cx) as i64 * 256 + 128;
    let dy = (py - cy) as i64 * 256 + 128;
    let d2 = dx * dx + dy * dy;

    let outer = r256 + HALF_DIAGONAL;
    if d2 >= outer * outer {
        return 0;
    }
    let inner = (r256 - HALF_DIAGONAL).max(0);
    if d2 <= inner * inner {
        return 255;
    }

    let r2 = r256 * r256;
    let mut hit = 0u32;
    for sy in 0..SAMPLES {
        let y = (py - cy) as i64 * 256 + sy as i64 * STEP + STEP / 2;
        for sx in 0..SAMPLES {
            let x = (px - cx) as i64 * 256 + sx as i64 * STEP + STEP / 2;
            if x * x + y * y < r2 {
                hit += 1;
            }
        }
    }
    ((hit * 255) / (SAMPLES * SAMPLES) as u32) as u8
}

pub fn draw_line<C: Canvas>(fb: &mut C, x0: i32, y0: i32, x1: i32, y1: i32, c: Color) {
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut x = x0;
    let mut y = y0;
    let (bx0, by0, bx1, by1) = fb.bounds();
    loop {
        if x >= bx0 && y >= by0 && x < bx1 && y < by1 {
            fb.paint(x as usize, y as usize, c);
        }
        if x == x1 && y == y1 { break; }
        let e2 = 2 * err;
        if e2 >= dy { err += dy; x += sx; }
        if e2 <= dx { err += dx; y += sy; }
    }
}

pub fn shadow_bounds(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect::new(
        x - SHADOW_SPREAD,
        y + SHADOW_DROP - SHADOW_SPREAD,
        x + w + SHADOW_SPREAD,
        y + h + SHADOW_DROP + SHADOW_SPREAD,
    )
}

const SHADOW_SPREAD: i32 = 24;
const SHADOW_DROP: i32 = 8;

#[allow(clippy::too_many_arguments)]
pub fn drop_shadow<C: Canvas>(fb: &mut C, x: i32, y: i32, w: i32, h: i32, r: i32, strength: u8) {
    const SPREAD: i32 = SHADOW_SPREAD;
    const DROP: i32 = SHADOW_DROP;
    const PEAK: u8 = 62;
    let peak = color::mul255(PEAK, strength);
    if w <= 0 || h <= 0 || peak == 0 {
        return;
    }

    let (cx0, cy0, cx1, cy1) = fb.bounds();
    let sy = y + DROP;
    let x0 = (x - SPREAD).max(cx0);
    let y0 = (sy - SPREAD).max(cy0);
    let x1 = (x + w + SPREAD).min(cx1);
    let y1 = (sy + h + SPREAD).min(cy1);
    let shade = |fx: u8, fy: u8| -> Color {
        let weight = color::mul255(fx, fy);
        Color::rgba(30, 60, 100, color::mul255(color::mul255(weight, weight), peak))
    };

    let mut left_strip = [Color::TRANSPARENT; SPREAD as usize * 2 + 2];
    let mut right_strip = left_strip;
    let mut strips_fit = (-1, 0);
    for py in y0..y1 {
        let fy = falloff(py, sy, h, SPREAD);
        if fy == 0 {
            continue;
        }
        let ly = (py - y).clamp(0, h - 1);
        let inset = corner_inset(ly, h, r);
        let span_start = x + inset;
        let span_len = w - inset * 2;
        let mid_start = span_start.max(x0);
        let mid_end = (span_start + span_len).min(x1);

        let right = mid_end.max(mid_start);
        let left_n = (mid_start.min(x1) - x0).clamp(0, left_strip.len() as i32) as usize;
        let right_n = (x1 - right).clamp(0, right_strip.len() as i32) as usize;
        if strips_fit != (inset, fy) {
            strips_fit = (inset, fy);
            for (k, slot) in left_strip[..left_n].iter_mut().enumerate() {
                *slot = shade(falloff(x0 + k as i32, span_start, span_len, SPREAD), fy);
            }
            for (k, slot) in right_strip[..right_n].iter_mut().enumerate() {
                *slot = shade(falloff(right + k as i32, span_start, span_len, SPREAD), fy);
            }
        }
        if left_n > 0 {
            fb.blend_row(x0 as usize, py as usize, &left_strip[..left_n], 255);
        }

        if mid_end > mid_start && (py < y || py >= y + h) {
            let c = shade(255, fy);
            if c.a > 0 {
                fb.fill_row(mid_start as usize, py as usize, (mid_end - mid_start) as usize, c);
            }
        }

        if right_n > 0 {
            fb.blend_row(right as usize, py as usize, &right_strip[..right_n], 255);
        }
    }
}

#[inline(always)]
fn falloff(v: i32, start: i32, len: i32, spread: i32) -> u8 {
    let d = if v < start {
        start - v
    } else if v >= start + len {
        v - (start + len) + 1
    } else {
        return 255;
    };
    if d >= spread {
        0
    } else {
        (255 - d * 255 / spread) as u8
    }
}

pub fn radial_glow<C: Canvas>(fb: &mut C, cx: i32, cy: i32, r: i32, inner: Color, outer_alpha: u8) {
    let alpha = |t: u32| (inner.a as u32 * (255 - t) / 255 + outer_alpha as u32 * t / 255) as u8;
    glow(fb, cx, cy, r, inner, core::array::from_fn(|t| alpha(t as u32)));
}

pub fn soft_glow<C: Canvas>(fb: &mut C, cx: i32, cy: i32, r: i32, inner: Color) {
    let alpha = |t: u32| {
        let left = 255 - t;
        (inner.a as u32 * left * left * left / (255 * 255 * 255)) as u8
    };
    glow(fb, cx, cy, r, inner, core::array::from_fn(|t| alpha(t as u32)));
}

const GLOW_RUN: usize = 256;

fn glow<C: Canvas>(fb: &mut C, cx: i32, cy: i32, r: i32, inner: Color, alphas: [u8; 256]) {
    if r <= 0 { return; }
    let r_sq = r as i64 * r as i64;
    let fall = ((255i64 << 32) + r_sq - 1) / r_sq;
    let shades = alphas.map(|alpha| inner.with_alpha(alpha));
    let mut run = [Color::TRANSPARENT; GLOW_RUN];
    let (bx0, by0, bx1, by1) = fb.bounds();
    for py in (cy - r).max(by0)..(cy + r).min(by1) {
        let dy = (py - cy) as i64;
        let reach = r_sq - dy * dy - 1;
        if reach < 0 { continue; }
        let half = reach.isqrt() as i32;
        let (mut from, to) = ((cx - half).max(bx0), (cx + half + 1).min(bx1));
        while from < to {
            let n = ((to - from) as usize).min(GLOW_RUN);
            let dx = (from - cx) as i64;
            let mut depth = (dx * dx + dy * dy) * fall;
            let mut growth = (2 * dx + 1) * fall;
            for slot in run[..n].iter_mut() {
                *slot = shades[((depth >> 32) as usize).min(255)];
                depth += growth;
                growth += 2 * fall;
            }
            fb.blend_row(from as usize, py as usize, &run[..n], 255);
            from += n as i32;
        }
    }
}

pub fn cloud<C: Canvas>(fb: &mut C, cx: i32, cy: i32, scale: i32, color: Color) {
    let bumps = [
        ( 0,  0, 16, 255),
        (-12, 2, 12, 240),
        ( 12, 2, 12, 240),
        (-22, 4, 9,  210),
        ( 22, 4, 9,  210),
        (-6, -8, 11, 230),
        ( 7, -7, 12, 235),
    ];
    for (dx, dy, r, a) in bumps {
        let alpha = ((color.a as u32 * a as u32) / 255) as u8;
        let radius = (r * scale + 5) / 10;
        fill_circle(fb, cx + dx * scale / 10, cy + dy * scale / 10, radius, color.with_alpha(alpha));
    }
}

pub fn glass_highlights<C: Canvas>(fb: &mut C, x: i32, y: i32, w: i32, h: i32, r: i32, strength: u8) {
    let inset = r.max(2);
    let scaled = |a: u32| ((a * strength as u32) / 255) as u8;
    for i in 0..3 {
        let alpha = scaled(130 - i as u32 * 35);
        fill_rect(fb, x + inset, y + 1 + i, w - inset * 2, 1, Color::rgba(255, 255, 255, alpha));
    }
    fill_rect(fb, x + inset, y + h - 2, w - inset * 2, 1, Color::rgba(255, 255, 255, scaled(35)));
    stroke_rounded_rect(fb, x, y, w, h, r, Color::rgba(255, 255, 255, scaled(70)));
}

pub fn stroke_rounded_rect<C: Canvas>(fb: &mut C, x: i32, y: i32, w: i32, h: i32, r: i32, c: Color) {
    if w <= 0 || h <= 0 { return; }
    let r = r.max(0).min(w / 2).min(h / 2);

    let (bx0, by0, bx1, by1) = fb.bounds();
    if x >= bx1 || x + w <= bx0 {
        return;
    }
    for py in y.max(by0)..(y + h).min(by1) {
        let ly = py - y;
        let bend = if ly < r || ly >= h - r { r } else { 0 };
        for (from, to) in [(0, bend), (w - bend, w)] {
            for px in (x + from).max(bx0)..(x + to).min(bx1) {
                let full = rounded_coverage_signed(px - x, ly, w, h, r, 0);
                let edge = full.saturating_sub(rounded_coverage_signed(px - x, ly, w, h, r, 1));
                if edge > 0 {
                    fb.blend_pixel(px as usize, py as usize, c.fade(edge));
                }
            }
        }
        if ly == 0 || ly == h - 1 {
            fill_rect(fb, x + bend, py, w - bend * 2, 1, c);
        } else if bend == 0 {
            fill_rect(fb, x, py, 1, 1, c);
            if w > 1 {
                fill_rect(fb, x + w - 1, py, 1, 1, c);
            }
        }
    }
}

fn rounded_coverage_signed(lx: i32, ly: i32, w: i32, h: i32, r: i32, shrink: i32) -> u8 {
    let inner_w = w - shrink * 2;
    let inner_h = h - shrink * 2;
    let inner_r = (r - shrink).max(0);
    let llx = lx - shrink;
    let lly = ly - shrink;
    if llx < 0 || lly < 0 || llx >= inner_w || lly >= inner_h { return 0; }
    rounded_coverage(llx, lly, inner_w, inner_h, inner_r)
}

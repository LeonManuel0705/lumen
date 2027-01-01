use crate::gfx::{Canvas, Color, Rect};

pub const REACH: i32 = 6;

const SIDE: usize = REACH as usize * 2 + 1;
const HALO_EDGE: i32 = 40;
const HALO_PEAK: i32 = 170;
const CORE_EDGE: i32 = 6;
const EMBER_EDGE: i32 = 5;
const EMBER_REACH: i32 = 2;

#[derive(Copy, Clone)]
struct Light {
    alpha: u8,
    white: u8,
}

const GLINT: [[Light; SIDE]; SIDE] = {
    let mut mask = [[Light { alpha: 0, white: 0 }; SIDE]; SIDE];
    let mut y = 0;
    while y < SIDE {
        let mut x = 0;
        while x < SIDE {
            let (dx, dy) = (x as i32 - REACH, y as i32 - REACH);
            let away = dx * dx + dy * dy;
            if away < HALO_EDGE {
                let left = HALO_EDGE - away;
                mask[y][x].alpha = (left * left * HALO_PEAK / (HALO_EDGE * HALO_EDGE)) as u8;
            }
            if away < CORE_EDGE {
                let core = (CORE_EDGE - away) * 255 / CORE_EDGE;
                mask[y][x].white = core as u8;
                mask[y][x].alpha = if core > 150 { 255 } else { 215 };
            }
            x += 1;
        }
        y += 1;
    }
    mask
};

pub fn cell(x: f32, y: f32) -> Rect {
    let (x, y) = (x as i32, y as i32);
    Rect::new(x - REACH - 1, y - REACH - 1, x + REACH + 2, y + REACH + 2)
}

pub fn glint<C: Canvas>(fb: &mut C, x: f32, y: f32, color: Color, strength: f32) {
    let strength = (strength.clamp(0.0, 1.0) * 255.0) as u8;
    let area = cell(x, y).intersect(&fb.clip());
    if strength < 6 || area.is_empty() {
        return;
    }
    let (left, top) = (x as i32 - REACH, y as i32 - REACH);
    for py in area.y0.max(top)..area.y1.min(top + SIDE as i32) {
        for px in area.x0.max(left)..area.x1.min(left + SIDE as i32) {
            let light = GLINT[(py - top) as usize][(px - left) as usize];
            if light.alpha > 0 {
                let tone = if light.white > 0 { Color::lerp(color, Color::WHITE, light.white) } else { color };
                fb.blend_pixel(px as usize, py as usize, tone.with_alpha(light.alpha).fade(strength));
            }
        }
    }
}

pub fn ember<C: Canvas>(fb: &mut C, x: f32, y: f32, color: Color, strength: f32) {
    let strength = strength.clamp(0.0, 1.0) * 48.0;
    let area = cell(x, y).intersect(&fb.clip());
    if strength < 1.0 || area.is_empty() {
        return;
    }
    let (cx, cy) = (x as i32, y as i32);
    for py in area.y0.max(cy - EMBER_REACH)..area.y1.min(cy + EMBER_REACH + 1) {
        for px in area.x0.max(cx - EMBER_REACH)..area.x1.min(cx + EMBER_REACH + 1) {
            let near = EMBER_EDGE - (px - cx) * (px - cx) - (py - cy) * (py - cy);
            if near > 0 {
                fb.blend_pixel(px as usize, py as usize, color.with_alpha((near as f32 * strength) as u8));
            }
        }
    }
}

use super::{Canvas, Color, Rect};

const UNIT: i64 = 16;

#[derive(Copy, Clone)]
pub struct Dab {
    x: i16,
    y: i16,
    r: i16,
}

impl Dab {
    pub fn new(x: f32, y: f32, r: f32) -> Self {
        let fixed = |v: f32| (v * UNIT as f32).clamp(-32000.0, 32000.0) as i16;
        Self { x: fixed(x), y: fixed(y), r: fixed(r).max(UNIT as i16 / 2) }
    }

    pub fn parts(&self) -> [i16; 3] {
        [self.x, self.y, self.r]
    }

    pub fn from_parts([x, y, r]: [i16; 3], thickest: f32) -> Self {
        Self { x, y, r: r.clamp(UNIT as i16 / 2, (thickest * UNIT as f32) as i16) }
    }

    pub fn bounds(&self) -> Rect {
        let reach = self.r as i32 / UNIT as i32 + 2;
        let (x, y) = (self.x as i32 / UNIT as i32, self.y as i32 / UNIT as i32);
        Rect::new(x - reach, y - reach, x + reach + 1, y + reach + 1)
    }
}

pub fn segment<C: Canvas>(canvas: &mut C, a: Dab, b: Dab, color: Color, mut plot: impl FnMut(&mut C, usize, usize, Color)) {
    let area = a.bounds().union(&b.bounds()).intersect(&canvas.clip());
    if area.is_empty() {
        return;
    }
    let (ax, ay, ar) = (a.x as i64, a.y as i64, a.r as i64);
    let (dx, dy, dr) = (b.x as i64 - ax, b.y as i64 - ay, b.r as i64 - ar);
    let length = dx * dx + dy * dy;

    for py in area.y0..area.y1 {
        let vy = py as i64 * UNIT + UNIT / 2 - ay;
        for px in area.x0..area.x1 {
            let vx = px as i64 * UNIT + UNIT / 2 - ax;
            let along = (vx * dx + vy * dy).clamp(0, length);
            let (ox, oy, r) = if length == 0 {
                (vx, vy, ar.max(b.r as i64))
            } else {
                (vx - dx * along / length, vy - dy * along / length, ar + dr * along / length)
            };
            let distance = ox * ox + oy * oy;
            let outer = r + UNIT / 2;
            let inner = (r - UNIT / 2).max(0);
            let (outer, inner) = (outer * outer, inner * inner);
            if distance >= outer {
                continue;
            }
            let coverage = if distance <= inner { 255 } else { (outer - distance) * 255 / (outer - inner) };
            plot(canvas, px as usize, py as usize, color.fade(coverage as u8));
        }
    }
}

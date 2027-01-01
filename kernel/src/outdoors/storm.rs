use alloc::vec::Vec;

use crate::anim::easing;
use crate::display::Frame;
use crate::gfx::{shapes, Canvas, Color, Rect};
use crate::{rng, sound};

const LIFE: f32 = 0.46;
const JOINTS: usize = 11;
const TWIGS: usize = 2;
const TWIG_JOINTS: usize = 4;
const GLOW: i32 = 230;
const GLOW_FROM_TOP: f32 = 0.3;
const FURTHEST: f32 = 1.4;
const CORE_RADIUS: f32 = 1.9;
const HAZE_RADIUS: f32 = 11.0;
const HAZE: f32 = 170.0;
const PER_PIXEL: usize = 4;
const SHADES: usize = HAZE_RADIUS as usize * PER_PIXEL;
const FINE: i32 = 256;
const SPILL: i32 = 28;
const LIGHT: Color = Color::rgb(198, 214, 255);

struct Bolt {
    lines: Vec<Vec<(f32, f32)>>,
    area: Rect,
    glow: (i32, i32),
    age: f32,
}

struct Thunder {
    x: f32,
    force: f32,
    delay: f32,
}

pub struct Storm {
    bolt: Option<Bolt>,
    until_next: f32,
    thunder: Vec<Thunder>,
}

impl Storm {
    pub const fn new() -> Self {
        Self { bolt: None, until_next: 1.4, thunder: Vec::new() }
    }

    pub fn step(&mut self, dt: f32, rages: bool, (width, ground): (f32, f32)) {
        if let Some(bolt) = self.bolt.as_mut() {
            bolt.age += dt;
        }
        if self.bolt.as_ref().is_some_and(|bolt| bolt.age >= LIFE) {
            self.bolt = None;
        }
        self.thunder.retain_mut(|thunder| {
            thunder.delay -= dt;
            if thunder.delay <= 0.0 {
                sound::set_stage(thunder.x, 1.0);
                sound::thunder(thunder.force);
            }
            thunder.delay > 0.0
        });
        if !rages {
            self.until_next = 1.4;
            return;
        }
        self.until_next -= dt;
        if self.until_next <= 0.0 {
            self.until_next = 2.2 + rng::unit() * 5.0;
            self.strike(width * (0.08 + rng::unit() * 0.84), ground);
        }
    }

    fn strike(&mut self, x: f32, ground: f32) {
        let lean = (rng::unit() - 0.5) * 260.0;
        let trunk = jagged((x + lean, 0.0), (x, ground), JOINTS, 46.0);
        let mut lines = Vec::with_capacity(TWIGS + 1);
        for _ in 0..TWIGS {
            let from = trunk[2 + (rng::next() % (JOINTS as u32 - 4)) as usize];
            let reach = rng::sign() * (70.0 + rng::unit() * 90.0);
            lines.push(jagged(from, (from.0 + reach, from.1 + 80.0 + rng::unit() * 90.0), TWIG_JOINTS, 26.0));
        }
        let glow = ((x + lean * (1.0 - GLOW_FROM_TOP)) as i32, (ground * GLOW_FROM_TOP) as i32);
        lines.push(trunk);
        let mut area = Rect::from_size(glow.0 - GLOW, glow.1 - GLOW, GLOW * 2, GLOW * 2);
        for (px, py) in lines.iter().flatten() {
            area = area.union(&Rect::from_size(*px as i32 - SPILL, *py as i32 - SPILL, SPILL * 2, SPILL * 2));
        }
        self.bolt = Some(Bolt { lines, area, glow, age: 0.0 });
        let distance = rng::unit();
        self.thunder.push(Thunder { x, force: 0.95 - 0.5 * distance, delay: 0.08 + distance * FURTHEST });
    }

    pub fn area(&self) -> Rect {
        self.bolt.as_ref().map_or(Rect::EMPTY, |bolt| bolt.area)
    }

    pub fn draw(&self, frame: &mut Frame) {
        let Some(bolt) = self.bolt.as_ref() else { return };
        if !bolt.area.intersects(&frame.clip()) {
            return;
        }
        let light = flicker(bolt.age / LIFE);
        shapes::radial_glow(frame, bolt.glow.0, bolt.glow.1, GLOW, LIGHT.with_alpha((light * 150.0) as u8), 0);
        let trunk = bolt.lines.len() - 1;
        let shades: [Color; SHADES] = core::array::from_fn(|i| shade(i as f32 / PER_PIXEL as f32).fade((light * 255.0) as u8));
        for (i, line) in bolt.lines.iter().enumerate() {
            let thick = if i == trunk { 1.0 } else { 0.55 };
            for (joint, pair) in line.windows(2).enumerate() {
                stretch(frame, pair[0], pair[1], thick * (1.0 - 0.5 * joint as f32 / line.len() as f32), &shades);
            }
        }
    }
}

fn shade(distance: f32) -> Color {
    let core = (CORE_RADIUS + 0.5 - distance).clamp(0.0, 1.0);
    let haze = (1.0 - distance / HAZE_RADIUS).max(0.0);
    let alpha = (haze * haze * HAZE).max(core * 255.0);
    Color::lerp(LIGHT, Color::WHITE, (core * 255.0) as u8).with_alpha(alpha as u8)
}

fn stretch(frame: &mut Frame, from: (f32, f32), to: (f32, f32), thick: f32, shades: &[Color; SHADES]) {
    let clip = frame.clip();
    let (first, last) = ((from.1 as i32).max(clip.y0), (to.1 as i32).min(clip.y1));
    if first >= last {
        return;
    }
    let slope = (to.0 - from.0) / (to.1 - from.1);
    let slant = (((1.0 + slope * slope) * 65_536.0) as i64).isqrt() as f32 / FINE as f32;
    let (narrow, reach) = ((PER_PIXEL as f32 * FINE as f32 / (slant * thick)) as i32, (HAZE_RADIUS * slant * thick) as i32 + 1);
    let step = (slope * FINE as f32) as i32;
    let start = (from.0 * FINE as f32) as i32;
    for y in first..last {
        let center = start + step * (y - from.1 as i32);
        let middle = center.div_euclid(FINE);
        for x in (middle - reach).max(clip.x0)..(middle + reach + 1).min(clip.x1) {
            let distance = (x * FINE + FINE / 2 - center).abs() as i64 * narrow as i64 / (FINE * FINE) as i64;
            if let Some(color) = shades.get(distance as usize) {
                frame.blend_pixel(x as usize, y as usize, *color);
            }
        }
    }
}

fn flicker(t: f32) -> f32 {
    let pulse = |start: f32, length: f32| {
        let age = (t - start) / length;
        if (0.0..1.0).contains(&age) { (1.0 - age) * (1.0 - age) } else { 0.0 }
    };
    pulse(0.0, 0.42).max(pulse(0.3, 0.7) * 0.85)
}

fn jagged(from: (f32, f32), to: (f32, f32), joints: usize, loose: f32) -> Vec<(f32, f32)> {
    (0..=joints)
        .map(|i| {
            let t = i as f32 / joints as f32;
            let slack = if i == 0 { 0.0 } else { (rng::unit() - 0.5) * loose };
            (easing::lerp(from.0, to.0, t) + slack, easing::lerp(from.1, to.1, t))
        })
        .collect()
}

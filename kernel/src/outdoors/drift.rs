use alloc::vec::Vec;

use crate::gfx::{Canvas, Color, Rect};
use crate::rng;

use super::Clump;

const STEP: i32 = 6;
const UNIT: i32 = 256;
const SHADES: i32 = 16;
const DEEPEST: i32 = 14 * UNIT;
const STEEPEST: i32 = 3 * UNIT;
const EVENING_OUT: i32 = 24;
const WORTH_SHOWING: i32 = 4;
const TALLEST: i32 = 15;
const OVERLAP: i32 = 9;
const TINTS: usize = 11;
const BROOM_HALF: i32 = 9;
const BROOM_ABOVE: f32 = 20.0;
const BROOM_BELOW: f32 = 2.0;
const LEAST_CLUMP: i32 = UNIT / 2;
const CROWDED: usize = 60;
const SLACK: f32 = 4.0;
const SNOW: Color = Color::rgb(252, 254, 255);
const SHADE: Color = Color::rgb(196, 211, 236);

pub enum Touch {
    Missed,
    Hidden,
    Landed(f32),
}

pub struct Drift {
    width: i32,
    corner: i32,
    depth: Vec<i32>,
    shown: Vec<i32>,
}

impl Drift {
    pub fn new(width: i32, corner: i32) -> Self {
        let mut drift = Self { width: 0, corner, depth: Vec::new(), shown: Vec::new() };
        drift.fit(width, |_, _| {});
        drift
    }

    pub fn fit(&mut self, width: i32, mut toss: impl FnMut(i32, i32)) {
        if width == self.width {
            return;
        }
        self.width = width.max(1);
        let columns = (width / STEP).max(1) as usize;
        for (i, depth) in self.depth.iter().enumerate().skip(columns) {
            if *depth > LEAST_CLUMP {
                toss(i as i32 * STEP + STEP / 2, *depth / UNIT);
            }
        }
        self.depth.resize(columns, 0);
        self.shown.resize(columns, 0);
    }

    pub fn is_bare(&self) -> bool {
        self.depth.iter().chain(&self.shown).all(|depth| *depth == 0)
    }

    fn column(&self, x: i32) -> usize {
        (x / STEP).clamp(0, self.depth.len() as i32 - 1) as usize
    }

    fn room(&self, column: usize) -> i32 {
        let x = column as i32 * STEP + STEP / 2;
        let inwards = x.min(self.width - x) - self.corner / 2;
        (inwards * UNIT * 2 / 3).clamp(0, DEEPEST)
    }

    pub fn catch(&mut self, frame: Rect, x: f32, (from, to): (f32, f32), amount: i32) -> Touch {
        let x = x as i32 - frame.x0;
        if x < 0 || x >= frame.x1 - frame.x0 {
            return Touch::Missed;
        }
        let surface = (frame.y0 - self.depth[self.column(x)] / UNIT) as f32;
        if to < surface {
            return Touch::Missed;
        }
        let ledge = self.corner / 2..self.width - self.corner / 2;
        if from <= surface + SLACK && ledge.contains(&x) {
            self.load(x, amount);
            return Touch::Landed(surface);
        }
        if to < frame.y1 as f32 { Touch::Hidden } else { Touch::Missed }
    }

    fn load(&mut self, x: i32, amount: i32) {
        let middle = self.column(x);
        for (column, share) in [(middle.wrapping_sub(1), 1), (middle, 2), (middle + 1, 1)] {
            if let Some(depth) = self.depth.get_mut(column) {
                *depth = (*depth + amount * share / 4).clamp(0, DEEPEST);
            }
        }
    }

    pub fn settle(&mut self, thaw: i32) {
        for i in 1..self.depth.len() {
            let gap = self.depth[i - 1] - self.depth[i];
            let slide = gap / EVENING_OUT + if gap.abs() > STEEPEST { (gap - STEEPEST * gap.signum()) / 3 } else { 0 };
            self.depth[i - 1] -= slide;
            self.depth[i] += slide;
        }
        for i in 0..self.depth.len() {
            self.depth[i] = (self.depth[i] - thaw).clamp(0, self.room(i));
        }
    }

    pub fn shed(&mut self, chance: f32, mut toss: impl FnMut(i32, i32)) {
        let everything = chance >= 1.0;
        let sparse = everything && self.depth.len() > CROWDED;
        for (i, depth) in self.depth.iter_mut().enumerate() {
            let falls = *depth > LEAST_CLUMP && (everything || rng::unit() < chance);
            if falls && !(sparse && i % 2 == 1) {
                toss(i as i32 * STEP + STEP / 2, *depth * if sparse { 2 } else { 1 } / UNIT);
            }
            if falls || everything {
                *depth = 0;
            }
        }
    }

    pub fn sweep(&mut self, frame: Rect, (x, y): (f32, f32), velocity: (f32, f32), mut toss: impl FnMut(Clump)) -> bool {
        let (lx, above) = (x as i32 - frame.x0, frame.y0 as f32 - y);
        if lx < 0 || lx >= frame.x1 - frame.x0 || !(-BROOM_BELOW..BROOM_ABOVE).contains(&above) {
            return false;
        }
        for i in self.column(lx - BROOM_HALF)..=self.column(lx + BROOM_HALF) {
            let depth = self.depth[i] / UNIT;
            if depth > 0 {
                let at = (frame.x0 + i as i32 * STEP + STEP / 2, frame.y0 - depth / 2);
                toss(Clump::new((at.0 as f32, at.1 as f32), (velocity.0 * 0.45, velocity.1 * 0.3 - 150.0), depth));
                self.depth[i] = 0;
            }
        }
        true
    }

    pub fn show(&mut self) -> Rect {
        let (mut first, mut last) = (i32::MAX, i32::MIN);
        for (i, (depth, shown)) in self.depth.iter().zip(self.shown.iter_mut()).enumerate() {
            let now = *depth * SHADES / UNIT;
            let fades = now < WORTH_SHOWING && *shown > 0;
            if fades || (now >= WORTH_SHOWING && (now - *shown).abs() >= WORTH_SHOWING) {
                *shown = if now < WORTH_SHOWING { 0 } else { now };
                first = first.min(i as i32);
                last = last.max(i as i32);
            }
        }
        if first > last {
            return Rect::EMPTY;
        }
        Rect::new((first - 1) * STEP, -TALLEST, (last + 2) * STEP, OVERLAP)
    }

    fn shown_at(&self, x: i32) -> i32 {
        let at = (x - STEP / 2).max(0);
        let left = ((at / STEP) as usize).min(self.shown.len() - 1);
        let right = (left + 1).min(self.shown.len() - 1);
        (self.shown[left] * (STEP - at % STEP) + self.shown[right] * (at % STEP)) / STEP
    }

    fn sill(&self, x: i32) -> i32 {
        let near = self.corner - x.min(self.width - 1 - x).max(0);
        if near <= 0 {
            return 0;
        }
        self.corner - (self.corner * self.corner - near * near).max(0).isqrt()
    }

    pub fn draw<C: Canvas>(&self, canvas: &mut C, (x, y, w): (i32, i32, i32), opacity: u8) {
        let clip = canvas.clip();
        if w <= 0 || opacity == 0 || clip.y1 <= y - TALLEST || clip.y0 >= y + OVERLAP || self.shown.iter().all(|shown| *shown == 0) {
            return;
        }
        let tints: [Color; TINTS] = core::array::from_fn(|i| Color::lerp(SNOW, SHADE, (i * 20).min(200) as u8).fade(opacity));
        for px in clip.x0.max(x)..clip.x1.min(x + w) {
            let lx = if w == self.width { px - x } else { (px - x) * self.width / w };
            let depth = (self.shown_at(lx) * w / self.width).min((TALLEST - 1) * SHADES);
            if depth <= 0 {
                continue;
            }
            let base = y + self.sill(lx);
            let top = base * SHADES - depth;
            let first = top.div_euclid(SHADES);
            if (clip.y0..clip.y1).contains(&first) {
                let edge = SHADES - top.rem_euclid(SHADES);
                canvas.paint(px as usize, first as usize, tints[0].fade((edge * 255 / SHADES) as u8));
            }
            for py in (first + 1).max(clip.y0)..(base + 1).min(clip.y1) {
                canvas.paint(px as usize, py as usize, tints[((py - first) as usize).min(TINTS - 1)]);
            }
        }
    }
}

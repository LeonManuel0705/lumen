use crate::anim::{easing, Tween};
use crate::gfx::{Canvas, Rect, Surface};

const POUR_SECONDS: f32 = 0.52;
const RISE_SECONDS: f32 = 0.46;
const NECK_SHARE: f32 = 0.6;
const FALL_START: f32 = 0.34;
const SHADOW_SHARE: f32 = 0.2;

pub struct Genie {
    tween: Tween,
    pub leaving: bool,
    pub portrait: Option<Surface>,
}

impl Genie {
    pub fn pour(delay: f32) -> Self {
        Self { tween: Tween::new(POUR_SECONDS, delay), leaving: true, portrait: None }
    }

    pub fn rise(delay: f32) -> Self {
        Self { tween: Tween::new(RISE_SECONDS, delay), leaving: false, portrait: None }
    }

    pub fn turn_around(&mut self) {
        self.leaving = !self.leaving;
        self.tween.reverse();
    }

    pub fn step(&mut self, dt: f32) {
        self.tween.step(dt);
    }

    pub fn is_done(&self) -> bool {
        self.tween.is_done()
    }

    fn depth(&self) -> f32 {
        if self.leaving { self.tween.t() } else { 1.0 - self.tween.t() }
    }

    pub fn shadow(&self) -> u8 {
        ((1.0 - self.depth() / SHADOW_SHARE).max(0.0) * 255.0) as u8
    }

    pub fn flow(&self, window: [f32; 4], tile: [f32; 4]) -> Flow {
        let depth = self.depth();
        let neck = easing::ease_in_out_cubic((depth / NECK_SHARE).min(1.0));
        let fall = easing::ease_in_quad(((depth - FALL_START) / (1.0 - FALL_START)).max(0.0));
        let [x, y, w, h] = window;
        let [tx, ty, tw, th] = tile;
        Flow {
            left: (x, tx),
            right: (x + w, tx + tw),
            top: easing::lerp(y, ty, fall),
            bottom: easing::lerp(y + h, ty + th, neck),
            neck,
            fall,
        }
    }
}

pub struct Flow {
    left: (f32, f32),
    right: (f32, f32),
    top: f32,
    bottom: f32,
    neck: f32,
    fall: f32,
}

impl Flow {
    fn span(&self, v: f32) -> (f32, f32) {
        let curve = v * v * (3.0 - 2.0 * v);
        let pull = (curve * self.neck).max(self.fall);
        (
            easing::lerp(self.left.0, self.left.1, pull),
            easing::lerp(self.right.0, self.right.1, pull),
        )
    }

    pub fn bounds(&self) -> Rect {
        let (l0, r0) = self.span(0.0);
        let (l1, r1) = self.span(1.0);
        Rect::new(
            l0.min(l1) as i32 - 2,
            self.top as i32 - 2,
            r0.max(r1) as i32 + 3,
            self.bottom as i32 + 3,
        )
    }

    pub fn draw<C: Canvas>(&self, canvas: &mut C, portrait: &Surface, from_y: i32) {
        let height = (self.bottom - self.top).max(1.0);
        let first = (self.top as i32).max(from_y);
        portrait.blit_rows(canvas, first, self.bottom as i32, |y| {
            let v = ((y as f32 + 0.5 - self.top) / height).clamp(0.0, 1.0);
            let (left, right) = self.span(v);
            (left, right, v)
        });
    }
}

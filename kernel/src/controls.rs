use crate::anim::Spring;
use crate::gfx::{shapes, Canvas, Color, Rect};
use crate::theme;

const TRACK: Color = Color::rgba(20, 50, 90, 46);
const TRAY: Color = Color::rgba(232, 242, 252, 235);
const KNOB_SHADOW: Color = Color::rgba(20, 50, 90, 70);
const TRACK_HEIGHT: i32 = 8;
const KNOB: f32 = 10.0;
const SWITCH_WIDTH: i32 = 50;
const SWITCH_HEIGHT: i32 = 28;
const REST: f32 = 0.002;

pub fn advance(spring: &mut Spring, dt: f32) -> bool {
    if spring.is_resting() {
        return false;
    }
    spring.step(dt);
    if spring.is_settled(REST) {
        spring.rest();
    }
    true
}

pub struct Slider {
    knob: Spring,
    grip: Spring,
    held: bool,
}

impl Slider {
    pub const fn new(value: f32) -> Self {
        Self {
            knob: Spring::new(value, 420.0, 28.0),
            grip: Spring::new(0.0, 420.0, 20.0),
            held: false,
        }
    }

    pub fn value(&self) -> f32 {
        self.knob.target
    }

    pub fn set(&mut self, value: f32) {
        self.knob.set_target(value.clamp(0.0, 1.0));
    }

    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    pub fn is_held(&self) -> bool {
        self.held
    }

    pub fn follow(&mut self, track: Rect, px: f32) {
        self.set((px - track.x0 as f32) / (track.x1 - track.x0).max(1) as f32);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.grip.set_target(if self.held { 1.0 } else { 0.0 });
        advance(&mut self.knob, dt) | advance(&mut self.grip, dt)
    }

    pub fn draw<C: Canvas>(&self, canvas: &mut C, track: Rect, mark: Option<f32>) {
        let (w, cy) = (track.x1 - track.x0, (track.y0 + track.y1) / 2);
        let top = cy - TRACK_HEIGHT / 2;
        let at = track.x0 + (self.knob.current.clamp(0.0, 1.0) * w as f32 + 0.5) as i32;
        shapes::fill_rounded_rect(canvas, track.x0, top, w, TRACK_HEIGHT, TRACK_HEIGHT / 2, TRACK);
        if let Some(mark) = mark {
            let x = track.x0 + (mark * w as f32) as i32;
            shapes::fill_circle(canvas, x, cy, 2, Color::WHITE.with_alpha(210));
        }
        shapes::fill_rounded_rect(canvas, track.x0, top, at - track.x0, TRACK_HEIGHT, TRACK_HEIGHT / 2, theme::accent());
        draw_knob(canvas, at, cy, KNOB * (1.0 + 0.28 * self.grip.current.clamp(-0.5, 1.5)));
    }
}

pub struct Switch {
    slide: Spring,
    on: bool,
}

impl Switch {
    pub const fn new(on: bool) -> Self {
        Self { slide: Spring::new(if on { 1.0 } else { 0.0 }, 380.0, 23.0), on }
    }

    pub fn flip(&mut self) -> bool {
        self.on = !self.on;
        self.slide.set_target(if self.on { 1.0 } else { 0.0 });
        self.on
    }

    pub fn step(&mut self, dt: f32) -> bool {
        advance(&mut self.slide, dt)
    }

    pub fn draw<C: Canvas>(&self, canvas: &mut C, right: i32, cy: i32) {
        let x = right - SWITCH_WIDTH;
        let slide = self.slide.current;
        let lit = theme::accent().fade((slide.clamp(0.0, 1.0) * 255.0) as u8);
        shapes::fill_rounded_rect(canvas, x, cy - SWITCH_HEIGHT / 2, SWITCH_WIDTH, SWITCH_HEIGHT, SWITCH_HEIGHT / 2, TRACK);
        shapes::fill_rounded_rect(canvas, x, cy - SWITCH_HEIGHT / 2, SWITCH_WIDTH, SWITCH_HEIGHT, SWITCH_HEIGHT / 2, lit);
        let reach = (SWITCH_WIDTH - SWITCH_HEIGHT) as f32;
        let at = x + SWITCH_HEIGHT / 2 + (slide.clamp(-0.1, 1.1) * reach + 0.5) as i32;
        draw_knob(canvas, at, cy, KNOB + 1.0);
    }
}

pub fn draw_tray<C: Canvas>(canvas: &mut C, tray: Rect) {
    let (w, h) = (tray.x1 - tray.x0, tray.y1 - tray.y0);
    shapes::fill_rounded_rect(canvas, tray.x0, tray.y0, w, h, h / 2, TRAY);
    shapes::stroke_rounded_rect(canvas, tray.x0, tray.y0, w, h, h / 2, Color::WHITE);
}

fn draw_knob<C: Canvas>(canvas: &mut C, x: i32, y: i32, r: f32) {
    let r = (r + 0.5) as i32;
    shapes::fill_circle(canvas, x, y + 2, r, KNOB_SHADOW);
    shapes::fill_circle(canvas, x, y, r, Color::WHITE);
}

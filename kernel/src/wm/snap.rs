use crate::anim::Spring;
use crate::gfx::{shapes, Canvas, Color, Damage, Rect};

use super::window::CORNER;
use super::{FILL_BOTTOM, SNAP_MARGIN, TOP_BAR_FLOOR};

const EDGE: f32 = 5.0;
const FILL_ALPHA: f32 = 74.0;
const RIM_ALPHA: f32 = 190.0;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Zone {
    Left,
    Right,
    Full,
}

impl Zone {
    pub fn at((x, y): (f32, f32), (sw, _): (f32, f32)) -> Option<Zone> {
        if y <= EDGE {
            Some(Zone::Full)
        } else if x <= EDGE {
            Some(Zone::Left)
        } else if x >= sw - 1.0 - EDGE {
            Some(Zone::Right)
        } else {
            None
        }
    }

    pub fn area(self, (sw, sh): (f32, f32)) -> [f32; 4] {
        let height = sh - TOP_BAR_FLOOR - FILL_BOTTOM;
        let half = (sw - SNAP_MARGIN * 3.0) * 0.5;
        match self {
            Zone::Left => [SNAP_MARGIN, TOP_BAR_FLOOR, half, height],
            Zone::Right => [SNAP_MARGIN * 2.0 + half, TOP_BAR_FLOOR, half, height],
            Zone::Full => [SNAP_MARGIN, TOP_BAR_FLOOR, sw - SNAP_MARGIN * 2.0, height],
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
struct Pane {
    rect: Rect,
    fill: u8,
    rim: u8,
}

const HIDDEN: Pane = Pane { rect: Rect::EMPTY, fill: 0, rim: 0 };

pub struct Ghost {
    axes: [Spring; 4],
    glow: Spring,
    pane: Pane,
    drawn: Pane,
}

impl Ghost {
    pub fn new() -> Self {
        const AXIS: Spring = Spring::new(0.0, 260.0, 25.0);
        Self {
            axes: [AXIS; 4],
            glow: Spring::new(0.0, 190.0, 26.0),
            pane: HIDDEN,
            drawn: HIDDEN,
        }
    }

    pub fn update(&mut self, dt: f32, target: Option<[f32; 4]>, from: [f32; 4]) {
        if target.is_none() && self.glow.current == 0.0 {
            return;
        }
        if let Some(area) = target {
            if self.glow.current < 0.02 {
                for (axis, start) in self.axes.iter_mut().zip(from) {
                    axis.current = start;
                    axis.velocity = 0.0;
                }
            }
            for (axis, goal) in self.axes.iter_mut().zip(area) {
                axis.set_target(goal);
            }
        }
        self.glow.set_target(if target.is_some() { 1.0 } else { 0.0 });
        self.glow.step(dt);
        for axis in self.axes.iter_mut() {
            axis.step(dt);
        }
        if self.glow.is_settled(0.01) {
            self.glow.rest();
        }

        let glow = self.glow.current.clamp(0.0, 1.0);
        let [x, y, w, h] = self.axes.map(|axis| (axis.current + 0.5) as i32);
        self.pane = if glow == 0.0 {
            HIDDEN
        } else {
            Pane {
                rect: Rect::from_size(x, y, w, h),
                fill: (glow * FILL_ALPHA) as u8,
                rim: (glow * RIM_ALPHA) as u8,
            }
        };
    }

    pub fn damage(&mut self, into: &mut Damage) {
        if self.pane != self.drawn {
            into.add(self.pane.rect.union(&self.drawn.rect));
            self.drawn = self.pane;
        }
    }

    pub fn forget(&mut self) {
        self.glow.current = 0.0;
        self.glow.velocity = 0.0;
        self.pane = HIDDEN;
        self.drawn = HIDDEN;
    }

    pub fn draw<C: Canvas>(&self, canvas: &mut C) {
        let Pane { rect, fill, rim } = self.pane;
        if rect.is_empty() || !rect.intersects(&canvas.clip()) {
            return;
        }
        let (w, h) = (rect.x1 - rect.x0, rect.y1 - rect.y0);
        shapes::fill_rounded_rect(canvas, rect.x0, rect.y0, w, h, CORNER, Color::WHITE.with_alpha(fill));
        shapes::stroke_rounded_rect(canvas, rect.x0, rect.y0, w, h, CORNER, Color::WHITE.with_alpha(rim));
    }
}

use alloc::vec::Vec;

use crate::anim::easing;
use crate::gfx::font_data::FONT_BIG;
use crate::gfx::{Canvas, Color, Rect};
use crate::rng;

use super::glint::{cell, glint};
use super::shell::COLORS;

const SPARKS: usize = 340;
const SCALE: f32 = 2.2;
const GRAIN: usize = 5;
const INKED: u8 = 120;
const PULL: f32 = 130.0;
const DRAG: f32 = 15.0;
const ENTRY_SPEED: f32 = 900.0;
const SCATTER_SPEED: f32 = 620.0;
const FALL_GRAVITY: f32 = 260.0;
const FALL_DRAG: f32 = 1.4;
const FALL_SECONDS: f32 = 1.6;

struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    goal: (f32, f32),
    phase: f32,
    color: Color,
}

pub struct Figure {
    sparks: Vec<Spark>,
    center: (f32, f32),
    falling: Option<f32>,
}

struct Dot {
    x: f32,
    y: f32,
    digit: usize,
}

fn dots_of(text: &str) -> Vec<Dot> {
    let width: i32 = text.chars().filter_map(|c| FONT_BIG.glyph(c)).map(|glyph| glyph.advance as i32).sum();
    let tallest = text.chars().filter_map(|c| FONT_BIG.glyph(c)).map(|glyph| glyph.h).max().unwrap_or(0);
    let mut dots = Vec::new();
    let mut pen = -width as f32 * 0.5;
    for (digit, glyph) in text.chars().filter_map(|c| FONT_BIG.glyph(c)).enumerate() {
        let (w, h) = (glyph.w as usize, glyph.h as usize);
        for y in (GRAIN / 2..h).step_by(GRAIN) {
            for x in (GRAIN / 2..w).step_by(GRAIN) {
                if FONT_BIG.bitmap[glyph.offset as usize + y * w + x] > INKED {
                    let (across, down) = (pen + glyph.xmin as f32 + x as f32, y as f32 - tallest as f32 * 0.5);
                    dots.push(Dot { x: across * SCALE, y: down * SCALE, digit });
                }
            }
        }
        pen += glyph.advance as f32;
    }
    dots
}

impl Figure {
    pub fn new(center: (f32, f32)) -> Self {
        let sparks = (0..SPARKS)
            .map(|_| Spark {
                x: center.0,
                y: center.1,
                vx: (rng::unit() - 0.5) * ENTRY_SPEED * 2.0,
                vy: (rng::unit() - 0.5) * ENTRY_SPEED,
                goal: (0.0, 0.0),
                phase: rng::unit(),
                color: Color::WHITE,
            })
            .collect();
        Self { sparks, center, falling: None }
    }

    pub fn spell(&mut self, text: &str, tone: usize) {
        let dots = dots_of(text);
        let shared = SPARKS > dots.len();
        for (i, spark) in self.sparks.iter_mut().enumerate() {
            let Some(dot) = dots.get(i * dots.len() / SPARKS) else { continue };
            let loose = |turn: usize| if shared { ((i * turn) % 7) as f32 - 3.0 } else { 0.0 };
            spark.goal = (dot.x + loose(3), dot.y + loose(5));
            spark.color = COLORS[(tone + dot.digit) % COLORS.len()];
        }
        self.falling = None;
    }

    pub fn move_to(&mut self, center: (f32, f32)) {
        self.center = center;
    }

    pub fn scatter(&mut self) {
        if self.falling.is_some() {
            return;
        }
        self.falling = Some(1.0);
        for spark in &mut self.sparks {
            let (dx, dy) = ((spark.x - self.center.0) / 300.0, (spark.y - self.center.1) / 90.0);
            spark.vx += (dx + rng::unit() - 0.5) * SCATTER_SPEED;
            spark.vy += (dy + rng::unit() - 0.8) * SCATTER_SPEED * 0.6;
        }
    }

    pub fn is_out(&self) -> bool {
        self.falling.is_some_and(|left| left <= 0.0)
    }

    pub fn step(&mut self, dt: f32) {
        if let Some(left) = self.falling.as_mut() {
            *left -= dt / FALL_SECONDS;
        }
        for spark in &mut self.sparks {
            if self.falling.is_some() {
                let keep = (1.0 - FALL_DRAG * dt).max(0.0);
                spark.vx *= keep;
                spark.vy = spark.vy * keep + FALL_GRAVITY * dt;
            } else {
                let away = (self.center.0 + spark.goal.0 - spark.x, self.center.1 + spark.goal.1 - spark.y);
                spark.vx += (away.0 * PULL - spark.vx * DRAG) * dt;
                spark.vy += (away.1 * PULL - spark.vy * DRAG) * dt;
            }
            spark.x += spark.vx * dt;
            spark.y += spark.vy * dt;
            spark.phase = easing::fraction(spark.phase + dt * 0.9);
        }
    }

    pub fn bounds(&self) -> Rect {
        self.sparks.iter().fold(Rect::EMPTY, |area, spark| area.union(&cell(spark.x, spark.y)))
    }

    pub fn draw<C: Canvas>(&self, fb: &mut C) {
        let left = easing::ease_out_quad(self.falling.unwrap_or(1.0).clamp(0.0, 1.0));
        for spark in &self.sparks {
            let twinkle = 0.78 + 0.22 * easing::wave(spark.phase);
            glint(fb, spark.x, spark.y, spark.color, twinkle * left);
        }
    }
}

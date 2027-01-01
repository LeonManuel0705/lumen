use alloc::vec::Vec;

use crate::anim::easing;
use crate::gfx::{shapes, Canvas, Color, Rect};
use crate::{rng, theme};

use super::glint::{cell, ember, glint};

const FLIGHT_SECONDS: f32 = 0.95;
const TRAIL: usize = 9;
const TRAIL_STEP: f32 = 0.022;
const TAIL_STEP: f32 = 0.013;
const FLASH_SECONDS: f32 = 0.22;
const FLASH_RADIUS: i32 = 46;

const GOLD: Color = Color::rgb(255, 208, 112);
pub const COLORS: [Color; 6] = [
    GOLD,
    Color::rgb(255, 92, 132),
    Color::rgb(92, 174, 255),
    Color::rgb(96, 236, 168),
    Color::rgb(182, 126, 255),
    Color::rgb(255, 142, 72),
];

#[derive(Copy, Clone, PartialEq, Eq)]
enum Kind {
    Peony,
    Ring,
    Willow,
    Crackle,
}

struct Manner {
    sparks: usize,
    speed: f32,
    drag: f32,
    gravity: f32,
    seconds: f32,
    tail: usize,
}

impl Kind {
    fn any() -> Self {
        match rng::next() % 10 {
            0..=3 => Kind::Peony,
            4..=5 => Kind::Ring,
            6..=7 => Kind::Willow,
            _ => Kind::Crackle,
        }
    }

    fn manner(self) -> Manner {
        match self {
            Kind::Peony => Manner { sparks: 78, speed: 380.0, drag: 2.3, gravity: 80.0, seconds: 1.45, tail: 4 },
            Kind::Ring => Manner { sparks: 60, speed: 350.0, drag: 2.3, gravity: 70.0, seconds: 1.35, tail: 3 },
            Kind::Willow => Manner { sparks: 54, speed: 270.0, drag: 1.7, gravity: 120.0, seconds: 2.3, tail: 9 },
            Kind::Crackle => Manner { sparks: 70, speed: 330.0, drag: 2.6, gravity: 60.0, seconds: 1.7, tail: 2 },
        }
    }
}

struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    left: f32,
    pace: f32,
    phase: f32,
    color: Color,
}

pub struct Shell {
    kind: Kind,
    center: (f32, f32),
    age: f32,
    manner: Manner,
    sparks: Vec<Spark>,
}

pub fn any_color() -> Color {
    match rng::next() as usize % (COLORS.len() + 1) {
        i if i < COLORS.len() => COLORS[i],
        _ => theme::accent(),
    }
}

fn heading(turn: f32) -> (f32, f32) {
    (-easing::wave(turn), -easing::wave(turn + 0.75))
}

impl Shell {
    pub fn burst(center: (f32, f32), size: f32) -> Self {
        let kind = Kind::any();
        let manner = kind.manner();
        let (main, second) = (if kind == Kind::Willow { GOLD } else { any_color() }, any_color());
        let tilt = 0.45 + rng::unit() * 0.55;
        let sparks = (0..manner.sparks)
            .map(|i| {
                let inner = kind == Kind::Ring && i % 3 == 0;
                let turn = if kind == Kind::Ring { i as f32 / manner.sparks as f32 } else { rng::unit() };
                let (dx, dy) = heading(turn);
                let share = match (kind, inner) {
                    (Kind::Ring, false) => 1.0,
                    (Kind::Ring, true) => 0.42,
                    _ => easing::ease_out_quad(rng::unit()),
                };
                let speed = manner.speed * size * share;
                Spark {
                    x: center.0,
                    y: center.1,
                    vx: dx * speed,
                    vy: dy * speed * if kind == Kind::Ring { tilt } else { 1.0 },
                    left: 1.0,
                    pace: (0.8 + rng::unit() * 0.4) / manner.seconds,
                    phase: rng::unit(),
                    color: if inner || (kind == Kind::Peony && share < 0.55) { second } else { main },
                }
            })
            .collect();
        Self { kind, center, age: 0.0, manner, sparks }
    }

    pub fn is_out(&self) -> bool {
        self.sparks.is_empty()
    }

    pub fn step(&mut self, dt: f32) {
        self.age += dt;
        let keep = (1.0 - self.manner.drag * dt).max(0.0);
        for spark in &mut self.sparks {
            spark.vx *= keep;
            spark.vy = spark.vy * keep + self.manner.gravity * dt;
            spark.x += spark.vx * dt;
            spark.y += spark.vy * dt;
            spark.left -= spark.pace * dt;
            spark.phase = easing::fraction(spark.phase + dt * 5.0);
        }
        self.sparks.retain(|spark| spark.left > 0.0);
    }

    fn flash(&self) -> f32 {
        1.0 - self.age / FLASH_SECONDS
    }

    fn flash_area(&self) -> Rect {
        let (x, y) = (self.center.0 as i32, self.center.1 as i32);
        let reach = FLASH_RADIUS + 1;
        if self.flash() > 0.0 { Rect::new(x - reach, y - reach, x + reach, y + reach) } else { Rect::EMPTY }
    }

    pub fn bounds(&self) -> Rect {
        let back = self.manner.tail as f32 * TAIL_STEP;
        self.sparks.iter().fold(self.flash_area(), |area, spark| {
            area.union(&cell(spark.x, spark.y)).union(&cell(spark.x - spark.vx * back, spark.y - spark.vy * back))
        })
    }

    pub fn draw<C: Canvas>(&self, fb: &mut C) {
        if self.flash_area().intersects(&fb.clip()) {
            let glow = Color::rgba(255, 246, 224, (self.flash() * 120.0) as u8);
            shapes::radial_glow(fb, self.center.0 as i32, self.center.1 as i32, FLASH_RADIUS, glow, 0);
        }
        for spark in &self.sparks {
            let mut strength = easing::ease_out_quad(spark.left.clamp(0.0, 1.0));
            let mut color = spark.color;
            if self.kind == Kind::Crackle && spark.left < 0.55 {
                strength = if spark.phase < 0.4 { 1.0 } else { 0.12 };
                color = Color::rgb(255, 244, 220);
            }
            for step in (1..=self.manner.tail).rev() {
                let back = step as f32 * TAIL_STEP;
                let fade = strength * (1.0 - step as f32 / (self.manner.tail + 1) as f32);
                ember(fb, spark.x - spark.vx * back, spark.y - spark.vy * back, color, fade);
            }
            glint(fb, spark.x, spark.y, color, strength);
        }
    }
}

pub struct Rocket {
    from: (f32, f32),
    to: (f32, f32),
    wait: f32,
    flown: f32,
    color: Color,
    pub size: f32,
}

impl Rocket {
    pub fn new(from: (f32, f32), to: (f32, f32), wait: f32, size: f32) -> Self {
        Self { from, to, wait, flown: 0.0, color: GOLD, size }
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let was_waiting = self.wait > 0.0;
        self.wait -= dt;
        if self.wait <= 0.0 {
            self.flown += dt / FLIGHT_SECONDS;
        }
        was_waiting && self.wait <= 0.0
    }

    pub fn has_arrived(&self) -> bool {
        self.flown >= 1.0
    }

    pub fn target(&self) -> (f32, f32) {
        self.to
    }

    fn at(&self, flown: f32) -> (f32, f32) {
        let t = flown.clamp(0.0, 1.0);
        (easing::lerp(self.from.0, self.to.0, t), easing::lerp(self.from.1, self.to.1, easing::ease_out_quad(t)))
    }

    pub fn bounds(&self) -> Rect {
        if self.flown <= 0.0 {
            return Rect::EMPTY;
        }
        let (head, tail) = (self.at(self.flown), self.at(self.flown - TRAIL as f32 * TRAIL_STEP));
        cell(head.0, head.1).union(&cell(tail.0, tail.1))
    }

    pub fn draw<C: Canvas>(&self, fb: &mut C) {
        if self.flown <= 0.0 {
            return;
        }
        for step in (1..=TRAIL).rev() {
            let (x, y) = self.at(self.flown - step as f32 * TRAIL_STEP);
            ember(fb, x, y, self.color, 1.0 - step as f32 / (TRAIL + 1) as f32);
        }
        let (x, y) = self.at(self.flown);
        glint(fb, x, y, self.color, 0.9);
    }
}

use alloc::vec::Vec;
use core::ops::Range;

use crate::anim::easing;
use crate::gfx::stroke::{self, Dab};
use crate::gfx::{font_data, shapes, text, Canvas, Color, Rect, Surface};
use crate::{rng, theme};

use super::page::{Edit, Spot, DONE};

pub const LINE: i32 = 28;
pub const BASELINE: i32 = 20;

const FINE: i32 = 256;
const FULL: i32 = 256;
const UNIT: f32 = 65_536.0;
const PULL: f32 = 430.0;
const DRAG: f32 = 27.0;
const ENTRANCE_SECONDS: f32 = 0.16;
const STRIKE_SECONDS: f32 = 0.12;
const STRIKE_STAGGER: i32 = 34;
const LONGEST_RAIN: i32 = 1_100;
const DROP: i32 = 13 * FINE;
const HOP: i32 = 70 * FINE;
const NEAR: i32 = FINE / 6;
const SLOW: i32 = 6 * FINE;
const MARK_RADIUS: f32 = 7.0;
const FALL_GRAVITY: f32 = 1_500.0;
const FALL_SECONDS: f32 = 0.5;
const MOST_FALLEN: usize = 90;
const INK_ALPHA: i32 = 235;
const DONE_ALPHA: i32 = 105;

struct Letter {
    shape: char,
    x: i32,
    y: i32,
    vx: i32,
    vy: i32,
    home: (i32, i32),
    age: i32,
    strike: i32,
    advance: i32,
    done: bool,
    mark: bool,
    fresh: bool,
    resting: bool,
}

struct Pace {
    pull: i64,
    drag: i64,
    travel: i64,
    age: i32,
    strike: i32,
}

struct Fallen {
    shape: char,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    left: f32,
}

fn cell(x: i32, y: i32) -> Rect {
    Rect::new(x - 4, y - 21, x + 26, y + 9)
}

impl Letter {
    fn new(shape: char) -> Self {
        Self {
            shape,
            x: 0,
            y: 0,
            vx: 0,
            vy: 0,
            home: (0, 0),
            age: 0,
            strike: 0,
            advance: 0,
            done: false,
            mark: false,
            fresh: true,
            resting: false,
        }
    }

    fn bounds(&self) -> Rect {
        cell(self.x / FINE, self.y / FINE)
    }

    fn settle(&mut self) {
        (self.x, self.y) = self.home;
        (self.vx, self.vy) = (0, 0);
        self.age = FULL;
        self.strike = if self.done { FULL } else { 0 };
        self.fresh = false;
        self.resting = true;
    }

    fn step(&mut self, pace: &Pace) -> Rect {
        let before = self.bounds();
        self.age = (self.age + pace.age).min(FULL);
        self.strike = if self.done { (self.strike + pace.strike).min(FULL) } else { (self.strike - pace.strike).max(0) };
        if self.age > 0 {
            let along = |at: &mut i32, speed: &mut i32, home: i32| {
                let force = (home - *at) as i64 * pace.pull - *speed as i64 * pace.drag;
                *speed += (force >> 16) as i32;
                *at += (*speed as i64 * pace.travel >> 16) as i32;
            };
            along(&mut self.x, &mut self.vx, self.home.0);
            along(&mut self.y, &mut self.vy, self.home.1);
        }
        let there = (self.home.0 - self.x).abs().max((self.home.1 - self.y).abs()) < NEAR;
        let still = self.vx.abs().max(self.vy.abs()) < SLOW;
        if there && still && self.age == FULL && self.strike == if self.done { FULL } else { 0 } {
            self.settle();
        }
        before.union(&self.bounds())
    }

    fn draw(&self, surface: &mut Surface, origin: (i32, i32)) {
        let (x, y) = (self.x / FINE + origin.0, self.y / FINE + origin.1);
        let shown = self.age.clamp(0, FULL);
        let struck = self.strike.clamp(0, FULL);
        if shown == 0 || !cell(x, y).intersects(&surface.clip()) {
            return;
        }
        if self.mark {
            self.draw_mark(surface, x + 8, y - 6, shown);
            return;
        }
        let alpha = (INK_ALPHA + (DONE_ALPHA - INK_ALPHA) * struck / FULL) * shown / FULL;
        let ink = Color::LUMEN_INK.with_alpha(alpha as u8);
        text::draw_char(surface, &font_data::FONT_UI, self.shape, x, y, ink);
        if struck > 0 {
            shapes::fill_rect(surface, x, y - 6, self.advance * struck / FULL, 2, ink);
        }
    }

    fn draw_mark(&self, surface: &mut Surface, x: i32, y: i32, shown: i32) {
        let swell = easing::ease_out_back(shown as f32 / FULL as f32);
        let r = MARK_RADIUS * swell;
        if self.shape != DONE {
            shapes::stroke_circle(surface, x, y, r as i32, 2, Color::LUMEN_INK.with_alpha((150 * shown / FULL) as u8));
            return;
        }
        shapes::fill_circle(surface, x, y, (r + 0.5) as i32, theme::accent());
        let at = |dx: f32, dy: f32| Dab::new(x as f32 + dx * swell, y as f32 + dy * swell, 1.1);
        for (from, to) in [((-3.2, 0.2), (-0.8, 2.6)), ((-0.8, 2.6), (3.4, -2.4))] {
            stroke::segment(surface, at(from.0, from.1), at(to.0, to.1), Color::LUMEN_INK, |s, px, py, c| s.blend_pixel(px, py, c));
        }
    }
}

impl Fallen {
    fn bounds(&self) -> Rect {
        cell(self.x as i32, self.y as i32)
    }
}

#[derive(Default)]
pub struct Letters {
    row: Vec<Letter>,
    fallen: Vec<Fallen>,
}

pub struct Place {
    pub spot: Spot,
    pub advance: i32,
    pub mark: bool,
    pub done: bool,
    pub from_mark: usize,
}

impl Letters {
    pub fn apply(&mut self, edit: Edit, shapes: &[char]) -> Rect {
        let fresh = shapes[edit.at..edit.at + edit.inserted].iter().map(|shape| Letter::new(*shape));
        let removed: Vec<Letter> = self.row.splice(edit.at..edit.at + edit.removed, fresh).collect();
        let mut gone = Rect::EMPTY;
        for letter in removed {
            gone = gone.union(&letter.bounds());
            if letter.shape.is_whitespace() || letter.mark || self.fallen.len() >= MOST_FALLEN {
                continue;
            }
            self.fallen.push(Fallen {
                shape: letter.shape,
                x: (letter.x / FINE) as f32,
                y: (letter.y / FINE) as f32,
                vx: (rng::unit() - 0.5) * 120.0,
                vy: -60.0 - rng::unit() * 110.0,
                left: 1.0,
            });
        }
        gone
    }

    pub fn hop_beside(&mut self, at: usize) {
        for (distance, letter) in self.row[..at].iter_mut().rev().take(3).enumerate() {
            letter.vy -= HOP / (distance as i32 + 1);
            letter.resting = false;
        }
    }

    pub fn rain(&mut self, shown: Range<usize>) {
        let stagger = (LONGEST_RAIN / shown.len().max(1) as i32).min(24);
        for (i, letter) in self.row[shown].iter_mut().enumerate() {
            letter.age = -(i as i32 * stagger).min(LONGEST_RAIN);
        }
    }

    pub fn place(&mut self, places: impl Iterator<Item = Place>, in_view: &Range<usize>) -> Rect {
        let mut left_behind = Rect::EMPTY;
        for (letter, place) in self.row.iter_mut().zip(places) {
            let home = (place.spot.x * FINE, (place.spot.line as i32 * LINE + BASELINE) * FINE);
            letter.advance = place.advance;
            letter.resting &= letter.mark == place.mark;
            letter.mark = place.mark;
            if letter.fresh {
                letter.fresh = false;
                (letter.x, letter.y) = (home.0, home.1 - DROP);
                letter.strike = if place.done { FULL } else { 0 };
                letter.done = place.done;
            }
            if letter.done != place.done {
                letter.done = place.done;
                let wait = (place.from_mark as i32 * STRIKE_STAGGER).min(LONGEST_RAIN);
                letter.strike = match (place.done, letter.strike) {
                    (true, ..=0) => -wait,
                    (false, FULL..) => FULL + wait,
                    (_, halfway) => halfway,
                };
                letter.resting = false;
            }
            if letter.home != home {
                letter.home = home;
                letter.resting = false;
            }
            if !in_view.contains(&place.spot.line) && !letter.resting {
                left_behind = left_behind.union(&letter.bounds());
                letter.settle();
            }
        }
        left_behind
    }

    pub fn step(&mut self, dt: f32) -> Rect {
        let pace = Pace {
            pull: (PULL * dt * UNIT) as i64,
            drag: (DRAG * dt * UNIT) as i64,
            travel: (dt * UNIT) as i64,
            age: (dt / ENTRANCE_SECONDS * FULL as f32) as i32 + 1,
            strike: (dt / STRIKE_SECONDS * FULL as f32) as i32 + 1,
        };
        let moving = self.row.iter_mut().filter(|letter| !letter.resting);
        let mut area = moving.fold(Rect::EMPTY, |area, letter| area.union(&letter.step(&pace)));
        for piece in &mut self.fallen {
            area = area.union(&piece.bounds());
            piece.vy += FALL_GRAVITY * dt;
            piece.x += piece.vx * dt;
            piece.y += piece.vy * dt;
            piece.left -= dt / FALL_SECONDS;
            area = area.union(&piece.bounds());
        }
        self.fallen.retain(|piece| piece.left > 0.0);
        area
    }

    pub fn draw(&self, surface: &mut Surface, shown: Range<usize>, origin: (i32, i32)) {
        self.row[shown].iter().for_each(|letter| letter.draw(surface, origin));
        for piece in &self.fallen {
            let ink = Color::LUMEN_INK.with_alpha((piece.left.clamp(0.0, 1.0) * INK_ALPHA as f32) as u8);
            let (x, y) = (piece.x as i32 + origin.0, piece.y as i32 + origin.1);
            text::draw_char(surface, &font_data::FONT_UI, piece.shape, x, y, ink);
        }
    }
}

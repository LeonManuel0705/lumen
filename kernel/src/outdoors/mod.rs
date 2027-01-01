mod drift;
mod falling;
mod flock;
mod storm;

use alloc::vec::Vec;

use crate::anim::{easing, Spring};
use crate::display::Frame;
use crate::gfx::{Damage, Rect};
use crate::veil::Veil;
use crate::{sound, theme};

pub use drift::{Drift, Touch};
pub use falling::Clump;

use falling::{Air, Fall, Falling, HORIZON};
use flock::Flock;
use storm::Storm;

const FLAKES: usize = 190;
const DROPS: usize = 230;
const DOZE_SECONDS: f32 = 120.0;
const CELEBRATING: f32 = 0.5;
const FAINT: f32 = 0.01;
const BEATS: u32 = 4;
const BEATS_CELEBRATING: u32 = 12;
const BROOM_STEP: f32 = 14.0;
const MOST_BROOM_STEPS: i32 = 60;
const RAIN_LEVEL: f32 = 0.2;
const WIND_LEVEL: f32 = 0.17;
const SWIRL_SPEED: f32 = 140.0;
const BRUSH_SPEED: f32 = 90.0;
const DRY_THAW: f32 = 0.45;
const WET_THAW: f32 = 1.6;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Weather {
    Sun,
    Rain,
    Snow,
    Storm,
}

impl Weather {
    pub const ALL: [Weather; 4] = [Weather::Sun, Weather::Rain, Weather::Snow, Weather::Storm];

    fn name(self) -> &'static str {
        match self {
            Weather::Sun => "sun",
            Weather::Rain => "rain",
            Weather::Snow => "snow",
            Weather::Storm => "storm",
        }
    }

    fn rain(self) -> f32 {
        match self {
            Weather::Rain => 0.55,
            Weather::Storm => 1.0,
            _ => 0.0,
        }
    }

    fn snow(self) -> f32 {
        if self == Weather::Snow { 1.0 } else { 0.0 }
    }

    fn wind(self) -> f32 {
        match self {
            Weather::Sun => 0.0,
            Weather::Rain => 0.28,
            Weather::Snow => 0.12,
            Weather::Storm => 0.85,
        }
    }
}

struct Ledge {
    frame: Rect,
    drift: Drift,
    stale: Rect,
}

impl Ledge {
    fn new(frame: Rect, corner: i32) -> Self {
        Self { frame, drift: Drift::new(frame.x1 - frame.x0, corner), stale: Rect::EMPTY }
    }
}

pub struct Outdoors {
    size: (f32, f32),
    flock: Flock,
    falling: Falling,
    storm: Storm,
    rain: Spring,
    snow: Spring,
    wind: Spring,
    gust: f32,
    time: f32,
    idle: f32,
    beat: u32,
    beats: u32,
    melted: f32,
    thaw: i32,
    last_cursor: (f32, f32),
    last_weather: Option<Weather>,
    bar: Ledge,
    dock: Ledge,
}

pub struct Moment {
    pub cursor: (f32, f32),
    pub is_stirred: bool,
    pub is_desktop: bool,
    pub is_celebrating: bool,
}

pub trait Roofs {
    fn catch(&mut self, x: f32, span: (f32, f32), amount: i32) -> Option<f32>;
    fn thaw(&mut self, turn: (u32, u32), thaw: i32);
    fn brush(&mut self, at: (f32, f32), velocity: (f32, f32));
    fn take_shed(&mut self) -> Vec<Clump>;
}

impl Outdoors {
    pub fn new(size: (f32, f32), (bar, bar_corner): (Rect, i32), (dock, dock_corner): (Rect, i32)) -> Self {
        let slow = Spring::new(0.0, 5.0, 4.6);
        Self {
            size,
            flock: Flock::new(),
            falling: Falling::new(FLAKES, DROPS),
            storm: Storm::new(),
            rain: slow,
            snow: slow,
            wind: slow,
            gust: 0.0,
            time: 0.0,
            idle: 0.0,
            beat: 0,
            beats: BEATS,
            melted: 0.0,
            thaw: 0,
            last_cursor: (0.0, 0.0),
            last_weather: None,
            bar: Ledge::new(bar, bar_corner),
            dock: Ledge::new(dock, dock_corner),
        }
    }

    pub fn update(&mut self, dt: f32, moment: &Moment, roofs: &mut impl Roofs) {
        let real_dt = dt / theme::tempo();
        self.idle = if moment.is_stirred { 0.0 } else { self.idle + real_dt };
        if theme::weather() != self.last_weather {
            self.last_weather = theme::weather();
            crate::serial_println!("[outdoors] {}", self.last_weather.map_or("left alone", Weather::name));
        }
        let weather = self.last_weather.filter(|_| self.idle < DOZE_SECONDS).unwrap_or(Weather::Sun);
        let thickness = if moment.is_celebrating { CELEBRATING } else { 1.0 };
        for (spring, goal) in [
            (&mut self.rain, weather.rain() * thickness),
            (&mut self.snow, weather.snow() * thickness),
            (&mut self.wind, weather.wind()),
        ] {
            spring.set_target(goal);
            spring.step(dt);
            if spring.is_settled(FAINT * 0.1) {
                spring.rest();
            }
        }
        self.time += dt;
        self.gust = self.wind.current * (1.0 + 0.45 * easing::wave(self.time * 0.07) + 0.25 * easing::wave(self.time * 0.19));

        let velocity = ((moment.cursor.0 - self.last_cursor.0) / real_dt, (moment.cursor.1 - self.last_cursor.1) / real_dt);
        let speed = velocity.0.abs() + velocity.1.abs();
        let from = core::mem::replace(&mut self.last_cursor, moment.cursor);
        roofs.take_shed().into_iter().for_each(|clump| self.falling.toss(clump));
        if moment.is_desktop && speed > BRUSH_SPEED {
            let way = (moment.cursor.0 - from.0, moment.cursor.1 - from.1);
            let steps = (((way.0.abs() + way.1.abs()) / BROOM_STEP) as i32 + 1).min(MOST_BROOM_STEPS);
            for step in 1..=steps {
                let t = step as f32 / steps as f32;
                self.brush((from.0 + way.0 * t, from.1 + way.1 * t), velocity, roofs);
            }
        }
        self.beat += 1;
        if self.beat >= self.beats {
            self.beat = 0;
            self.beats = if moment.is_celebrating { BEATS_CELEBRATING } else { BEATS };
        }
        self.thaw(dt, roofs);

        let air = Air {
            size: self.size,
            wind: self.gust,
            time: self.time,
            cursor: moment.cursor,
            swirl: if speed > SWIRL_SPEED { (velocity.0 * 0.4, velocity.1 * 0.4) } else { (0.0, 0.0) },
        };
        let Self { falling, bar, dock, .. } = self;
        let mut catch = |fall: Fall| {
            if !moment.is_desktop {
                return None;
            }
            for (ledge, is_passed) in [(&mut *dock, false), (&mut *bar, fall.passes_bar)] {
                if is_passed {
                    continue;
                }
                match ledge.drift.catch(ledge.frame, fall.x, fall.span, fall.load) {
                    Touch::Landed(y) => return Some(y),
                    Touch::Hidden => return None,
                    Touch::Missed => {}
                }
            }
            roofs.catch(fall.x, fall.span, fall.load)
        };
        falling.snow(dt, self.snow.current, &air, &mut catch);
        falling.rain(dt, self.rain.current, &air, &mut catch);
        falling.tumble(dt, &air, &mut catch);

        self.storm.step(dt, weather == Weather::Storm, (self.size.0, self.size.1 - HORIZON));
    }

    pub fn hum(&self) {
        sound::hum_outside(self.rain.current.clamp(0.0, 1.0) * RAIN_LEVEL, self.gust.clamp(0.0, 1.4) * WIND_LEVEL);
    }

    fn thaw(&mut self, dt: f32, roofs: &mut impl Roofs) {
        let wet = self.rain.current.clamp(0.0, 1.0);
        let snowing = self.snow.current > FAINT && self.snow.target > 0.0;
        let dozing = self.idle >= DOZE_SECONDS && theme::weather() == Some(Weather::Snow);
        let rate = if snowing || dozing { 0.0 } else { easing::lerp(DRY_THAW, WET_THAW, wet) };
        if self.beat == 0 {
            self.thaw = self.melted as i32;
            self.melted -= self.thaw as f32;
        }
        self.melted += rate * dt * 256.0;
        for (turn, ledge) in [&mut self.bar, &mut self.dock].into_iter().enumerate() {
            if self.beat == turn as u32 * 2 && !ledge.drift.is_bare() {
                ledge.drift.settle(self.thaw);
                ledge.stale = ledge.stale.union(&ledge.drift.show());
            }
        }
        roofs.thaw((self.beat, self.beats), self.thaw);
    }

    fn brush(&mut self, (x, y): (f32, f32), velocity: (f32, f32), roofs: &mut impl Roofs) {
        for ledge in [&mut self.bar, &mut self.dock] {
            let falling = &mut self.falling;
            let hit = ledge.drift.sweep(ledge.frame, (x, y), velocity, |clump| falling.toss(clump));
            if hit || ledge.frame.contains(x as usize, y as usize) {
                return;
            }
        }
        roofs.brush((x, y), velocity);
    }

    pub fn damage(&mut self, into: &mut Damage) {
        into.add(self.storm.area());
        for ledge in [&mut self.bar, &mut self.dock] {
            let stale = core::mem::replace(&mut ledge.stale, Rect::EMPTY);
            if !stale.is_empty() {
                into.add(stale.translate(ledge.frame.x0, ledge.frame.y0));
            }
        }
    }

    pub fn draw_sky(&self, frame: &mut Frame) {
        self.storm.draw(frame);
    }

    pub fn draw_on_bar(&self, frame: &mut Frame, lift: i32, opacity: u8) {
        let at = self.bar.frame;
        self.bar.drift.draw(frame, (at.x0, at.y0 - lift, at.x1 - at.x0), opacity);
    }

    pub fn draw_on_dock(&self, frame: &mut Frame, y: i32, opacity: u8) {
        let at = self.dock.frame;
        self.dock.drift.draw(frame, (at.x0, y, at.x1 - at.x0), opacity);
    }

    pub fn is_falling(&self) -> bool {
        !self.falling.is_over()
    }

    pub fn draw_falling(&self, veil: &mut Veil) {
        self.falling.draw(veil, &self.flock, self.gust);
    }
}

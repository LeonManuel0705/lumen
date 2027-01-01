use alloc::vec::Vec;

use crate::anim::easing;
use crate::gfx::Color;
use crate::rng;
use crate::veil::Veil;

use super::flock::Flock;

pub const HORIZON: f32 = 110.0;
pub const FLAKE_LOAD: i32 = 1100;
pub const DROP_LOAD: i32 = -420;

const MARGIN: f32 = 40.0;
const NEAR_FLAKE: usize = 2;
const NEAR_DROP: f32 = 0.35;
const SWIRL_REACH: f32 = 90.0;
const SWIRL_SHARE: f32 = 0.5;
const REST_SECONDS: f32 = 2.4;
const SPLASH_SECONDS: f32 = 0.28;
const GRAVITY: f32 = 1500.0;
const BREAKING_FREE: f32 = 0.28;
const CLUMP_LOAD: i32 = 150;
const MOST_CLUMPS: usize = 320;
const MOST_RESTS: usize = 90;
const MOST_SPLASHES: usize = 48;
const FLAKE: Color = Color::WHITE;
const DROP: Color = Color::rgb(226, 238, 255);

const PASSING_THE_BAR: f32 = 0.6;

pub struct Fall {
    pub x: f32,
    pub span: (f32, f32),
    pub load: i32,
    pub passes_bar: bool,
}

pub type Catch<'a> = &'a mut dyn FnMut(Fall) -> Option<f32>;

pub struct Air {
    pub size: (f32, f32),
    pub wind: f32,
    pub time: f32,
    pub cursor: (f32, f32),
    pub swirl: (f32, f32),
}

impl Air {
    fn wrapped(&self, x: f32) -> f32 {
        let span = self.size.0 + MARGIN * 2.0;
        if x < -MARGIN {
            x + span
        } else if x > self.size.0 + MARGIN {
            x - span
        } else {
            x
        }
    }

    fn anywhere(&self) -> f32 {
        rng::unit() * (self.size.0 + MARGIN * 2.0) - MARGIN
    }

    fn floor(&self, nearness: f32) -> f32 {
        self.size.1 - HORIZON + 4.0 + nearness * 66.0 + rng::unit() * 30.0
    }
}

#[derive(Copy, Clone)]
struct Flake {
    x: f32,
    y: f32,
    push: (f32, f32),
    size: usize,
    phase: f32,
    floor: f32,
    falls: bool,
}

#[derive(Copy, Clone)]
struct Drop {
    x: f32,
    y: f32,
    nearness: f32,
    floor: f32,
    falls: bool,
}

struct Rest {
    at: (f32, f32),
    size: usize,
    left: f32,
}

struct Splash {
    at: (f32, f32),
    spread: f32,
    age: f32,
}

pub struct Clump {
    pub at: (f32, f32),
    pub velocity: (f32, f32),
    size: usize,
    load: i32,
    floor: f32,
    age: f32,
}

impl Clump {
    pub fn new(at: (f32, f32), velocity: (f32, f32), depth: i32) -> Self {
        let size = match depth {
            0..=2 => 2,
            3..=4 => 3,
            5..=7 => 4,
            8..=10 => 5,
            _ => 6,
        };
        let loose = |v: f32| v * (0.7 + rng::unit() * 0.6) + (rng::unit() - 0.5) * 50.0;
        Self { at, velocity: (loose(velocity.0), loose(velocity.1)), size, load: depth * CLUMP_LOAD, floor: rng::unit(), age: 0.0 }
    }
}

pub struct Falling {
    flakes: Vec<Flake>,
    drops: Vec<Drop>,
    rests: Vec<Rest>,
    splashes: Vec<Splash>,
    clumps: Vec<Clump>,
}

impl Falling {
    pub fn new(flakes: usize, drops: usize) -> Self {
        let flake = Flake { x: 0.0, y: 0.0, push: (0.0, 0.0), size: 0, phase: 0.0, floor: 0.0, falls: false };
        let drop = Drop { x: 0.0, y: 0.0, nearness: 0.0, floor: 0.0, falls: false };
        Self {
            flakes: alloc::vec![flake; flakes],
            drops: alloc::vec![drop; drops],
            rests: Vec::new(),
            splashes: Vec::new(),
            clumps: Vec::new(),
        }
    }

    pub fn is_over(&self) -> bool {
        self.rests.is_empty()
            && self.splashes.is_empty()
            && self.clumps.is_empty()
            && !self.flakes.iter().any(|flake| flake.falls)
            && !self.drops.iter().any(|drop| drop.falls)
    }

    pub fn toss(&mut self, clump: Clump) {
        if self.clumps.len() < MOST_CLUMPS {
            self.clumps.push(clump);
        }
    }

    pub fn snow(&mut self, dt: f32, share: f32, air: &Air, catch: Catch) {
        let wanted = (share.clamp(0.0, 1.0) * self.flakes.len() as f32) as usize;
        for (i, flake) in self.flakes.iter_mut().enumerate() {
            if !flake.falls {
                if i < wanted {
                    let size = (rng::next() % 5) as usize;
                    let y = -10.0 - rng::unit() * air.size.1 * 0.8;
                    let floor = air.floor(size as f32 / 4.0);
                    *flake = Flake { x: air.anywhere(), y, push: (0.0, 0.0), size, phase: rng::unit(), floor, falls: true };
                }
                continue;
            }
            let pace = 0.42 + size_share(flake.size) * 0.58;
            let (dx, dy) = (flake.x - air.cursor.0, flake.y - air.cursor.1);
            if air.swirl != (0.0, 0.0) && dx.abs() < SWIRL_REACH && dy.abs() < SWIRL_REACH {
                let hold = (1.0 - dx.abs() / SWIRL_REACH) * (1.0 - dy.abs() / SWIRL_REACH) * SWIRL_SHARE;
                flake.push.0 += (air.swirl.0 - flake.push.0) * hold;
                flake.push.1 += (air.swirl.1 - flake.push.1) * hold;
            }
            let calm = 1.0 - (2.2 * dt).min(1.0);
            flake.push = (flake.push.0 * calm, flake.push.1 * calm);
            let sway = easing::wave(air.time * (0.22 + flake.phase * 0.16) + flake.phase) * 24.0;
            let from = flake.y;
            flake.x = air.wrapped(flake.x + ((air.wind * 130.0 + sway) * pace + flake.push.0) * dt);
            flake.y += (104.0 * pace + flake.push.1) * dt;
            let landed = if flake.y >= flake.floor {
                Some(flake.floor)
            } else if flake.size >= NEAR_FLAKE && flake.y > from {
                let passes_bar = flake.phase < PASSING_THE_BAR;
                catch(Fall { x: flake.x, span: (from, flake.y), load: FLAKE_LOAD, passes_bar }).map(|_| f32::MAX)
            } else {
                None
            };
            if let Some(floor) = landed {
                if floor < f32::MAX && self.rests.len() < MOST_RESTS {
                    self.rests.push(Rest { at: (flake.x, floor), size: flake.size, left: REST_SECONDS });
                }
                flake.falls = i < wanted;
                flake.x = air.anywhere();
                flake.y = -10.0 - rng::unit() * 60.0;
                flake.push = (0.0, 0.0);
            }
        }
    }

    pub fn rain(&mut self, dt: f32, share: f32, air: &Air, catch: Catch) {
        let wanted = (share.clamp(0.0, 1.0) * self.drops.len() as f32) as usize;
        for (i, drop) in self.drops.iter_mut().enumerate() {
            if !drop.falls {
                if i < wanted {
                    let nearness = rng::unit();
                    let y = -20.0 - rng::unit() * air.size.1;
                    *drop = Drop { x: air.anywhere(), y, nearness, floor: air.floor(nearness), falls: true };
                }
                continue;
            }
            let speed = fall_speed(drop.nearness);
            let from = drop.y;
            drop.y += speed * dt;
            drop.x = air.wrapped(drop.x + speed * lean(air.wind) * dt);
            let landed = if drop.y >= drop.floor {
                Some(drop.floor)
            } else if drop.nearness >= NEAR_DROP {
                let passes_bar = easing::fraction(drop.nearness * 7.0) < PASSING_THE_BAR;
                catch(Fall { x: drop.x, span: (from, drop.y), load: DROP_LOAD, passes_bar })
            } else {
                None
            };
            if let Some(floor) = landed {
                if self.splashes.len() < MOST_SPLASHES {
                    self.splashes.push(Splash { at: (drop.x, floor), spread: 4.0 + drop.nearness * 6.0, age: 0.0 });
                }
                drop.falls = i < wanted;
                drop.x = air.anywhere();
                drop.y = -20.0 - rng::unit() * 120.0;
            }
        }
    }

    pub fn tumble(&mut self, dt: f32, air: &Air, catch: Catch) {
        let Self { clumps, rests, splashes, .. } = self;
        clumps.retain_mut(|clump| {
            clump.age += dt;
            clump.velocity.1 += GRAVITY * dt;
            let from = clump.at.1;
            clump.at.0 += (clump.velocity.0 + air.wind * 60.0) * dt;
            clump.at.1 += clump.velocity.1 * dt;
            let floor = air.size.1 - HORIZON * (0.75 - 0.65 * clump.floor);
            if clump.at.1 >= floor {
                for side in [-1.0, 0.0, 1.0] {
                    if rests.len() < MOST_RESTS {
                        let at = (clump.at.0 + side * clump.size as f32 * 2.5, floor + side * side * 2.0);
                        rests.push(Rest { at, size: clump.size / 2 + (side == 0.0) as usize, left: REST_SECONDS * (0.6 + rng::unit() * 0.4) });
                    }
                }
                return false;
            }
            let fall = Fall { x: clump.at.0, span: (from, clump.at.1), load: clump.load, passes_bar: false };
            clump.age <= BREAKING_FREE || catch(fall).is_none()
        });
        rests.retain_mut(|rest| {
            rest.left -= dt;
            rest.left > 0.0
        });
        splashes.retain_mut(|splash| {
            splash.age += dt;
            splash.age < SPLASH_SECONDS
        });
    }

    pub fn draw<'a>(&self, veil: &mut Veil<'a>, flock: &Flock, wind: f32) {
        for drop in self.drops.iter().filter(|drop| drop.falls && drop.y > 0.0) {
            let rows = 13 + (drop.nearness * 17.0) as i32;
            let alpha = (76.0 + drop.nearness * 110.0) as u8;
            veil.streak((drop.x, drop.y), lean(wind), rows, DROP.with_alpha(alpha));
        }
        for splash in &self.splashes {
            let t = splash.age / SPLASH_SECONDS;
            let hop = t * (1.0 - t) * 4.0 * splash.spread * 0.7;
            let tint = DROP.with_alpha(((1.0 - t) * 210.0) as u8);
            for side in [-1.0, 1.0] {
                flock.draw(veil, (splash.at.0 + side * (1.0 + splash.spread * t), splash.at.1 - hop), 0, tint);
            }
        }
        for rest in &self.rests {
            let alpha = (rest.left / REST_SECONDS * 2.0).min(1.0) * brightness(rest.size);
            flock.draw(veil, rest.at, rest.size, FLAKE.with_alpha(alpha as u8));
        }
        for flake in self.flakes.iter().filter(|flake| flake.falls && flake.y > -8.0) {
            flock.draw(veil, (flake.x, flake.y), flake.size, FLAKE.with_alpha(brightness(flake.size) as u8));
        }
        veil.behind(&[]);
        for clump in &self.clumps {
            flock.draw(veil, clump.at, clump.size, FLAKE.with_alpha(250));
        }
    }
}

fn size_share(size: usize) -> f32 {
    size as f32 * 0.25
}

fn brightness(size: usize) -> f32 {
    150.0 + size_share(size).min(1.0) * 100.0
}

fn fall_speed(nearness: f32) -> f32 {
    760.0 + nearness * 520.0
}

fn lean(wind: f32) -> f32 {
    wind * 0.34
}

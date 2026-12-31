use crate::anim::Spring;
use crate::gfx::{shapes, Color, Rect, Surface};
use crate::input::Key;
use crate::sound;

use super::{App, AppInput};

const TRAIL_LEN: usize = 22;
const GRAVITY: f32 = 1800.0;
const MOON_GRAVITY: f32 = 600.0;
const HEAVY_FACTOR: f32 = 2.0;
const RADIUS: f32 = 24.0;
const HALO: f32 = 1.18;
const WALL_DAMPING: f32 = 0.88;
const FLOOR_DAMPING: f32 = 0.84;
const SUPERBALL_DAMPING: f32 = 0.985;
const ARROW_PUSH: f32 = 180.0;
const MAX_SIDE_SPEED: f32 = 900.0;
const SLAM_SPEED: f32 = 1100.0;
const SLOW_TEMPO: f32 = 0.3;
const HOMING_GAIN: f32 = 3.0;
const QUAKE_SIDE: f32 = 420.0;
const QUAKE_LIFT: f32 = 380.0;
const UNDERWATER_DRAG: f32 = 2.6;
const LOB_LIFT: f32 = 820.0;
const LOB_GAIN: f32 = 1.2;
const MAGNET_PULL: f32 = 14.0;
const WHEEL_LIFT: f32 = 240.0;
const JELLY_SQUASH: f32 = 26.0;
const JELLY_PULSE: f32 = -5.0;
const LOUDEST_HIT: f32 = 1300.0;
const BARS: f32 = 11.0;
const LOWEST_BAR: i32 = 4;
const WALL_BARS: (i32, i32) = (2, 3);

pub struct BallApp {
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    squash: Spring,
    pulse: Spring,
    gravity: Spring,
    tempo: Spring,
    slow: bool,
    superball: bool,
    wrap: bool,
    underwater: bool,
    magnet: bool,
    moon: bool,
    weightless: bool,
    inverted: bool,
    heavy: bool,
    open_top: bool,
    paused: bool,
    trail_hidden: bool,
    shadow_hidden: bool,
    trail: [(f32, f32); TRAIL_LEN],
    trail_idx: usize,
}

impl BallApp {
    pub fn new(width: usize, height: usize) -> Self {
        let w = width as f32;
        let start = (w * 0.5, RADIUS + 8.0);
        Self {
            width: w,
            height: height as f32,
            x: start.0,
            y: start.1,
            vx: 220.0,
            vy: 0.0,
            squash: Spring::new(0.0, 220.0, 14.0),
            pulse: Spring::new(1.0, 120.0, 12.0),
            gravity: Spring::new(GRAVITY, 60.0, 15.5),
            tempo: Spring::new(1.0, 80.0, 18.0),
            slow: false,
            superball: false,
            wrap: false,
            underwater: false,
            magnet: false,
            moon: false,
            weightless: false,
            inverted: false,
            heavy: false,
            open_top: false,
            paused: false,
            trail_hidden: false,
            shadow_hidden: false,
            trail: [start; TRAIL_LEN],
            trail_idx: 0,
        }
    }

    fn radii(&self) -> (i32, i32) {
        let stretch = self.squash.current.clamp(-18.0, 18.0) * 0.012;
        let pulse = self.pulse.current.clamp(0.7, 1.4);
        ((RADIUS * (1.0 - stretch) * pulse) as i32, (RADIUS * (1.0 + stretch) * pulse) as i32)
    }

    fn ink(&self) -> Rect {
        let spot = |x: f32, y: f32| Rect::from_size(x as i32, y as i32, 1, 1);
        let mut r = spot(self.x, self.y);
        if !self.trail_hidden {
            r = self.trail.iter().fold(r, |all, (x, y)| all.union(&spot(*x, *y)));
        }
        let (rx, ry) = self.radii();
        let pad = (rx.max(ry).max(RADIUS as i32) as f32 * HALO) as i32 + 3;
        let r = r.expand(pad);
        let shadow_half = (RADIUS * 1.3) as i32 + 4;
        let floor = Rect::new(
            self.x as i32 - shadow_half,
            self.height as i32 - (RADIUS as i32),
            self.x as i32 + shadow_half,
            self.height as i32,
        );
        r.union(&floor)
    }

    fn reset(&mut self) {
        self.x = self.width * 0.5;
        self.y = RADIUS + 8.0;
        self.vx = 220.0;
        self.vy = 0.0;
        self.moon = false;
        self.weightless = false;
        self.inverted = false;
        self.heavy = false;
        self.open_top = false;
        self.slow = false;
        self.superball = false;
        self.wrap = false;
        self.underwater = false;
        self.magnet = false;
        self.trail_hidden = false;
        self.shadow_hidden = false;
        self.tempo.set_target(1.0);
        self.paused = false;
        self.gravity.set_target(GRAVITY);
        self.trail = [(self.x, self.y); TRAIL_LEN];
    }

    fn fit(&mut self, width: usize, height: usize) {
        self.width = width as f32;
        self.height = height as f32;
        let far = ((self.width - RADIUS).max(RADIUS), (self.height - RADIUS).max(RADIUS));
        self.x = self.x.clamp(RADIUS, far.0);
        self.y = self.y.clamp(RADIUS, far.1);
        for (tx, ty) in self.trail.iter_mut() {
            *tx = tx.clamp(RADIUS, far.0);
            *ty = ty.clamp(RADIUS, far.1);
        }
    }

    fn strike_floor(&self) {
        let bar = LOWEST_BAR + (self.x / self.width * BARS) as i32;
        sound::strike(bar, 0.12 + self.vy.abs() / LOUDEST_HIT);
    }

    fn strike_wall(&self, bar: i32) {
        sound::strike(bar, self.vx.abs() / LOUDEST_HIT);
    }

    fn damping(&self, base: f32) -> f32 {
        if self.superball { SUPERBALL_DAMPING } else { base }
    }

    fn retarget_gravity(&mut self) {
        let target = match (self.weightless, self.moon) {
            (true, _) => 0.0,
            (false, true) => MOON_GRAVITY,
            (false, false) => GRAVITY,
        };
        let target = if self.heavy { target * HEAVY_FACTOR } else { target };
        self.gravity.set_target(if self.inverted { -target } else { target });
    }
}

impl App for BallApp {
    fn title(&self) -> &'static str {
        "Ball"
    }

    fn painted(&mut self) -> Option<Rect> {
        Some(self.ink())
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.fit(width, height);
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        if input.keys.pressed(Key::Char('r')) {
            self.reset();
        }

        if input.keys.pressed(Key::Char('t')) {
            self.trail_hidden = !self.trail_hidden;
        }

        if input.keys.pressed(Key::Char('h')) {
            self.shadow_hidden = !self.shadow_hidden;
        }

        if input.keys.pressed(Key::Char('p')) {
            self.paused = !self.paused;
        }
        if self.paused {
            return;
        }

        if input.keys.pressed(Key::Char('s')) {
            self.slow = !self.slow;
            self.tempo.set_target(if self.slow { SLOW_TEMPO } else { 1.0 });
            self.pulse.nudge(3.0);
        }
        self.tempo.step(dt);
        let dt = dt * self.tempo.current.max(0.05);

        if input.clicked {
            let dx = input.cursor.0 - self.x;
            let dy = input.cursor.1 - self.y;
            let len_sq = dx * dx + dy * dy;
            if len_sq < (RADIUS * 2.2) * (RADIUS * 2.2) {
                let scale = if len_sq > 4.0 { 1.0 / RADIUS } else { 0.0 };
                self.vx = -dx * scale * 620.0;
                self.vy = -dy * scale * 620.0 - 260.0;
                self.squash.nudge(-15.0);
                self.pulse.nudge(-3.0);
            }
        }

        if input.wheel != 0 {
            self.vy -= input.wheel as f32 * WHEEL_LIFT;
            self.squash.nudge(-3.0);
        }

        if input.keys.pressed(Key::Down) {
            self.vy = self.vy.max(0.0) + SLAM_SPEED;
            self.squash.nudge(10.0);
        }

        if input.keys.pressed(Key::Space) || input.keys.pressed(Key::Up) {
            self.vy = -640.0;
            self.vx += crate::rng::sign() * 80.0;
            self.squash.nudge(-10.0);
            self.pulse.nudge(-2.0);
        }

        let push = input.keys.pressed(Key::Right) as i32 - input.keys.pressed(Key::Left) as i32;
        if push != 0 {
            self.vx = (self.vx + push as f32 * ARROW_PUSH).clamp(-MAX_SIDE_SPEED, MAX_SIDE_SPEED);
            self.squash.nudge(-4.0);
        }

        if input.keys.pressed(Key::Char('m')) {
            self.vx = ((input.cursor.0 - self.x) * HOMING_GAIN).clamp(-MAX_SIDE_SPEED, MAX_SIDE_SPEED);
            self.vy = ((input.cursor.1 - self.y) * HOMING_GAIN).clamp(-MAX_SIDE_SPEED, MAX_SIDE_SPEED);
            self.squash.nudge(-8.0);
            self.pulse.nudge(-2.0);
        }

        if input.keys.pressed(Key::Char('k')) {
            self.vx = ((self.x - input.cursor.0) * HOMING_GAIN).clamp(-MAX_SIDE_SPEED, MAX_SIDE_SPEED);
            self.vy = ((self.y - input.cursor.1) * HOMING_GAIN).clamp(-MAX_SIDE_SPEED, MAX_SIDE_SPEED);
            self.squash.nudge(10.0);
            self.pulse.nudge(-2.0);
        }

        if input.keys.pressed(Key::Char('l')) {
            self.vx = ((input.cursor.0 - self.x) * LOB_GAIN).clamp(-MAX_SIDE_SPEED, MAX_SIDE_SPEED);
            self.vy = -LOB_LIFT;
            self.squash.nudge(-10.0);
            self.pulse.nudge(-2.0);
        }

        if input.keys.pressed(Key::Char('n')) {
            let toward = if self.x < self.width * 0.5 { -1.0 } else { 1.0 };
            self.vx = toward * MAX_SIDE_SPEED;
            self.squash.nudge(-8.0);
            self.pulse.nudge(-2.0);
        }

        if input.keys.pressed(Key::Char('v')) {
            self.x = input.cursor.0.clamp(RADIUS, self.width - RADIUS);
            self.y = input.cursor.1.clamp(RADIUS, self.height - RADIUS);
            self.vx = 0.0;
            self.vy = 0.0;
            self.trail = [(self.x, self.y); TRAIL_LEN];
            self.squash.nudge(-6.0);
            self.pulse.nudge(2.0);
        }

        if input.keys.pressed(Key::Char('e')) {
            let span_x = (self.width - RADIUS * 2.0).max(0.0);
            let span_y = (self.height - RADIUS * 2.0).max(0.0);
            self.x = RADIUS + crate::rng::unit() * span_x;
            self.y = RADIUS + crate::rng::unit() * span_y;
            self.vx = 0.0;
            self.vy = 0.0;
            self.trail = [(self.x, self.y); TRAIL_LEN];
            self.squash.nudge(-8.0);
            self.pulse.nudge(4.0);
        }

        if input.keys.pressed(Key::Char('j')) {
            self.squash.nudge(JELLY_SQUASH);
            self.pulse.nudge(JELLY_PULSE);
        }

        if input.keys.pressed(Key::Char('q')) {
            self.vx = (self.vx + crate::rng::sign() * QUAKE_SIDE).clamp(-MAX_SIDE_SPEED, MAX_SIDE_SPEED);
            self.vy -= QUAKE_LIFT;
            self.squash.nudge(-12.0);
            self.pulse.nudge(-3.0);
        }

        if input.keys.pressed(Key::Char('x')) {
            self.vx = 0.0;
            self.vy = 0.0;
            self.squash.nudge(6.0);
            self.pulse.nudge(-2.0);
        }

        if input.keys.pressed(Key::Char('c')) {
            self.x = self.width * 0.5;
            self.squash.nudge(-6.0);
            self.pulse.nudge(2.0);
        }

        if input.keys.pressed(Key::Char('f')) {
            self.vx = -self.vx;
            self.squash.nudge(8.0);
            self.pulse.nudge(-2.0);
        }

        if input.keys.pressed(Key::Char('d')) {
            self.y = RADIUS + 8.0;
            self.vy = 0.0;
            self.trail = [(self.x, self.y); TRAIL_LEN];
            self.squash.nudge(-6.0);
            self.pulse.nudge(2.0);
        }

        if input.keys.pressed(Key::Char('g')) {
            self.moon = !self.moon;
            self.retarget_gravity();
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('b')) {
            self.superball = !self.superball;
            self.squash.nudge(-8.0);
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('u')) {
            self.underwater = !self.underwater;
            self.squash.nudge(6.0);
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('a')) {
            self.magnet = !self.magnet;
            self.squash.nudge(-6.0);
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('w')) {
            self.wrap = !self.wrap;
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('y')) {
            self.heavy = !self.heavy;
            self.retarget_gravity();
            self.squash.nudge(8.0);
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('o')) {
            self.open_top = !self.open_top;
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('i')) {
            self.inverted = !self.inverted;
            self.retarget_gravity();
            self.pulse.nudge(3.0);
        }

        if input.keys.pressed(Key::Char('z')) {
            self.weightless = !self.weightless;
            self.retarget_gravity();
            self.pulse.nudge(3.0);
        }
        self.gravity.step(dt);

        if self.underwater {
            let keep = (1.0 - UNDERWATER_DRAG * dt).max(0.0);
            self.vx *= keep;
            self.vy *= keep;
        }
        if self.magnet {
            self.vx += (input.cursor.0 - self.x) * MAGNET_PULL * dt;
            self.vy += (input.cursor.1 - self.y) * MAGNET_PULL * dt;
        }
        self.vy += self.gravity.current * dt;
        self.x += self.vx * dt;
        self.y += self.vy * dt;

        if self.wrap {
            let span = self.width + RADIUS * 2.0;
            if self.x < -RADIUS {
                self.x += span;
                self.pulse.nudge(-2.0);
            } else if self.x > self.width + RADIUS {
                self.x -= span;
                self.pulse.nudge(-2.0);
            }
        } else {
            if self.x - RADIUS < 0.0 {
                self.x = RADIUS;
                self.strike_wall(WALL_BARS.0);
                self.vx = self.vx.abs() * self.damping(WALL_DAMPING);
                self.squash.nudge(8.0);
                self.pulse.nudge(-2.0);
            }
            if self.x + RADIUS > self.width {
                self.x = self.width - RADIUS;
                self.strike_wall(WALL_BARS.1);
                self.vx = -self.vx.abs() * self.damping(WALL_DAMPING);
                self.squash.nudge(8.0);
                self.pulse.nudge(-2.0);
            }
        }
        if self.y + RADIUS > self.height {
            self.y = self.height - RADIUS;
            self.strike_floor();
            if self.vy.abs() < 60.0 {
                self.vy = -460.0;
                self.vx += crate::rng::sign() * 80.0;
            } else {
                self.vy = -self.vy.abs() * self.damping(FLOOR_DAMPING);
            }
            self.squash.nudge(-12.0);
            self.pulse.nudge(-4.0);
        }
        if self.y - RADIUS < 0.0 && (!self.open_top || self.inverted) {
            self.y = RADIUS;
            self.strike_floor();
            if self.inverted && self.vy.abs() < 60.0 {
                self.vy = 460.0;
                self.vx += crate::rng::sign() * 80.0;
            } else {
                let damping = if self.inverted { self.damping(FLOOR_DAMPING) } else { 0.7 };
                self.vy = self.vy.abs() * damping;
            }
            self.squash.nudge(-6.0);
        }

        self.squash.set_target(0.0);
        self.squash.step(dt);
        self.pulse.set_target(1.0);
        self.pulse.step(dt);

        self.trail[self.trail_idx] = (self.x, self.y);
        self.trail_idx = (self.trail_idx + 1) % TRAIL_LEN;
    }

    fn draw(&self, surface: &mut Surface) {
        let accent = crate::theme::accent();
        let floor_y = self.height as i32;
        shapes::fill_rect(surface, 0, floor_y - 2, self.width as i32, 2, Color::rgba(255, 255, 255, 150));

        if !self.trail_hidden {
            for i in 0..TRAIL_LEN {
                let idx = (self.trail_idx + i) % TRAIL_LEN;
                let age = i as f32 / TRAIL_LEN as f32;
                let alpha = (age * age * 90.0) as u8;
                if alpha < 8 {
                    continue;
                }
                let (tx, ty) = self.trail[idx];
                let r = (RADIUS * (0.4 + age * 0.5)) as i32;
                shapes::fill_circle(surface, tx as i32, ty as i32, r, accent.with_alpha(alpha));
            }
        }

        if !self.shadow_hidden {
            let above = (floor_y as f32 - self.y - RADIUS).max(0.0);
            let shadow_t = (1.0 - (above / 260.0).min(1.0)).max(0.1);
            shapes::fill_ellipse(
                surface,
                self.x as i32,
                floor_y - 3,
                (RADIUS * (0.6 + shadow_t * 0.7)) as i32,
                ((RADIUS * 0.18 * (0.5 + shadow_t)) as i32).max(2),
                Color::rgba(20, 50, 90, (80.0 * shadow_t) as u8),
            );
        }

        let (rx, ry) = self.radii();
        let (cx, cy) = (self.x as i32, self.y as i32);

        shapes::fill_ellipse(surface, cx, cy, (rx as f32 * HALO) as i32, (ry as f32 * HALO) as i32, accent.with_alpha(80));
        shapes::fill_ellipse(surface, cx, cy, rx, ry, accent);
        shapes::fill_ellipse(surface, cx - rx / 3, cy - ry / 3, rx / 3, ry / 3, Color::rgba(255, 255, 255, 200));
    }
}

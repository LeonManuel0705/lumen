use alloc::vec::Vec;
use core::cell::RefCell;

use crate::anim::{easing, Spring, Tween};
use crate::controls;
use crate::gfx::stroke::{self, Dab};
use crate::gfx::{shapes, Canvas, Color, Rect, Surface};
use crate::input::Key;
use crate::outdoors::Weather;
use crate::pack::{Packer, Unpacker};
use crate::sky::Sky;
use crate::sound::{self, Bed};
use crate::{rng, theme};

use super::{App, AppInput};

const CARD_INSET: i32 = 4;
const CARD_CORNER: i32 = 12;
const DROPS: usize = 110;
const FLAKES: usize = 90;
const SPLASHES: usize = 26;
const COLUMNS: usize = 64;
const DEEPEST: f32 = 46.0;
const FLAKE_HEIGHT: f32 = 2.4;
const RAIN_SPEED: f32 = 640.0;
const RAIN_DRIFT: f32 = 260.0;
const SNOW_DRIFT: f32 = 90.0;
const SPLASH_SECONDS: f32 = 0.26;
const BOLT_SECONDS: f32 = 0.24;
const WIND_STEP: f32 = 0.22;
const GUST: f32 = 5.0;
const TRAY_WIDTH: i32 = 224;
const TRAY_HEIGHT: i32 = 38;
const TRAY_BOTTOM: i32 = 14;
const PITCH: i32 = 38;
const DOOR_GAP: i32 = 10;
const TONE_SECONDS: f32 = 0.9;
const TRAY_SPILL: i32 = 4;
const SWELL_STEPS: f32 = 64.0;
const THINNEST: f32 = 0.05;
const SPOKES: [(f32, f32); 12] = [
    (1.0, 0.0), (0.866, 0.5), (0.5, 0.866), (0.0, 1.0), (-0.5, 0.866), (-0.866, 0.5),
    (-1.0, 0.0), (-0.866, -0.5), (-0.5, -0.866), (0.0, -1.0), (0.5, -0.866), (0.866, -0.5),
];
const CLOUDS: [(f32, i32, i32); 5] = [(0.08, 34, 17), (0.3, 56, 13), (0.52, 30, 19), (0.74, 60, 14), (0.93, 38, 16)];
const STORM_CLOUD: Color = Color::rgb(104, 118, 146);
const STORM_SKY: (Color, Color) = (Color::rgb(66, 80, 112), Color::rgb(142, 158, 184));
const RAIN_LEVEL: f32 = 0.24;
const WIND_LEVEL: f32 = 0.22;
const DRIP_SHARE: f32 = 0.05;
const DRIPS: (i32, f32) = (13, 9.0);
const DIVIDER: Color = Color::rgba(20, 50, 90, 50);
const RAIN: Color = Color::rgba(222, 238, 255, 170);

const KINDS: [Weather; 4] = Weather::ALL;
const DOOR: usize = KINDS.len();
const BUTTONS: usize = KINDS.len() + 1;
const DOOR_KEY: Key = Key::Char('d');

struct Mood {
    sun: f32,
    cover: f32,
    rain: f32,
    snow: f32,
    gloom: f32,
    wind: f32,
}

impl Mood {
    fn of(weather: Weather) -> Self {
        match weather {
            Weather::Sun => Mood { sun: 1.0, cover: 0.25, rain: 0.0, snow: 0.0, gloom: 0.0, wind: 0.12 },
            Weather::Rain => Mood { sun: 0.0, cover: 1.0, rain: 0.6, snow: 0.0, gloom: 0.55, wind: 0.25 },
            Weather::Snow => Mood { sun: 0.0, cover: 0.9, rain: 0.0, snow: 1.0, gloom: 0.22, wind: 0.1 },
            Weather::Storm => Mood { sun: 0.0, cover: 1.0, rain: 1.0, snow: 0.0, gloom: 1.0, wind: 0.8 },
        }
    }
}

#[derive(Copy, Clone)]
struct Mote {
    x: f32,
    y: f32,
    pace: f32,
}

#[derive(Copy, Clone)]
struct Splash {
    x: f32,
    y: f32,
    age: f32,
}

#[derive(Copy, Clone)]
struct Column {
    soil: i32,
    snow: i32,
    floor: i32,
}

struct TrayArt {
    pixels: Surface,
    look: Option<(usize, bool, Color, [i32; BUTTONS])>,
}

struct Bolt {
    points: Vec<(f32, f32)>,
    age: f32,
}

pub struct WeatherApp {
    width: f32,
    height: f32,
    kind: usize,
    sun: Spring,
    cover: Spring,
    rain: Spring,
    snow: Spring,
    gloom: Spring,
    wind: Spring,
    drops: [Mote; DROPS],
    flakes: [Mote; FLAKES],
    splashes: [Splash; SPLASHES],
    next_splash: usize,
    depth: [f32; COLUMNS],
    snowed_in: bool,
    skyline: Vec<Column>,
    tray_art: RefCell<TrayArt>,
    drift: f32,
    time: f32,
    bolt: Option<Bolt>,
    flash: f32,
    until_bolt: f32,
    buttons: [Spring; BUTTONS],
    door_is_held: bool,
    sky: Sky,
    tone: (Color, Color),
    old_tone: (Color, Color),
    toning: Tween,
}

fn scattered(slowest: f32) -> Mote {
    Mote { x: rng::unit(), y: rng::unit() - 1.0, pace: slowest + rng::unit() * (1.0 - slowest) }
}

fn tone_of(sky: Sky) -> (Color, Color) {
    let look = sky.palette();
    (look.top, Color::lerp(look.mid, look.bottom, 120))
}

fn blend(a: (Color, Color), b: (Color, Color), t: f32) -> (Color, Color) {
    let t = (t.clamp(0.0, 1.0) * 255.0) as u8;
    (Color::lerp(a.0, b.0, t), Color::lerp(a.1, b.1, t))
}

impl WeatherApp {
    pub fn new(width: usize, height: usize) -> Self {
        const HOVER: Spring = Spring::new(0.0, 420.0, 22.0);
        let slow = |v: f32| Spring::new(v, 26.0, 9.0);
        let mood = Mood::of(Weather::Sun);
        let sky = theme::current_sky();
        let mut toning = Tween::new(TONE_SECONDS, 0.0);
        toning.finish();
        let tray_pixels = Surface::new((TRAY_WIDTH + TRAY_SPILL * 2) as usize, (TRAY_HEIGHT + TRAY_SPILL * 2) as usize);
        let mut app = Self {
            width: width as f32,
            height: height as f32,
            kind: 0,
            sun: Spring::new(0.0, 60.0, 9.5),
            cover: slow(0.0),
            rain: slow(0.0),
            snow: slow(0.0),
            gloom: slow(0.0),
            wind: Spring::new(mood.wind, 14.0, 4.0),
            drops: core::array::from_fn(|_| scattered(0.75)),
            flakes: core::array::from_fn(|_| scattered(0.45)),
            splashes: [Splash { x: 0.0, y: 0.0, age: SPLASH_SECONDS }; SPLASHES],
            next_splash: 0,
            depth: [0.0; COLUMNS],
            snowed_in: false,
            skyline: Vec::new(),
            tray_art: RefCell::new(TrayArt { pixels: tray_pixels, look: None }),
            drift: 0.0,
            time: 0.0,
            bolt: None,
            flash: 0.0,
            until_bolt: 1.2,
            buttons: [HOVER; BUTTONS],
            door_is_held: false,
            sky,
            tone: tone_of(sky),
            old_tone: tone_of(sky),
            toning,
        };
        app.trace_skyline();
        app
    }

    fn trace_skyline(&mut self) {
        let card = self.card();
        let mut skyline = core::mem::take(&mut self.skyline);
        skyline.clear();
        skyline.extend((card.x0..card.x1).map(|x| {
            let share = (x as f32 + 0.5) / self.width;
            let hill = self.height - self.hill(share);
            let depth = if self.snowed_in { self.depth_at(share) } else { 0.0 };
            let soil = hill as i32;
            let snow = if depth >= 0.5 { (hill - depth) as i32 } else { soil };
            let floor = card.y1 - shapes::corner_inset(x - card.x0, card.x1 - card.x0, CARD_CORNER);
            Column { soil: if snow < soil { soil + 2 } else { soil }, snow, floor }
        }));
        self.skyline = skyline;
    }

    fn card(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32).expand(-CARD_INSET)
    }

    fn tray(&self) -> Rect {
        let x = (self.width as i32 - TRAY_WIDTH) / 2;
        Rect::from_size(x, self.height as i32 - TRAY_HEIGHT - TRAY_BOTTOM, TRAY_WIDTH, TRAY_HEIGHT)
    }

    fn button_at(&self, i: usize) -> (i32, i32) {
        let tray = self.tray();
        let gap = if i == DOOR { DOOR_GAP } else { 0 };
        (tray.x0 + 31 + i as i32 * PITCH + gap, (tray.y0 + tray.y1) / 2)
    }

    fn button_under(&self, (px, py): (f32, f32)) -> Option<usize> {
        let tray = self.tray();
        if py < tray.y0 as f32 || py >= tray.y1 as f32 {
            return None;
        }
        (0..BUTTONS).find(|i| (px - self.button_at(*i).0 as f32).abs() < PITCH as f32 * 0.5)
    }

    fn hill(&self, share: f32) -> f32 {
        let swell = easing::wave(share * 0.9 + 0.1) * 11.0 + easing::wave(share * 2.3 + 0.6) * 4.0;
        self.height * 0.2 + swell
    }

    fn column(share: f32) -> usize {
        ((share * COLUMNS as f32) as usize).min(COLUMNS - 1)
    }

    fn depth_at(&self, share: f32) -> f32 {
        let at = (share * COLUMNS as f32 - 0.5).clamp(0.0, COLUMNS as f32 - 1.0);
        let left = at as usize;
        let right = (left + 1).min(COLUMNS - 1);
        easing::lerp(self.depth[left], self.depth[right], at - left as f32)
    }

    fn ground(&self, share: f32) -> f32 {
        self.height - self.hill(share) - self.depth_at(share)
    }

    fn choose(&mut self, kind: usize) {
        self.kind = kind;
        self.buttons[kind].nudge(-12.0);
        self.until_bolt = 0.9;
        self.wind.set_target(Mood::of(KINDS[kind]).wind);
        if theme::weather().is_some() {
            theme::set_weather(Some(KINDS[kind]));
        }
    }

    fn open_door(&mut self) {
        let outside = theme::weather().is_none();
        theme::set_weather(outside.then_some(KINDS[self.kind]));
        self.buttons[DOOR].nudge(-12.0);
        sound::sweep(if outside { 5 } else { 9 }, if outside { 9 } else { 5 });
    }

    fn strike(&mut self, x: f32) {
        let share = (x / self.width).clamp(0.02, 0.98);
        let end = self.ground(share);
        let steps = 9;
        let mut points = Vec::with_capacity(steps + 1);
        let start = x + (rng::unit() - 0.5) * self.width * 0.2;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let loose = if i == 0 || i == steps { 0.0 } else { 34.0 };
            points.push((easing::lerp(start, x, t) + (rng::unit() - 0.5) * loose, easing::lerp(48.0, end, t)));
        }
        self.bolt = Some(Bolt { points, age: 0.0 });
        sound::thunder(1.0);
        self.flash = 1.0;
        self.until_bolt = 1.6 + rng::unit() * 3.4;
    }

    fn splash(&mut self, x: f32, y: f32) {
        self.splashes[self.next_splash] = Splash { x, y, age: 0.0 };
        self.next_splash = (self.next_splash + 1) % SPLASHES;
    }

    fn handle_input(&mut self, input: &AppInput<'_>) {
        let pressed = |key| input.keys.pressed(key);
        if input.clicked {
            match self.button_under(input.cursor) {
                Some(DOOR) => self.open_door(),
                Some(kind) => self.choose(kind),
                None => {
                    self.wind.nudge(if input.cursor.0 < self.width * 0.5 { -GUST } else { GUST });
                    if KINDS[self.kind] == Weather::Storm {
                        self.strike(input.cursor.0);
                    }
                }
            }
        }
        self.door_is_held &= input.focused;
        for event in input.keys.iter().filter(|event| event.key == DOOR_KEY) {
            if event.pressed && !self.door_is_held {
                self.open_door();
            }
            self.door_is_held = event.pressed;
        }
        if pressed(Key::Space) {
            self.choose((self.kind + 1) % KINDS.len());
        }
        let blow = input.wheel + pressed(Key::Right) as i32 - pressed(Key::Left) as i32;
        if blow != 0 {
            self.wind.set_target((self.wind.target + blow as f32 * WIND_STEP).clamp(-1.5, 1.5));
        }
    }

    fn advance_mood(&mut self, dt: f32) {
        let mood = Mood::of(KINDS[self.kind]);
        let pairs = [
            (&mut self.sun, mood.sun),
            (&mut self.cover, mood.cover),
            (&mut self.rain, mood.rain),
            (&mut self.snow, mood.snow),
            (&mut self.gloom, mood.gloom),
        ];
        for (spring, goal) in pairs {
            spring.set_target(goal);
            spring.step(dt);
        }
        self.wind.step(dt);
        self.drift += self.wind.current * dt * 0.05;
        sound::hum(Bed::Rain, self.rain.current.max(0.0) * RAIN_LEVEL);
        sound::hum(Bed::Wind, self.wind.current.abs().min(1.6) * WIND_LEVEL);
        self.time += dt;

        if self.sky != theme::current_sky() {
            self.old_tone = self.tone;
            self.sky = theme::current_sky();
            self.toning.restart();
        }
        self.toning.step(dt);
        self.tone = blend(self.old_tone, tone_of(self.sky), self.toning.t());
    }

    fn advance_rain(&mut self, dt: f32) {
        let falling = (self.rain.current.clamp(0.0, 1.0) * DROPS as f32) as usize;
        let slant = self.wind.current * RAIN_DRIFT;
        for i in 0..DROPS {
            let mut drop = self.drops[i];
            if i >= falling && drop.y < 0.0 {
                continue;
            }
            drop.x = easing::fraction(drop.x + slant * dt / self.width);
            drop.y += RAIN_SPEED * drop.pace * dt / self.height;
            let ground = self.ground(drop.x);
            if drop.y * self.height >= ground {
                self.splash(drop.x * self.width, ground);
                if rng::unit() < DRIP_SHARE {
                    sound::drip(DRIPS.0 + (rng::unit() * DRIPS.1) as i32, 0.4 + rng::unit() * 0.6);
                }
                let column = Self::column(drop.x);
                self.depth[column] = (self.depth[column] - 0.5).max(0.0);
                drop = Mote { y: -0.05 - rng::unit() * 0.4, ..scattered(0.75) };
            }
            self.drops[i] = drop;
        }
        for splash in self.splashes.iter_mut() {
            splash.age += dt;
        }
    }

    fn advance_snow(&mut self, dt: f32) {
        let falling = (self.snow.current.clamp(0.0, 1.0) * FLAKES as f32) as usize;
        for i in 0..FLAKES {
            let mut flake = self.flakes[i];
            if i >= falling && flake.y < 0.0 {
                continue;
            }
            let sway = easing::wave(self.time * 0.32 + flake.pace * 7.0) * 16.0;
            flake.x = easing::fraction(flake.x + (self.wind.current * SNOW_DRIFT + sway) * dt / self.width);
            flake.y += 96.0 * flake.pace * dt / self.height;
            if flake.y * self.height >= self.ground(flake.x) {
                let column = Self::column(flake.x);
                self.depth[column] = (self.depth[column] + FLAKE_HEIGHT).min(DEEPEST);
                flake = Mote { y: -0.05 - rng::unit() * 0.3, ..scattered(0.45) };
            }
            self.flakes[i] = flake;
        }

        let melt = 1.0 - dt * (0.02 + 0.22 * self.sun.current.max(0.0));
        let before = self.depth;
        for i in 0..COLUMNS {
            let around = (before[i.saturating_sub(1)] + before[(i + 1).min(COLUMNS - 1)]) * 0.5;
            let depth = (before[i] + (around - before[i]) * (6.0 * dt).min(0.5)) * melt;
            self.depth[i] = if depth < THINNEST { 0.0 } else { depth };
        }
        let was_snowed_in = self.snowed_in;
        self.snowed_in = self.depth.iter().any(|depth| *depth > 0.0);
        if self.snowed_in || was_snowed_in {
            self.trace_skyline();
        }
    }

    fn advance_storm(&mut self, dt: f32) {
        self.flash = (self.flash - dt * 4.2).max(0.0);
        if let Some(bolt) = self.bolt.as_mut() {
            bolt.age += dt;
        }
        if self.bolt.as_ref().is_some_and(|b| b.age > BOLT_SECONDS) {
            self.bolt = None;
        }
        if KINDS[self.kind] == Weather::Storm {
            self.until_bolt -= dt;
            if self.until_bolt <= 0.0 {
                self.strike(self.width * (0.1 + rng::unit() * 0.8));
            }
        }
    }

    fn draw_sun(&self, surface: &mut Surface) {
        let rise = self.sun.current;
        if rise < 0.02 {
            return;
        }
        let x = self.width * 0.74;
        let y = easing::lerp(self.height + 60.0, self.height * 0.3, rise);
        let (cx, cy) = (x as i32, y as i32);
        if self.sky == Sky::Night {
            shapes::radial_glow(surface, cx, cy, 74, Color::rgba(190, 210, 255, 120), 0);
            shapes::fill_circle(surface, cx, cy, 24, Color::rgb(238, 242, 255));
            shapes::fill_circle(surface, cx - 8, cy - 5, 5, Color::rgba(176, 190, 228, 130));
            shapes::fill_circle(surface, cx + 7, cy + 6, 6, Color::rgba(176, 190, 228, 130));
            return;
        }
        shapes::radial_glow(surface, cx, cy, 92, Color::LUMEN_GLOW.with_alpha(170), 0);
        for (i, (dx, dy)) in SPOKES.iter().enumerate() {
            let breath = easing::wave(self.time * 0.4 + i as f32 / 6.0);
            let (near, far) = (36.0, 45.0 + 5.0 * breath);
            let from = Dab::new(x + dx * near, y + dy * near, 2.2);
            let to = Dab::new(x + dx * far, y + dy * far, 1.6);
            stroke::segment(surface, from, to, Color::LUMEN_ACCENT, |s, px, py, c| s.blend_pixel(px, py, c));
        }
        shapes::fill_circle(surface, cx, cy, 27, Color::LUMEN_ACCENT);
        shapes::fill_circle(surface, cx, cy, 20, Color::LUMEN_GLOW);
    }

    fn draw_clouds(&self, surface: &mut Surface) {
        let cover = self.cover.current.clamp(0.0, 1.1);
        let gloom = (self.gloom.current.clamp(0.0, 1.0) * 200.0) as u8;
        let span = self.width + 160.0;
        for (i, (share, y, scale)) in CLOUDS.iter().enumerate() {
            let shown = (cover * CLOUDS.len() as f32 - (i * 2 % CLOUDS.len()) as f32).clamp(0.0, 1.0);
            if shown <= 0.02 {
                continue;
            }
            let x = easing::fraction(share + self.drift * (0.7 + 0.12 * i as f32)) * span - 80.0;
            let bob = easing::wave(self.time * 0.11 + share) * 3.0;
            let y = *y as f32 - (1.0 - shown) * 70.0 + bob;
            let tint = Color::lerp(Color::WHITE, STORM_CLOUD, gloom).with_alpha((shown * 225.0) as u8);
            shapes::cloud(surface, x as i32, y as i32, *scale, tint);
        }
    }

    fn draw_ground(&self, surface: &mut Surface) {
        let card = self.card();
        let soil = Color::lerp(Color::lerp(self.tone.1, Color::WHITE, 90), STORM_SKY.0, (self.gloom.current.clamp(0.0, 1.0) * 90.0) as u8);
        let snow = Color::rgb(250, 253, 255);
        let clip = surface.clip();
        let highest = self.skyline.iter().map(|c| c.snow).min().unwrap_or(card.y1);
        for y in highest.max(clip.y0)..card.y1.min(clip.y1) {
            let layer = |c: &Column| (y < c.floor && y >= c.snow) as u8 + (y < c.floor && y >= c.soil) as u8;
            let mut x = card.x0;
            for run in self.skyline.chunk_by(|a, b| layer(a) == layer(b)) {
                match layer(&run[0]) {
                    1 => surface.fill_row(x as usize, y as usize, run.len(), snow),
                    2 => surface.fill_row(x as usize, y as usize, run.len(), soil),
                    _ => {}
                }
                x += run.len() as i32;
            }
        }
    }

    fn draw_falling(&self, surface: &mut Surface) {
        let slant = self.wind.current * RAIN_DRIFT / RAIN_SPEED;
        for drop in self.drops.iter().filter(|d| d.y > 0.0) {
            let (x, y) = (drop.x * self.width, drop.y * self.height);
            let length = 13.0 * drop.pace;
            shapes::draw_line(surface, x as i32, y as i32, (x - slant * length) as i32, (y - length) as i32, RAIN);
        }
        for splash in self.splashes.iter().filter(|s| s.age < SPLASH_SECONDS) {
            let t = splash.age / SPLASH_SECONDS;
            let spread = 2.0 + 6.0 * t;
            let hop = 5.0 * t * (1.0 - t) * 4.0;
            let tint = Color::WHITE.with_alpha(((1.0 - t) * 200.0) as u8);
            for side in [-1.0, 1.0] {
                shapes::fill_rect(surface, (splash.x + side * spread) as i32, (splash.y - hop) as i32, 2, 2, tint);
            }
        }
        for flake in self.flakes.iter().filter(|f| f.y > 0.0) {
            let r = 1 + (flake.pace * 3.0) as i32 / 2;
            shapes::fill_circle(surface, (flake.x * self.width) as i32, (flake.y * self.height) as i32, r, Color::WHITE.with_alpha(235));
        }
    }

    fn draw_bolt(&self, surface: &mut Surface) {
        let Some(bolt) = self.bolt.as_ref() else { return };
        let left = 1.0 - bolt.age / BOLT_SECONDS;
        for (width, tint) in [(6.0, Color::rgba(206, 222, 255, 90)), (2.0, Color::WHITE)] {
            let tint = tint.fade((left.clamp(0.0, 1.0) * 255.0) as u8);
            for pair in bolt.points.windows(2) {
                let from = Dab::new(pair[0].0, pair[0].1, width);
                let to = Dab::new(pair[1].0, pair[1].1, width * 0.85);
                stroke::segment(surface, from, to, tint, |s, x, y, c| s.blend_pixel(x, y, c));
            }
        }
    }

    fn draw_buttons(&self, surface: &mut Surface) {
        let mut art = self.tray_art.borrow_mut();
        let swells = core::array::from_fn(|i| (self.buttons[i].current.clamp(-0.8, 1.5) * SWELL_STEPS) as i32);
        let look = Some((self.kind, theme::weather().is_some(), theme::accent(), swells));
        let tray = self.tray();
        let (left, top) = (tray.x0 - TRAY_SPILL, tray.y0 - TRAY_SPILL);
        if art.look != look {
            art.look = look;
            let full = art.pixels.full_rect();
            art.pixels.clear_rect(full, Color::TRANSPARENT);
            self.paint_buttons(&mut art.pixels, (left, top), swells);
        }
        art.pixels.blit(surface, left, top, 255);
    }

    fn paint_buttons(&self, surface: &mut Surface, (left, top): (i32, i32), swells: [i32; BUTTONS]) {
        controls::draw_tray(surface, self.tray().translate(-left, -top));
        let (door, middle) = self.button_at(DOOR);
        let divider = door - (PITCH + DOOR_GAP) / 2;
        shapes::fill_rect(surface, divider - left, middle - 9 - top, 1, 18, DIVIDER);
        for (i, swell) in swells.iter().enumerate() {
            let (x, y) = self.button_at(i);
            let (x, y) = (x - left, y - top);
            let swell = 1.0 + 0.2 * *swell as f32 / SWELL_STEPS;
            if i == self.kind || (i == DOOR && theme::weather().is_some()) {
                shapes::fill_circle(surface, x, y, (15.0 * swell) as i32, theme::accent().with_alpha(150));
            }
            let at = |dx: f32, dy: f32| (x as f32 + dx * swell, y as f32 + dy * swell);
            let mut line = |from: (f32, f32), to: (f32, f32), r: f32| {
                let (from, to) = (at(from.0, from.1), at(to.0, to.1));
                stroke::segment(
                    surface,
                    Dab::new(from.0, from.1, r),
                    Dab::new(to.0, to.1, r),
                    Color::LUMEN_INK,
                    |s, px, py, c| s.blend_pixel(px, py, c),
                );
            };
            if i == DOOR {
                for (from, to) in [
                    ((-7.5, -5.5), (7.5, -5.5)),
                    ((7.5, -5.5), (7.5, 3.5)),
                    ((7.5, 3.5), (-7.5, 3.5)),
                    ((-7.5, 3.5), (-7.5, -5.5)),
                    ((0.0, 3.5), (0.0, 7.0)),
                    ((-3.5, 7.0), (3.5, 7.0)),
                ] {
                    line(from, to, 0.9);
                }
                continue;
            }
            match KINDS[i] {
                Weather::Sun => {
                    line((0.0, 0.0), (0.0, 0.0), 3.6);
                    for (dx, dy) in SPOKES.iter().step_by(2) {
                        line((dx * 6.6, dy * 6.6), (dx * 8.2, dy * 8.2), 0.8);
                    }
                }
                Weather::Rain => {
                    for (dx, dy) in [(-5.0, -1.0), (0.0, 1.5), (5.0, -1.0)] {
                        line((dx + 1.0, dy - 4.0), (dx - 1.0, dy + 3.0), 1.0);
                    }
                }
                Weather::Snow => {
                    for (dx, dy) in SPOKES[..6].iter().step_by(2) {
                        line((-dx * 7.0, -dy * 7.0), (dx * 7.0, dy * 7.0), 0.9);
                    }
                }
                Weather::Storm => {
                    line((2.0, -7.0), (-3.0, 1.0), 1.1);
                    line((-3.0, 1.0), (3.0, 0.0), 1.1);
                    line((3.0, 0.0), (-1.5, 7.5), 1.1);
                }
            }
        }
    }
}

impl App for WeatherApp {
    fn pack(&self, into: &mut Packer) {
        into.byte(self.kind as u8);
    }

    fn unpack(&mut self, from: &mut Unpacker) -> Option<()> {
        self.choose((from.byte()? as usize).min(KINDS.len() - 1));
        Some(())
    }

    fn title(&self) -> &'static str {
        "Wetter"
    }

    fn painted(&mut self) -> Option<Rect> {
        Some(self.card())
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width as f32;
        self.height = height as f32;
        self.trace_skyline();
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        self.handle_input(input);
        let hovered = self.button_under(input.cursor).filter(|_| input.hovering);
        for (i, button) in self.buttons.iter_mut().enumerate() {
            button.set_target(if hovered == Some(i) { 1.0 } else { 0.0 });
            button.step(dt);
        }
        self.advance_mood(dt);
        self.advance_rain(dt);
        self.advance_snow(dt);
        self.advance_storm(dt);
    }

    fn draw(&self, surface: &mut Surface) {
        let card = self.card();
        let outer = surface.clip();
        surface.set_clip(outer.intersect(&card));
        let gloom = self.gloom.current * if self.sky == Sky::Night { 0.35 } else { 0.85 };
        let (top, bottom) = blend(self.tone, STORM_SKY, gloom);
        let (w, h) = (card.x1 - card.x0, card.y1 - card.y0);
        shapes::fill_rounded_rect_vgrad(surface, card.x0, card.y0, w, h, CARD_CORNER, top, bottom);
        self.draw_sun(surface);
        self.draw_clouds(surface);
        self.draw_ground(surface);
        self.draw_falling(surface);
        self.draw_bolt(surface);
        if self.flash > 0.0 {
            let glare = Color::WHITE.with_alpha((self.flash * self.flash * 130.0) as u8);
            shapes::fill_rounded_rect(surface, card.x0, card.y0, w, h, CARD_CORNER, glare);
        }
        self.draw_buttons(surface);
        surface.set_clip(outer);
    }
}

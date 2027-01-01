use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};

use crate::gfx::Color;
use crate::outdoors::Weather;
use crate::pack::{Packer, Unpacker};
use crate::sky::{Backdrop, Sky};

pub const AMBER: Color = Color::LUMEN_ACCENT;
pub const NORMAL_TEMPO: f32 = 1.0;
pub const SLOWEST_TEMPO: f32 = 0.1;
pub const FASTEST_TEMPO: f32 = 2.0;
pub const NORMAL_BOUNCE: f32 = 0.34;
pub const NORMAL_VOLUME: f32 = 0.6;

const EASE_SHARE: i32 = 6;
const TEMPO_EASE: f32 = 0.12;
const AUTOMATIC: u8 = u8::MAX;
const INDOORS: u8 = u8::MAX;

struct EasedColor {
    now: AtomicU32,
    goal: AtomicU32,
}

impl EasedColor {
    const fn new(c: Color) -> Self {
        Self { now: AtomicU32::new(pack_color(c)), goal: AtomicU32::new(pack_color(c)) }
    }

    fn step(&self) {
        let (now, goal) = (unpack_color(self.now.load(Relaxed)), unpack_color(self.goal.load(Relaxed)));
        if now == goal {
            return;
        }
        let ease = |from: u8, to: u8| {
            let gap = to as i32 - from as i32;
            (from as i32 + (gap + gap.signum() * (EASE_SHARE - 1)) / EASE_SHARE) as u8
        };
        let next = Color::rgb(ease(now.r, goal.r), ease(now.g, goal.g), ease(now.b, goal.b));
        self.now.store(pack_color(next), Relaxed);
    }
}

struct Level(AtomicU32);

impl Level {
    const fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }

    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
}

static ACCENT: EasedColor = EasedColor::new(AMBER);
static WALL_INK: EasedColor = EasedColor::new(Color::LUMEN_INK);
static TEMPO: Level = Level::new(NORMAL_TEMPO);
static TEMPO_GOAL: Level = Level::new(NORMAL_TEMPO);
static BOUNCE: Level = Level::new(NORMAL_BOUNCE);
static VOLUME: Level = Level::new(NORMAL_VOLUME);
static VOLUME_BEFORE_MUTE: Level = Level::new(NORMAL_VOLUME);
static SECONDS: AtomicBool = AtomicBool::new(true);
static TWELVE_HOUR: AtomicBool = AtomicBool::new(false);
static SKY: AtomicU8 = AtomicU8::new(AUTOMATIC);
static CURRENT_SKY: AtomicU8 = AtomicU8::new(0);
static WEATHER: AtomicU8 = AtomicU8::new(INDOORS);

const fn pack_color(c: Color) -> u32 {
    (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
}

fn unpack_color(bits: u32) -> Color {
    Color::rgb((bits >> 16) as u8, (bits >> 8) as u8, bits as u8)
}

pub fn step() {
    ACCENT.step();
    WALL_INK.step();
    let gap = TEMPO_GOAL.get() - TEMPO.get();
    TEMPO.set(if gap.abs() < 0.005 { TEMPO_GOAL.get() } else { TEMPO.get() + gap * TEMPO_EASE });
}

pub fn accent() -> Color {
    unpack_color(ACCENT.now.load(Relaxed))
}

pub fn accent_goal() -> Color {
    unpack_color(ACCENT.goal.load(Relaxed))
}

pub fn set_accent(c: Color) {
    ACCENT.goal.store(pack_color(c), Relaxed);
}

pub fn wall_ink() -> Color {
    unpack_color(WALL_INK.now.load(Relaxed))
}

pub fn wall_ink_is_easing() -> bool {
    WALL_INK.now.load(Relaxed) != WALL_INK.goal.load(Relaxed)
}

pub fn set_wall_ink(c: Color, at_once: bool) {
    WALL_INK.goal.store(pack_color(c), Relaxed);
    if at_once {
        WALL_INK.now.store(pack_color(c), Relaxed);
    }
}

pub fn tempo() -> f32 {
    TEMPO.get()
}

pub fn tempo_goal() -> f32 {
    TEMPO_GOAL.get()
}

pub fn set_tempo(v: f32) {
    TEMPO_GOAL.set(v);
}

pub fn bounce() -> f32 {
    BOUNCE.get()
}

pub fn set_bounce(v: f32) {
    BOUNCE.set(v);
}

pub fn volume() -> f32 {
    VOLUME.get()
}

pub fn set_volume(v: f32) {
    VOLUME.set(v);
    crate::sound::set_volume(v);
}

pub fn toggle_mute() {
    let volume = VOLUME.get();
    if volume > 0.0 {
        VOLUME_BEFORE_MUTE.set(volume);
        set_volume(0.0);
    } else {
        set_volume(VOLUME_BEFORE_MUTE.get());
    }
}

pub fn seconds() -> bool {
    SECONDS.load(Relaxed)
}

pub fn set_seconds(on: bool) {
    SECONDS.store(on, Relaxed);
}

pub fn twelve_hour() -> bool {
    TWELVE_HOUR.load(Relaxed)
}

pub fn set_twelve_hour(on: bool) {
    TWELVE_HOUR.store(on, Relaxed);
}

pub fn chosen_sky() -> Option<Sky> {
    Sky::ALL.get(SKY.load(Relaxed) as usize).copied()
}

pub fn choose_sky(sky: Option<Sky>) {
    let index = sky.and_then(|sky| Sky::ALL.iter().position(|s| *s == sky));
    SKY.store(index.map_or(AUTOMATIC, |i| i as u8), Relaxed);
}

pub fn current_sky() -> Sky {
    Sky::ALL[CURRENT_SKY.load(Relaxed) as usize % Sky::ALL.len()]
}

pub fn set_current_sky(sky: Sky) {
    let index = Sky::ALL.iter().position(|s| *s == sky).unwrap_or(0);
    CURRENT_SKY.store(index as u8, Relaxed);
}

pub fn weather() -> Option<Weather> {
    Weather::ALL.get(WEATHER.load(Relaxed) as usize).copied()
}

pub fn set_weather(weather: Option<Weather>) {
    let index = weather.and_then(|weather| Weather::ALL.iter().position(|w| *w == weather));
    WEATHER.store(index.map_or(INDOORS, |i| i as u8), Relaxed);
}

pub fn backdrop(sky: Sky) -> Backdrop {
    Backdrop { sky, weather: weather().unwrap_or(Weather::Sun) }
}

pub fn pack(into: &mut Packer) {
    into.word(pack_color(accent_goal()));
    for level in [&TEMPO_GOAL, &BOUNCE, &VOLUME, &VOLUME_BEFORE_MUTE] {
        into.real(level.get());
    }
    into.flag(seconds());
    into.flag(twelve_hour());
    into.byte(SKY.load(Relaxed));
    into.byte(WEATHER.load(Relaxed));
}

pub fn unpack(from: &mut Unpacker) -> Option<()> {
    let accent = unpack_color(from.word()?);
    let tempo = from.real(SLOWEST_TEMPO, FASTEST_TEMPO)?;
    let [bounce, volume, before_mute] = [from.real(0.0, 1.0)?, from.real(0.0, 1.0)?, from.real(0.0, 1.0)?];
    let (seconds, twelve_hour, sky) = (from.flag()?, from.flag()?, from.byte()?);
    let weather = from.byte().unwrap_or(INDOORS);

    set_accent(accent);
    ACCENT.now.store(pack_color(accent), Relaxed);
    TEMPO_GOAL.set(tempo);
    TEMPO.set(tempo);
    set_bounce(bounce);
    VOLUME.set(volume);
    VOLUME_BEFORE_MUTE.set(before_mute);
    set_seconds(seconds);
    set_twelve_hour(twelve_hour);
    SKY.store(sky, Relaxed);
    WEATHER.store(weather, Relaxed);
    Some(())
}

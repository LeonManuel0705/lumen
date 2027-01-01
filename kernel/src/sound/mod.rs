mod synth;

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use spin::Mutex;
use x86_64::instructions::interrupts::without_interrupts;

use crate::arch::ac97::Ac97;
use crate::arch::idt::TICKS;
use crate::arch::TICK_HZ;
use synth::{Synth, Tone};

pub use synth::Bed;

const LOWEST: f32 = 146.83;
const SCALE: [f32; 5] = [1.0, 1.122_46, 1.259_92, 1.498_31, 1.681_79];
const GLASS: f32 = 2.76;
const WOOD: f32 = 3.93;
const MIDDLE_DEGREE: i32 = 7;
const LISTENING_SECONDS: f32 = 25.0;
const FADING_SECONDS: f32 = 5.0;
const LEAD_SCALE: i64 = 256;
const LEAD_EASE: i64 = 24;
const LEAD_JUMP: i64 = 2_400;

struct Player {
    card: Ac97,
    synth: Synth,
    head: Head,
}

struct Head {
    rendered: i64,
    lead: Option<i64>,
}

impl Head {
    fn expected() -> i64 {
        (TICKS.load(Relaxed) * synth::RATE as u64 / TICK_HZ as u64) as i64
    }

    fn settle(&mut self) {
        let lead = (self.rendered - Self::expected()) * LEAD_SCALE;
        self.lead = Some(match self.lead {
            Some(steady) if (lead - steady).abs() < LEAD_JUMP * LEAD_SCALE => steady + (lead - steady) / LEAD_EASE,
            _ => lead,
        });
    }

    fn correction(&self) -> f32 {
        let late = self.lead.map_or(0, |steady| steady / LEAD_SCALE - (self.rendered - Self::expected()));
        late as f32 / synth::RATE as f32
    }
}

static PLAYER: Mutex<Option<Player>> = Mutex::new(None);
static STIRRED: AtomicU64 = AtomicU64::new(0);
static BACKLOG: AtomicU64 = AtomicU64::new(0);
static LAST_CLOSE: AtomicU64 = AtomicU64::new(0);
static LAST_FLUMP: AtomicU64 = AtomicU64::new(0);
static OUTSIDE: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static SCREEN_WIDTH: AtomicU32 = AtomicU32::new(1);
static STAGE_X: AtomicU32 = AtomicU32::new(0);
static STAGE_LEVEL: AtomicU32 = AtomicU32::new(0);

const FLUMP_TICKS: u64 = 6;

const PLUCK: Tone = Tone {
    pitch: LOWEST,
    bend_to: LOWEST,
    level: 0.3,
    attack: 0.002,
    decay: 0.34,
    partial: GLASS,
    partial_level: 0.35,
    pan: 0.5,
    delay: 0.0,
    rumble: false,
};

pub fn init(screen_width: usize) {
    SCREEN_WIDTH.store(screen_width.max(1) as u32, Relaxed);
    let card = Ac97::find(synth::RATE);
    match card {
        Some(card) => {
            crate::serial_println!("[sound] ac97 plays at {} Hz", synth::RATE);
            let mut synth = Synth::new();
            synth.set_volume(crate::theme::volume());
            without_interrupts(|| *PLAYER.lock() = Some(Player { card, synth, head: Head { rendered: 0, lead: None } }));
        }
        None => crate::serial_println!("[sound] no sound card, staying quiet"),
    }
}

pub fn tick() {
    let Some(mut guard) = PLAYER.try_lock() else { return };
    let Some(player) = guard.as_mut() else { return };
    let Player { card, synth, head } = player;
    let (running, silent) = (card.is_running(), synth.is_silent());
    let render = |buffer: &mut [i16]| {
        synth.render(buffer);
        head.rendered += (buffer.len() / synth::CHANNELS) as i64;
    };
    match (running, silent) {
        (true, true) => card.stop(),
        (true, false) => card.top_up(render),
        (false, false) => card.start(render),
        (false, true) => {}
    }
    if silent {
        head.lead = None;
    } else {
        head.settle();
    }
}

fn with_player(act: impl FnOnce(&mut Player)) {
    without_interrupts(|| {
        if let Some(player) = PLAYER.lock().as_mut() {
            act(player);
        }
    });
}

fn with_synth(act: impl FnOnce(&mut Synth)) {
    with_player(|player| act(&mut player.synth));
}

fn note(degree: i32) -> f32 {
    let octave = degree.div_euclid(SCALE.len() as i32).clamp(0, 6);
    LOWEST * (1 << octave) as f32 * SCALE[degree.rem_euclid(SCALE.len() as i32) as usize]
}

fn pluck(degree: i32, level: f32, delay: f32) -> Tone {
    Tone { pitch: note(degree), bend_to: note(degree), level, delay, ..PLUCK }
}

fn play(tones: &[Tone]) {
    with_synth(|synth| tones.iter().for_each(|tone| synth.play(tone)));
}

pub fn set_volume(volume: f32) {
    with_synth(|synth| synth.set_volume(volume));
}

pub fn stir() {
    STIRRED.store(TICKS.load(Relaxed), Relaxed);
}

fn attention() -> f32 {
    let idle = (TICKS.load(Relaxed) - STIRRED.load(Relaxed)) as f32 / TICK_HZ as f32;
    (1.0 - (idle - LISTENING_SECONDS) / FADING_SECONDS).clamp(0.0, 1.0)
}

fn pan_at(x: f32) -> f32 {
    0.2 + (x / SCREEN_WIDTH.load(Relaxed) as f32).clamp(0.0, 1.0) * 0.6
}

pub fn set_stage(x: f32, level: f32) {
    STAGE_X.store(x.to_bits(), Relaxed);
    STAGE_LEVEL.store(level.to_bits(), Relaxed);
}

fn stage() -> (f32, f32) {
    let (x, level) = (f32::from_bits(STAGE_X.load(Relaxed)), f32::from_bits(STAGE_LEVEL.load(Relaxed)));
    (pan_at(x), level * attention())
}

pub fn set_backlog(ticks: u64) {
    BACKLOG.store(ticks, Relaxed);
}

pub fn music(degree: i32, level: f32, delay: f32) {
    let behind = BACKLOG.load(Relaxed) as f32 / TICK_HZ as f32;
    with_player(|player| {
        let delay = delay - behind + player.head.correction();
        let pan = 0.5 + 0.04 * (degree - MIDDLE_DEGREE) as f32;
        player.synth.play(&Tone { decay: 0.4, partial_level: 0.28, pan, ..pluck(degree, level, delay) });
    });
}

fn play_on_stage(tone: Tone) {
    let (pan, level) = stage();
    if level * tone.level > 0.004 {
        play(&[Tone { pan, level: tone.level * level, ..tone }]);
    }
}

pub fn strike(degree: i32, force: f32) {
    let force = force.clamp(0.0, 1.0);
    play_on_stage(Tone { partial: WOOD, decay: 0.16 + 0.22 * force, ..pluck(degree, 0.34 * force, 0.0) });
}

pub fn drip(degree: i32, force: f32) {
    play_on_stage(Tone { decay: 0.09, partial_level: 0.15, ..pluck(degree, 0.09 * force.clamp(0.0, 1.0), 0.0) });
}

pub fn thunder(force: f32) {
    let roll = Tone { attack: 0.004, decay: 0.8, partial_level: 0.0, rumble: true, level: 0.5 * force, ..PLUCK };
    play_on_stage(Tone { pitch: 900.0, bend_to: 90.0, ..roll });
    play_on_stage(Tone { pitch: 160.0, bend_to: 60.0, attack: 0.35, decay: 1.2, level: 0.6 * force, ..roll });
}

pub fn hum(bed: Bed, level: f32) {
    let (pan, stage) = stage();
    let (inside, outside) = (level * stage, outside(bed));
    let (level, pan) = if outside > inside { (outside, 0.5) } else { (inside, pan) };
    with_synth(|synth| synth.hum(bed, level, pan));
}

pub fn hum_outside(rain: f32, wind: f32) {
    for (bed, level) in [(Bed::Rain, rain), (Bed::Wind, wind)] {
        let before = OUTSIDE[bed as usize].swap(level.to_bits(), Relaxed);
        if level > 0.0 || before != 0 {
            with_synth(|synth| synth.hum(bed, outside(bed), 0.5));
        }
    }
}

fn outside(bed: Bed) -> f32 {
    OUTSIDE.get(bed as usize).map_or(0.0, |level| f32::from_bits(level.load(Relaxed)) * attention())
}

pub fn wake() {
    let swell = |degree: i32, delay: f32, pan: f32| Tone {
        attack: 0.42,
        decay: 1.5,
        partial: 2.0,
        partial_level: 0.22,
        pan,
        ..pluck(degree, 0.11, delay)
    };
    play(&[
        swell(0, 0.0, 0.5),
        swell(3, 0.06, 0.35),
        swell(5, 0.12, 0.65),
        swell(7, 0.2, 0.25),
        swell(8, 0.28, 0.75),
        swell(12, 0.38, 0.5),
    ]);
}

pub fn unlock() {
    play(&[pluck(5, 0.24, 0.0), pluck(8, 0.24, 0.09), pluck(12, 0.26, 0.18)]);
}

pub fn lock() {
    play(&[pluck(12, 0.2, 0.0), pluck(8, 0.2, 0.09), pluck(5, 0.24, 0.18)]);
}

pub fn open(x: f32) {
    let pan = pan_at(x);
    play(&[Tone { pan, ..pluck(8, 0.17, 0.0) }, Tone { pan, ..pluck(10, 0.19, 0.07) }]);
}

pub fn close(x: f32) {
    let pan = pan_at(x);
    let now = TICKS.load(Relaxed);
    if LAST_CLOSE.swap(now, Relaxed) == now {
        return;
    }
    let short = |degree: i32, delay: f32| Tone { pan, decay: 0.16, ..pluck(degree, 0.16, delay) };
    play(&[short(7, 0.0), short(5, 0.06)]);
}

pub fn pour(x: f32, down: bool, delay: f32) {
    let pan = pan_at(x);
    let (from, to) = if down { (10, 5) } else { (5, 10) };
    play(&[Tone { bend_to: note(to), attack: 0.05, decay: 0.2, partial_level: 0.1, pan, ..pluck(from, 0.17, delay) }]);
}

pub fn tock(x: f32, level: f32) {
    let pan = pan_at(x);
    play(&[Tone { decay: 0.06, partial: WOOD, partial_level: 0.6, pan, ..pluck(5, level, 0.0) }]);
}

pub fn rocket(x: f32) {
    let hiss = Tone { attack: 0.35, decay: 0.3, partial_level: 0.0, rumble: true, pan: pan_at(x), ..PLUCK };
    play(&[Tone { pitch: 2_200.0, bend_to: 3_800.0, level: 0.13, ..hiss }]);
}

pub fn burst(x: f32, size: f32) {
    let pan = pan_at(x);
    let boom = Tone { attack: 0.002, decay: 0.42, partial_level: 0.0, rumble: true, pan, ..PLUCK };
    let glitter = |delay: f32| Tone { pan, decay: 0.22, ..pluck(12 + (crate::rng::next() % 8) as i32, 0.045 * size, delay) };
    play(&[
        Tone { pitch: 520.0, bend_to: 70.0, level: 0.2 * size, ..boom },
        glitter(0.05),
        glitter(0.13),
        glitter(0.24),
    ]);
}

pub fn flump(x: f32, level: f32) {
    let now = TICKS.load(Relaxed);
    if now - LAST_FLUMP.load(Relaxed) < FLUMP_TICKS {
        return;
    }
    LAST_FLUMP.store(now, Relaxed);
    let soft = Tone { attack: 0.02, decay: 0.16, partial_level: 0.0, rumble: true, pan: pan_at(x), ..PLUCK };
    play(&[Tone { pitch: 420.0, bend_to: 120.0, level, ..soft }]);
}

pub fn jubilee() {
    let ring = |degree: i32, delay: f32| Tone { decay: 1.3, partial: 2.0, ..pluck(degree, 0.15, delay) };
    play(&[ring(0, 0.0), ring(5, 0.0), ring(8, 0.04), ring(10, 0.09), ring(12, 0.15), ring(15, 0.22)]);
}

pub fn chime(degree: i32) {
    play(&[pluck(degree, 0.22, 0.0)]);
}

pub fn gather(back: bool) {
    let (from, to) = if back { (10, 6) } else { (6, 10) };
    play(&[Tone { bend_to: note(to), attack: 0.03, decay: 0.16, partial_level: 0.1, ..pluck(from, 0.15, 0.0) }]);
}

pub fn sweep(from: i32, to: i32) {
    play_on_stage(Tone { bend_to: note(to), attack: 0.02, decay: 0.14, partial_level: 0.1, ..pluck(from, 0.14, 0.0) });
}

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

pub const RATE: u32 = 24_000;
pub const CHANNELS: usize = 2;

const VOICES: usize = 20;
const BLOCK: usize = 32;
const WAVE_BITS: u32 = 11;
const WAVE: usize = 1 << WAVE_BITS;
const UNITY: f32 = 65_536.0;
const INAUDIBLE: i64 = 12;
const PARTIAL_DECAY: f32 = 0.3;
const COMBS: [usize; 4] = [607, 695, 641, 738];
const DIFFUSERS: [usize; 2] = [302, 240];
const ROOM_KEEP: i32 = 50_000;
const ROOM_DAMP: i32 = 21_000;
const ROOM_SEND: u32 = 3;
const TAIL_BLOCKS: u32 = RATE * 2 / BLOCK as u32;
const KNEE: i32 = 21_000;
const BED_HOLD: u32 = RATE / 8 / BLOCK as u32;

#[derive(Copy, Clone)]
pub struct Tone {
    pub pitch: f32,
    pub bend_to: f32,
    pub level: f32,
    pub attack: f32,
    pub decay: f32,
    pub partial: f32,
    pub partial_level: f32,
    pub pan: f32,
    pub delay: f32,
    pub rumble: bool,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Bed {
    Rain,
    Wind,
    Pen,
}

const BEDS: usize = 3;
const BED_BANDS: [(f32, f32, f32, i64); BEDS] = [(3_600.0, 900.0, 0.55, 260), (520.0, 150.0, 1.9, 420), (3_400.0, 1_100.0, 0.7, 24)];

#[derive(Copy, Clone)]
struct Voice {
    wait: u32,
    phase: u32,
    step: i64,
    goal: i64,
    bend: i64,
    partial_phase: u32,
    partial_ratio: i64,
    level: i64,
    keep: i64,
    partial_level: i64,
    partial_keep: i64,
    swell: i64,
    rise: i64,
    left: i64,
    right: i64,
    rumble: bool,
    low: [i32; 2],
}

impl Voice {
    const SILENT: Voice = Voice {
        wait: 0,
        phase: 0,
        step: 0,
        goal: 0,
        bend: 0,
        partial_phase: 0,
        partial_ratio: 0,
        level: 0,
        keep: 0,
        partial_level: 0,
        partial_keep: 0,
        swell: 0,
        rise: 0,
        left: 0,
        right: 0,
        rumble: false,
        low: [0; 2],
    };

    fn is_free(&self) -> bool {
        self.level < INAUDIBLE && self.partial_level < INAUDIBLE
    }

    fn from_tone(tone: &Tone) -> Self {
        let step = |hz: f32| (hz / RATE as f32 * UNITY * UNITY) as i64;
        let fade = |seconds: f32| {
            let share = BLOCK as f32 / (seconds.max(0.004) * RATE as f32);
            (UNITY * (1.0 - share + share * share * 0.5).clamp(0.0, 1.0)) as i64
        };
        let pan = tone.pan.clamp(0.0, 1.0);
        let level = (tone.level.clamp(0.0, 1.0) * UNITY) as i64;
        Self {
            wait: (tone.delay.max(0.0) * RATE as f32) as u32 / BLOCK as u32,
            phase: 0,
            step: step(tone.pitch),
            goal: step(tone.bend_to),
            bend: (UNITY * BLOCK as f32 / (0.07 * RATE as f32)) as i64,
            partial_phase: 0,
            partial_ratio: (tone.partial * 256.0) as i64,
            level,
            keep: fade(tone.decay),
            partial_level: (level as f32 * tone.partial_level) as i64,
            partial_keep: fade(tone.decay * PARTIAL_DECAY),
            swell: 0,
            rise: (UNITY * BLOCK as f32 / (tone.attack.max(0.0015) * RATE as f32)) as i64,
            left: ((1.0 - pan * pan) * 256.0) as i64,
            right: ((1.0 - (1.0 - pan) * (1.0 - pan)) * 256.0) as i64,
            rumble: tone.rumble,
            low: [0; 2],
        }
    }

    fn render(&mut self, wave: &[i16], noise: &mut Noise, out: &mut [i32]) {
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        let swelled = (self.swell + self.rise).min(UNITY as i64);
        let next_level = if swelled < UNITY as i64 { self.level } else { self.level * self.keep >> 16 };
        let next_partial = if swelled < UNITY as i64 { self.partial_level } else { self.partial_level * self.partial_keep >> 16 };
        self.step += (self.goal - self.step) * self.bend >> 16;

        let mut loud = self.level * self.swell >> 16;
        let mut bright = self.partial_level * self.swell >> 16;
        let louder = ((next_level * swelled >> 16) - loud) / BLOCK as i64;
        let brighter = ((next_partial * swelled >> 16) - bright) / BLOCK as i64;
        let partial_step = (self.step * self.partial_ratio >> 8) as u32;
        let cut = (self.step >> 14) as i32;
        for frame in out.chunks_exact_mut(CHANNELS) {
            let sample = if self.rumble {
                self.low[0] += ((noise.next() - self.low[0]) as i64 * cut as i64 >> 16) as i32;
                self.low[1] += ((self.low[0] - self.low[1]) as i64 * cut as i64 >> 16) as i32;
                self.low[1] as i64 * 9 * loud >> 16
            } else {
                let body = wave[(self.phase >> (32 - WAVE_BITS)) as usize] as i64 * loud;
                let glint = wave[(self.partial_phase >> (32 - WAVE_BITS)) as usize] as i64 * bright;
                body + glint >> 16
            };
            frame[0] += (sample * self.left >> 8) as i32;
            frame[1] += (sample * self.right >> 8) as i32;
            self.phase = self.phase.wrapping_add(self.step as u32);
            self.partial_phase = self.partial_phase.wrapping_add(partial_step);
            loud += louder;
            bright += brighter;
        }
        self.level = next_level;
        self.partial_level = next_partial;
        self.swell = swelled;
    }
}

struct Noise(u32);

impl Noise {
    #[inline(always)]
    fn next(&mut self) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 16) as i32 - 32_768
    }
}

#[derive(Copy, Clone)]
struct BedState {
    level: i64,
    goal: i64,
    hold: u32,
    pan: i64,
    high: i32,
    low: i32,
    cuts: (i64, i64),
    gain: i64,
    ease: i64,
}

impl BedState {
    fn new((high, low, gain, ease): (f32, f32, f32, i64)) -> Self {
        let cut = |hz: f32| {
            let turn = 6.2832 * hz / RATE as f32;
            (UNITY * turn / (1.0 + turn)) as i64
        };
        Self {
            level: 0,
            goal: 0,
            hold: 0,
            pan: 128,
            high: 0,
            low: 0,
            cuts: (cut(high), cut(low)),
            gain: (gain * 256.0) as i64,
            ease,
        }
    }

    fn render(&mut self, noise: &mut Noise, out: &mut [i32]) {
        if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.goal = 0;
        }
        let gap = self.goal - self.level;
        let next = if gap.abs() < self.ease { self.goal } else { self.level + gap / self.ease };
        if self.level == 0 && next == 0 {
            return;
        }
        let mut loud = self.level;
        let louder = (next - self.level) / BLOCK as i64;
        for frame in out.chunks_exact_mut(CHANNELS) {
            self.high += ((noise.next() - self.high) as i64 * self.cuts.0 >> 16) as i32;
            self.low += ((self.high - self.low) as i64 * self.cuts.1 >> 16) as i32;
            let sample = ((self.high - self.low) as i64 * loud >> 16) * self.gain >> 8;
            frame[0] += (sample * (256 - self.pan) >> 7) as i32;
            frame[1] += (sample * self.pan >> 7) as i32;
            loud += louder;
        }
        self.level = next;
    }
}

struct Loop {
    past: Vec<i32>,
    at: usize,
    soft: i32,
}

impl Loop {
    fn new(length: usize) -> Self {
        Self { past: vec![0; length], at: 0, soft: 0 }
    }

    #[inline(always)]
    fn turn(&mut self, fresh: i32) {
        self.past[self.at] = fresh;
        self.at += 1;
        if self.at == self.past.len() {
            self.at = 0;
        }
    }

    #[inline(always)]
    fn comb(&mut self, input: i32) -> i32 {
        let out = self.past[self.at];
        self.soft = out + ((self.soft - out) as i64 * ROOM_DAMP as i64 >> 16) as i32;
        self.turn(input + (self.soft as i64 * ROOM_KEEP as i64 >> 16) as i32);
        out
    }

    #[inline(always)]
    fn diffuse(&mut self, input: i32) -> i32 {
        let held = self.past[self.at];
        self.turn(input + held / 2);
        held - input / 2
    }
}

pub struct Synth {
    wave: Box<[i16]>,
    voices: [Voice; VOICES],
    beds: [BedState; BEDS],
    combs: [Loop; 4],
    diffusers: [Loop; 2],
    noise: Noise,
    volume: i64,
    volume_goal: i64,
    quiet_blocks: u32,
}

impl Synth {
    pub fn new() -> Self {
        Self {
            wave: sine_table(),
            voices: [Voice::SILENT; VOICES],
            beds: BED_BANDS.map(BedState::new),
            combs: COMBS.map(Loop::new),
            diffusers: DIFFUSERS.map(Loop::new),
            noise: Noise(0x4C75_6D65),
            volume: 0,
            volume_goal: 0,
            quiet_blocks: TAIL_BLOCKS,
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.volume_goal = (volume * volume * UNITY) as i64;
    }

    pub fn play(&mut self, tone: &Tone) {
        if self.volume_goal == 0 {
            return;
        }
        let weight = |v: &Voice| if v.is_free() { -1 } else { v.level + v.partial_level };
        if let Some(voice) = self.voices.iter_mut().min_by_key(|v| weight(v)) {
            *voice = Voice::from_tone(tone);
            self.quiet_blocks = 0;
        }
    }

    pub fn hum(&mut self, bed: Bed, level: f32, pan: f32) {
        if self.volume_goal == 0 {
            return;
        }
        let state = &mut self.beds[bed as usize];
        state.goal = (level.clamp(0.0, 1.0) * UNITY) as i64;
        state.pan = (pan.clamp(0.0, 1.0) * 256.0) as i64;
        state.hold = BED_HOLD;
        if state.goal > 0 {
            self.quiet_blocks = 0;
        }
    }

    pub fn is_silent(&self) -> bool {
        self.quiet_blocks >= TAIL_BLOCKS
    }

    pub fn render(&mut self, out: &mut [i16]) {
        for block in out.chunks_exact_mut(BLOCK * CHANNELS) {
            self.render_block(block);
        }
    }

    fn render_block(&mut self, out: &mut [i16]) {
        let mut mix = [0i32; BLOCK * CHANNELS];
        let mut sounding = false;
        for voice in self.voices.iter_mut().filter(|v| !v.is_free()) {
            voice.render(&self.wave, &mut self.noise, &mut mix);
            sounding = true;
        }
        for bed in self.beds.iter_mut() {
            bed.render(&mut self.noise, &mut mix);
            sounding |= bed.level > 0;
        }
        self.quiet_blocks = if sounding { 0 } else { (self.quiet_blocks + 1).min(TAIL_BLOCKS) };

        let gap = self.volume_goal - self.volume;
        let next = if gap.abs() < 24 { self.volume_goal } else { self.volume + gap / 24 };
        let mut volume = self.volume;
        let steeper = (next - self.volume) / BLOCK as i64;
        self.volume = next;

        for (frame, slot) in mix.chunks_exact(CHANNELS).zip(out.chunks_exact_mut(CHANNELS)) {
            let send = (frame[0] + frame[1]) >> ROOM_SEND;
            let [a, b, c, d] = &mut self.combs;
            let wet_left = self.diffusers[0].diffuse(a.comb(send) + b.comb(send));
            let wet_right = self.diffusers[1].diffuse(c.comb(send) + d.comb(send));
            slot[0] = soften((frame[0] + wet_left) as i64 * volume >> 16);
            slot[1] = soften((frame[1] + wet_right) as i64 * volume >> 16);
            volume += steeper;
        }
    }
}

fn soften(sample: i64) -> i16 {
    let sample = sample.clamp(-(1 << 24), 1 << 24) as i32;
    let over = sample.abs() - KNEE;
    if over <= 0 {
        return sample as i16;
    }
    let room = i16::MAX as i32 - KNEE;
    let bent = KNEE + (over as i64 * room as i64 / (over + room) as i64) as i32;
    (bent * sample.signum()) as i16
}

fn sine_table() -> Box<[i16]> {
    let turn = core::f32::consts::TAU / WAVE as f32;
    let (sin, cos) = (turn - turn * turn * turn / 6.0, 1.0 - turn * turn / 2.0 + turn * turn * turn * turn / 24.0);
    let (mut x, mut y) = (1.0f32, 0.0f32);
    (0..WAVE)
        .map(|_| {
            let now = y;
            (x, y) = (x * cos - y * sin, x * sin + y * cos);
            let drift = 1.5 - 0.5 * (x * x + y * y);
            (x, y) = (x * drift, y * drift);
            (now * 32_000.0) as i16
        })
        .collect()
}

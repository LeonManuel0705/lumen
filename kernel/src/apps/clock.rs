use crate::anim::Spring;
use crate::gfx::{font_data, text, Canvas, Color, Rect, Surface};
use crate::input::Key;
use crate::pack::{Packer, Unpacker};
use crate::sound;
use crate::widgets::{self, RollingClock};

use super::{App, AppInput};

const HOP_KICK: f32 = -420.0;
const DIMMED: f32 = 0.35;
const SWAY_KICK: f32 = 420.0;
const SWAY_REACH: f32 = 36.0;
const MINUTE_HOP: f32 = -220.0;
const SHAKE_KICK: f32 = 260.0;
const SHAKE_LIFT: f32 = -200.0;
const TICK_HOP: f32 = -90.0;
const DROP_KICK: f32 = 640.0;
const CAPTION_DROP: i32 = 34;
const TICK_TOCK: [i32; 2] = [13, 10];

pub struct ClockApp {
    clock: RollingClock,
    phase: f32,
    hop: Spring,
    sway: Spring,
    dim: Spring,
    dimmed: bool,
    frozen: bool,
    latest: u32,
    caption_hidden: bool,
    beating: bool,
    ticking: bool,
    ticked: bool,
    width: i32,
    height: i32,
}

impl ClockApp {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            clock: RollingClock::new(&font_data::FONT_CLOCK, true),
            phase: 0.0,
            hop: Spring::new(0.0, 220.0, 12.0),
            sway: Spring::new(0.0, 150.0, 8.0),
            dim: Spring::new(1.0, 90.0, 14.0),
            dimmed: false,
            frozen: false,
            latest: 0,
            caption_hidden: false,
            beating: true,
            ticking: false,
            ticked: false,
            width: width as i32,
            height: height as i32,
        }
    }

    fn caption(&self) -> &'static str {
        if self.clock.is_twelve_hour() { "Ortszeit, 12 Stunden" } else { "Ortszeit" }
    }
}

impl App for ClockApp {
    fn pack(&self, into: &mut Packer) {
        for flag in [self.clock.shows_seconds(), self.clock.is_twelve_hour(), self.dimmed, self.caption_hidden, self.beating, self.ticking] {
            into.flag(flag);
        }
    }

    fn unpack(&mut self, from: &mut Unpacker) -> Option<()> {
        if from.flag()? != self.clock.shows_seconds() {
            self.clock.toggle_seconds();
        }
        if from.flag()? != self.clock.is_twelve_hour() {
            self.clock.toggle_twelve_hour();
        }
        self.dimmed = from.flag()?;
        self.caption_hidden = from.flag()?;
        self.beating = from.flag()?;
        self.ticking = from.flag()?;
        Some(())
    }

    fn title(&self) -> &'static str {
        "Uhr"
    }

    fn painted(&mut self) -> Option<Rect> {
        let digit_h = self.clock.digit_height();
        let baseline = self.height / 2 + digit_h / 2 - 8;
        let caption_width = text::measure(&font_data::FONT_UI, self.caption());
        let half = self.clock.width().max(caption_width) / 2 + 8 + SWAY_REACH as i32;
        Some(Rect::new(
            self.width / 2 - half,
            baseline - digit_h - digit_h,
            self.width / 2 + half,
            baseline + CAPTION_DROP - font_data::FONT_UI.descent as i32 + 2,
        ))
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width as i32;
        self.height = height as i32;
    }

    fn set_clock(&mut self, day_seconds: u32) {
        if self.latest / 60 != day_seconds / 60 {
            self.hop.velocity = self.hop.velocity.min(MINUTE_HOP);
        } else if self.ticking && !self.frozen && self.latest != day_seconds {
            self.hop.velocity = self.hop.velocity.min(TICK_HOP);
            self.ticked = true;
        }
        self.latest = day_seconds;
        if !self.frozen {
            self.clock.set(day_seconds);
        }
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        if input.keys.pressed(Key::Char('r')) {
            if !self.clock.shows_seconds() {
                self.clock.toggle_seconds();
            }
            if self.clock.is_twelve_hour() {
                self.clock.toggle_twelve_hour();
            }
            self.caption_hidden = false;
            self.beating = true;
            self.dimmed = false;
            if self.frozen {
                self.frozen = false;
                self.clock.set(self.latest);
            }
        }
        if input.keys.pressed(Key::Char('f')) {
            self.frozen = !self.frozen;
            if !self.frozen {
                self.clock.set(self.latest);
            }
        }
        if input.keys.pressed(Key::Char('d')) {
            self.dimmed = !self.dimmed;
        }
        self.dim.set_target(if self.dimmed { DIMMED } else { 1.0 });
        self.dim.step(dt);
        if input.keys.pressed(Key::Char('s')) {
            self.clock.toggle_seconds();
        }
        if input.keys.pressed(Key::Char('h')) {
            self.clock.toggle_twelve_hour();
        }
        if input.keys.pressed(Key::Char('c')) {
            self.caption_hidden = !self.caption_hidden;
        }
        if input.keys.pressed(Key::Char('p')) {
            self.beating = !self.beating;
        }
        if input.keys.pressed(Key::Char('t')) {
            self.ticking = !self.ticking;
        }
        if input.keys.pressed(Key::Char('y')) {
            self.sway.rest();
            self.hop.rest();
        }
        if input.keys.pressed(Key::Char('g')) {
            self.hop.nudge(DROP_KICK);
        }
        if input.keys.pressed(Key::Char('m')) {
            let quiet = !self.caption_hidden || self.beating;
            self.caption_hidden = quiet;
            self.beating = !quiet;
        }
        if input.clicked || input.keys.pressed(Key::Space) {
            self.hop.nudge(HOP_KICK);
            sound::strike(12, 0.6);
        }
        if input.keys.pressed(Key::Char('w')) {
            self.sway.nudge(crate::rng::sign() * SWAY_KICK);
        }
        if input.keys.pressed(Key::Char('q')) {
            self.sway.nudge(crate::rng::sign() * SHAKE_KICK);
            self.hop.nudge(SHAKE_LIFT);
        }
        if core::mem::take(&mut self.ticked) {
            sound::drip(TICK_TOCK[self.latest as usize % TICK_TOCK.len()], 1.0);
        }
        self.sway.step(dt);
        self.hop.step(dt);
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.clock.update(dt);
    }

    fn draw(&self, surface: &mut Surface) {
        let sway = self.sway.current.clamp(-SWAY_REACH, SWAY_REACH) as i32;
        let cx = surface.width() as i32 / 2 + sway;
        let baseline = surface.height() as i32 / 2 + self.clock.digit_height() / 2 - 8;
        let pulse = if self.beating { 4.0 * self.phase * (1.0 - self.phase) } else { 0.0 };
        let reach = self.clock.digit_height() as f32 * 0.3;
        let rise = self.hop.current.clamp(-reach, reach) as i32;
        self.clock.draw(surface, cx, baseline + rise, Color::LUMEN_INK, self.dim.current.clamp(0.0, 1.0), pulse);
        if self.caption_hidden {
            return;
        }
        widgets::text_embossed(surface, &font_data::FONT_UI, self.caption(), cx, baseline + CAPTION_DROP, 150);
    }
}

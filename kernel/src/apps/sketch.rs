use alloc::vec::Vec;
use core::ops::Range;

use crate::anim::Spring;
use crate::arch;
use crate::controls;
use crate::gfx::stroke::{self, Dab};
use crate::gfx::{shapes, Canvas, Color, Rect, Surface};
use crate::input::Key;
use crate::pack::{Packer, Unpacker};
use crate::sound::{self, Bed};
use crate::theme;

use super::{App, AppInput};

const PAPER: Color = Color::rgba(255, 255, 255, 150);
const PAPER_INSET: i32 = 4;
const PAPER_CORNER: i32 = 12;
const TRAY_WIDTH: i32 = 282;
const TRAY_HEIGHT: i32 = 38;
const TRAY_BOTTOM: i32 = 14;
const PITCH: i32 = 36;
const DOT: f32 = 9.0;
const SMALLEST: f32 = 1.5;
const LARGEST: f32 = 22.0;
const WHEEL_STEP: f32 = 1.3;
const WIDEST: f32 = 1.15;
const FAST: f32 = 2200.0;
const SPACING: f32 = 1.4;
const FALL_GRAVITY: f32 = 2600.0;
const UNWIND_SECONDS: f32 = 0.32;
const SHEET_GRAIN: usize = 256;
const PEN_LEVEL: f32 = 0.3;
const REPLAY_DELAY: f32 = 0.3;
const REPLAY_SECONDS: f32 = 0.9;
const REPLAY_SHARE: u64 = 4;
const HURRIED_SHARE: u64 = 2;
const REPLAY_CHUNK: usize = 16;
const PART_BYTES: usize = 6;
const MOST_PARTS: usize = 240_000;

const INKS: [Color; 5] = [
    Color::LUMEN_INK,
    Color::rgb(238, 92, 104),
    Color::rgb(72, 148, 246),
    Color::rgb(62, 184, 132),
    Color::rgb(148, 112, 240),
];
const ACCENT: usize = INKS.len();
const CLEAR: usize = INKS.len() + 1;
const BUTTONS: usize = INKS.len() + 2;

struct Stroke {
    color: Color,
    dabs: Vec<Dab>,
}

impl Stroke {
    fn bounds(&self) -> Rect {
        self.dabs.iter().fold(Rect::EMPTY, |all, dab| all.union(&dab.bounds()))
    }

    fn ink(&self, sheet: &mut Surface, from: usize) {
        self.ink_part(sheet, from..self.dabs.len());
    }

    fn ink_part(&self, sheet: &mut Surface, part: Range<usize>) {
        for i in part {
            let before = self.dabs[i.saturating_sub(1)];
            stroke::segment(sheet, before, self.dabs[i], self.color, |sheet, x, y, c| sheet.soak(x, y, c));
        }
    }

    fn draw(&self, surface: &mut Surface, count: usize) {
        for i in 0..count.min(self.dabs.len()) {
            let before = self.dabs[i.saturating_sub(1)];
            stroke::segment(surface, before, self.dabs[i], self.color, |surface, x, y, c| surface.blend_pixel(x, y, c));
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
struct Ring {
    x: i32,
    y: i32,
    r: i32,
    color: Color,
}

impl Ring {
    fn bounds(&self) -> Rect {
        let reach = self.r + 2;
        Rect::new(self.x - reach, self.y - reach, self.x + reach, self.y + reach)
    }
}

struct Replay {
    wait: f32,
    pace: usize,
    share: u64,
    stroke: usize,
    dab: usize,
}

struct Falling {
    sheet: Surface,
    y: f32,
    speed: f32,
}

pub struct SketchApp {
    width: i32,
    height: i32,
    sheet: Surface,
    strokes: Vec<Stroke>,
    cleared: Vec<Stroke>,
    drawing: bool,
    pen: (Spring, Spring),
    inked_to: (f32, f32),
    width_now: f32,
    size: Spring,
    chosen: usize,
    buttons: [Spring; BUTTONS],
    unwinding: Option<(Stroke, f32)>,
    falling: Option<Falling>,
    replay: Option<Replay>,
    ring: Option<Ring>,
    accent: Color,
    dirty: Rect,
}

impl SketchApp {
    pub fn new(width: usize, height: usize) -> Self {
        const HOVER: Spring = Spring::new(0.0, 420.0, 22.0);
        Self {
            width: width as i32,
            height: height as i32,
            sheet: Surface::new(width, height),
            strokes: Vec::new(),
            cleared: Vec::new(),
            drawing: false,
            pen: (Spring::new(0.0, 1500.0, 70.0), Spring::new(0.0, 1500.0, 70.0)),
            inked_to: (0.0, 0.0),
            width_now: 0.0,
            size: Spring::new(4.5, 320.0, 20.0),
            chosen: 0,
            buttons: [HOVER; BUTTONS],
            unwinding: None,
            falling: None,
            replay: None,
            ring: None,
            accent: theme::accent(),
            dirty: Rect::EMPTY,
        }
    }

    fn everything(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    fn color(&self) -> Color {
        INKS.get(self.chosen).copied().unwrap_or(theme::accent())
    }

    fn tray(&self) -> Rect {
        Rect::from_size(
            (self.width - TRAY_WIDTH) / 2,
            self.height - TRAY_HEIGHT - TRAY_BOTTOM,
            TRAY_WIDTH,
            TRAY_HEIGHT,
        )
    }

    fn button_at(&self, i: usize) -> (i32, i32) {
        let tray = self.tray();
        (tray.x0 + 33 + i as i32 * PITCH, (tray.y0 + tray.y1) / 2)
    }

    fn button_under(&self, (px, py): (f32, f32)) -> Option<usize> {
        let tray = self.tray();
        if py < tray.y0 as f32 || py >= tray.y1 as f32 {
            return None;
        }
        (0..BUTTONS).find(|i| (px - self.button_at(*i).0 as f32).abs() < PITCH as f32 * 0.5)
    }

    fn on_tray(&self, (px, py): (f32, f32)) -> bool {
        let tray = self.tray();
        px >= tray.x0 as f32 && px < tray.x1 as f32 && py >= tray.y0 as f32 && py < tray.y1 as f32
    }

    fn touch(&mut self, rect: Rect) {
        self.dirty = self.dirty.union(&rect);
    }

    fn replay_from_start(&mut self, wait: f32) {
        let parts: usize = self.strokes.iter().map(|s| s.dabs.len()).sum();
        let frames = REPLAY_SECONDS * arch::TICK_HZ as f32;
        self.replay = Some(Replay { wait, pace: (parts as f32 / frames) as usize + 1, share: REPLAY_SHARE, stroke: 0, dab: 0 });
    }

    fn replay_on(&mut self, dt: f32) {
        let Some(replay) = self.replay.as_mut() else { return };
        if replay.wait > 0.0 {
            replay.wait -= dt;
            return;
        }
        let (started, share) = (arch::cycles(), arch::cycles_per_tick() / replay.share);
        let (mut fresh, mut left) = (Rect::EMPTY, replay.pace);
        while left > 0 && arch::cycles() - started < share {
            let Some(stroke) = self.strokes.get(replay.stroke) else {
                self.replay = None;
                break;
            };
            let part = replay.dab..stroke.dabs.len().min(replay.dab + REPLAY_CHUNK.min(left));
            stroke.ink_part(&mut self.sheet, part.clone());
            fresh = stroke.dabs[part.start.saturating_sub(1)..part.end].iter().fold(fresh, |all, dab| all.union(&dab.bounds()));
            left -= part.len().min(left);
            replay.dab = part.end;
            if replay.dab >= stroke.dabs.len() {
                (replay.stroke, replay.dab) = (replay.stroke + 1, 0);
            }
        }
        self.touch(fresh);
    }

    fn hurry_replay(&mut self) {
        if let Some(replay) = self.replay.as_mut() {
            *replay = Replay { wait: 0.0, pace: usize::MAX, share: HURRIED_SHARE, ..*replay };
        }
    }

    fn begin_stroke(&mut self, (x, y): (f32, f32)) {
        self.settle_unwinding();
        self.pen.0.current = x;
        self.pen.0.velocity = 0.0;
        self.pen.1.current = y;
        self.pen.1.velocity = 0.0;
        self.width_now = self.size.target * 0.8;
        let dabs = Vec::from([Dab::new(x, y, self.width_now)]);
        self.strokes.push(Stroke { color: self.color(), dabs });
        self.inked_to = (x, y);
        self.drawing = true;
        self.ink_from(0);
    }

    fn extend_stroke(&mut self, dt: f32, (x, y): (f32, f32)) {
        self.pen.0.set_target(x);
        self.pen.1.set_target(y);
        self.pen.0.step(dt);
        self.pen.1.step(dt);
        let speed = self.pen.0.velocity.abs().max(self.pen.1.velocity.abs());
        let wanted = self.size.target * (WIDEST - (speed / FAST).min(0.65));
        self.width_now += (wanted - self.width_now) * 0.25;
        sound::hum(Bed::Pen, (speed / FAST).min(1.0) * PEN_LEVEL);

        let now = (self.pen.0.current, self.pen.1.current);
        if (now.0 - self.inked_to.0).abs() + (now.1 - self.inked_to.1).abs() < SPACING {
            return;
        }
        self.lay_dab(now);
    }

    fn finish_stroke(&mut self, at: (f32, f32)) {
        self.drawing = false;
        if at != self.inked_to {
            self.lay_dab(at);
        }
    }

    fn lay_dab(&mut self, at: (f32, f32)) {
        self.inked_to = at;
        let dab = Dab::new(at.0, at.1, self.width_now);
        if let Some(stroke) = self.strokes.last_mut() {
            stroke.dabs.push(dab);
            let last = stroke.dabs.len() - 1;
            self.ink_from(last);
        }
    }

    fn ink_from(&mut self, first: usize) {
        let Some(stroke) = self.strokes.last() else { return };
        stroke.ink(&mut self.sheet, first);
        let fresh = stroke.dabs[first.saturating_sub(1)..]
            .iter()
            .fold(Rect::EMPTY, |all, dab| all.union(&dab.bounds()));
        self.touch(fresh);
    }

    fn redraw_sheet(&mut self, area: Rect) {
        let area = area.intersect(&self.sheet.full_rect());
        self.sheet.clear_rect(area, Color::TRANSPARENT);
        self.sheet.set_clip(area);
        for stroke in self.strokes.iter().filter(|s| s.bounds().intersects(&area)) {
            stroke.ink(&mut self.sheet, 0);
        }
        let full = self.sheet.full_rect();
        self.sheet.set_clip(full);
        self.touch(area);
    }

    fn settle_unwinding(&mut self) {
        if let Some((stroke, _)) = self.unwinding.take() {
            self.touch(stroke.bounds());
        }
    }

    fn undo(&mut self) {
        self.drawing = false;
        self.settle_unwinding();
        if let Some(stroke) = self.strokes.pop() {
            self.replay = self.replay.take().filter(|replay| replay.stroke < self.strokes.len());
            self.redraw_sheet(stroke.bounds());
            sound::sweep(7, 12);
            self.unwinding = Some((stroke, 1.0));
        } else if !self.cleared.is_empty() {
            self.falling = None;
            self.strokes = core::mem::take(&mut self.cleared);
            self.redraw_sheet(self.sheet.full_rect());
        }
    }

    fn clear(&mut self) {
        self.drawing = false;
        self.settle_unwinding();
        if self.strokes.is_empty() {
            return;
        }
        self.replay = None;
        self.cleared = core::mem::take(&mut self.strokes);
        sound::sweep(12, 2);
        let fresh = Surface::new(self.sheet.width(), self.sheet.height());
        let sheet = core::mem::replace(&mut self.sheet, fresh);
        self.falling = Some(Falling { sheet, y: 0.0, speed: -160.0 });
        self.touch(self.everything());
    }

    fn choose(&mut self, i: usize) {
        self.buttons[i].nudge(-12.0);
        if i == CLEAR {
            self.clear();
        } else {
            self.chosen = i;
        }
        self.touch(self.tray());
    }

    fn handle_keys(&mut self, input: &AppInput<'_>) {
        let pressed = |key| input.keys.pressed(key);
        let grow = input.wheel as f32 + pressed(Key::Up) as i32 as f32 - pressed(Key::Down) as i32 as f32;
        if grow != 0.0 {
            self.size.set_target((self.size.target + grow * WHEEL_STEP).clamp(SMALLEST, LARGEST));
        }
        let turn = pressed(Key::Right) as usize + pressed(Key::Left) as usize * ACCENT;
        if turn > 0 {
            self.choose((self.chosen + turn) % (ACCENT + 1));
        }
        if pressed(Key::Char('z')) || pressed(Key::Backspace) {
            self.undo();
        }
        if pressed(Key::Char('c')) {
            self.choose(CLEAR);
        }
    }

    fn animate(&mut self, dt: f32, input: &AppInput<'_>) {
        let hovered = self.button_under(input.cursor).filter(|_| input.hovering && !self.drawing);
        let mut stirring = false;
        for (i, button) in self.buttons.iter_mut().enumerate() {
            button.set_target(if hovered == Some(i) { 1.0 } else { 0.0 });
            if !button.is_resting() {
                button.step(dt);
                if button.is_settled(0.01) {
                    button.rest();
                }
                stirring = true;
            }
        }
        if stirring || self.accent != theme::accent() {
            self.accent = theme::accent();
            self.touch(self.tray().expand(4));
        }

        if let Some((stroke, left)) = self.unwinding.as_mut() {
            *left -= dt / UNWIND_SECONDS;
            let (bounds, done) = (stroke.bounds(), *left <= 0.0);
            self.touch(bounds);
            if done {
                self.unwinding = None;
            }
        }
        if let Some(falling) = self.falling.as_mut() {
            falling.speed += FALL_GRAVITY * dt;
            falling.y += falling.speed * dt;
            if falling.y > self.height as f32 {
                self.falling = None;
            }
            self.touch(self.everything());
        }

        self.size.step(dt);
        let ring = (input.hovering && !self.drawing && !self.on_tray(input.cursor)).then(|| Ring {
            x: input.cursor.0 as i32,
            y: input.cursor.1 as i32,
            r: (self.size.current + 0.5) as i32 + 2,
            color: self.color(),
        });
        if ring != self.ring {
            for ring in [ring, self.ring].into_iter().flatten() {
                self.touch(ring.bounds());
            }
            self.ring = ring;
        }
    }
}

impl App for SketchApp {
    fn pack(&self, into: &mut Packer) {
        into.byte(self.chosen as u8);
        into.real(self.size.target);
        let mut parts = 0;
        let recent = self.strokes.iter().rev().take_while(|stroke| {
            parts += stroke.dabs.len();
            parts <= MOST_PARTS
        });
        for stroke in &self.strokes[self.strokes.len() - recent.count()..] {
            let Color { r, g, b, a } = stroke.color;
            into.bytes(&[r, g, b, a]);
            into.word((stroke.dabs.len() * PART_BYTES) as u32);
            stroke.dabs.iter().flat_map(|dab| dab.parts()).for_each(|part| into.short(part));
        }
    }

    fn unpack(&mut self, from: &mut Unpacker) -> Option<()> {
        self.chosen = (from.byte()? as usize).min(ACCENT);
        self.size = Spring { current: 0.0, ..self.size };
        self.size.set_target(from.real(SMALLEST, LARGEST)?);
        while let Some([r, g, b, a]) = from.bytes(4) {
            let Some(parcel) = from.parcel() else { break };
            let mut parts = Unpacker::new(parcel);
            let next = || Some(Dab::from_parts([parts.short()?, parts.short()?, parts.short()?], LARGEST * WIDEST));
            let dabs: Vec<Dab> = core::iter::from_fn(next).collect();
            if !dabs.is_empty() {
                self.strokes.push(Stroke { color: Color::rgba(*r, *g, *b, *a), dabs });
            }
        }
        self.replay_from_start(REPLAY_DELAY);
        Some(())
    }

    fn title(&self) -> &'static str {
        "Skizze"
    }

    fn painted(&mut self) -> Option<Rect> {
        let dirty = core::mem::replace(&mut self.dirty, Rect::EMPTY);
        (!dirty.is_empty()).then_some(dirty)
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width as i32;
        self.height = height as i32;
        self.falling = None;
        if width > self.sheet.width() || height > self.sheet.height() {
            let roomy = |need: usize, have: usize| need.max(have).next_multiple_of(SHEET_GRAIN);
            let old = self.sheet.full_rect();
            self.sheet.grow(roomy(width, self.sheet.width()), roomy(height, self.sheet.height()));
            let new = self.sheet.full_rect();
            if let Some(replay) = self.replay.take() {
                self.sheet.clear_rect(new, Color::TRANSPARENT);
                self.replay_from_start(replay.wait);
                self.touch(self.everything());
                return;
            }
            self.redraw_sheet(Rect::new(old.x1, 0, new.x1, old.y1));
            self.redraw_sheet(Rect::new(0, old.y1, new.x1, new.y1));
        }
        self.touch(self.everything());
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        if input.clicked || input.keys.iter().any(|event| event.pressed) {
            self.hurry_replay();
        }
        self.replay_on(dt);
        if input.clicked {
            match self.button_under(input.cursor) {
                Some(i) => self.choose(i),
                None if !self.on_tray(input.cursor) => self.begin_stroke(input.cursor),
                None => {}
            }
        }
        if self.drawing && input.held {
            self.extend_stroke(dt / theme::tempo(), input.cursor);
        } else if self.drawing {
            self.finish_stroke(input.cursor);
        }
        self.handle_keys(input);
        self.animate(dt, input);
    }

    fn draw(&self, surface: &mut Surface) {
        let paper = self.everything().expand(-PAPER_INSET);
        shapes::fill_rounded_rect(surface, paper.x0, paper.y0, paper.x1 - paper.x0, paper.y1 - paper.y0, PAPER_CORNER, PAPER);
        self.sheet.blit(surface, 0, 0, 255);
        if let Some((stroke, left)) = self.unwinding.as_ref() {
            stroke.draw(surface, (stroke.dabs.len() as f32 * left.max(0.0)) as usize);
        }
        if let Some(falling) = self.falling.as_ref() {
            falling.sheet.blit(surface, 0, falling.y as i32, 255);
        }
        if let Some(Ring { x, y, r, color }) = self.ring {
            shapes::stroke_circle(surface, x, y, r, 1, color.with_alpha(170));
        }
        self.draw_tray(surface);
    }
}

impl SketchApp {
    fn draw_tray(&self, surface: &mut Surface) {
        let tray = self.tray();
        if !tray.expand(6).intersects(&surface.clip()) {
            return;
        }
        controls::draw_tray(surface, tray);
        for (i, button) in self.buttons.iter().enumerate() {
            let (x, y) = self.button_at(i);
            let swell = 1.0 + 0.24 * button.current.clamp(-0.8, 1.5);
            let r = (DOT * swell + 0.5) as i32;
            if i == CLEAR {
                let arm = r / 2 + 1;
                shapes::fill_circle(surface, x, y, r, Color::rgba(20, 50, 90, 36));
                for (sx, sy) in [(-1, -1), (-1, 1)] {
                    let a = Dab::new((x + sx * arm) as f32, (y + sy * arm) as f32, 1.0);
                    let b = Dab::new((x - sx * arm) as f32, (y - sy * arm) as f32, 1.0);
                    stroke::segment(surface, a, b, Color::LUMEN_INK, |surface, x, y, c| surface.blend_pixel(x, y, c));
                }
                continue;
            }
            let color = INKS.get(i).copied().unwrap_or(theme::accent());
            if i == self.chosen {
                shapes::stroke_circle(surface, x, y, r + 4, 2, color);
            }
            shapes::fill_circle(surface, x, y, r, color);
            shapes::fill_circle(surface, x - r / 3, y - r / 3, (r / 3).max(1), Color::WHITE.with_alpha(120));
        }
    }
}

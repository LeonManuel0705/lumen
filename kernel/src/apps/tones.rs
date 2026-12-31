use crate::anim::{easing, Spring};
use crate::controls::{self, Slider};
use crate::gfx::stroke::{self, Dab};
use crate::gfx::{shapes, Canvas, Color, Rect, Surface};
use crate::input::Key;
use crate::pack::{Packer, Unpacker};
use crate::{rng, sound, theme};

use super::{App, AppInput};

const COLUMNS: usize = 16;
const ROWS: usize = 8;
const EDGE: i32 = 12;
const TRAY_WIDTH: i32 = 268;
const TRAY_HEIGHT: i32 = 38;
const TRAY_BOTTOM: i32 = 12;
const TRAY_GAP: i32 = 12;
const BUTTON_PITCH: i32 = 38;
const TILE_GAP: i32 = 6;
const LOWEST: i32 = 3;
const SLOWEST: f32 = 3.0;
const FASTEST: f32 = 15.0;
const NORMAL_PACE: f32 = 7.5;
const PACE_STEP: f32 = 0.05;
const BEAM: Color = Color::rgba(255, 255, 255, 74);
const BEAM_REACH: i32 = 3;
const LATENCY: f32 = 0.07;
const HORIZON: f32 = 0.045;
const TOO_LATE: f32 = 0.05;
const CATCH_UP: usize = 4;
const HOTTEST: u16 = 1000;
const TAP_HEAT: u16 = 620;
const GROWTH: i32 = 7;
const CHANCE: f32 = 0.13;
const LEVEL: f32 = 0.2;
const PLAY: usize = 0;
const SHUFFLE: usize = 1;
const CLEAR: usize = 2;
const BUTTONS: usize = 3;
const OPENING_TUNE: [u8; COLUMNS] = [
    0b0000_1001, 0, 0b0001_0000, 0, 0b0010_0000, 0, 0b0001_0000, 0b1000_0000,
    0b0000_0101, 0, 0b0000_1000, 0b0010_0000, 0, 0b0001_0000, 0b0100_0000, 0,
];

pub struct TonesApp {
    width: i32,
    height: i32,
    lit: [u8; COLUMNS],
    heat: [[u16; ROWS]; COLUMNS],
    playing: bool,
    beat: f32,
    due: usize,
    pace: Slider,
    painting: Option<bool>,
    under: Option<(usize, usize)>,
    buttons: [Spring; BUTTONS],
    accent: Color,
    warm: Rect,
    dirty: Rect,
}

fn pace_of(value: f32) -> f32 {
    easing::lerp(SLOWEST, FASTEST, value)
}

impl TonesApp {
    pub fn new(width: usize, height: usize) -> Self {
        const HOVER: Spring = Spring::new(0.0, 420.0, 22.0);
        Self {
            width: width as i32,
            height: height as i32,
            lit: OPENING_TUNE,
            heat: [[0; ROWS]; COLUMNS],
            playing: true,
            beat: COLUMNS as f32 - 1.0,
            due: 0,
            pace: Slider::new((NORMAL_PACE - SLOWEST) / (FASTEST - SLOWEST)),
            painting: None,
            under: None,
            buttons: [HOVER; BUTTONS],
            accent: theme::accent(),
            warm: Rect::EMPTY,
            dirty: Rect::EMPTY,
        }
    }

    fn everything(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    fn pitch(&self) -> i32 {
        let across = (self.width - EDGE * 2) / COLUMNS as i32;
        let down = (self.height - EDGE - TRAY_GAP - TRAY_HEIGHT - TRAY_BOTTOM) / ROWS as i32;
        across.min(down).max(TILE_GAP + 4)
    }

    fn board(&self) -> Rect {
        let pitch = self.pitch();
        let (w, h) = (pitch * COLUMNS as i32, pitch * ROWS as i32);
        let room = self.height - TRAY_GAP - TRAY_HEIGHT - TRAY_BOTTOM;
        Rect::from_size((self.width - w) / 2, EDGE + (room - EDGE - h) / 2, w, h)
    }

    fn tile_center(&self, column: usize, row: usize) -> (i32, i32) {
        let (board, pitch) = (self.board(), self.pitch());
        (board.x0 + pitch * column as i32 + pitch / 2, board.y1 - pitch * row as i32 - pitch / 2)
    }

    fn tile_at(&self, (px, py): (f32, f32)) -> Option<(usize, usize)> {
        let board = self.board();
        if px < board.x0 as f32 || py < board.y0 as f32 || px >= board.x1 as f32 || py >= board.y1 as f32 {
            return None;
        }
        let pitch = self.pitch();
        let column = (px as i32 - board.x0) / pitch;
        let row = (board.y1 - 1 - py as i32) / pitch;
        Some((column as usize, row as usize))
    }

    fn tray(&self) -> Rect {
        Rect::from_size((self.width - TRAY_WIDTH) / 2, self.height - TRAY_HEIGHT - TRAY_BOTTOM, TRAY_WIDTH, TRAY_HEIGHT)
    }

    fn button_at(&self, i: usize) -> (i32, i32) {
        let tray = self.tray();
        (tray.x0 + 30 + i as i32 * BUTTON_PITCH, (tray.y0 + tray.y1) / 2)
    }

    fn button_under(&self, (px, py): (f32, f32)) -> Option<usize> {
        let tray = self.tray();
        if py < tray.y0 as f32 || py >= tray.y1 as f32 {
            return None;
        }
        (0..BUTTONS).find(|i| (px - self.button_at(*i).0 as f32).abs() < BUTTON_PITCH as f32 * 0.5)
    }

    fn pace_track(&self) -> Rect {
        let tray = self.tray();
        Rect::new(self.button_at(CLEAR).0 + 34, tray.y0 + 7, tray.x1 - 28, tray.y1 - 7)
    }

    fn is_lit(&self, column: usize, row: usize) -> bool {
        self.lit[column] & 1 << row != 0
    }

    fn touch_tray(&mut self) {
        let tray = self.tray().expand(5);
        self.dirty = self.dirty.union(&tray);
    }

    fn paint(&mut self, (column, row): (usize, usize), on: bool) {
        if self.is_lit(column, row) == on {
            return;
        }
        self.lit[column] ^= 1 << row;
        self.heat[column][row] = self.heat[column][row].max(TAP_HEAT);
        if on && !self.playing {
            sound::strike(LOWEST + row as i32, 0.7);
        }
    }

    fn choose(&mut self, button: usize) {
        self.buttons[button].nudge(-12.0);
        match button {
            PLAY => self.playing = !self.playing,
            SHUFFLE => self.shuffle(),
            _ => self.lit = [0; COLUMNS],
        }
        self.dirty = self.everything();
    }

    fn shuffle(&mut self) {
        for column in 0..COLUMNS {
            self.lit[column] = (0..ROWS).filter(|_| rng::unit() < CHANCE).fold(0, |all, row| all | 1 << row);
            for row in 0..ROWS {
                if self.is_lit(column, row) {
                    self.heat[column][row] = TAP_HEAT;
                }
            }
        }
    }

    fn set_pace(&mut self, value: f32) {
        self.pace.set(value);
        self.touch_tray();
    }

    fn handle_input(&mut self, input: &AppInput<'_>) {
        let pressed = |key| input.keys.pressed(key);
        if input.clicked {
            let track = self.pace_track().expand(8);
            if let Some(tile) = self.tile_at(input.cursor) {
                self.painting = Some(!self.is_lit(tile.0, tile.1));
            } else if let Some(button) = self.button_under(input.cursor) {
                self.choose(button);
            } else if track.contains(input.cursor.0.max(0.0) as usize, input.cursor.1.max(0.0) as usize) {
                self.pace.hold(true);
            }
        }
        if !input.held {
            self.painting = None;
            self.pace.hold(false);
        }
        if let (Some(on), Some(tile)) = (self.painting, self.tile_at(input.cursor)) {
            self.paint(tile, on);
        }
        if self.pace.is_held() {
            self.pace.follow(self.pace_track(), input.cursor.0);
            self.touch_tray();
        }
        for (key, button) in [(Key::Space, PLAY), (Key::Char('r'), SHUFFLE), (Key::Char('c'), CLEAR)] {
            if pressed(key) {
                self.choose(button);
            }
        }
        let faster = input.wheel + pressed(Key::Right) as i32 - pressed(Key::Left) as i32;
        if faster != 0 {
            self.set_pace(self.pace.value() + faster as f32 * PACE_STEP);
        }
    }

    fn advance_music(&mut self, dt: f32) {
        if !self.playing {
            return;
        }
        let pace = pace_of(self.pace.value());
        let before = self.beat;
        self.beat = easing::fraction((before + dt * pace) / COLUMNS as f32) * COLUMNS as f32;
        let column = self.beat as usize % COLUMNS;
        if column != before as usize % COLUMNS {
            for row in 0..ROWS {
                if self.is_lit(column, row) {
                    self.heat[column][row] = HOTTEST;
                }
            }
        }

        for _ in 0..CATCH_UP {
            let mut gap = self.due as f32 - self.beat;
            if gap < -(COLUMNS as f32) * 0.5 {
                gap += COLUMNS as f32;
            }
            let ahead = gap / (pace * theme::tempo()) - LATENCY;
            if ahead > HORIZON {
                break;
            }
            if ahead > -TOO_LATE {
                self.sound_column(ahead);
            }
            self.due = (self.due + 1) % COLUMNS;
        }
    }

    fn sound_column(&self, delay: f32) {
        let chord = self.lit[self.due].count_ones().max(1) as f32;
        for row in (0..ROWS).filter(|row| self.is_lit(self.due, *row)) {
            sound::music(LOWEST + row as i32, LEVEL * (1.0 - 0.08 * chord), delay);
        }
    }

    fn spread_heat(&mut self) {
        let before = self.heat;
        for column in 0..COLUMNS {
            for row in 0..ROWS {
                let at = |dc: i32, dr: i32| {
                    let (c, r) = (column as i32 + dc, row as i32 + dr);
                    let inside = (0..COLUMNS as i32).contains(&c) && (0..ROWS as i32).contains(&r);
                    if inside { before[c as usize][r as usize] as u32 } else { 0 }
                };
                let around = at(-1, 0) + at(1, 0) + at(0, -1) + at(0, 1);
                self.heat[column][row] = ((at(0, 0) * 214 + around * 10) / 256).saturating_sub(3) as u16;
            }
        }
    }

    fn warm_area(&self) -> Rect {
        let half = self.pitch() / 2 + GROWTH;
        let mut area = Rect::EMPTY;
        for column in 0..COLUMNS {
            for row in 0..ROWS {
                if self.heat[column][row] > 0 {
                    let (x, y) = self.tile_center(column, row);
                    area = area.union(&Rect::from_size(x - half, y - half, half * 2, half * 2));
                }
            }
        }
        area
    }

    fn beams(&self) -> [Rect; 2] {
        let (board, pitch) = (self.board(), self.pitch());
        let x = board.x0 + (self.beat * pitch as f32) as i32;
        let whole = Rect::new(x, board.y0 - BEAM_REACH, x + pitch, board.y1 + BEAM_REACH);
        [whole, whole.translate(board.x0 - board.x1, 0)]
    }

    fn draw_tile(&self, surface: &mut Surface, column: usize, row: usize) {
        let heat = self.heat[column][row] as i32;
        let side = self.pitch() - TILE_GAP + heat * GROWTH / HOTTEST as i32;
        let (x, y) = self.tile_center(column, row);
        let (left, top) = (x - side / 2, y - side / 2);
        if !Rect::from_size(left, top, side, side).intersects(&surface.clip()) {
            return;
        }
        let glare = (heat * 210 / HOTTEST as i32) as u8;
        let color = if self.is_lit(column, row) {
            let pale = Color::lerp(self.accent, Color::WHITE, (row * 9) as u8);
            Color::lerp(pale, Color::WHITE, glare)
        } else {
            let touched = self.under == Some((column, row));
            Color::WHITE.with_alpha(if touched { 120 } else { 54 }.max(glare / 2 + 54))
        };
        shapes::fill_rounded_rect(surface, left, top, side, side, side * 3 / 10, color);
    }

    fn draw_tray(&self, surface: &mut Surface) {
        controls::draw_tray(surface, self.tray());
        for (i, spring) in self.buttons.iter().enumerate() {
            let (x, y) = self.button_at(i);
            let swell = 1.0 + 0.2 * spring.current.clamp(-0.8, 1.5);
            if i == PLAY {
                shapes::fill_circle(surface, x, y, (15.0 * swell) as i32, self.accent.with_alpha(170));
            }
            let mut line = |from: (f32, f32), to: (f32, f32), r: f32| {
                let dab = |at: (f32, f32)| Dab::new(x as f32 + at.0 * swell, y as f32 + at.1 * swell, r);
                stroke::segment(surface, dab(from), dab(to), Color::LUMEN_INK, |s, px, py, c| s.blend_pixel(px, py, c));
            };
            match (i, self.playing) {
                (PLAY, true) => {
                    line((-3.4, -5.0), (-3.4, 5.0), 1.6);
                    line((3.4, -5.0), (3.4, 5.0), 1.6);
                }
                (PLAY, false) => {
                    line((-1.0, 0.0), (1.6, 0.0), 2.6);
                    for (from, to) in [((-3.0, -4.6), (4.6, 0.0)), ((4.6, 0.0), (-3.0, 4.6)), ((-3.0, 4.6), (-3.0, -4.6))] {
                        line(from, to, 1.7);
                    }
                }
                (SHUFFLE, _) => {
                    for spot in [(-5.0, 4.0), (0.0, -4.5), (5.0, 1.0)] {
                        line(spot, spot, 2.4);
                    }
                }
                _ => {
                    line((-4.4, -4.4), (4.4, 4.4), 1.2);
                    line((4.4, -4.4), (-4.4, 4.4), 1.2);
                }
            }
        }
        let normal = (NORMAL_PACE - SLOWEST) / (FASTEST - SLOWEST);
        self.pace.draw(surface, self.pace_track(), Some(normal));
    }
}

impl App for TonesApp {
    fn pack(&self, into: &mut Packer) {
        into.bytes(&self.lit);
        into.flag(self.playing);
        into.real(self.pace.value());
    }

    fn unpack(&mut self, from: &mut Unpacker) -> Option<()> {
        self.lit.copy_from_slice(from.bytes(COLUMNS)?);
        self.playing = from.flag()?;
        self.pace = Slider::new(from.real(0.0, 1.0)?);
        Some(())
    }

    fn title(&self) -> &'static str {
        "Klang"
    }

    fn painted(&mut self) -> Option<Rect> {
        let warm = self.warm_area();
        let cooled = core::mem::replace(&mut self.warm, warm);
        let mut ink = core::mem::replace(&mut self.dirty, Rect::EMPTY).union(&warm).union(&cooled);
        if self.playing {
            let board = self.board().expand(BEAM_REACH);
            ink = self.beams().iter().fold(ink, |ink, beam| ink.union(&beam.intersect(&board)));
        }
        (!ink.is_empty()).then_some(ink)
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width as i32;
        self.height = height as i32;
        self.dirty = self.everything();
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        self.handle_input(input);
        self.advance_music(dt);
        self.spread_heat();

        let under = self.tile_at(input.cursor).filter(|_| input.hovering);
        if under != self.under {
            self.under = under;
            self.dirty = self.dirty.union(&self.board().expand(GROWTH));
        }
        if self.accent != theme::accent() {
            self.accent = theme::accent();
            self.dirty = self.everything();
        }
        let hovered = self.button_under(input.cursor).filter(|_| input.hovering);
        let mut stirring = self.pace.step(dt);
        for (i, button) in self.buttons.iter_mut().enumerate() {
            button.set_target(if hovered == Some(i) { 1.0 } else { 0.0 });
            stirring |= controls::advance(button, dt);
        }
        if stirring {
            self.touch_tray();
        }
    }

    fn draw(&self, surface: &mut Surface) {
        if self.playing {
            let clip = surface.clip();
            surface.set_clip(clip.intersect(&self.board().expand(BEAM_REACH)));
            for beam in self.beams() {
                shapes::fill_rounded_rect(surface, beam.x0, beam.y0, beam.x1 - beam.x0, beam.y1 - beam.y0, 8, BEAM);
            }
            surface.set_clip(clip);
        }
        for column in 0..COLUMNS {
            for row in 0..ROWS {
                self.draw_tile(surface, column, row);
            }
        }
        if self.tray().expand(5).intersects(&surface.clip()) {
            self.draw_tray(surface);
        }
    }
}

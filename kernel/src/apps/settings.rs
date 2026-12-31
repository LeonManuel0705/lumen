use alloc::string::String;
use core::fmt::Write;

use crate::anim::Spring;
use crate::controls::{Slider, Switch};
use crate::gfx::{font_data, shapes, text, Color, Rect, Surface};
use crate::input::Key;
use crate::sky::Sky;
use crate::{sound, theme};

use super::{App, AppInput};

const MARGIN: i32 = 12;
const LABEL_X: i32 = 26;
const ROWS: usize = 6;
const SKY: usize = 0;
const TEMPO: usize = 1;
const BOUNCE: usize = 2;
const VOLUME: usize = 3;
const SECONDS: usize = 4;
const TWELVE: usize = 5;
const LABELS: [&str; ROWS] = ["Himmel", "Tempo", "Federung", "Ton", "Sekunden", "12 Stunden"];
const SLIDERS: [usize; 3] = [TEMPO, BOUNCE, VOLUME];
const VOLUME_NOTES: f32 = 10.0;
const LOWEST_NOTE: i32 = 5;

const SKIES: usize = Sky::ALL.len() + 1;
const SKY_PITCH: i32 = 42;
const SKY_RADIUS: f32 = 13.0;
const SLIDER_WIDTH: i32 = 170;
const NUMBER_WIDTH: i32 = 62;
const SNAP: f32 = 0.025;
const STEP: f32 = 0.05;
const REST: f32 = 0.002;

pub struct SettingsApp {
    width: i32,
    height: i32,
    sliders: [Slider; SLIDERS.len()],
    seconds: Switch,
    twelve: Switch,
    sky: usize,
    sky_ring: Spring,
    skies: [Spring; SKIES],
    row: usize,
    pointer: (f32, f32),
    glow_y: Spring,
    glow: Spring,
    accent: Color,
    dirty: bool,
}

fn tempo_to_slider(tempo: f32) -> f32 {
    (tempo - theme::SLOWEST_TEMPO) / (theme::FASTEST_TEMPO - theme::SLOWEST_TEMPO)
}

fn slider_to_tempo(value: f32) -> f32 {
    theme::SLOWEST_TEMPO + value * (theme::FASTEST_TEMPO - theme::SLOWEST_TEMPO)
}

fn snapped(value: f32, normal: f32) -> f32 {
    if (value - normal).abs() < SNAP { normal } else { value }
}

impl SettingsApp {
    pub fn new(width: usize, height: usize) -> Self {
        const HOVER: Spring = Spring::new(0.0, 420.0, 22.0);
        let sky = theme::chosen_sky()
            .and_then(|sky| Sky::ALL.iter().position(|s| *s == sky))
            .map_or(0, |i| i + 1);
        let mut app = Self {
            width: width as i32,
            height: height as i32,
            sliders: [tempo_to_slider(theme::tempo_goal()), theme::bounce(), theme::volume()].map(Slider::new),
            seconds: Switch::new(theme::seconds()),
            twelve: Switch::new(theme::twelve_hour()),
            sky,
            sky_ring: Spring::new(sky as f32, 300.0, 24.0),
            skies: [HOVER; SKIES],
            row: 0,
            pointer: (0.0, 0.0),
            glow_y: Spring::new(0.0, 420.0, 34.0),
            glow: Spring::new(0.0, 200.0, 26.0),
            accent: theme::accent(),
            dirty: true,
        };
        app.glow_y = Spring::new(app.row_center(0) as f32, 420.0, 34.0);
        app
    }

    fn row_height(&self) -> i32 {
        (self.height - MARGIN * 2) / ROWS as i32
    }

    fn row_center(&self, row: usize) -> i32 {
        MARGIN + self.row_height() * row as i32 + self.row_height() / 2
    }

    fn row_under(&self, (px, py): (f32, f32)) -> Option<usize> {
        if px < 0.0 || px >= self.width as f32 || py < MARGIN as f32 {
            return None;
        }
        let row = (py as i32 - MARGIN) / self.row_height().max(1);
        (row < ROWS as i32).then_some(row as usize)
    }

    fn right(&self) -> i32 {
        self.width - LABEL_X
    }

    fn track(&self, row: usize) -> Rect {
        let right = self.right() - NUMBER_WIDTH;
        let width = SLIDER_WIDTH.min(right - 130);
        Rect::from_size(right - width, self.row_center(row) - 12, width, 24)
    }

    fn sky_x(&self, position: f32) -> i32 {
        let first = self.right() - (SKIES as i32 - 1) * SKY_PITCH - SKY_RADIUS as i32 - 3;
        first + (position * SKY_PITCH as f32 + 0.5) as i32
    }

    fn sky_under(&self, (px, _): (f32, f32)) -> Option<usize> {
        (0..SKIES).find(|i| (px - self.sky_x(*i as f32) as f32).abs() < SKY_PITCH as f32 * 0.5)
    }

    fn choose_sky(&mut self, i: usize) {
        self.sky = i;
        self.sky_ring.set_target(i as f32);
        self.skies[i].nudge(-12.0);
        sound::strike(LOWEST_NOTE + i as i32, 0.6);
        theme::choose_sky(i.checked_sub(1).map(|i| Sky::ALL[i]));
        self.dirty = true;
    }

    fn slider(&mut self, row: usize) -> &mut Slider {
        &mut self.sliders[row - TEMPO]
    }

    fn normal(row: usize) -> f32 {
        match row {
            TEMPO => tempo_to_slider(theme::NORMAL_TEMPO),
            BOUNCE => theme::NORMAL_BOUNCE,
            _ => theme::NORMAL_VOLUME,
        }
    }

    fn slide(&mut self, row: usize, value: f32) {
        self.slider(row).set(snapped(value, Self::normal(row)));
        let value = self.slider(row).value();
        match row {
            TEMPO => theme::set_tempo(slider_to_tempo(value)),
            BOUNCE => theme::set_bounce(value),
            _ => {
                let note = |volume: f32| (volume * VOLUME_NOTES + 0.5) as i32;
                let before = theme::volume();
                theme::set_volume(value);
                if note(before) != note(value) {
                    sound::chime(LOWEST_NOTE + note(value));
                }
            }
        }
        self.dirty = true;
    }

    fn flip(&mut self, row: usize) {
        let on = if row == SECONDS {
            theme::set_seconds(self.seconds.flip());
            theme::seconds()
        } else {
            theme::set_twelve_hour(self.twelve.flip());
            theme::twelve_hour()
        };
        sound::strike(if on { 10 } else { 7 }, 0.5);
    }

    fn press(&mut self, at: (f32, f32)) {
        let Some(row) = self.row_under(at) else { return };
        self.row = row;
        match row {
            SKY => {
                if let Some(i) = self.sky_under(at) {
                    self.choose_sky(i);
                }
            }
            TEMPO | BOUNCE | VOLUME => {
                let reach = self.track(row).expand(12);
                if at.0 >= reach.x0 as f32 && at.0 < reach.x1 as f32 {
                    self.slider(row).hold(true);
                }
            }
            _ => self.flip(row),
        }
    }

    fn follow_pointer(&mut self, px: f32) {
        for row in SLIDERS {
            let track = self.track(row);
            let slider = self.slider(row);
            if slider.is_held() {
                slider.follow(track, px);
                let value = slider.value();
                self.slide(row, value);
            }
        }
    }

    fn adjust(&mut self, row: usize, by: i32) {
        match row {
            SKY => self.choose_sky((self.sky as i32 + by).rem_euclid(SKIES as i32) as usize),
            TEMPO | BOUNCE | VOLUME => {
                let value = self.slider(row).value() + by as f32 * STEP;
                self.slide(row, value);
            }
            _ => self.flip(row),
        }
    }

    fn handle_keys(&mut self, input: &AppInput<'_>) -> bool {
        let pressed = |key| input.keys.pressed(key);
        let down = pressed(Key::Down) as usize + pressed(Key::Up) as usize * (ROWS - 1);
        self.row = (self.row + down) % ROWS;
        let across = pressed(Key::Right) as i32 - pressed(Key::Left) as i32;
        if across != 0 {
            self.adjust(self.row, across);
        }
        if pressed(Key::Space) || pressed(Key::Enter) {
            self.adjust(self.row, 1);
        }
        if input.wheel != 0 {
            if let Some(row) = self.row_under(input.cursor).filter(|row| SLIDERS.contains(row)) {
                self.adjust(row, input.wheel);
            }
        }
        down > 0 || across != 0
    }
}

impl App for SettingsApp {
    fn title(&self) -> &'static str {
        "Einstellungen"
    }

    fn painted(&mut self) -> Option<Rect> {
        let full = Rect::new(0, 0, self.width, self.height);
        core::mem::take(&mut self.dirty).then_some(full)
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width as i32;
        self.height = height as i32;
        self.glow_y.current = self.row_center(self.row) as f32;
        self.dirty = true;
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        if input.clicked {
            self.press(input.cursor);
        }
        if !input.held {
            self.sliders.iter_mut().for_each(|slider| slider.hold(false));
        }
        self.follow_pointer(input.cursor.0);
        self.slider(VOLUME).set(theme::volume());
        let by_keys = self.handle_keys(input);

        let hovered = self.row_under(input.cursor).filter(|_| input.hovering);
        if input.cursor != self.pointer {
            self.pointer = input.cursor;
            self.row = hovered.filter(|_| !input.held).unwrap_or(self.row);
        }
        if by_keys {
            self.glow.nudge(6.0);
        }
        self.glow.set_target(if hovered.is_some() { 1.0 } else { 0.45 });
        self.glow_y.set_target(self.row_center(self.row) as f32);
        let near = hovered.filter(|row| *row == SKY).and_then(|_| self.sky_under(input.cursor));
        for (i, sky) in self.skies.iter_mut().enumerate() {
            sky.set_target(if near == Some(i) { 1.0 } else { 0.0 });
        }

        self.dirty |= self.seconds.step(dt) | self.twelve.step(dt);
        for slider in self.sliders.iter_mut() {
            self.dirty |= slider.step(dt);
        }
        self.dirty |= self.accent != theme::accent();
        self.accent = theme::accent();
        let springs = [&mut self.glow, &mut self.glow_y, &mut self.sky_ring];
        for spring in springs.into_iter().chain(self.skies.iter_mut()) {
            if spring.is_resting() {
                continue;
            }
            spring.step(dt);
            if spring.is_settled(REST) {
                spring.rest();
            }
            self.dirty = true;
        }
    }

    fn draw(&self, surface: &mut Surface) {
        let font = &font_data::FONT_UI;
        let ink = Color::LUMEN_INK;
        let half = self.row_height() / 2 - 3;
        let glow = Color::WHITE.with_alpha((self.glow.current.clamp(0.0, 1.2) * 76.0) as u8);
        let glow_y = self.glow_y.current as i32;
        shapes::fill_rounded_rect(surface, MARGIN, glow_y - half, self.width - MARGIN * 2, half * 2, 14, glow);

        for (row, label) in LABELS.iter().enumerate() {
            text::draw_text(surface, font, label, LABEL_X, self.row_center(row) + 7, ink.with_alpha(225));
        }

        self.draw_skies(surface);
        for (row, slider) in SLIDERS.into_iter().zip(&self.sliders) {
            slider.draw(surface, self.track(row), Some(Self::normal(row)));
            let value = if row == TEMPO { slider_to_tempo(slider.value()) } else { slider.value() };
            let mut number = String::new();
            let _ = write!(number, "{} %", (value * 100.0 + 0.5) as i32);
            let x = self.right() - text::measure(font, &number);
            text::draw_text(surface, font, &number, x, self.row_center(row) + 7, ink.with_alpha(150));
        }
        self.seconds.draw(surface, self.right(), self.row_center(SECONDS));
        self.twelve.draw(surface, self.right(), self.row_center(TWELVE));
    }
}

impl SettingsApp {
    fn draw_skies(&self, surface: &mut Surface) {
        let cy = self.row_center(SKY);
        let ring_x = self.sky_x(self.sky_ring.current);
        shapes::stroke_circle(surface, ring_x, cy, SKY_RADIUS as i32 + 4, 2, theme::accent());
        for (i, spring) in self.skies.iter().enumerate() {
            let x = self.sky_x(i as f32);
            let r = (SKY_RADIUS * (1.0 + 0.16 * spring.current.clamp(-0.8, 1.4)) + 0.5) as i32;
            let look = i.checked_sub(1).map(|i| Sky::ALL[i].palette());
            let (top, bottom) = look.map_or((Color::WHITE, Color::rgb(206, 220, 238)), |p| (Color::lerp(p.top, p.mid, 70), p.bottom));
            shapes::fill_rounded_rect_vgrad(surface, x - r, cy - r, r * 2, r * 2, r, top, bottom);
            if look.is_none() {
                self.draw_dial(surface, x, cy);
            }
        }
    }

    fn draw_dial(&self, surface: &mut Surface, x: i32, y: i32) {
        shapes::fill_rounded_rect(surface, x - 1, y - 7, 2, 8, 1, Color::LUMEN_INK);
        shapes::fill_rounded_rect(surface, x - 1, y - 1, 7, 2, 1, Color::LUMEN_INK);
    }
}

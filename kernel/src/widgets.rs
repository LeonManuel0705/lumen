use crate::anim::easing;
use crate::gfx::text::{self, Font};
use crate::gfx::{Canvas, Color, Rect};

const ROLL_SECONDS: f32 = 0.28;

pub struct RollingClock {
    font: &'static Font,
    show_seconds: bool,
    twelve_hour: bool,
    day_seconds: u32,
    chars: [u8; 8],
    prev: [u8; 8],
    anim: [f32; 8],
    moved_this_frame: [bool; 8],
}

impl RollingClock {
    pub const fn new(font: &'static Font, show_seconds: bool) -> Self {
        Self {
            font,
            show_seconds,
            twelve_hour: false,
            day_seconds: 0,
            chars: [0; 8],
            prev: [0; 8],
            anim: [1.0; 8],
            moved_this_frame: [false; 8],
        }
    }

    fn len(&self) -> usize {
        if self.show_seconds { 8 } else { 5 }
    }

    pub fn set(&mut self, day_seconds: u32) {
        self.moved_this_frame = [false; 8];
        self.day_seconds = day_seconds;
        let h = match (day_seconds / 3600) % 24 {
            hour if !self.twelve_hour => hour,
            hour => (hour + 11) % 12 + 1,
        };
        let m = (day_seconds / 60) % 60;
        let s = day_seconds % 60;
        let new = [
            b'0' + (h / 10) as u8, b'0' + (h % 10) as u8, b':',
            b'0' + (m / 10) as u8, b'0' + (m % 10) as u8, b':',
            b'0' + (s / 10) as u8, b'0' + (s % 10) as u8,
        ];
        if self.chars[0] == 0 {
            self.chars = new;
            self.prev = new;
            return;
        }
        for i in 0..self.len() {
            if new[i] != self.chars[i] {
                self.prev[i] = self.chars[i];
                self.anim[i] = 0.0;
            }
        }
        self.chars = new;
    }

    pub fn toggle_seconds(&mut self) {
        self.show_seconds = !self.show_seconds;
        self.prev = self.chars;
        self.anim = [0.0; 8];
    }

    pub fn toggle_twelve_hour(&mut self) {
        self.twelve_hour = !self.twelve_hour;
        self.set(self.day_seconds);
    }

    pub fn shows_seconds(&self) -> bool {
        self.show_seconds
    }

    pub fn is_twelve_hour(&self) -> bool {
        self.twelve_hour
    }

    pub fn update(&mut self, dt: f32) {
        for (a, moved) in self.anim.iter_mut().zip(self.moved_this_frame.iter_mut()) {
            if *a < 1.0 {
                *moved = true;
            }
            *a = (*a + dt / ROLL_SECONDS).min(1.0);
        }
    }

    pub fn width(&self) -> i32 {
        let cell = self.font.digit_advance as i32;
        let colon_adv = self.font.glyph(':').map(|g| g.advance as i32).unwrap_or(8);
        let colons = if self.show_seconds { 2 } else { 1 };
        (self.len() as i32 - colons) * cell + colons * colon_adv
    }

    pub fn digit_height(&self) -> i32 {
        self.font.glyph('0').map(|g| g.h as i32).unwrap_or(20)
    }

    pub fn changed_rect(&self, center_x: i32, baseline: i32) -> Rect {
        self.cells_rect(center_x, baseline, |i, colon| {
            colon || self.anim[i] < 1.0 || self.moved_this_frame[i]
        })
    }

    pub fn full_rect(&self, center_x: i32, baseline: i32) -> Rect {
        self.cells_rect(center_x, baseline, |_, _| true)
    }

    fn cells_rect(&self, center_x: i32, baseline: i32, include: impl Fn(usize, bool) -> bool) -> Rect {
        if self.chars[0] == 0 {
            return Rect::EMPTY;
        }
        let font = self.font;
        let cell = font.digit_advance as i32;
        let colon_adv = font.glyph(':').map(|g| g.advance as i32).unwrap_or(8);
        let digit_h = self.digit_height();
        let lift = (digit_h as f32 * 0.65) as i32;
        let mut pen = center_x - self.width() / 2;
        let mut changed = Rect::EMPTY;

        for i in 0..self.len() {
            let colon = self.chars[i] as char == ':';
            let advance = if colon { colon_adv } else { cell };
            if include(i, colon) {
                changed = changed.union(&Rect::new(
                    pen - 4,
                    baseline - digit_h - lift - 4,
                    pen + advance + 4,
                    baseline + lift + 6,
                ));
            }
            pen += advance;
        }
        changed
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw<C: Canvas>(&self, fb: &mut C, center_x: i32, baseline: i32, ink: Color, master: f32, pulse: f32) {
        if master <= 0.01 || self.chars[0] == 0 {
            return;
        }
        let font = self.font;
        let cell = font.digit_advance as i32;
        let colon_adv = font.glyph(':').map(|g| g.advance as i32).unwrap_or(8);
        let digit_h = self.digit_height();
        let lift = (digit_h as f32 * 0.65) as i32;
        let mut pen = center_x - self.width() / 2;

        for i in 0..self.len() {
            let c = self.chars[i] as char;
            if c == ':' {
                let alpha = (master * (140.0 + 90.0 * pulse)) as u8;
                glyph_embossed(fb, font, ':', pen, baseline, ink.with_alpha(alpha));
                pen += colon_adv;
                continue;
            }
            let centered = |ch: char| pen + (cell - font.glyph(ch).map(|g| g.advance as i32).unwrap_or(cell)) / 2;
            let p = self.anim[i];
            if p >= 1.0 {
                glyph_embossed(fb, font, c, centered(c), baseline, ink.with_alpha((master * 235.0) as u8));
            } else {
                let pe = easing::ease_out_quad(p);
                let prev = self.prev[i] as char;
                let off_old = (-pe * lift as f32) as i32;
                let off_new = ((1.0 - pe) * lift as f32) as i32;
                glyph_embossed(fb, font, prev, centered(prev), baseline + off_old, ink.with_alpha((master * (1.0 - pe) * 235.0) as u8));
                glyph_embossed(fb, font, c, centered(c), baseline + off_new, ink.with_alpha((master * pe * 235.0) as u8));
            }
            pen += cell;
        }
    }
}

fn emboss(ink: Color) -> Color {
    let edge = if ink.r > 128 { Color::BLACK } else { Color::WHITE };
    edge.with_alpha((ink.a as u32 * 70 / 255) as u8)
}

pub fn glyph_embossed<C: Canvas>(fb: &mut C, font: &Font, c: char, x: i32, baseline: i32, ink: Color) {
    if ink.a < 4 {
        return;
    }
    text::draw_char(fb, font, c, x, baseline + 1, emboss(ink));
    text::draw_char(fb, font, c, x, baseline, ink);
}

pub fn text_embossed<C: Canvas>(fb: &mut C, font: &'static Font, s: &str, center_x: i32, baseline: i32, alpha: u8) {
    text_tinted(fb, font, s, center_x, baseline, Color::LUMEN_INK.with_alpha(alpha));
}

pub fn text_tinted<C: Canvas>(fb: &mut C, font: &'static Font, s: &str, center_x: i32, baseline: i32, ink: Color) {
    if ink.a < 4 {
        return;
    }
    let x = center_x - text::measure(font, s) / 2;
    text::draw_text(fb, font, s, x, baseline + 1, emboss(ink));
    text::draw_text(fb, font, s, x, baseline, ink);
}

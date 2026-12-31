use alloc::string::String;
use core::fmt::Write;

use crate::anim::Spring;
use crate::gfx::{font_data, shapes, Canvas, Color, Rect, Surface};
use crate::input::Key;
use crate::{rng, sound, theme, widgets};

use super::{App, AppInput};

const MARGIN: i32 = 14;
const SIDE_WIDTH: i32 = 118;
const BAR_HEIGHT: i32 = 18;
const FIELD_CORNER: i32 = 12;
const HANDLE: f32 = 9.0;
const DROP: f32 = 34.0;
const SWATCH: f32 = 11.0;
const SWATCH_PITCH: i32 = 34;
const HUES: f32 = 6.0;
const WHEEL_HUE: f32 = 0.16;
const KEY_STEP: f32 = 0.06;
const REST: f32 = 0.002;

const LOWEST_SWATCH: i32 = 6;
const SWATCHES: [Color; 6] = [
    theme::AMBER,
    Color::rgb(255, 132, 108),
    Color::rgb(255, 128, 178),
    Color::rgb(166, 138, 255),
    Color::rgb(92, 172, 255),
    Color::rgb(92, 214, 164),
];

#[derive(Copy, Clone, PartialEq, Eq)]
enum Grab {
    None,
    Field,
    Bar,
}

pub struct ColoursApp {
    width: i32,
    height: i32,
    hue: Spring,
    saturation: Spring,
    value: Spring,
    grip: Spring,
    wobble: Spring,
    swatches: [Spring; SWATCHES.len()],
    grab: Grab,
    gripped: Grab,
    field: Surface,
    bar: Surface,
    field_hue: Color,
    shown: Color,
    dirty: bool,
}

impl ColoursApp {
    pub fn new(width: usize, height: usize) -> Self {
        const HOVER: Spring = Spring::new(0.0, 420.0, 24.0);
        let (h, s, v) = to_hsv(theme::accent_goal());
        let mut app = Self {
            width: width as i32,
            height: height as i32,
            hue: Spring::new(h, 230.0, 26.0),
            saturation: Spring::new(s, 230.0, 24.0),
            value: Spring::new(v, 230.0, 24.0),
            grip: Spring::new(0.0, 420.0, 22.0),
            wobble: Spring::new(0.0, 260.0, 11.0),
            swatches: [HOVER; SWATCHES.len()],
            grab: Grab::None,
            gripped: Grab::None,
            field: Surface::new(1, 1),
            bar: Surface::new(1, 1),
            field_hue: Color::TRANSPARENT,
            shown: theme::accent_goal(),
            dirty: true,
        };
        app.lay_out();
        app
    }

    fn field_rect(&self) -> Rect {
        let w = (self.width - SIDE_WIDTH - MARGIN * 2).max(24);
        let h = (self.height - MARGIN * 3 - BAR_HEIGHT).max(24);
        Rect::from_size(MARGIN, MARGIN, w, h)
    }

    fn bar_rect(&self) -> Rect {
        let field = self.field_rect();
        Rect::from_size(field.x0, field.y1 + MARGIN, field.x1 - field.x0, BAR_HEIGHT)
    }

    fn side_center(&self) -> i32 {
        self.width - SIDE_WIDTH / 2
    }

    fn swatch_at(&self, i: usize) -> (i32, i32) {
        let (col, row) = (i as i32 % 3 - 1, i as i32 / 3);
        (self.side_center() + col * SWATCH_PITCH, self.height - MARGIN - 24 - (1 - row) * SWATCH_PITCH)
    }

    fn lay_out(&mut self) {
        let field = self.field_rect();
        self.field.resize((field.x1 - field.x0) as usize, (field.y1 - field.y0) as usize);
        self.field_hue = Color::TRANSPARENT;
        let w = (field.x1 - field.x0) as usize;
        self.bar.resize(w, BAR_HEIGHT as usize);
        for y in 0..BAR_HEIGHT as usize {
            for (x, slot) in self.bar.row_mut(y).iter_mut().enumerate() {
                *slot = hue_color((x * 1536 / w) as u32);
            }
        }
        self.bar.round_corners(BAR_HEIGHT / 2, true, true);
        self.dirty = true;
    }

    fn paint_field(&mut self) {
        let hue = hue_color((self.hue.current.clamp(0.0, HUES) * 256.0) as u32);
        if hue == self.field_hue {
            return;
        }
        self.field_hue = hue;
        let (w, h) = (self.field.width() as i32, self.field.height() as i32);
        for y in 0..h {
            let light = ((h - 1 - y) * 255 / (h - 1).max(1)) as u32;
            let end = [hue.r, hue.g, hue.b].map(|c| (c as u32 * light / 255) as i32);
            let start = (light as i32) << 16;
            let step = end.map(|c| ((c << 16) - start) / w);
            let mut now = [start; 3];
            for slot in self.field.row_mut(y as usize) {
                *slot = Color::rgb((now[0] >> 16) as u8, (now[1] >> 16) as u8, (now[2] >> 16) as u8);
                for (c, s) in now.iter_mut().zip(step) {
                    *c += s;
                }
            }
        }
        self.field.round_corners(FIELD_CORNER, true, true);
    }

    fn color(&self) -> Color {
        from_hsv(
            self.hue.current.clamp(0.0, HUES),
            self.saturation.current.clamp(0.0, 1.0),
            self.value.current.clamp(0.0, 1.0),
        )
    }

    fn pick(&mut self, swatch: usize) {
        self.aim(SWATCHES[swatch]);
        sound::strike(LOWEST_SWATCH + swatch as i32, 0.7);
    }

    fn aim(&mut self, c: Color) {
        let (h, s, v) = to_hsv(c);
        if s > 0.0 {
            self.hue.set_target(h);
        }
        self.saturation.set_target(s);
        self.value.set_target(v);
        self.wobble.nudge(9.0);
    }

    fn follow(&mut self, (px, py): (f32, f32)) {
        let along = |v: f32, from: i32, to: i32| ((v - from as f32) / (to - from) as f32).clamp(0.0, 1.0);
        match self.grab {
            Grab::Field => {
                let r = self.field_rect();
                self.saturation.set_target(along(px, r.x0, r.x1));
                self.value.set_target(1.0 - along(py, r.y0, r.y1));
            }
            Grab::Bar => {
                let r = self.bar_rect();
                self.hue.set_target(along(px, r.x0, r.x1) * HUES);
            }
            Grab::None => {}
        }
    }

    fn press(&mut self, at: (f32, f32)) {
        let within = |r: Rect| {
            let r = r.expand(6);
            at.0 >= r.x0 as f32 && at.0 < r.x1 as f32 && at.1 >= r.y0 as f32 && at.1 < r.y1 as f32
        };
        self.grab = if within(self.bar_rect()) {
            Grab::Bar
        } else if within(self.field_rect()) {
            Grab::Field
        } else {
            Grab::None
        };
        if self.grab != Grab::None {
            self.gripped = self.grab;
        }
        if let Some(i) = self.hovered(at) {
            self.swatches[i].nudge(-14.0);
            self.pick(i);
        }
    }

    fn hovered(&self, (px, py): (f32, f32)) -> Option<usize> {
        (0..SWATCHES.len()).find(|i| {
            let (x, y) = self.swatch_at(*i);
            let (dx, dy) = (px - x as f32, py - y as f32);
            dx * dx + dy * dy < (SWATCH + 5.0) * (SWATCH + 5.0)
        })
    }

    fn handle_keys(&mut self, input: &AppInput<'_>) {
        let pressed = |key| input.keys.pressed(key);
        let nudge = |spring: &mut Spring, by: f32, max: f32| spring.set_target((spring.target + by).clamp(0.0, max));
        let across = pressed(Key::Right) as i32 - pressed(Key::Left) as i32;
        let up = pressed(Key::Up) as i32 - pressed(Key::Down) as i32;
        nudge(&mut self.saturation, across as f32 * KEY_STEP, 1.0);
        nudge(&mut self.value, up as f32 * KEY_STEP, 1.0);
        nudge(&mut self.hue, input.wheel as f32 * WHEEL_HUE, HUES);
        if pressed(Key::Char('r')) {
            sound::strike(LOWEST_SWATCH + (rng::unit() * SWATCHES.len() as f32) as i32, 0.7);
            self.aim(from_hsv(rng::unit() * HUES, 0.35 + rng::unit() * 0.45, 0.85 + rng::unit() * 0.15));
        }
        if pressed(Key::Space) {
            let goal = from_hsv(self.hue.target, self.saturation.target, self.value.target);
            let next = SWATCHES.iter().position(|c| near(*c, goal)).map_or(0, |i| (i + 1) % SWATCHES.len());
            self.pick(next);
        }
    }

    fn draw_handle(&self, surface: &mut Surface, (x, y): (i32, i32), fill: Color, held: bool) {
        let grip = if held { self.grip.current.max(0.0) } else { 0.0 };
        let r = (HANDLE * (1.0 + 0.35 * grip) + 0.5) as i32;
        shapes::fill_circle(surface, x, y + 2, r + 2, Color::rgba(20, 50, 90, 60));
        shapes::fill_circle(surface, x, y, r + 2, Color::WHITE);
        shapes::fill_circle(surface, x, y, r - 1, fill);
    }
}

impl App for ColoursApp {
    fn title(&self) -> &'static str {
        "Farben"
    }

    fn painted(&mut self) -> Option<Rect> {
        let full = Rect::new(0, 0, self.width, self.height);
        core::mem::take(&mut self.dirty).then_some(full)
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width as i32;
        self.height = height as i32;
        self.lay_out();
        self.paint_field();
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        if input.clicked {
            self.press(input.cursor);
        }
        if !input.held {
            self.grab = Grab::None;
        }
        self.follow(input.cursor);
        self.handle_keys(input);

        self.grip.set_target(if self.grab == Grab::None { 0.0 } else { 1.0 });
        let hovered = self.hovered(input.cursor).filter(|_| input.hovering);
        for (i, swatch) in self.swatches.iter_mut().enumerate() {
            swatch.set_target(if hovered == Some(i) { 1.0 } else { 0.0 });
        }

        let springs = [&mut self.hue, &mut self.saturation, &mut self.value, &mut self.grip, &mut self.wobble];
        for spring in springs.into_iter().chain(self.swatches.iter_mut()) {
            if spring.is_resting() {
                continue;
            }
            spring.step(dt);
            if spring.is_settled(REST) {
                spring.rest();
            }
            self.dirty = true;
        }

        let now = self.color();
        if now != self.shown {
            let jump = now.r.abs_diff(self.shown.r).max(now.g.abs_diff(self.shown.g)).max(now.b.abs_diff(self.shown.b));
            self.wobble.nudge(jump as f32 * 0.02);
            self.shown = now;
            self.dirty = true;
            theme::set_accent(now);
        }
        if self.dirty {
            self.paint_field();
        }
    }

    fn draw(&self, surface: &mut Surface) {
        let field = self.field_rect();
        let bar = self.bar_rect();
        self.field.blit(surface, field.x0, field.y0, 255);
        self.bar.blit(surface, bar.x0, bar.y0, 255);
        let rim = Color::WHITE.with_alpha(130);
        shapes::stroke_rounded_rect(surface, field.x0, field.y0, field.x1 - field.x0, field.y1 - field.y0, FIELD_CORNER, rim);
        shapes::stroke_rounded_rect(surface, bar.x0, bar.y0, bar.x1 - bar.x0, BAR_HEIGHT, BAR_HEIGHT / 2, rim);

        let place = |t: f32, from: i32, to: i32| from + (t.clamp(0.0, 1.0) * (to - from) as f32 + 0.5) as i32;
        let hue_x = place(self.hue.current / HUES, bar.x0, bar.x1);
        self.draw_handle(surface, (hue_x, (bar.y0 + bar.y1) / 2), self.field_hue, self.gripped == Grab::Bar);
        let at = (
            place(self.saturation.current, field.x0, field.x1),
            place(1.0 - self.value.current, field.y0, field.y1),
        );
        self.draw_handle(surface, at, self.shown, self.gripped == Grab::Field);

        let cx = self.side_center();
        let cy = MARGIN + DROP as i32 + 8;
        let bend = self.wobble.current.clamp(-1.6, 1.6) * 0.14;
        let (rx, ry) = ((DROP * (1.0 + bend)) as i32, (DROP * (1.0 - bend)) as i32);
        shapes::radial_glow(surface, cx, cy, DROP as i32 + 20, self.shown.with_alpha(130), 0);
        shapes::fill_ellipse(surface, cx, cy, rx, ry, self.shown);
        shapes::fill_ellipse(surface, cx - rx / 3, cy - ry / 3, rx / 3, ry / 4, Color::WHITE.with_alpha(150));

        let mut hex = String::new();
        let _ = write!(hex, "#{:02X}{:02X}{:02X}", self.shown.r, self.shown.g, self.shown.b);
        widgets::text_embossed(surface, &font_data::FONT_UI, &hex, cx, cy + DROP as i32 + 34, 210);

        for (i, (swatch, color)) in self.swatches.iter().zip(SWATCHES).enumerate() {
            let (x, y) = self.swatch_at(i);
            let r = (SWATCH * (1.0 + 0.28 * swatch.current.clamp(-0.6, 1.4)) + 0.5) as i32;
            if near(color, self.shown) {
                shapes::stroke_circle(surface, x, y, r + 4, 2, Color::WHITE.with_alpha(230));
            }
            shapes::fill_circle(surface, x, y, r, color);
            shapes::fill_circle(surface, x - r / 3, y - r / 3, (r / 3).max(1), Color::WHITE.with_alpha(130));
        }
    }
}

fn near(a: Color, b: Color) -> bool {
    a.r.abs_diff(b.r) < 4 && a.g.abs_diff(b.g) < 4 && a.b.abs_diff(b.b) < 4
}

fn hue_color(step: u32) -> Color {
    let step = step % 1536;
    let (rise, fall) = ((step % 256) as u8, 255 - (step % 256) as u8);
    match step / 256 {
        0 => Color::rgb(255, rise, 0),
        1 => Color::rgb(fall, 255, 0),
        2 => Color::rgb(0, 255, rise),
        3 => Color::rgb(0, fall, 255),
        4 => Color::rgb(rise, 0, 255),
        _ => Color::rgb(255, 0, fall),
    }
}

fn from_hsv(h: f32, s: f32, v: f32) -> Color {
    let pure = hue_color((h * 256.0) as u32);
    let mix = |c: u8| ((255.0 + (c as f32 - 255.0) * s) * v + 0.5) as u8;
    Color::rgb(mix(pure.r), mix(pure.g), mix(pure.b))
}

fn to_hsv(c: Color) -> (f32, f32, f32) {
    let (r, g, b) = (c.r as f32, c.g as f32, c.b as f32);
    let max = r.max(g).max(b);
    let span = max - r.min(g).min(b);
    if span <= 0.0 {
        return (0.0, 0.0, max / 255.0);
    }
    let h = if max == r {
        (g - b) / span + if g < b { HUES } else { 0.0 }
    } else if max == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    (h, span / max, max / 255.0)
}

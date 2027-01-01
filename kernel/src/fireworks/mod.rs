mod figure;
mod glint;
mod shell;

use alloc::format;
use alloc::vec::Vec;

use crate::anim::Spring;
use crate::arch::rtc::Date;
use crate::controls;
use crate::gfx::{font_data, shapes, text, Canvas, Color, Damage, Rect};
use crate::{rng, sound, theme, widgets};

use figure::Figure;
use shell::{Rocket, Shell};

const DAY_SECONDS: u32 = 86_400;
const COUNTDOWN: u32 = 10;
const LATEST_WELCOME: u32 = 600;
const SHORTLY_BEFORE: u32 = 120;
const MOST_SHELLS: usize = 12;
const MOST_ROCKETS: usize = 9;
const OPENING_SHELLS: usize = 5;
const YEAR_AT: f32 = 1.4;
const YEAR_ENDS: f32 = 13.0;
const FINALE_AT: f32 = 48.0;
const FINALE_ENDS: f32 = 60.0;
const SHOW_ENDS: f32 = 600.0;
const HIGHEST: f32 = 0.13;
const LOWEST: f32 = 0.46;
const SALUTE: usize = 3;
const GREETING: &str = "Frohes neues Jahr";
const GREETING_DROP: f32 = 112.0;
const PANE_COUNTING: f32 = 250.0;
const PANE_GREETING: f32 = 640.0;
const PANE_TALLEST: f32 = 268.0;
const PANE_RISE: f32 = 106.0;
const PANE_CORNER: i32 = 34;
const PANE: Color = Color::rgb(14, 22, 54);
const GREETING_SHADE: Color = Color::rgb(16, 30, 66);

pub struct Fireworks {
    size: (f32, f32),
    rockets: Vec<Rocket>,
    shells: Vec<Shell>,
    figure: Option<Figure>,
    center: (f32, f32),
    greeting: Spring,
    pane: Spring,
    backdrop: f32,
    show: Option<f32>,
    next_launch: f32,
    year: u32,
    is_eve: bool,
    is_festive: bool,
    arriving: Option<u32>,
    welcomed: u32,
    last_second: Option<u32>,
}

impl Fireworks {
    pub fn new(size: (f32, f32)) -> Self {
        Self {
            size,
            rockets: Vec::new(),
            shells: Vec::new(),
            figure: None,
            center: (size.0 * 0.5, size.1 * 0.5),
            greeting: Spring::new(0.0, 40.0, 12.0),
            pane: Spring::new(0.0, 170.0, 21.0),
            backdrop: 0.0,
            show: None,
            next_launch: 0.0,
            year: 0,
            is_eve: false,
            is_festive: false,
            arriving: None,
            welcomed: 0,
            last_second: None,
        }
    }

    pub fn set_date(&mut self, date: &Date) {
        let just_started = self.year == 0;
        let was_eve = self.is_eve;
        let is_new_year = (date.month, date.day) == (1, 1);
        self.is_eve = (date.month, date.day) == (12, 31);
        self.is_festive = self.is_eve || is_new_year;
        if (was_eve || just_started) && is_new_year && self.welcomed != date.year {
            self.arriving = Some(date.year);
        }
        self.year = date.year;
    }

    pub fn is_celebrating(&self) -> bool {
        self.show.is_some_and(|at| at < FINALE_ENDS)
    }

    pub fn is_festive(&self) -> bool {
        self.is_festive
    }

    pub fn follow_clock(&mut self, second: u32) {
        let last = self.last_second.replace(second);
        if last.is_none() && second >= LATEST_WELCOME {
            self.arriving = None;
        }
        let left = DAY_SECONDS - second;
        if left <= COUNTDOWN {
            if self.is_eve && last != Some(second) && self.welcomed != self.year + 1 {
                self.count(left);
            }
        } else if second < LATEST_WELCOME {
            if let Some(year) = self.arriving.take() {
                self.begin_show(year);
            }
        } else if left > SHORTLY_BEFORE && self.arriving.take().is_some() {
            self.put_away();
        }
    }

    fn figure(&mut self) -> &mut Figure {
        let center = self.center;
        self.figure.get_or_insert_with(|| Figure::new(center))
    }

    fn count(&mut self, left: u32) {
        self.arriving = Some(self.year + 1);
        self.figure().spell(&format!("{left}"), left as usize);
        self.pane.set_target(PANE_COUNTING);
        sound::chime((COUNTDOWN - left) as i32 + 5);
    }

    fn put_away(&mut self) {
        if let Some(figure) = self.figure.as_mut() {
            figure.scatter();
        }
        self.greeting.set_target(0.0);
        self.pane.set_target(0.0);
    }

    fn begin_show(&mut self, year: u32) {
        crate::serial_println!("[fireworks] welcome to {}", year);
        self.welcomed = year;
        self.show = Some(0.0);
        self.next_launch = YEAR_AT;
        if let Some(figure) = self.figure.as_mut() {
            figure.scatter();
        }
        for i in 0..OPENING_SHELLS {
            let x = self.size.0 * (0.14 + 0.18 * i as f32);
            let y = self.size.1 * (0.2 + 0.16 * rng::unit());
            self.explode((x, y), 1.15);
        }
        sound::jubilee();
    }

    fn explode(&mut self, at: (f32, f32), size: f32) {
        if self.shells.len() >= MOST_SHELLS {
            self.shells.remove(0);
        }
        self.shells.push(Shell::burst(at, size));
        sound::burst(at.0, size);
    }

    fn launch(&mut self, to: (f32, f32), wait: f32) {
        if self.rockets.len() < MOST_ROCKETS {
            let from = (to.0 + (rng::unit() - 0.5) * 160.0, self.size.1);
            self.rockets.push(Rocket::new(from, to, wait, 0.75 + rng::unit() * 0.4));
        }
    }

    pub fn launch_at(&mut self, x: f32, y: f32) {
        self.launch((x, y), 0.001);
    }

    fn launch_anywhere(&mut self, wait: f32) {
        let x = self.size.0 * (0.08 + 0.84 * rng::unit());
        let y = self.size.1 * (HIGHEST + (LOWEST - HIGHEST) * rng::unit());
        self.launch((x, y), wait);
    }

    pub fn salute(&mut self) {
        for i in 0..SALUTE {
            self.launch_anywhere(0.001 + i as f32 * 0.22);
        }
    }

    fn run_show(&mut self, dt: f32) {
        let Some(at) = self.show else { return };
        let now = at + dt;
        self.show = (now < SHOW_ENDS).then_some(now);
        if at < YEAR_AT && now >= YEAR_AT {
            let mut figure = Figure::new(self.center);
            figure.spell(&format!("{}", self.welcomed), 0);
            self.figure = Some(figure);
            self.greeting.set_target(1.0);
            self.pane.set_target(PANE_GREETING);
        }
        if at < YEAR_ENDS && now >= YEAR_ENDS {
            self.put_away();
        }
        self.next_launch -= dt;
        if self.next_launch <= 0.0 {
            self.launch_anywhere(0.001);
            self.next_launch = match now {
                t if t < YEAR_ENDS => 0.7,
                t if t < FINALE_AT => 0.45,
                t if t < FINALE_ENDS => 0.2,
                _ => 5.0,
            } * (0.6 + 0.8 * rng::unit());
        }
    }

    pub fn greeting(&self) -> f32 {
        self.greeting.current.clamp(0.0, 1.0)
    }

    pub fn update(&mut self, dt: f32, center: (f32, f32), backdrop: f32) {
        self.center = center;
        self.backdrop = backdrop;
        let real_dt = dt / theme::tempo();
        self.run_show(real_dt);
        for i in (0..self.rockets.len()).rev() {
            if self.rockets[i].step(dt) {
                sound::rocket(self.rockets[i].target().0);
            }
            if self.rockets[i].has_arrived() {
                let rocket = self.rockets.swap_remove(i);
                self.explode(rocket.target(), rocket.size);
            }
        }
        self.shells.iter_mut().for_each(|shell| shell.step(dt));
        self.shells.retain(|shell| !shell.is_out());
        if let Some(figure) = self.figure.as_mut() {
            figure.move_to(center);
            figure.step(real_dt);
        }
        self.figure.take_if(|figure| figure.is_out());
        controls::advance(&mut self.greeting, real_dt);
        controls::advance(&mut self.pane, real_dt);
    }

    fn pane_area(&self) -> Rect {
        let w = self.pane.current;
        if w < 4.0 || self.backdrop <= 0.0 {
            return Rect::EMPTY;
        }
        let tall = PANE_RISE * 2.0 + (PANE_TALLEST - PANE_RISE * 2.0) * self.greeting();
        let h = tall * (w / PANE_COUNTING).min(1.0);
        let top = self.center.1 - PANE_RISE * (h / tall);
        Rect::from_size((self.center.0 - w * 0.5) as i32, top as i32, w as i32, h as i32)
    }

    fn greeting_area(&self) -> Rect {
        if self.greeting.current <= 0.0 {
            return Rect::EMPTY;
        }
        let half = text::measure(&font_data::FONT_CLOCK, GREETING) / 2 + 6;
        let (x, y) = (self.center.0 as i32, (self.center.1 + GREETING_DROP) as i32);
        Rect::new(x - half, y - 40, x + half, y + 24)
    }

    pub fn damage(&self, into: &mut Damage) {
        self.shells.iter().for_each(|shell| into.add(shell.bounds()));
        self.rockets.iter().for_each(|rocket| into.add(rocket.bounds()));
        if let Some(figure) = &self.figure {
            into.add(figure.bounds());
        }
        into.add(self.greeting_area());
        into.add(self.pane_area());
    }

    pub fn draw_sky<C: Canvas>(&self, fb: &mut C) {
        let clip = fb.clip();
        self.shells.iter().filter(|shell| shell.bounds().intersects(&clip)).for_each(|shell| shell.draw(fb));
        self.rockets.iter().for_each(|rocket| rocket.draw(fb));
    }

    pub fn draw_writing<C: Canvas>(&self, fb: &mut C) {
        let pane = self.pane_area();
        if pane.intersects(&fb.clip()) {
            let (w, h) = (pane.x1 - pane.x0, pane.y1 - pane.y0);
            let corner = PANE_CORNER.min(w / 2).min(h / 2);
            shapes::fill_rounded_rect(fb, pane.x0, pane.y0, w, h, corner, PANE.with_alpha((self.backdrop * 226.0) as u8));
            shapes::stroke_rounded_rect(fb, pane.x0, pane.y0, w, h, corner, Color::WHITE.with_alpha((self.backdrop * 70.0) as u8));
        }
        if let Some(figure) = &self.figure {
            figure.draw(fb);
        }
        let shown = self.greeting();
        if shown > 0.01 && self.greeting_area().intersects(&fb.clip()) {
            let (x, y) = (self.center.0 as i32, (self.center.1 + GREETING_DROP + (1.0 - shown) * 14.0) as i32);
            for (drop, ink) in [(2, GREETING_SHADE.with_alpha((shown * 150.0) as u8)), (0, Color::WHITE.with_alpha((shown * 245.0) as u8))] {
                widgets::text_tinted(fb, &font_data::FONT_CLOCK, GREETING, x, y + drop, ink);
            }
        }
    }
}

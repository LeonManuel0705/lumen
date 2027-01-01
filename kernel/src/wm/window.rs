use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::anim::{easing, Spring, Tween};
use crate::apps::{App, AppKind};
use crate::display::{self, Frame};
use crate::gfx::{font_data, shapes, text, Canvas, Color, Rect, Surface};
use crate::outdoors::{Clump, Drift, Touch};
use crate::pack::{Packer, Unpacker};
use crate::sound;
use crate::veil::Cover;

use super::genie::{Flow, Genie};
use super::glide::Glide;
use super::overview::Cell;
use super::{SPACES, TOP_BAR_FLOOR};

pub const TITLE_BAR: i32 = 38;
pub const CORNER: i32 = 20;
pub const CONTENT_INSET: i32 = 8;
const OPEN_SECONDS: f32 = 0.42;
const CLOSE_SECONDS: f32 = 0.24;
const RETREAT_SECONDS: f32 = 0.3;
const CLOSE_DOT: i32 = 11;
const DOT_GAP: i32 = 30;
const GRIP_SIZE: f32 = 26.0;
const SMALLEST_CONTENT: i32 = 48;
const TINT_REST: f32 = 92.0;
const TINT_FOCUS: f32 = 20.0;
const ARRIVAL_KICK: f32 = 16.0;
const VIEW_MARGIN: f32 = 8.0;
const SCALE_SPILL: i32 = 2;
const FAINTEST: u8 = 4;
const TINT_STEPS: f32 = 4.0;
const HIDES_FROM: u8 = 120;
const SHAKING: f32 = 420.0;
const SHAKEN_CLEAN: f32 = 3200.0;
const SNOW_LAG: f32 = 0.35;
const HEARD: i32 = 60;
const LEAP: f32 = 400.0;
const DOT_REST: Color = Color::rgba(255, 255, 255, 150);
const DOT_CLOSE: Color = Color::rgb(255, 120, 130);
const DOT_MINIMIZE: Color = Color::rgb(255, 190, 90);

#[derive(Copy, Clone)]
pub struct Placement {
    pub at: (f32, f32),
    pub content: (i32, i32),
}

pub struct Window {
    pub id: u32,
    pub kind: AppKind,
    pub app: Box<dyn App>,
    pub surface: Surface,
    pub x: f32,
    pub y: f32,
    pub home: (f32, f32),
    pub width: i32,
    pub height: i32,
    pub minimized: bool,
    pub space: usize,
    pub away: bool,
    pub carried: bool,
    pub shift: f32,
    pub cell: Option<Cell>,
    zoom: f32,
    smooth: bool,
    pub before_snap: Option<Placement>,
    pub lift: Spring,
    pub glide: Glide,
    pub content_damage: Rect,
    tile: [f32; 4],
    open: Tween,
    closing: Option<Tween>,
    retreat: Option<Tween>,
    genie: Option<Genie>,
    doomed: bool,
    focus: Spring,
    moved: bool,
    shown: Rect,
    last_ink: Rect,
    first_frame: bool,
    snow: Drift,
    snow_damage: Rect,
    was_at: Option<(f32, f32)>,
}

impl Window {
    pub fn new(id: u32, kind: AppKind, (x, y): (f32, f32), tile: [f32; 4], delay: f32) -> Self {
        let (content_w, content_h) = kind.content_size();
        let (width, height) = Self::outer_size((content_w as i32, content_h as i32));
        Self {
            id,
            kind,
            app: kind.spawn(content_w, content_h),
            surface: Surface::new(content_w, content_h),
            x,
            y,
            home: (x, y),
            width,
            height,
            minimized: false,
            space: 0,
            away: false,
            carried: false,
            shift: 0.0,
            cell: None,
            zoom: 0.0,
            smooth: false,
            before_snap: None,
            lift: Spring::new(0.0, 190.0, 22.0),
            glide: Glide::new(),
            content_damage: Rect::EMPTY,
            tile,
            open: Tween::new(OPEN_SECONDS, delay),
            closing: None,
            retreat: None,
            genie: None,
            doomed: false,
            focus: Spring::new(0.0, 240.0, 28.0),
            moved: true,
            shown: Rect::EMPTY,
            last_ink: Rect::EMPTY,
            first_frame: true,
            snow: Drift::new(width, CORNER),
            snow_damage: Rect::EMPTY,
            was_at: None,
        }
    }

    pub fn app_state(&self) -> Vec<u8> {
        let mut state = Packer::default();
        self.app.pack(&mut state);
        state.finish()
    }

    pub fn pack(&self, into: &mut Packer) {
        into.byte(self.kind.slot() as u8);
        into.byte(self.space as u8);
        into.flag(self.minimized || self.is_pouring());
        let (w, h) = self.content_size();
        for value in [self.x, self.y, self.home.0, self.home.1, w as f32, h as f32] {
            into.real(value);
        }
    }

    pub fn unpack(&mut self, from: &mut Unpacker, screen: (f32, f32)) -> Option<()> {
        self.space = (from.byte()? as usize).min(SPACES - 1);
        let minimized = from.flag()?;
        let mut along = |length: f32| from.real(-length, length);
        let (x, y) = (along(screen.0)?, along(screen.1)?);
        self.home = (along(screen.0)?, along(screen.1)?);
        self.fit((along(screen.0)? as i32, along(screen.1)? as i32), (screen.0, screen.1 - TOP_BAR_FLOOR));
        self.place(x, y, screen);
        if minimized {
            self.minimized = true;
            self.open.finish();
        }
        Some(())
    }

    fn smallest(&self) -> (i32, i32) {
        let (w, h) = self.kind.min_content_size();
        (w as i32, h as i32)
    }

    pub fn outer_size((content_w, content_h): (i32, i32)) -> (i32, i32) {
        (content_w + CONTENT_INSET * 2, content_h + TITLE_BAR + CONTENT_INSET)
    }

    pub fn inner_size(width: f32, height: f32) -> (i32, i32) {
        (width as i32 - CONTENT_INSET * 2, height as i32 - TITLE_BAR - CONTENT_INSET)
    }

    pub fn content_size(&self) -> (i32, i32) {
        Self::inner_size(self.width as f32, self.height as f32)
    }

    pub fn placement(&self) -> Placement {
        Placement { at: (self.x, self.y), content: self.content_size() }
    }

    pub fn opening(&self) -> Placement {
        let (content_w, content_h) = self.kind.content_size();
        Placement { at: self.home, content: (content_w as i32, content_h as i32) }
    }

    fn presentation(&self) -> (f32, u8) {
        let t = self.open.t();
        let scale = 0.86 + 0.14 * easing::ease_out_back(t);
        let opacity = easing::ease_out_quad(t);
        let Some(leave) = self.closing.as_ref().or(self.retreat.as_ref()) else {
            return (scale, (opacity * 255.0) as u8);
        };
        let c = leave.t();
        (
            scale * (1.0 - 0.12 * easing::ease_in_quad(c)),
            (opacity * (1.0 - c) * 255.0) as u8,
        )
    }

    fn scale(&self) -> f32 {
        let zoom = self.cell.map_or(1.0, |cell| easing::lerp(1.0, cell.scale, self.zoom));
        self.presentation().0 * (1.0 + 0.02 * self.lift.current.clamp(0.0, 1.5)) * zoom
    }

    pub fn is_leaving(&self) -> bool {
        self.closing.is_some() || self.doomed
    }

    fn is_pouring(&self) -> bool {
        self.genie.as_ref().is_some_and(|g| g.leaving)
    }

    pub fn is_present(&self) -> bool {
        !self.is_leaving() && !self.is_pouring() && !self.minimized && !self.away
    }

    pub fn is_interactive(&self) -> bool {
        self.is_present() && self.genie.is_none() && self.presentation().1 >= 8
    }

    pub fn begin_close(&mut self) {
        if self.genie.is_some() {
            self.begin_minimize(0.0);
            self.doomed = true;
        } else {
            self.closing = Some(Tween::new(CLOSE_SECONDS, 0.0));
            sound::close(self.center_x());
        }
        crate::serial_println!("[wm] window {} closing", self.id);
    }

    pub fn is_gone(&self) -> bool {
        self.closing.as_ref().is_some_and(|c| c.is_done()) || (self.doomed && self.minimized)
    }

    pub fn retreat(&mut self, delay: f32) {
        self.retreat = Some(Tween::new(RETREAT_SECONDS, delay));
    }

    pub fn arrive_again(&mut self, delay: f32) {
        self.retreat = None;
        self.open = Tween::new(OPEN_SECONDS, delay);
    }

    pub fn begin_minimize(&mut self, delay: f32) {
        self.open.finish();
        match self.genie.as_mut() {
            Some(genie) if !genie.leaving => genie.turn_around(),
            Some(_) => {}
            None => self.genie = Some(Genie::pour(delay)),
        }
        sound::pour(self.center_x(), true, delay);
        crate::serial_println!("[wm] window {} minimizing", self.id);
    }

    pub fn restore(&mut self, delay: f32) {
        match self.genie.as_mut() {
            Some(genie) if genie.leaving => genie.turn_around(),
            Some(_) => {}
            None => self.genie = Some(Genie::rise(delay)),
        }
        sound::pour(self.center_x(), false, delay);
        self.minimized = false;
        self.retreat = None;
        self.moved = true;
        crate::serial_println!("[wm] window {} restored", self.id);
    }

    pub fn settle(&mut self) {
        self.finish_genie();
        self.retreat = None;
        self.cell = None;
        self.set_zoom(0.0, false);
    }

    pub fn set_zoom(&mut self, zoom: f32, resting: bool) {
        let smooth = resting && zoom > 0.0;
        self.moved |= self.cell.is_some() && (zoom, smooth) != (self.zoom, self.smooth);
        self.zoom = zoom;
        self.smooth = smooth;
    }

    pub fn is_on_show(&self) -> bool {
        !self.is_leaving() && !self.is_pouring() && !self.minimized
    }

    pub fn frame_contains(&self, (px, py): (f32, f32)) -> bool {
        let (x, y, w, h) = self.frame_rect();
        px >= x as f32 && py >= y as f32 && px < (x + w) as f32 && py < (y + h) as f32
    }

    pub fn is_tucked_away(&self) -> bool {
        !self.is_leaving() && !self.away && (self.minimized || self.is_pouring())
    }

    pub fn redraw(&mut self) {
        self.first_frame = true;
    }

    pub fn finish_genie(&mut self) -> bool {
        let Some(genie) = self.genie.as_ref() else { return false };
        let leaving = genie.leaving;
        self.genie = None;
        self.moved = true;
        if leaving {
            self.minimized = true;
            crate::serial_println!("[wm] window {} minimized", self.id);
        } else {
            self.first_frame = true;
            self.lift.nudge(ARRIVAL_KICK);
        }
        leaving
    }

    fn flow(&self) -> Option<(&Genie, Flow)> {
        let genie = self.genie.as_ref()?;
        Some((genie, genie.flow(self.visual(), self.tile)))
    }

    pub fn visual(&self) -> [f32; 4] {
        let [dx, dy, dw, dh] = self.glide.offset();
        let (least_w, least_h) = Self::outer_size(self.smallest());
        let (w, h) = ((self.width as f32 + dw).max(least_w as f32), (self.height as f32 + dh).max(least_h as f32));
        let (mut x, mut y) = (self.x + dx + self.shift, self.y + dy);
        if let Some(cell) = self.cell {
            x += (cell.center.0 - w * 0.5 - x) * self.zoom;
            y += (cell.center.1 - h * 0.5 - y) * self.zoom;
        }
        [x, y, w, h]
    }

    fn frame_rect(&self) -> (i32, i32, i32, i32) {
        let scale = self.scale();
        let [vx, vy, vw, vh] = self.visual();
        let w = (vw * scale) as i32;
        let h = (vh * scale) as i32;
        let cx = vx + vw * 0.5;
        let cy = vy + vh * 0.5;
        ((cx - w as f32 * 0.5) as i32, (cy - h as f32 * 0.5) as i32, w, h)
    }

    fn hit_rect(&self) -> (i32, i32, i32, i32) {
        (self.x as i32, self.y as i32, self.width, self.height)
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        let (x, y, w, h) = self.hit_rect();
        px >= x as f32 && py >= y as f32 && px < (x + w) as f32 && py < (y + h) as f32
    }

    pub fn on_title_bar(&self, px: f32, py: f32) -> bool {
        self.contains(px, py) && py < self.y + TITLE_BAR as f32
    }

    fn close_dot(&self) -> (i32, i32) {
        let (x, y, _, _) = self.hit_rect();
        (x + 20, y + TITLE_BAR / 2)
    }

    fn minimize_dot(&self) -> (i32, i32) {
        let (cx, cy) = self.close_dot();
        (cx + DOT_GAP, cy)
    }

    pub fn on_grip(&self, px: f32, py: f32) -> bool {
        let (x, y, w, h) = self.hit_rect();
        self.contains(px, py) && px >= (x + w) as f32 - GRIP_SIZE && py >= (y + h) as f32 - GRIP_SIZE
    }

    fn near_dot(px: f32, py: f32, (cx, cy): (i32, i32)) -> bool {
        let dx = px - cx as f32;
        let dy = py - cy as f32;
        dx * dx + dy * dy < ((CLOSE_DOT + 5) * (CLOSE_DOT + 5)) as f32
    }

    pub fn on_close(&self, px: f32, py: f32) -> bool {
        Self::near_dot(px, py, self.close_dot())
    }

    pub fn on_minimize(&self, px: f32, py: f32) -> bool {
        Self::near_dot(px, py, self.minimize_dot())
    }

    pub fn content_origin(&self) -> (f32, f32) {
        (self.x + CONTENT_INSET as f32, self.y + TITLE_BAR as f32)
    }

    pub fn painted(&self) -> Rect {
        if self.minimized {
            return Rect::EMPTY;
        }
        let (x, y, w, h) = self.frame_rect();
        if let Some((genie, flow)) = self.flow() {
            let shape = flow.bounds();
            return if genie.shadow() > 0 { shape.union(&shapes::shadow_bounds(x, y, w, h)) } else { shape };
        }
        Rect::from_size(x, y, w, h).union(&shapes::shadow_bounds(x, y, w, h))
    }

    pub fn solid_parts(&self) -> [Rect; 2] {
        if self.minimized || self.genie.is_some() || self.presentation().1 < 255 {
            return [Rect::EMPTY; 2];
        }
        let (x, y, w, h) = self.frame_rect();
        let r = (CORNER as f32 * self.scale()) as i32 + 1;
        [Rect::from_size(x, y + r, w, h - r * 2), Rect::from_size(x + r, y, w - r * 2, h)]
    }

    pub fn place(&mut self, x: f32, y: f32, screen: (f32, f32)) {
        let max_x = (screen.0 - self.width as f32 * 0.4).max(0.0);
        let max_y = (screen.1 - TITLE_BAR as f32 - 8.0).max(TOP_BAR_FLOOR);
        self.x = x.clamp(-self.width as f32 * 0.6, max_x);
        self.y = y.clamp(TOP_BAR_FLOOR, max_y);
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width as f32 * 0.5
    }

    pub fn outline(&self) -> [f32; 4] {
        [self.x, self.y, self.width as f32, self.height as f32]
    }

    pub fn glide_from(&mut self, from: [f32; 4]) {
        let now = self.outline();
        self.glide.shift(core::array::from_fn(|i| from[i] - now[i]));
    }

    pub fn glide_to(&mut self, (x, y): (f32, f32), screen: (f32, f32)) {
        let from = self.outline();
        self.place(x, y, screen);
        self.glide_from(from);
    }

    pub fn glide_onto(&mut self, to: Placement, screen: (f32, f32)) {
        let from = self.outline();
        self.fit(to.content, (screen.0, screen.1 - TOP_BAR_FLOOR));
        self.place(to.at.0, to.at.1, screen);
        self.glide_from(from);
    }

    pub fn glide_into(&mut self, area: [f32; 4], screen: (f32, f32)) {
        self.glide_onto(Placement { at: (area[0], area[1]), content: Self::inner_size(area[2], area[3]) }, screen);
    }

    pub fn fills(&self, area: [f32; 4]) -> bool {
        self.outline().iter().zip(area).all(|(side, goal)| (side - goal).abs() < 1.5)
    }

    pub fn glide_to_size(&mut self, content: (i32, i32), screen: (f32, f32)) {
        if content == self.content_size() {
            return;
        }
        let from = self.outline();
        self.before_snap = None;
        self.fit(content, (screen.0, screen.1 - TOP_BAR_FLOOR));
        let x = self.x.min(screen.0 - self.width as f32 - VIEW_MARGIN).max(VIEW_MARGIN);
        let y = self.y.min(screen.1 - self.height as f32 - VIEW_MARGIN);
        self.place(x, y, screen);
        self.glide_from(from);
    }

    pub fn grow(&mut self, content: (i32, i32), screen: (f32, f32)) {
        self.before_snap = None;
        let room = (screen.0 - self.x.max(0.0), screen.1 - self.y);
        self.fit(content, (room.0.max(self.width as f32), room.1.max(self.height as f32)));
        self.place(self.x, self.y, screen);
    }

    pub fn fitted(&self, (content_w, content_h): (i32, i32), room: (f32, f32)) -> (i32, i32) {
        let (min_w, min_h) = self.smallest();
        let (max_w, max_h) = Self::inner_size(room.0, room.1);
        Self::outer_size((content_w.clamp(min_w, max_w.max(min_w)), content_h.clamp(min_h, max_h.max(min_h))))
    }

    pub fn fit(&mut self, content: (i32, i32), room: (f32, f32)) {
        (self.width, self.height) = self.fitted(content, room);
    }

    fn fit_surface(&mut self) {
        let [_, _, w, h] = self.visual();
        let (content_w, content_h) = Self::inner_size(w, h);
        let size = (content_w.max(SMALLEST_CONTENT) as usize, content_h.max(SMALLEST_CONTENT) as usize);
        if size == (self.surface.width(), self.surface.height()) {
            return;
        }
        self.surface.resize(size.0, size.1);
        self.app.resize(size.0, size.1);
        self.first_frame = true;
        self.last_ink = Rect::EMPTY;
    }

    pub fn reset_size(&mut self, screen: (f32, f32)) {
        self.glide_to_size(self.opening().content, screen);
    }

    pub fn animate(&mut self, dt: f32, focused: bool, dragged: bool) -> bool {
        let before = self.shown;
        self.lift.set_target(if dragged { 1.0 } else { 0.0 });
        self.focus.set_target(if focused { 1.0 } else { 0.0 });
        let stirring = !self.is_open_done()
            || !self.glide.is_resting()
            || !self.lift.is_resting()
            || !self.focus.is_resting()
            || self.closing.is_some()
            || self.retreat.is_some()
            || self.genie.is_some();

        self.open.step(dt);
        self.glide.step(dt);
        self.lift.step(dt);
        if self.lift.is_settled(0.002) {
            self.lift.rest();
        }
        self.focus.step(dt);
        if self.focus.is_settled(0.01) {
            self.focus.rest();
        }
        for leave in [&mut self.closing, &mut self.retreat].into_iter().flatten() {
            leave.step(dt);
        }
        if let Some(genie) = self.genie.as_mut() {
            genie.step(dt);
        }
        let poured = self.genie.as_ref().is_some_and(|g| g.is_done()) && self.finish_genie();
        self.fit_surface();

        let after = self.painted();
        self.shown = after;
        self.moved |= stirring || self.first_frame || dragged || before != after;
        if self.moved {
            self.content_damage = self.content_damage.union(&before).union(&after);
        }
        poured
    }

    pub fn cover(&self) -> Option<Cover> {
        if self.minimized || self.genie.is_some() || self.presentation().1 < HIDES_FROM {
            return None;
        }
        let (x, y, w, h) = self.frame_rect();
        Some(Cover { area: Rect::from_size(x, y, w, h), corner: (CORNER as f32 * self.scale()) as i32 })
    }

    pub fn roof(&self) -> Option<Rect> {
        if !self.is_interactive() || self.cell.is_some() {
            return None;
        }
        let (x, y, w, h) = self.frame_rect();
        Some(Rect::from_size(x, y, w, h))
    }

    pub fn catch(&mut self, roof: Rect, x: f32, span: (f32, f32), amount: i32) -> Touch {
        self.snow.catch(roof, x, span, amount)
    }

    pub fn sweep(&mut self, roof: Rect, at: (f32, f32), velocity: (f32, f32), toss: impl FnMut(Clump)) -> bool {
        self.snow.sweep(roof, at, velocity, toss) || self.frame_contains(at)
    }

    pub fn thaw(&mut self, thaw: i32) {
        if self.snow.is_bare() {
            return;
        }
        self.snow.settle(thaw);
        let stale = self.snow.show();
        self.claim_snow(stale);
    }

    fn claim_snow(&mut self, stale: Rect) {
        let (x, y, w, _) = self.frame_rect();
        if stale.is_empty() || self.width == 0 {
            return;
        }
        let across = |lx: i32| lx * w / self.width;
        let part = Rect::new(x + across(stale.x0) - SCALE_SPILL, y + stale.y0, x + across(stale.x1) + SCALE_SPILL, y + stale.y1);
        self.snow_damage = self.snow_damage.union(&part);
    }

    pub fn shake(&mut self, dt: f32, mut toss: impl FnMut(Clump)) {
        let [dx, dy, ..] = self.glide.offset();
        let at = (self.x + dx, self.y + dy);
        self.snow.fit(self.visual()[2] as i32, |lx, depth| {
            toss(Clump::new((at.0 + lx as f32, at.1 - depth as f32 * 0.5), (0.0, 0.0), depth));
        });
        let before = self.was_at.replace(at).unwrap_or(at);
        let leapt = (at.0 - before.0).abs() + (at.1 - before.1).abs() > LEAP;
        if self.snow.is_bare() || self.away || leapt {
            return;
        }
        let velocity = ((at.0 - before.0) / dt, (at.1 - before.1) / dt);
        let speed = velocity.0.abs() + velocity.1.abs();
        let chance = if self.is_leaving() || self.genie.is_some() || self.minimized {
            1.0
        } else if speed > SHAKING {
            (speed - SHAKING) / SHAKEN_CLEAN
        } else {
            return;
        };
        let mut fallen = 0;
        self.snow.shed(chance, |lx, depth| {
            fallen += depth;
            toss(Clump::new((at.0 + lx as f32, at.1 - depth as f32 * 0.5), (velocity.0 * SNOW_LAG, velocity.1 * SNOW_LAG), depth));
        });
        if fallen > HEARD {
            sound::flump(self.center_x(), (fallen as f32 / 2200.0).clamp(0.05, 0.22));
        }
        let stale = self.snow.show();
        self.claim_snow(stale);
    }

    pub fn take_snow_damage(&mut self) -> Rect {
        core::mem::replace(&mut self.snow_damage, Rect::EMPTY)
    }

    fn is_open_done(&self) -> bool {
        self.open.t() >= 1.0
    }

    pub fn refresh(&mut self) {
        if self.is_leaving() && self.genie.is_none() || self.minimized {
            return;
        }
        if self.genie.as_ref().is_some_and(|g| g.portrait.is_some()) {
            return;
        }
        self.render_surface();
        if self.genie.is_some() {
            if !self.is_pouring() {
                self.focus.rest();
            }
            let portrait = self.portrait();
            if let Some(genie) = self.genie.as_mut() {
                genie.portrait = Some(portrait);
            }
        }
    }

    fn portrait(&self) -> Surface {
        let [x, y, _, _] = self.visual();
        let (w, h) = (self.width, self.height);
        let mut portrait = Surface::new(w as usize, h as usize);
        display::copy_glass(&mut portrait, x as i32, y as i32, self.glass_tint());
        portrait.round_corners(CORNER, true, true);
        self.draw_face(&mut portrait, (0, 0, w, h), 1.0, 255);
        portrait
    }

    fn render_surface(&mut self) {
        let full = self.surface.full_rect();
        let ink = if self.first_frame { Some(full) } else { self.app.painted() };
        self.first_frame = false;
        let Some(ink) = ink else { return };

        let changed = ink.union(&self.last_ink).intersect(&full);
        self.last_ink = ink;

        self.surface.clear_rect(changed, Color::TRANSPARENT);
        self.surface.set_clip(changed);
        self.app.draw(&mut self.surface);
        self.surface.round_corners(CORNER - CONTENT_INSET, false, true);
        self.surface.set_clip(full);
        self.content_damage = self
            .content_damage
            .union(&self.on_screen(changed));
    }

    fn content_frame(&self) -> (i32, i32, i32, i32) {
        let (x, y, w, h) = self.frame_rect();
        let scale = self.scale();
        let (inset, bar) = ((CONTENT_INSET as f32 * scale) as i32, (TITLE_BAR as f32 * scale) as i32);
        (x + inset, y + bar, w - inset * 2, h - bar - inset)
    }

    fn on_screen(&self, part: Rect) -> Rect {
        let (x, y, w, h) = self.content_frame();
        let (sw, sh) = (self.surface.width() as i32, self.surface.height() as i32);
        if part.is_empty() || (w, h) == (sw, sh) {
            return part.translate(x, y);
        }
        Rect::new(
            x + part.x0 * w / sw - SCALE_SPILL,
            y + part.y0 * h / sh - SCALE_SPILL,
            x + part.x1 * w / sw + SCALE_SPILL,
            y + part.y1 * h / sh + SCALE_SPILL,
        )
    }

    pub fn stale_ink(&self) -> Option<(usize, usize)> {
        if self.first_frame || self.genie.is_some() || !self.is_present() || self.presentation().1 < FAINTEST {
            return None;
        }
        let mut fresh = Surface::new(self.surface.width(), self.surface.height());
        self.app.draw(&mut fresh);
        fresh.round_corners(CORNER - CONTENT_INSET, false, true);
        fresh.first_difference(&self.surface)
    }

    pub fn take_damage(&mut self) -> Rect {
        self.moved = false;
        core::mem::replace(&mut self.content_damage, Rect::EMPTY)
    }

    pub fn draw(&self, frame: &mut Frame) {
        let (_, opacity) = self.presentation();
        if opacity < FAINTEST {
            return;
        }
        let (x, y, w, h) = self.frame_rect();
        let scale = self.scale();
        let radius = (CORNER as f32 * scale) as i32;
        if let Some((genie, _)) = self.flow() {
            shapes::drop_shadow(frame, x, y, w, h, radius, genie.shadow());
            self.draw_pouring(frame, i32::MIN);
            return;
        }

        shapes::drop_shadow(frame, x, y, w, h, radius, opacity);
        frame.glass_fill(x, y, w, h, radius, self.glass_tint(), opacity);
        self.draw_face(frame, (x, y, w, h), scale, opacity);
        self.snow.draw(frame, (x, y, w), opacity);
    }

    pub fn draw_pouring(&self, frame: &mut Frame, from_y: i32) {
        if let Some((genie, flow)) = self.flow() {
            if let Some(portrait) = genie.portrait.as_ref() {
                flow.draw(frame, portrait, from_y);
            }
        }
    }

    fn glass_tint(&self) -> Color {
        let focus = self.focus.current.clamp(0.0, 1.0);
        let stepped = (focus * TINT_STEPS + 0.5) as i32 as f32 / TINT_STEPS;
        Color::LUMEN_CARD.with_alpha((TINT_REST + TINT_FOCUS * stepped) as u8)
    }

    fn draw_face<C: Canvas>(&self, canvas: &mut C, (x, y, w, h): (i32, i32, i32, i32), scale: f32, opacity: u8) {
        let focus = self.focus.current.clamp(0.0, 1.0);
        let radius = (CORNER as f32 * scale) as i32;
        let fade = |a: f32| ((a as u32 * opacity as u32) / 255) as u8;
        let toward = |rest: f32, focused: f32| fade(easing::lerp(rest, focused, focus));

        shapes::glass_highlights(canvas, x, y, w, h, radius, fade(255.0));

        let bar_h = (TITLE_BAR as f32 * scale) as i32;
        shapes::fill_rect(canvas, x + 10, y + bar_h - 1, w - 20, 1, Color::WHITE.with_alpha(fade(90.0)));

        let dot_y = y + bar_h / 2;
        let dot_r = (CLOSE_DOT as f32 * scale) as i32;
        for (offset, accent) in [(20, DOT_CLOSE), (20 + DOT_GAP, DOT_MINIMIZE)] {
            let dot_x = x + (offset as f32 * scale) as i32;
            let color = Color::lerp(DOT_REST, accent, (focus * 255.0) as u8);
            shapes::fill_circle(canvas, dot_x, dot_y, dot_r, color.fade(opacity));
            shapes::fill_circle(
                canvas,
                dot_x - dot_r / 4,
                dot_y - dot_r / 4,
                (dot_r / 3).max(1),
                Color::WHITE.with_alpha(fade(150.0)),
            );
        }

        let title = self.app.title();
        let title_x = x + w / 2 - text::measure(&font_data::FONT_UI, title) / 2;
        let title_baseline = y + bar_h / 2 + 7;
        text::draw_text(canvas, &font_data::FONT_UI, title, title_x, title_baseline + 1, Color::WHITE.with_alpha(fade(70.0)));
        text::draw_text(canvas, &font_data::FONT_UI, title, title_x, title_baseline, Color::LUMEN_INK.with_alpha(toward(150.0, 230.0)));

        let inset = (CONTENT_INSET as f32 * scale) as i32;
        self.surface
            .blit_into(canvas, x + inset, y + bar_h, w - inset * 2, h - bar_h - inset, opacity, self.smooth);

        let grip_color = Color::WHITE.with_alpha(toward(100.0, 170.0));
        let grip_dot = ((2.0 * scale) as i32).max(1);
        let (grip_x, grip_y) = (x + w - (13.0 * scale) as i32, y + h - (13.0 * scale) as i32);
        let grip_gap = (6.0 * scale) as i32;
        for row in 0..3 {
            for col in 0..=row {
                shapes::fill_circle(canvas, grip_x - col * grip_gap, grip_y - (row - col) * grip_gap, grip_dot, grip_color);
            }
        }

        let ring = toward(0.0, 120.0);
        if ring > 0 {
            shapes::stroke_rounded_rect(canvas, x, y, w, h, radius, Color::WHITE.with_alpha(ring));
        }
    }
}

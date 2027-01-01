mod genie;
mod glide;
mod layout;
mod overview;
mod snap;
mod spaces;
mod window;

use alloc::vec::Vec;

use crate::apps::{AppInput, AppKind};
use crate::display::Frame;
use crate::gfx::{Canvas, Damage, Patches, Rect};
use crate::dock::{Dock, SLOTS};
use crate::input::KeyBatch;
use crate::outdoors::{Clump, Roofs, Touch};
use crate::pack::{Packer, Unpacker};
use crate::sound;
use crate::theme;
use crate::veil::Cover;

pub use spaces::SPACES;

use overview::Overview;
use snap::{Ghost, Zone};
use spaces::Spaces;
use window::{Placement, Window};

const TOP_BAR_FLOOR: f32 = 86.0;
const SNAP_MARGIN: f32 = 24.0;
const FILL_BOTTOM: f32 = 120.0;
const OPEN_STEP: (f32, f32) = (34.0, 30.0);
const OPEN_TRIES: usize = 6;
const DOUBLE_CLICK_SECONDS: f32 = 0.36;
const UNSNAP_DISTANCE: f32 = 10.0;
const FLING_SPEED: f32 = 620.0;
const FLING_REACH: f32 = 0.15;
const FLING_LIMIT: f32 = 2600.0;
const FLING_MARGIN: f32 = 12.0;
const RAISE_KICK: f32 = 12.0;
const GENIE_STAGGER: f32 = 0.07;
const RETREAT_STAGGER: f32 = 0.04;
const RETREAT_LATEST: f32 = 0.12;
const WORTH_SPLITTING: i64 = 85;
const SPACE_NOTES: [i32; SPACES] = [5, 7, 8];

struct Kept {
    by: u32,
    state: Vec<u8>,
}

struct Drag {
    id: u32,
    grab: (f32, f32),
    start: (f32, f32),
    last: (f32, f32),
    velocity: (f32, f32),
    zone: Option<Zone>,
}

pub struct Pointer {
    pub at: (f32, f32),
    pub clicked: bool,
    pub held: bool,
    pub wheel: i32,
    pub covered: bool,
}

pub struct WindowManager {
    windows: Vec<Window>,
    dragging: Option<Drag>,
    resizing: Option<(u32, f32, f32)>,
    pressing: Option<u32>,
    next_id: u32,
    screen: (f32, f32),
    layout_memory: Vec<(u32, Placement, Option<Placement>)>,
    ghost: Ghost,
    spaces: Spaces,
    overview: Overview,
    pointer_at: (f32, f32),
    title_click: (u32, f32),
    tiles: [[f32; 4]; SLOTS],
    poured: Vec<AppKind>,
    kept: [Kept; SLOTS],
    shed: Vec<Clump>,
    roofs: Vec<(usize, Rect)>,
}

impl WindowManager {
    pub fn new(width: f32, height: f32, tiles: [[f32; 4]; SLOTS]) -> Self {
        Self {
            windows: Vec::new(),
            dragging: None,
            resizing: None,
            pressing: None,
            next_id: 1,
            screen: (width, height),
            layout_memory: Vec::new(),
            ghost: Ghost::new(),
            spaces: Spaces::new(width),
            overview: Overview::new(),
            pointer_at: (width * 0.5, height * 0.5),
            title_click: (0, DOUBLE_CLICK_SECONDS),
            tiles,
            poured: Vec::new(),
            kept: [const { Kept { by: 0, state: Vec::new() } }; SLOTS],
            shed: Vec::new(),
            roofs: Vec::new(),
        }
    }

    fn index_of_kind(&self, kind: AppKind) -> Option<usize> {
        self.windows
            .iter()
            .position(|w| w.kind == kind && !w.is_leaving())
    }

    pub fn is_open(&self, kind: AppKind) -> bool {
        self.index_of_kind(kind).is_some()
    }

    pub fn focused_kind(&self) -> Option<AppKind> {
        self.windows.iter().rev().find(|w| w.is_present()).map(|w| w.kind)
    }

    pub fn is_under(&self, (px, py): (f32, f32)) -> bool {
        self.is_overview() || self.windows.iter().any(|w| w.is_present() && w.contains(px, py))
    }

    pub fn is_writing(&self) -> bool {
        !self.is_overview() && self.windows.iter().rev().find(|w| w.is_present()).is_some_and(|w| w.app.takes_text())
    }

    pub fn drop_drag(&mut self) {
        if let Some(drag) = self.dragging.take() {
            crate::serial_println!("[wm] window {} dropped", drag.id);
        }
        self.resizing = None;
        self.pressing = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some() || self.resizing.is_some() || self.pressing.is_some()
    }

    pub fn open(&mut self, kind: AppKind, x: f32, y: f32, delay: f32) {
        self.leave_overview();
        if let Some(idx) = self.index_of_kind(kind) {
            self.go_to_space(self.windows[idx].space);
            let mut win = self.windows.remove(idx);
            if win.is_present() {
                win.lift.nudge(RAISE_KICK);
            } else {
                win.restore(0.0);
            }
            self.windows.push(win);
            return;
        }

        let (content_w, content_h) = kind.content_size();
        let (width, height) = Window::outer_size((content_w as i32, content_h as i32));
        let id = self.next_id;
        self.next_id += 1;

        let (mut x, mut y) = (x, y);
        for _ in 0..OPEN_TRIES {
            let taken = self
                .windows
                .iter()
                .any(|w| !w.away && (w.x - x).abs() < 12.0 && (w.y - y).abs() < 12.0);
            if !taken {
                break;
            }
            x += OPEN_STEP.0;
            y += OPEN_STEP.1;
        }

        let x = x.clamp(8.0, (self.screen.0 - width as f32 - 8.0).max(8.0));
        let y = y.clamp(TOP_BAR_FLOOR, (self.screen.1 - height as f32 - 8.0).max(TOP_BAR_FLOOR));
        let mut win = Window::new(id, kind, (x, y), self.tiles[kind.slot()], delay);
        win.space = self.spaces.current();
        win.app.unpack(&mut Unpacker::new(&self.state_of(kind)));
        if delay == 0.0 {
            sound::open(win.center_x());
        }
        self.windows.push(win);
        crate::serial_println!("[wm] window {} opened ({}x{})", id, width, height);
    }

    fn state_of(&self, kind: AppKind) -> Vec<u8> {
        let kept = &self.kept[kind.slot()];
        let newest = self.windows.iter().filter(|w| w.kind == kind && w.id >= kept.by).max_by_key(|w| w.id);
        newest.map_or_else(|| kept.state.clone(), |win| win.app_state())
    }

    fn drop_where(&mut self, is_gone: impl Fn(&Window) -> bool) {
        for win in self.windows.iter().filter(|w| is_gone(w)) {
            let kept = &mut self.kept[win.kind.slot()];
            if win.id >= kept.by {
                *kept = Kept { by: win.id, state: win.app_state() };
            }
        }
        self.windows.retain(|w| !is_gone(w));
    }

    pub fn pack(&self, into: &mut Packer) {
        into.byte(SLOTS as u8);
        for slot in 0..SLOTS {
            into.parcel(&self.state_of(Dock::app(slot)));
        }
        into.byte(self.spaces.current() as u8);
        for win in self.windows.iter().filter(|w| !w.is_leaving()) {
            win.pack(into);
        }
    }

    pub fn unpack(&mut self, from: &mut Unpacker, delay: f32, stagger: f32) -> Option<()> {
        for slot in 0..from.byte()? as usize {
            let state = from.parcel()?;
            if let Some(kept) = self.kept.get_mut(slot) {
                kept.state = state.to_vec();
            }
        }
        let current = (from.byte()? as usize).min(SPACES - 1);
        self.spaces.appear_at(current);
        while let Some(slot) = from.byte() {
            let kind = Dock::app((slot as usize).min(SLOTS - 1));
            if self.is_open(kind) {
                return None;
            }
            let arrival = delay + self.windows.len() as f32 * stagger;
            let mut win = Window::new(self.next_id, kind, (0.0, 0.0), self.tiles[kind.slot()], arrival);
            win.unpack(from, self.screen)?;
            win.away = win.space != current;
            win.app.unpack(&mut Unpacker::new(&self.kept[kind.slot()].state));
            crate::serial_println!("[wm] window {} opened ({}x{}) again", win.id, win.width, win.height);
            self.next_id += 1;
            self.windows.push(win);
        }
        Some(())
    }

    pub fn set_clock(&mut self, day_seconds: u32) {
        for win in self.windows.iter_mut() {
            win.app.set_clock(day_seconds);
        }
    }

    fn focused_id(&self) -> Option<u32> {
        self.windows
            .iter()
            .rev()
            .find(|w| w.is_present())
            .map(|w| w.id)
    }

    fn press(&mut self, px: f32, py: f32) {
        let Some(idx) = self
            .windows
            .iter()
            .rposition(|w| w.is_interactive() && w.contains(px, py))
        else {
            return;
        };

        let win = self.windows.remove(idx);
        self.windows.push(win);
        let win = self.windows.last_mut().unwrap();

        if win.on_close(px, py) {
            win.begin_close();
        } else if win.on_minimize(px, py) {
            win.begin_minimize(0.0);
        } else if win.on_grip(px, py) {
            win.before_snap = None;
            self.resizing = Some((
                win.id,
                win.x + win.width as f32 - px,
                win.y + win.height as f32 - py,
            ));
        } else if win.on_title_bar(px, py) {
            let id = win.id;
            let doubled = self.title_click.0 == id && self.title_click.1 < DOUBLE_CLICK_SECONDS;
            self.title_click = (id, if doubled { DOUBLE_CLICK_SECONDS } else { 0.0 });
            if doubled {
                self.fill_focused();
                return;
            }
            let win = self.windows.last_mut().unwrap();
            self.dragging = Some(Drag {
                id,
                grab: (px - win.x, py - win.y),
                start: (px, py),
                last: (px, py),
                velocity: (0.0, 0.0),
                zone: None,
            });
        } else {
            self.pressing = Some(win.id);
        }
    }

    pub fn close_focused(&mut self) {
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.begin_close();
        }
    }

    pub fn close_all(&mut self) {
        self.drop_where(|w| w.minimized && !w.away);
        for win in self.windows.iter_mut().filter(|w| !w.is_leaving() && !w.away) {
            win.begin_close();
        }
    }

    pub fn close_others(&mut self) {
        let Some(keep) = self.focused_id() else { return };
        self.drop_where(|w| w.id != keep && w.minimized && !w.away);
        for win in self.windows.iter_mut().filter(|w| w.id != keep && !w.is_leaving() && !w.away) {
            win.begin_close();
        }
    }

    pub fn minimize_focused(&mut self) {
        self.drop_drag();
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.begin_minimize(0.0);
        }
    }

    pub fn minimize_all(&mut self) {
        self.drop_drag();
        for (step, win) in self.windows.iter_mut().rev().filter(|w| w.is_present()).enumerate() {
            win.begin_minimize(step as f32 * GENIE_STAGGER);
        }
    }

    pub fn minimize_others(&mut self) {
        let Some(keep) = self.focused_id() else { return };
        self.drop_drag();
        for (step, win) in self.windows.iter_mut().filter(|w| w.id != keep && w.is_present()).enumerate() {
            win.begin_minimize(step as f32 * GENIE_STAGGER);
        }
    }

    pub fn toggle_desktop(&mut self) {
        if self.windows.iter().any(|w| w.is_present()) {
            self.minimize_all();
        } else {
            self.restore_all();
        }
    }

    pub fn restore_all(&mut self) {
        for (step, win) in self.windows.iter_mut().filter(|w| w.is_tucked_away()).enumerate() {
            win.restore(step as f32 * GENIE_STAGGER);
        }
    }

    pub fn retreat(&mut self) {
        for (step, win) in self.windows.iter_mut().rev().filter(|w| w.is_on_show()).enumerate() {
            win.retreat((step as f32 * RETREAT_STAGGER).min(RETREAT_LATEST));
        }
    }

    pub fn arrive_again(&mut self, delay: f32, stagger: f32) {
        for (step, win) in self.windows.iter_mut().filter(|w| w.is_present()).enumerate() {
            win.arrive_again(delay + step as f32 * stagger);
        }
    }

    pub fn go_to_space(&mut self, space: usize) {
        self.travel(space, self.dragging.as_ref().map(|drag| drag.id));
    }

    fn travel(&mut self, space: usize, companion: Option<u32>) {
        if space == self.spaces.current() || space >= SPACES {
            return;
        }
        crate::serial_println!("[wm] space {}", space + 1);
        self.spaces.go_to(space);
        sound::chime(SPACE_NOTES[space]);
        self.leave_overview();
        self.resizing = None;
        self.pressing = None;
        for win in self.windows.iter_mut() {
            if Some(win.id) == companion {
                win.space = space;
                win.carried = true;
            } else if win.carried {
                win.carried = false;
                win.glide.shift([-self.spaces.offset_of(win.space), 0.0, 0.0, 0.0]);
            }
            if win.away {
                win.redraw();
            }
            win.away = win.space != space;
        }
    }

    pub fn step_space(&mut self, by: i32) {
        let space = (self.spaces.current() as i32 + by).clamp(0, SPACES as i32 - 1);
        self.go_to_space(space as usize);
    }

    pub fn carry_to_space(&mut self, space: usize) {
        if space == self.spaces.current() {
            return;
        }
        let companion = self.windows.iter_mut().rev().find(|w| w.is_present()).map(|win| {
            win.lift.nudge(RAISE_KICK);
            win.id
        });
        self.travel(space, companion);
    }

    pub fn space_look(&self) -> (f32, f32, [bool; SPACES]) {
        let used = core::array::from_fn(|space| self.windows.iter().any(|w| w.space == space && !w.is_leaving()));
        (self.spaces.position(), self.spaces.haste(), used)
    }

    pub fn take_poured(&mut self) -> Option<AppKind> {
        self.poured.pop()
    }

    pub fn cycle_focus(&mut self) {
        if self.windows.iter().filter(|w| w.is_present()).count() < 2 {
            return;
        }
        if let Some(idx) = self.windows.iter().position(|w| w.is_present()) {
            let mut win = self.windows.remove(idx);
            win.lift.nudge(RAISE_KICK);
            self.windows.push(win);
        }
    }

    pub fn cycle_focus_back(&mut self) {
        if self.windows.iter().filter(|w| w.is_present()).count() < 2 {
            return;
        }
        if let Some(idx) = self.windows.iter().rposition(|w| w.is_present()) {
            let win = self.windows.remove(idx);
            self.windows.insert(0, win);
        }
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.lift.nudge(RAISE_KICK);
        }
    }

    fn follow_drag(&mut self, dt: f32, cursor: (f32, f32)) {
        let screen = self.screen;
        let Some(drag) = self.dragging.as_mut() else { return };
        let Some(win) = self.windows.iter_mut().find(|w| w.id == drag.id && w.is_present()) else {
            self.dragging = None;
            return;
        };

        let blend = |old: f32, now: f32, before: f32| old + ((now - before) / dt - old) * 0.3;
        drag.velocity = (
            blend(drag.velocity.0, cursor.0, drag.last.0),
            blend(drag.velocity.1, cursor.1, drag.last.1),
        );
        drag.last = cursor;

        let travelled = (cursor.0 - drag.start.0).abs() + (cursor.1 - drag.start.1).abs();
        if travelled < UNSNAP_DISTANCE && win.before_snap.is_some() {
            return;
        }
        if travelled >= UNSNAP_DISTANCE {
            self.title_click.1 = DOUBLE_CLICK_SECONDS;
        }
        if let Some(earlier) = win.before_snap.take() {
            let from = win.outline();
            win.fit(earlier.content, screen);
            drag.grab.0 *= win.width as f32 / from[2];
            win.place(cursor.0 - drag.grab.0, cursor.1 - drag.grab.1, screen);
            win.glide_from(from);
        } else {
            win.place(cursor.0 - drag.grab.0, cursor.1 - drag.grab.1, screen);
        }
        drag.zone = if travelled < UNSNAP_DISTANCE { None } else { Zone::at(cursor, screen) };
    }

    fn release_drag(&mut self) {
        let screen = self.screen;
        let Some(drag) = self.dragging.take() else { return };
        let Some(win) = self.windows.iter_mut().find(|w| w.id == drag.id && w.is_present()) else { return };

        if let Some(zone) = drag.zone {
            let at = (drag.start.0 - drag.grab.0, drag.start.1 - drag.grab.1);
            win.before_snap = Some(Placement { at, ..win.placement() });
            win.glide_into(zone.area(screen), screen);
            sound::tock(win.center_x(), 0.22);
            crate::serial_println!("[wm] window {} snapped", win.id);
            return;
        }
        let (vx, vy) = (
            drag.velocity.0.clamp(-FLING_LIMIT, FLING_LIMIT),
            drag.velocity.1.clamp(-FLING_LIMIT, FLING_LIMIT),
        );
        if vx * vx + vy * vy > FLING_SPEED * FLING_SPEED {
            let right = (screen.0 - win.width as f32 - FLING_MARGIN).max(FLING_MARGIN);
            let bottom = (screen.1 - win.height as f32 - FLING_MARGIN).max(TOP_BAR_FLOOR);
            let x = (win.x + vx * FLING_REACH).clamp(FLING_MARGIN, right);
            let y = (win.y + vy * FLING_REACH).clamp(TOP_BAR_FLOOR, bottom);
            win.glide_to((x, y), screen);
            win.glide.throw((vx, vy));
        }
    }

    pub fn update(&mut self, dt: f32, pointer: &Pointer, keys: &KeyBatch) {
        let cursor = pointer.at;
        let real_dt = dt / theme::tempo();
        self.title_click.1 += real_dt;
        self.pointer_at = cursor;
        let hands_on = !self.is_overview();
        self.update_overview(dt, pointer);
        if pointer.clicked && hands_on {
            self.press(cursor.0, cursor.1);
        }
        if !pointer.held {
            self.release_drag();
            self.resizing = None;
        }

        if let Some((id, grab_x, grab_y)) = self.resizing {
            let screen = self.screen;
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == id && w.is_present()) {
                let size = Window::inner_size(cursor.0 + grab_x - win.x, cursor.1 + grab_y - win.y);
                win.grow(size, screen);
            }
        }
        self.follow_drag(real_dt, cursor);

        let focused_id = self.overview.chosen().or(self.focused_id());
        let under_cursor = self
            .windows
            .iter()
            .rfind(|w| w.is_interactive() && w.contains(cursor.0, cursor.1))
            .filter(|_| !pointer.covered && hands_on)
            .map(|w| w.id);
        let dragging_id = self.dragging.as_ref().map(|drag| drag.id);
        let zone = self.dragging.as_ref().and_then(|drag| drag.zone);
        let from = self.windows.last().map_or([0.0; 4], |w| w.visual());
        self.ghost.update(dt, zone.map(|z| z.area(self.screen)), from);

        self.spaces.step(dt);
        for win in self.windows.iter_mut() {
            win.carried &= !self.spaces.is_resting();
            win.shift = if win.carried { 0.0 } else { self.spaces.offset_of(win.space) };
            let focused = Some(win.id) == focused_id;
            sound::set_stage(win.center_x(), if focused { 1.0 } else { 0.0 });
            if win.animate(dt, focused, Some(win.id) == dragging_id) {
                self.poured.push(win.kind);
            }
            win.shake(real_dt, |clump| self.shed.push(clump));
            if win.is_leaving() {
                continue;
            }
            if win.minimized || win.away {
                win.app.update(dt, &AppInput::IDLE);
                continue;
            }

            let (ox, oy) = win.content_origin();
            let pressing = self.pressing == Some(win.id);
            let hovering = under_cursor == Some(win.id);
            let input = AppInput {
                cursor: (cursor.0 - ox, cursor.1 - oy),
                clicked: pointer.clicked && pressing,
                held: pressing && (pointer.held || pointer.clicked),
                hovering,
                focused,
                wheel: if hovering { pointer.wheel } else { 0 },
                keys: if focused { keys } else { &KeyBatch::EMPTY },
            };
            win.app.update(dt, &input);
        }

        if !pointer.held {
            self.pressing = None;
        }
        self.drop_where(|w| w.is_gone());
        self.roofs.clear();
        self.roofs.extend(self.windows.iter().enumerate().rev().filter_map(|(i, w)| Some((i, w.roof()?))));
    }

    pub fn settle(&mut self) {
        self.ghost = Ghost::new();
        self.overview = Overview::new();
        for win in self.windows.iter_mut() {
            win.settle();
        }
    }

    fn screen_rect(&self) -> Rect {
        Rect::from_size(0, 0, self.screen.0 as i32, self.screen.1 as i32)
    }

    pub fn render_surfaces(&mut self) {
        let screen = self.screen_rect();
        for win in self.windows.iter_mut().filter(|w| w.painted().intersects(&screen)) {
            win.refresh();
        }
    }

    pub fn stale_ink(&self) -> Option<(&'static str, usize, usize)> {
        let screen = self.screen_rect();
        self.windows.iter().filter(|w| w.painted().intersects(&screen)).find_map(|w| w.stale_ink().map(|(x, y)| (w.app.title(), x, y)))
    }

    pub fn damage_into(&mut self, into: &mut Damage) {
        for win in self.windows.iter_mut() {
            let damage = win.take_damage();
            if !damage.is_empty() {
                into.add(damage);
            }
            let snow = win.take_snow_damage();
            if !snow.is_empty() {
                into.add(snow);
            }
        }
        self.ghost.damage(into);
    }

    pub fn covers_into(&self, into: &mut Vec<Cover>) {
        let screen = self.screen_rect();
        into.extend(self.windows.iter().filter_map(|w| w.cover()).filter(|cover| cover.area.intersects(&screen)));
    }

    pub fn draw(&self, frame: &mut Frame) {
        let clip = frame.clip();
        let top = self.windows.len().saturating_sub(1);
        for (i, win) in self.windows.iter().enumerate() {
            if i == top {
                self.ghost.draw(frame);
            }
            let whole = win.painted().intersect(&clip);
            if whole.is_empty() {
                continue;
            }
            let mut visible = Patches::new(whole);
            if !frame.is_thorough() {
                self.windows[i + 1..].iter().flat_map(|w| w.solid_parts()).for_each(|part| visible.cut(&part));
            }
            if visible.area() * 100 > whole.area() * WORTH_SPLITTING {
                win.draw(frame);
                continue;
            }
            for part in visible.iter() {
                frame.set_clip(*part);
                win.draw(frame);
            }
            frame.set_clip(clip);
        }
        if self.windows.is_empty() {
            self.ghost.draw(frame);
        }
    }

    pub fn draw_pouring(&self, frame: &mut Frame, from_y: i32) {
        for win in &self.windows {
            win.draw_pouring(frame, from_y);
        }
    }
}

impl Roofs for WindowManager {
    fn catch(&mut self, x: f32, span: (f32, f32), amount: i32) -> Option<f32> {
        for (i, roof) in &self.roofs {
            match self.windows[*i].catch(*roof, x, span, amount) {
                Touch::Landed(y) => return Some(y),
                Touch::Hidden => return None,
                Touch::Missed => {}
            }
        }
        None
    }

    fn thaw(&mut self, (beat, beats): (u32, u32), thaw: i32) {
        for win in self.windows.iter_mut().filter(|w| w.id % beats == beat) {
            win.thaw(thaw);
        }
    }

    fn brush(&mut self, at: (f32, f32), velocity: (f32, f32)) {
        for (i, roof) in &self.roofs {
            if self.windows[*i].sweep(*roof, at, velocity, |clump| self.shed.push(clump)) {
                break;
            }
        }
    }

    fn take_shed(&mut self) -> Vec<Clump> {
        core::mem::take(&mut self.shed)
    }
}

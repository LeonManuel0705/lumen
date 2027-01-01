use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use crate::anim::{easing, Spring, Tween};
use crate::apps::AppKind;
use crate::arch::idt::TICKS;
use crate::arch::rtc::Date;
use crate::dawn::Dawn;
use crate::display::{self, Frame};
use crate::dock::{Dock, DockAction, SLOTS as DOCK_SLOTS};
use crate::fireworks::Fireworks;
use crate::gfx::{font_data, shapes, Canvas, Color, Damage, Rect};
use crate::input::{Key, KeyBatch, KeyEvent, Mods, Snapshot};
use crate::outdoors::{Moment, Outdoors};
use crate::pack::{Packer, Unpacker};
use crate::pager::Pager;
use crate::sky::{Backdrop, Sky};
use crate::sound;
use crate::theme;
use crate::veil::Cover;
use crate::widgets::{self, RollingClock};
use crate::wm::{Pointer, WindowManager, SPACES};

#[derive(PartialEq, Copy, Clone)]
enum ShellMode {
    Waking,
    Locked,
    Unlocking,
    Desktop,
    Locking,
}

const MAX_RIPPLES: usize = 8;
const LOCK_KEY: Key = Key::Char('l');
const MUTE_KEY: Key = Key::Char('t');
const FIREWORKS_KEY: Key = Key::Char('f');
const LOCK_SECONDS: f32 = 0.45;
const TOP_BAR_LIFT: f32 = 22.0;
const TOP_BAR_CORNER: i32 = 22;
const CHROME_HIDES_FROM: f32 = 0.5;
const HINT_FROM_BOTTOM: f32 = 138.0;
const RIPPLE_LIFETIME: f32 = 0.95;
const WRITING_LOCKED: f32 = 0.62;
const WRITING_DESKTOP: f32 = 0.45;

#[derive(Copy, Clone)]
struct Ripple {
    x: f32,
    y: f32,
    age: f32,
    alive: bool,
    start_r: f32,
    grow: f32,
    life: f32,
}

impl Ripple {
    const NONE: Ripple = Ripple { x: 0.0, y: 0.0, age: 0.0, alive: false, start_r: 0.0, grow: 0.0, life: 1.0 };
}

fn dock_key(c: char) -> Option<usize> {
    (c as usize).checked_sub('1' as usize).filter(|slot| *slot < DOCK_SLOTS)
}

fn space_key(c: char) -> Option<usize> {
    (c as usize).checked_sub('1' as usize).filter(|space| *space < SPACES)
}

pub struct Scene {
    width: f32,
    height: f32,
    clock_phase: f32,
    view: Backdrop,
    hour: u32,
    cursor_target_x: f32,
    cursor_target_y: f32,
    cursor_x: Spring,
    cursor_y: Spring,
    ripples: [Ripple; MAX_RIPPLES],
    next_ripple: usize,
    mode: ShellMode,
    dawn: Dawn,
    eager: bool,
    top_clock: RollingClock,
    big_clock: RollingClock,
    clock_entrance: Tween,
    lock_entrance: Tween,
    unlock: Tween,
    lock: Tween,
    date_buf: [u8; 48],
    date_len: usize,
    windows: WindowManager,
    dock: Dock,
    pager: Pager,
    fireworks: Fireworks,
    outdoors: Outdoors,
    greeted: bool,
    remembered: Option<Vec<u8>>,
    lock_key_down: bool,
    damage: Damage,
    last_cursor: (i32, i32),
    last_tint: Color,
    date_dirty: bool,
}

impl Scene {
    pub fn new(width: usize, height: usize, sky: Sky, remembered: Option<Vec<u8>>) -> Self {
        let w = width as f32;
        let h = height as f32;
        let mid_x = w * 0.5;
        let mid_y = h * 0.5;
        let dock = Dock::new(width as i32, height as i32);
        theme::set_current_sky(sky);
        let view = theme::backdrop(sky);
        theme::set_wall_ink(view.palette().ink, true);
        display::begin_baking(view);
        let bar = Self::top_bar_in(w);
        let bar = Rect::from_size(bar.0, bar.1, bar.2, bar.3);
        let outdoors = Outdoors::new((w, h), (bar, TOP_BAR_CORNER), dock.panel());
        Self {
            width: w,
            height: h,
            clock_phase: 0.0,
            view,
            hour: 0,
            cursor_target_x: mid_x,
            cursor_target_y: mid_y,
            cursor_x: Spring::new(mid_x, 8000.0, 200.0),
            cursor_y: Spring::new(mid_y, 8000.0, 200.0),
            ripples: [Ripple::NONE; MAX_RIPPLES],
            next_ripple: 0,
            mode: ShellMode::Waking,
            dawn: Dawn::new(),
            eager: false,
            top_clock: RollingClock::new(&font_data::FONT_CLOCK, true),
            big_clock: RollingClock::new(&font_data::FONT_BIG, false),
            clock_entrance: Tween::new(0.7, 0.35),
            lock_entrance: Tween::new(0.8, 0.3),
            unlock: Tween::new(0.55, 0.0),
            lock: Tween::new(LOCK_SECONDS, 0.0),
            date_buf: [0; 48],
            date_len: 0,
            windows: WindowManager::new(w, h, dock.tiles()),
            dock,
            pager: Pager::new(),
            fireworks: Fireworks::new((w, h)),
            outdoors,
            greeted: false,
            remembered,
            lock_key_down: false,
            damage: Damage::new(width as i32, height as i32),
            last_cursor: (mid_x as i32, mid_y as i32),
            last_tint: Color::LUMEN_ACCENT,
            date_dirty: true,
        }
    }

    pub fn finish_frame(&mut self) -> Damage {
        if self.shows_desktop() {
            self.windows.render_surfaces();
        }
        self.follow_sky();
        self.collect_damage();
        let out = self.damage;
        self.damage.clear();
        out
    }

    pub fn stale_ink(&self) -> Option<(&'static str, usize, usize)> {
        if self.shows_desktop() { self.windows.stale_ink() } else { None }
    }

    fn shows_desktop(&self) -> bool {
        !matches!(self.mode, ShellMode::Waking | ShellMode::Locked)
    }

    fn follow_sky(&mut self) {
        let cursor = self.cursor_at();
        if let Some(band) = display::keep_baking(cursor) {
            self.damage.add(band);
        }
        if self.mode == ShellMode::Waking {
            let was_opening = self.dawn.is_opening();
            self.dawn.follow_iris();
            if self.dawn.is_opening() && !was_opening {
                sound::wake();
            }
            self.damage.add(self.dawn.take_damage(cursor));
            if was_opening && !self.dawn.is_opening() {
                self.finish_waking();
            }
        }
        let wanted = theme::chosen_sky().unwrap_or(Sky::at_hour(self.hour));
        let wanted_view = theme::backdrop(wanted);
        if wanted_view != self.view && !display::is_baking() {
            self.view = wanted_view;
            theme::set_current_sky(wanted);
            theme::set_wall_ink(wanted_view.palette().ink, false);
            display::begin_baking(wanted_view);
        }
    }

    fn follow_clock_settings(&mut self) {
        if self.top_clock.shows_seconds() != theme::seconds() {
            self.top_clock.toggle_seconds();
            self.repaint_top_bar();
        }
        if self.top_clock.is_twelve_hour() != theme::twelve_hour() {
            self.top_clock.toggle_twelve_hour();
            self.big_clock.toggle_twelve_hour();
        }
    }

    fn repaint_top_bar(&mut self) {
        let (x, y, w, h) = self.top_bar_rect();
        self.damage.add(Rect::from_size(x, y, w, h));
    }

    pub fn pack_desktop(&self) -> Option<Vec<u8>> {
        self.greeted.then(|| {
            let mut desktop = Packer::default();
            self.windows.pack(&mut desktop);
            desktop.finish()
        })
    }

    pub fn is_locked(&self) -> bool {
        self.mode == ShellMode::Locked
    }

    pub fn repaint_everything(&mut self) {
        self.damage.mark_all();
    }

    fn cursor_at(&self) -> (i32, i32) {
        (self.cursor_x.current as i32, self.cursor_y.current as i32)
    }

    fn cursor_tint(&self) -> Color {
        self.dock.hover_tint().unwrap_or(theme::accent())
    }

    fn cursor_rect_at(at: (i32, i32)) -> Rect {
        Rect::from_size(at.0 - 24, at.1 - 24, 48, 48)
    }

    fn top_clock_rect(&self) -> Rect {
        let (bx, by, bw, bh) = self.top_bar_rect();
        let baseline = by + (bh + self.top_clock.digit_height()) / 2;
        self.top_clock.changed_rect(bx + bw / 2, baseline)
    }

    fn lock_slide(&self) -> f32 {
        if self.mode == ShellMode::Unlocking { self.unlock.t() } else { 0.0 }
    }

    fn lock_baselines(&self) -> (i32, i32) {
        let rise = ((1.0 - easing::ease_out_back(self.lock_entrance.t())) * 24.0) as i32;
        let slide = (easing::ease_in_quad(self.lock_slide()) * self.height * 0.45) as i32;
        ((self.height * 0.382) as i32 + rise - slide, (self.height - HINT_FROM_BOTTOM) as i32 - slide / 3)
    }

    fn damage_lock(&mut self, moving: bool) {
        let cx = (self.width * 0.5) as i32;
        let (baseline, hint_y) = self.lock_baselines();
        let moving = moving || self.lock_entrance.t() < 1.0 || theme::wall_ink_is_easing();
        self.damage.add(if moving {
            self.big_clock.full_rect(cx, baseline)
        } else {
            self.big_clock.changed_rect(cx, baseline)
        });
        self.damage.add(Rect::new(cx - 300, hint_y - 32, cx + 300, hint_y + 16));
        if moving || self.date_dirty {
            let font = &font_data::FONT_UI;
            let half = self.date_len as i32 * 12 + 24;
            let top = baseline + 66 - font.ascent as i32 - 4;
            self.damage.add(Rect::new(cx - half, top, cx + half, baseline + 66 - font.descent as i32 + 4));
            self.date_dirty = false;
        }
    }

    fn damage_desktop(&mut self) {
        if self.mode != ShellMode::Desktop || self.clock_entrance.t() < 1.0 {
            let (x, y, w, h) = self.top_bar_rect();
            let y = y - self.top_bar_lift();
            self.damage.add(Rect::from_size(x, y, w, h).union(&shapes::shadow_bounds(x, y, w, h)));
        } else {
            self.damage.add(self.top_clock_rect());
        }
        self.damage.add(self.pager.take_damage());
        self.windows.damage_into(&mut self.damage);
        self.dock.damage(&mut self.damage);
    }

    fn top_bar_lift(&self) -> i32 {
        ((1.0 - self.chrome_t()) * TOP_BAR_LIFT) as i32
    }

    pub fn set_clock(&mut self, day_seconds: u32) {
        self.hour = day_seconds / 3600;
        self.top_clock.set(day_seconds);
        self.big_clock.set(day_seconds);
        self.windows.set_clock(day_seconds);
        if self.mode != ShellMode::Waking {
            self.fireworks.follow_clock(day_seconds);
        }
    }

    pub fn set_date(&mut self, date: &Date, bytes: &[u8]) {
        self.fireworks.set_date(date);
        let n = bytes.len().min(self.date_buf.len());
        if self.date_len != n || self.date_buf[..n] != bytes[..n] {
            self.date_dirty = true;
        }
        self.date_buf[..n].copy_from_slice(&bytes[..n]);
        self.date_len = n;
    }

    fn finish_waking(&mut self) {
        crate::serial_println!("[shell] awake after {} ticks", TICKS.load(Ordering::Relaxed));
        self.mode = ShellMode::Locked;
        self.damage.mark_all();
        if self.eager {
            self.begin_unlock();
        }
    }

    fn begin_lock(&mut self) {
        if self.mode != ShellMode::Desktop {
            return;
        }
        crate::serial_println!("[shell] locking");
        sound::lock();
        self.mode = ShellMode::Locking;
        self.lock.restart();
        self.lock_entrance.restart();
        self.windows.drop_drag();
        self.windows.retreat();
        self.date_dirty = true;
    }

    fn begin_unlock(&mut self) {
        crate::serial_println!("[shell] unlocking");
        sound::unlock();
        self.mode = ShellMode::Unlocking;
        self.unlock.restart();
        self.clock_entrance.restart();
        self.dock.begin_entrance();
        if self.greeted {
            self.windows.arrive_again(0.24, 0.12);
            return;
        }
        self.greeted = true;
        if let Some(desktop) = self.remembered.take() {
            if self.windows.unpack(&mut Unpacker::new(&desktop), 0.24, 0.12).is_none() {
                crate::serial_println!("[shell] the remembered desktop broke off");
            }
            return;
        }
        self.windows.open(AppKind::Ball, self.width * 0.19, self.height * 0.28, 0.24);
        self.windows.open(AppKind::Clock, self.width * 0.63, self.height * 0.34, 0.44);
    }


    fn chrome_hit(&self, px: f32, py: f32) -> bool {
        let inside = |(x, y, w, h): (i32, i32, i32, i32)| {
            px >= x as f32 && px < (x + w) as f32 && py >= y as f32 && py < (y + h) as f32
        };
        inside(self.top_bar_rect())
    }

    fn dock_state(&self) -> [u8; DOCK_SLOTS] {
        let focused = self.windows.focused_kind();
        core::array::from_fn(|slot| {
            let kind = Dock::app(slot);
            if Some(kind) == focused {
                2
            } else {
                self.windows.is_open(kind) as u8
            }
        })
    }

    fn apply_dock(&mut self, action: DockAction) -> bool {
        match action {
            DockAction::None => false,
            DockAction::Consumed => true,
            DockAction::Launch(kind) => {
                self.windows.open(kind, self.width * 0.32, self.height * 0.3, 0.0);
                true
            }
        }
    }

    fn steer_overview(&mut self, event: &KeyEvent) -> bool {
        match event.key {
            Key::Tab if event.mods.alt => self.windows.leave_overview(),
            Key::Space if event.mods.alt => self.windows.leave_overview(),
            Key::Escape => self.windows.leave_overview(),
            Key::Enter | Key::Space => self.windows.pick_chosen(),
            Key::Tab => self.windows.choose_next(event.mods.shift),
            Key::Left if !event.mods.ctrl => self.windows.choose_beside(-1, 0),
            Key::Right if !event.mods.ctrl => self.windows.choose_beside(1, 0),
            Key::Up => self.windows.choose_beside(0, -1),
            Key::Down => self.windows.choose_beside(0, 1),
            _ => return !self.leaves_overview(event),
        }
        true
    }

    fn leaves_overview(&self, event: &KeyEvent) -> bool {
        let Mods { shift, ctrl, alt } = event.mods;
        match event.key {
            LOCK_KEY => ctrl,
            MUTE_KEY | FIREWORKS_KEY => alt,
            Key::Char(c) if dock_key(c).is_some() => !shift && (!alt || space_key(c).is_some()),
            Key::Left | Key::Right => ctrl && !alt && !shift,
            _ => false,
        }
    }

    fn handle_shortcuts(&mut self, keys: &KeyBatch) -> KeyBatch {
        let mut rest = KeyBatch::EMPTY;
        for event in keys.iter() {
            if self.mode == ShellMode::Locking {
                break;
            }
            if !event.pressed {
                rest.push(*event);
                continue;
            }
            if self.windows.is_overview() && self.steer_overview(event) {
                continue;
            }
            if event.text.is_some() && self.windows.is_writing() {
                rest.push(*event);
                continue;
            }
            match event.key {
                Key::Space | Key::Tab if event.mods.alt => self.windows.toggle_overview(),
                Key::Escape => self.windows.close_focused(),
                LOCK_KEY if event.mods.ctrl => self.begin_lock(),
                Key::Char('w') if event.mods.ctrl && event.mods.alt => self.windows.close_others(),
                Key::Char('w') if event.mods.ctrl && event.mods.shift => self.windows.close_all(),
                Key::Char('w') if event.mods.ctrl => self.windows.close_focused(),
                Key::Char('m') if event.mods.ctrl && event.mods.alt => self.windows.restore_all(),
                Key::Char('m') if event.mods.ctrl && event.mods.shift => self.windows.minimize_all(),
                Key::Char('m') if event.mods.ctrl => self.windows.minimize_focused(),
                Key::Char('m') if event.mods.alt && event.mods.shift => self.windows.minimize_others(),
                Key::Char('d') if event.mods.alt => self.windows.toggle_desktop(),
                FIREWORKS_KEY if event.mods.alt => self.fireworks.salute(),
                MUTE_KEY if event.mods.alt => {
                    theme::toggle_mute();
                    sound::chime(8);
                }
                Key::Char('c') if event.mods.alt && event.mods.shift => self.windows.cascade_all(),
                Key::Char('c') if event.mods.alt => self.windows.center_focused(),
                Key::Char('x') if event.mods.alt => self.windows.swap_focused(),
                Key::Char('h') if event.mods.alt && event.mods.shift => self.windows.home_all(),
                Key::Char('h') if event.mods.alt => self.windows.home_focused(),
                Key::Char('v') if event.mods.alt && event.mods.shift => self.windows.tile_rows(),
                Key::Enter if event.mods.alt && event.mods.shift => self.windows.tile_all(),
                Key::Char('g') if event.mods.alt => self.windows.tile_grid(),
                Key::Char('b') if event.mods.alt && event.mods.shift => self.windows.bounce_all(),
                Key::Char('b') if event.mods.alt => self.windows.bounce_focused(),
                Key::Char('e') if event.mods.alt => self.windows.match_size_all(),
                Key::Char('s') if event.mods.alt => self.windows.scatter_all(),
                Key::Char('u') if event.mods.alt => self.windows.undo_layout(),
                Key::Enter if event.mods.alt => self.windows.fill_focused(),
                Key::Char('r') if event.mods.alt && event.mods.shift => self.windows.reset_size_all(),
                Key::Char('r') if event.mods.alt => self.windows.reset_size_focused(),
                Key::Left if event.mods.alt && event.mods.ctrl => self.windows.snap_focused(-1, 0),
                Key::Right if event.mods.alt && event.mods.ctrl => self.windows.snap_focused(1, 0),
                Key::Up if event.mods.alt && event.mods.ctrl => self.windows.snap_focused(0, -1),
                Key::Down if event.mods.alt && event.mods.ctrl => self.windows.snap_focused(0, 1),
                Key::Left if event.mods.ctrl && event.mods.shift => self.windows.resize_focused(-1, 0),
                Key::Right if event.mods.ctrl && event.mods.shift => self.windows.resize_focused(1, 0),
                Key::Up if event.mods.ctrl && event.mods.shift => self.windows.resize_focused(0, -1),
                Key::Down if event.mods.ctrl && event.mods.shift => self.windows.resize_focused(0, 1),
                Key::Left if event.mods.ctrl => self.windows.step_space(-1),
                Key::Right if event.mods.ctrl => self.windows.step_space(1),
                Key::Left if event.mods.alt => self.windows.nudge_focused(-1, 0, event.mods.shift),
                Key::Right if event.mods.alt => self.windows.nudge_focused(1, 0, event.mods.shift),
                Key::Up if event.mods.alt => self.windows.nudge_focused(0, -1, event.mods.shift),
                Key::Down if event.mods.alt => self.windows.nudge_focused(0, 1, event.mods.shift),
                Key::Tab if event.mods.shift => self.windows.cycle_focus_back(),
                Key::Tab => self.windows.cycle_focus(),
                Key::Char(c) if event.mods.alt && space_key(c).is_some() => {
                    let space = space_key(c).unwrap_or_default();
                    if event.mods.shift {
                        self.windows.carry_to_space(space);
                    } else {
                        self.windows.go_to_space(space);
                    }
                }
                Key::Char(c) if dock_key(c).is_some() => {
                    let action = self.dock.activate_from_keyboard(dock_key(c).unwrap_or_default());
                    self.apply_dock(action);
                }
                _ => rest.push(*event),
            }
        }
        rest
    }


    pub fn update(&mut self, dt: f32, input: &Snapshot) {
        theme::step();
        if !input.is_idle() {
            sound::stir();
        }
        self.follow_clock_settings();
        self.clock_phase += dt;
        if self.clock_phase >= 1.0 {
            self.clock_phase -= 1.0;
        }

        self.cursor_target_x = (self.cursor_target_x + input.mouse_dx as f32).clamp(0.0, self.width - 1.0);
        self.cursor_target_y = (self.cursor_target_y + input.mouse_dy as f32).clamp(0.0, self.height - 1.0);
        self.cursor_x.set_target(self.cursor_target_x);
        self.cursor_y.set_target(self.cursor_target_y);
        self.cursor_x.step(dt);
        self.cursor_y.step(dt);
        let dt = dt * theme::tempo();

        let click = input.buttons_just_pressed & 0x01 != 0 && self.mode != ShellMode::Locking;
        let held = input.buttons & 0x01 != 0;
        let cursor = (self.cursor_x.current, self.cursor_y.current);

        if self.mode == ShellMode::Waking {
            self.dawn.update(dt);
            self.eager |= click || input.keys.iter().any(|e| e.pressed);
        } else if self.mode == ShellMode::Locked {
            self.outdoors.hum();
            if click {
                self.spawn_ripple(cursor.0, cursor.1);
            }
            let still_locking = |key| self.lock_key_down && key == LOCK_KEY;
            if input.keys.iter().any(|e| e.pressed && !still_locking(e.key)) || click {
                self.begin_unlock();
            }
        } else {
            self.outdoors.hum();
            if click {
                self.spawn_ripple(cursor.0, cursor.1);
            }
            let interactive = self.mode == ShellMode::Desktop && !self.windows.is_dragging();
            let state = self.dock_state();
            self.dock.set_presence(self.chrome_t());
            let action = self.dock.update(dt, cursor, click, held, &state, interactive);
            let on_bar = self.chrome_hit(cursor.0, cursor.1);
            let covered = on_bar || self.dock.covers(cursor.0, cursor.1);
            if on_bar && self.mode == ShellMode::Desktop {
                if input.wheel != 0 {
                    self.windows.step_space(-input.wheel.signum());
                }
                match Pager::space_at(self.top_bar_rect(), cursor.0, cursor.1) {
                    Some(space) if click => self.windows.go_to_space(space),
                    None if click => self.windows.toggle_overview(),
                    _ => {}
                }
            }
            let taken = self.apply_dock(action) || covered;
            let for_apps = if self.mode == ShellMode::Locking {
                KeyBatch::EMPTY
            } else {
                self.handle_shortcuts(&input.keys)
            };
            let pointer = Pointer { at: cursor, clicked: click && !taken, held, wheel: input.wheel, covered };
            if pointer.clicked && self.fireworks.is_festive() && !self.windows.is_under(cursor) {
                self.fireworks.launch_at(cursor.0, cursor.1);
            }
            self.windows.update(dt, &pointer, &for_apps);
            self.update_pager();
            while let Some(kind) = self.windows.take_poured() {
                self.dock.swallow(kind.slot());
            }
            if let Some((x, y)) = self.dock.take_landing() {
                self.spawn_ripple_sized(x, y, 10.0, 30.0, 0.42);
                sound::tock(x, 0.1);
            }
        }

        if let Some(event) = input.keys.iter().filter(|e| e.key == LOCK_KEY).last() {
            self.lock_key_down = event.pressed;
        }

        self.clock_entrance.step(dt);
        let lock_is_arriving = match self.mode {
            ShellMode::Waking => self.dawn.has_room(),
            ShellMode::Locked | ShellMode::Locking => true,
            _ => false,
        };
        if lock_is_arriving {
            self.lock_entrance.step(dt);
        }
        if self.mode == ShellMode::Locking {
            self.lock.step(dt);
            if self.lock.is_done() {
                self.mode = ShellMode::Locked;
                self.dock.vanish();
                self.windows.settle();
                self.damage.mark_all();
            }
        }
        if self.mode == ShellMode::Unlocking {
            self.unlock.step(dt);
            if self.unlock.is_done() {
                self.mode = ShellMode::Desktop;
            }
        }
        self.top_clock.update(dt);
        self.big_clock.update(dt);
        if self.mode != ShellMode::Waking {
            let height = easing::lerp(WRITING_LOCKED, WRITING_DESKTOP, self.chrome_t());
            self.fireworks.update(dt, (self.width * 0.5, self.height * height), self.chrome_t());
            let moment = Moment {
                cursor,
                is_stirred: !input.is_idle(),
                is_desktop: self.mode == ShellMode::Desktop,
                is_celebrating: self.fireworks.is_celebrating(),
            };
            self.outdoors.update(dt, &moment, &mut self.windows);
        }

        for r in self.ripples.iter_mut() {
            if !r.alive { continue; }
            r.age += dt;
            if r.age > r.life { r.alive = false; }
        }
    }

    fn collect_damage(&mut self) {
        let now = self.cursor_at();
        let tint = self.cursor_tint();
        if now != self.last_cursor || tint != self.last_tint {
            self.damage.add(Self::cursor_rect_at(self.last_cursor));
            self.damage.add(Self::cursor_rect_at(now));
            self.last_cursor = now;
            self.last_tint = tint;
        }

        for r in &self.ripples {
            if !r.alive {
                continue;
            }
            let radius = (r.start_r + (r.age / r.life) * r.grow) as i32 + 6;
            self.damage.add(Rect::from_size(
                r.x as i32 - radius,
                r.y as i32 - radius,
                radius * 2,
                radius * 2,
            ));
        }

        self.outdoors.damage(&mut self.damage);
        self.fireworks.damage(&mut self.damage);
        match self.mode {
            ShellMode::Waking if self.dawn.has_room() => self.damage_lock(true),
            ShellMode::Waking => {}
            ShellMode::Locked => self.damage_lock(false),
            ShellMode::Desktop => self.damage_desktop(),
            ShellMode::Unlocking | ShellMode::Locking => {
                self.damage_lock(true);
                self.damage_desktop();
            }
        }
    }

    fn spawn_ripple(&mut self, x: f32, y: f32) {
        self.spawn_ripple_sized(x, y, 16.0, 180.0, RIPPLE_LIFETIME);
    }

    fn spawn_ripple_sized(&mut self, x: f32, y: f32, start_r: f32, grow: f32, life: f32) {
        self.ripples[self.next_ripple] = Ripple { x, y, age: 0.0, alive: true, start_r, grow, life };
        self.next_ripple = (self.next_ripple + 1) % MAX_RIPPLES;
    }

    fn top_bar_rect(&self) -> (i32, i32, i32, i32) {
        Self::top_bar_in(self.width)
    }

    fn top_bar_in(width: f32) -> (i32, i32, i32, i32) {
        let bar_w = (width * 0.32) as i32;
        let bar_h = 56;
        ((width as i32 - bar_w) / 2, 18, bar_w, bar_h)
    }

    pub fn draw_veil(&self) {
        let mut covers = Vec::new();
        if self.outdoors.is_falling() && self.shows_desktop() {
            self.windows.covers_into(&mut covers);
            self.dock.covers_into(&mut covers);
            if self.chrome_t() > CHROME_HIDES_FROM {
                let (x, y, w, h) = self.top_bar_rect();
                covers.push(Cover { area: Rect::from_size(x, y - self.top_bar_lift(), w, h), corner: TOP_BAR_CORNER });
            }
        }
        display::veil(&covers, |veil| self.outdoors.draw_falling(veil));
    }


    fn chrome_t(&self) -> f32 {
        match self.mode {
            ShellMode::Waking | ShellMode::Locked => 0.0,
            ShellMode::Unlocking => easing::ease_out_quad(self.unlock.t()),
            ShellMode::Desktop => 1.0,
            ShellMode::Locking => 1.0 - easing::ease_in_out_cubic(self.lock.t()),
        }
    }

    fn draw_chrome(&self, frame: &mut Frame) {
        let t = self.chrome_t();
        if t <= 0.01 {
            return;
        }
        let alpha = |a: u8| (a as f32 * t) as u8;
        let clip = frame.clip();

        let (bx, by, bw, bh) = self.top_bar_rect();
        let bar_lift = self.top_bar_lift();
        if Rect::from_size(bx, by - bar_lift, bw, bh)
            .union(&shapes::shadow_bounds(bx, by - bar_lift, bw, bh))
            .intersects(&clip)
        {
            shapes::drop_shadow(frame, bx, by - bar_lift, bw, bh, TOP_BAR_CORNER, alpha(255));
            frame.glass_fill(bx, by - bar_lift, bw, bh, TOP_BAR_CORNER, Color::LUMEN_CARD.with_alpha(130), alpha(255));
            shapes::glass_highlights(frame, bx, by - bar_lift, bw, bh, TOP_BAR_CORNER, alpha(255));
            self.outdoors.draw_on_bar(frame, bar_lift, alpha(255));
        }
    }

    fn draw_top_clock<C: Canvas>(&self, fb: &mut C) {
        let t_in = self.clock_entrance.t();
        if t_in <= 0.0 {
            return;
        }
        let (bx, by, bw, bh) = self.top_bar_rect();
        let master = easing::ease_out_quad(t_in) * if self.mode == ShellMode::Locking { self.chrome_t() } else { 1.0 };
        let rise = ((1.0 - easing::ease_out_back(t_in)) * 14.0) as i32
            - if self.mode == ShellMode::Locking { self.top_bar_lift() } else { 0 };
        let baseline = by + (bh + self.top_clock.digit_height()) / 2 + rise;
        let pulse = 4.0 * self.clock_phase * (1.0 - self.clock_phase);
        self.top_clock.draw(fb, bx + bw / 2, baseline, Color::LUMEN_INK, master, pulse);
    }

    fn update_pager(&mut self) {
        let (position, haste, used) = self.windows.space_look();
        let (x, y, w, h) = self.top_bar_rect();
        let alpha = (easing::ease_out_quad(self.clock_entrance.t()) * self.chrome_t() * 255.0) as u8;
        self.pager.update((x, y - self.top_bar_lift(), w, h), position, haste, used, alpha);
    }

    fn draw_lock<C: Canvas>(&self, fb: &mut C) {
        let t_in = self.lock_entrance.t();
        let master = easing::ease_out_quad(t_in) * (1.0 - self.lock_slide());
        if master <= 0.01 {
            return;
        }
        let cx = (self.width * 0.5) as i32;
        let (big_baseline, hint_y) = self.lock_baselines();
        let pulse = 4.0 * self.clock_phase * (1.0 - self.clock_phase);

        let ink = theme::wall_ink();
        self.big_clock.draw(fb, cx, big_baseline, ink, master, pulse);

        if self.date_len > 0 {
            if let Ok(date) = core::str::from_utf8(&self.date_buf[..self.date_len]) {
                widgets::text_tinted(fb, &font_data::FONT_UI, date, cx, big_baseline + 66, ink.with_alpha((master * 220.0) as u8));
            }
        }

        let hint_alpha = master * (150.0 + 80.0 * pulse) * (1.0 - self.fireworks.greeting());
        widgets::text_tinted(fb, &font_data::FONT_UI, "Leertaste oder Klick zum Entsperren", cx, hint_y, ink.with_alpha(hint_alpha as u8));
    }

    pub fn draw(&self, fb: &mut Frame) {
        let desktop = self.shows_desktop();
        self.outdoors.draw_sky(fb);
        self.fireworks.draw_sky(fb);
        if desktop {
            self.windows.draw(fb);
        }
        self.draw_chrome(fb);
        self.dock.draw_panel(fb);
        let (panel_y, panel_alpha) = self.dock.panel_shown();
        self.outdoors.draw_on_dock(fb, panel_y, panel_alpha);
        if desktop {
            self.windows.draw_pouring(fb, self.dock.panel_top());
        }
        self.dock.draw_icons(fb);
        if desktop {
            self.draw_top_clock(fb);
            self.pager.draw(fb);
        }

        let clip = fb.clip();
        for r in &self.ripples {
            if !r.alive { continue; }
            let t = r.age / r.life;
            let radius = (r.start_r + t * r.grow) as i32;
            let alpha = ((1.0 - t) * (1.0 - t) * 200.0) as u8;
            if alpha < 6 { continue; }
            if !Rect::from_size(r.x as i32 - radius - 4, r.y as i32 - radius - 4, radius * 2 + 8, radius * 2 + 8)
                .intersects(&clip)
            {
                continue;
            }
            shapes::stroke_circle(fb, r.x as i32, r.y as i32, radius, 3, Color::WHITE.with_alpha(alpha));
            shapes::stroke_circle(fb, r.x as i32, r.y as i32, (radius - 8).max(1), 2, theme::accent().with_alpha(alpha / 2));
        }

        if self.mode != ShellMode::Desktop {
            self.draw_lock(fb);
        }
        self.fireworks.draw_writing(fb);

        let (cx, cy) = self.cursor_at();
        let mut size = 1.0;
        if self.mode == ShellMode::Waking {
            self.dawn.draw(fb, (cx, cy));
            size = self.dawn.spark_size();
        }
        let tint = self.cursor_tint();
        for (radius, color) in [
            (22.0, tint.with_alpha(35)),
            (14.0, tint.with_alpha(110)),
            (7.0, Color::WHITE.with_alpha(220)),
            (3.0, Color::WHITE),
        ] {
            shapes::fill_circle(fb, cx, cy, (radius * size) as i32, color);
        }
    }

}

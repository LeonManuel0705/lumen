use crate::anim::{easing, Spring, Tween};
use crate::apps::AppKind;
use crate::display::Frame;
use crate::dock::{Dock, DockAction, SLOTS as DOCK_SLOTS};
use crate::gfx::{font_data, shapes, Canvas, Color, Damage, Framebuffer, Rect};
use crate::input::{Key, KeyBatch, Snapshot};
use crate::theme;
use crate::widgets::{self, RollingClock};
use crate::wm::WindowManager;

#[derive(PartialEq, Copy, Clone)]
enum ShellMode {
    Locked,
    Unlocking,
    Desktop,
}

const FLOOR_FROM_BOTTOM: f32 = 110.0;
const MAX_RIPPLES: usize = 8;
const LOCK_RISE: i32 = 26;
const RIPPLE_LIFETIME: f32 = 0.95;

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

pub struct Scene {
    width: f32,
    height: f32,
    clock_phase: f32,
    sun_x: f32,
    sun_y: f32,
    cursor_target_x: f32,
    cursor_target_y: f32,
    cursor_x: Spring,
    cursor_y: Spring,
    ripples: [Ripple; MAX_RIPPLES],
    next_ripple: usize,
    mode: ShellMode,
    top_clock: RollingClock,
    big_clock: RollingClock,
    clock_entrance: Tween,
    lock_entrance: Tween,
    unlock: Tween,
    date_buf: [u8; 48],
    date_len: usize,
    windows: WindowManager,
    dock: Dock,
    greeted: bool,
    damage: Damage,
    last_cursor: (i32, i32),
    last_tint: Color,
    date_dirty: bool,
}

impl Scene {
    pub fn new(width: usize, height: usize) -> Self {
        let w = width as f32;
        let h = height as f32;
        let mid_x = w * 0.5;
        let mid_y = h * 0.5;
        let dock = Dock::new(width as i32, height as i32);
        Self {
            width: w,
            height: h,
            clock_phase: 0.0,
            sun_x: w - w * 0.18,
            sun_y: h * 0.22,
            cursor_target_x: mid_x,
            cursor_target_y: mid_y,
            cursor_x: Spring::new(mid_x, 8000.0, 200.0),
            cursor_y: Spring::new(mid_y, 8000.0, 200.0),
            ripples: [Ripple::NONE; MAX_RIPPLES],
            next_ripple: 0,
            mode: ShellMode::Locked,
            top_clock: RollingClock::new(&font_data::FONT_CLOCK, true),
            big_clock: RollingClock::new(&font_data::FONT_BIG, false),
            clock_entrance: Tween::new(0.7, 0.35),
            lock_entrance: Tween::new(0.8, 0.3),
            unlock: Tween::new(0.55, 0.0),
            date_buf: [0; 48],
            date_len: 0,
            windows: WindowManager::new(w, h, dock.tiles()),
            dock,
            greeted: false,
            damage: Damage::new(width as i32, height as i32),
            last_cursor: (mid_x as i32, mid_y as i32),
            last_tint: Color::LUMEN_ACCENT,
            date_dirty: true,
        }
    }

    pub fn finish_frame(&mut self) -> Damage {
        if self.mode != ShellMode::Locked {
            self.windows.render_surfaces();
        }
        self.collect_damage();
        let out = self.damage;
        self.damage.clear();
        out
    }

    pub fn repaint_everything(&mut self) {
        self.damage.mark_all();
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

    fn lock_rects(&self) -> (Rect, Rect, Rect) {
        let cx = (self.width * 0.5) as i32;
        let baseline = (self.height * 0.382) as i32;
        let clock = if self.lock_entrance.t() < 1.0 {
            self.big_clock
                .full_rect(cx, baseline)
                .union(&self.big_clock.full_rect(cx, baseline + LOCK_RISE))
        } else {
            self.big_clock.changed_rect(cx, baseline)
        };

        let font = &font_data::FONT_UI;
        let date_half = self.date_len as i32 * 12 + 24;
        let date_top = baseline + 66 - font.ascent as i32 - 4;
        let date = Rect::new(
            cx - date_half,
            date_top,
            cx + date_half,
            baseline + LOCK_RISE + 66 - font.descent as i32 + 4,
        );

        let hint_y = (self.height - 110.0) as i32;
        let hint = Rect::new(cx - 300, hint_y - 32, cx + 300, hint_y + 16);
        (clock, date, hint)
    }

    pub fn set_clock(&mut self, day_seconds: u32) {
        self.top_clock.set(day_seconds);
        self.big_clock.set(day_seconds);
        self.windows.set_clock(day_seconds);
    }

    pub fn set_date(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(self.date_buf.len());
        if self.date_len != n || self.date_buf[..n] != bytes[..n] {
            self.date_dirty = true;
        }
        self.date_buf[..n].copy_from_slice(&bytes[..n]);
        self.date_len = n;
    }

    fn begin_lock(&mut self) {
        self.mode = ShellMode::Locked;
        self.lock_entrance.restart();
        self.windows.drop_drag();
        self.date_dirty = true;
        self.damage.mark_all();
    }

    fn begin_unlock(&mut self) {
        self.mode = ShellMode::Unlocking;
        self.unlock.restart();
        self.clock_entrance.restart();
        self.dock.begin_entrance();
        if self.greeted {
            self.windows.arrive_again(0.24, 0.12);
            return;
        }
        self.greeted = true;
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
        let mut state = [0u8; DOCK_SLOTS];
        for (slot, entry) in state.iter_mut().enumerate() {
            if let Some(kind) = Dock::app_in_slot(slot) {
                *entry = if Some(kind) == focused {
                    2
                } else if self.windows.is_open(kind) {
                    1
                } else {
                    0
                };
            }
        }
        state
    }

    fn apply_dock(&mut self, action: DockAction) -> bool {
        match action {
            DockAction::None => false,
            DockAction::Consumed | DockAction::Denied => true,
            DockAction::Launch(kind) => {
                self.windows.open(kind, self.width * 0.32, self.height * 0.3, 0.0);
                true
            }
        }
    }

    fn handle_shortcuts(&mut self, keys: &KeyBatch) -> KeyBatch {
        let mut rest = KeyBatch::EMPTY;
        for event in keys.iter() {
            if !event.pressed {
                rest.push(*event);
                continue;
            }
            match event.key {
                Key::Escape => self.windows.close_focused(),
                Key::Char('l') if event.mods.ctrl => self.begin_lock(),
                Key::Char('w') if event.mods.ctrl && event.mods.alt => self.windows.close_others(),
                Key::Char('w') if event.mods.ctrl && event.mods.shift => self.windows.close_all(),
                Key::Char('w') if event.mods.ctrl => self.windows.close_focused(),
                Key::Char('m') if event.mods.ctrl && event.mods.alt => self.windows.restore_all(),
                Key::Char('m') if event.mods.ctrl && event.mods.shift => self.windows.minimize_all(),
                Key::Char('m') if event.mods.ctrl => self.windows.minimize_focused(),
                Key::Char('m') if event.mods.alt && event.mods.shift => self.windows.minimize_others(),
                Key::Char('d') if event.mods.alt => self.windows.toggle_desktop(),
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
                Key::Left if event.mods.alt => self.windows.nudge_focused(-1, 0, event.mods.shift),
                Key::Right if event.mods.alt => self.windows.nudge_focused(1, 0, event.mods.shift),
                Key::Up if event.mods.alt => self.windows.nudge_focused(0, -1, event.mods.shift),
                Key::Down if event.mods.alt => self.windows.nudge_focused(0, 1, event.mods.shift),
                Key::Tab if event.mods.shift => self.windows.cycle_focus_back(),
                Key::Tab => self.windows.cycle_focus(),
                Key::Char(c) if ('1'..='6').contains(&c) => {
                    let slot = c as usize - '1' as usize;
                    let action = self.dock.activate_from_keyboard(slot);
                    self.apply_dock(action);
                }
                _ => rest.push(*event),
            }
        }
        rest
    }


    pub fn update(&mut self, dt: f32, input: &Snapshot) {
        theme::step();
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

        let click = input.buttons_just_pressed & 0x01 != 0;
        let held = input.buttons & 0x01 != 0;
        let cursor = (self.cursor_x.current, self.cursor_y.current);

        if self.mode == ShellMode::Locked {
            if click {
                self.spawn_ripple(cursor.0, cursor.1);
            }
            if input.keys.iter().any(|e| e.pressed) || click {
                self.begin_unlock();
            }
        } else {
            if click {
                self.spawn_ripple(cursor.0, cursor.1);
            }
            let interactive = self.mode == ShellMode::Desktop && !self.windows.is_dragging();
            let state = self.dock_state();
            self.dock.set_presence(self.chrome_t());
            let action = self.dock.update(dt, cursor, click, held, &state, interactive);
            let mut taken = self.apply_dock(action);
            if click && !taken && self.chrome_hit(cursor.0, cursor.1) {
                taken = true;
            }
            let for_apps = self.handle_shortcuts(&input.keys);
            self.windows.update(dt, cursor, click && !taken, held, input.wheel, &for_apps);
            while let Some(kind) = self.windows.take_poured() {
                self.dock.swallow(kind.slot());
            }
            if let Some((x, y)) = self.dock.take_landing() {
                self.spawn_ripple_sized(x, y, 10.0, 30.0, 0.42);
            }
        }

        self.clock_entrance.step(dt);
        if self.mode == ShellMode::Locked {
            self.lock_entrance.step(dt);
        }
        if self.mode == ShellMode::Unlocking {
            self.unlock.step(dt);
            if self.unlock.is_done() {
                self.mode = ShellMode::Desktop;
            }
        }
        self.top_clock.update(dt);
        self.big_clock.update(dt);

        for r in self.ripples.iter_mut() {
            if !r.alive { continue; }
            r.age += dt;
            if r.age > r.life { r.alive = false; }
        }
    }

    fn collect_damage(&mut self) {
        let now = (self.cursor_x.current as i32, self.cursor_y.current as i32);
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

        match self.mode {
            ShellMode::Unlocking => self.damage.mark_all(),
            ShellMode::Locked => {
                let (clock, date, hint) = self.lock_rects();
                self.damage.add(clock);
                self.damage.add(hint);
                if self.lock_entrance.t() < 1.0 || self.date_dirty {
                    self.damage.add(date);
                    self.date_dirty = false;
                }
            }
            ShellMode::Desktop => {
                if self.clock_entrance.t() < 1.0 {
                    let (bx, by, bw, bh) = self.top_bar_rect();
                    self.damage
                        .add(Rect::from_size(bx, by, bw, bh).union(&shapes::shadow_bounds(bx, by, bw, bh)));
                } else {
                    self.damage.add(self.top_clock_rect());
                }
                self.windows.damage_into(&mut self.damage);
                self.dock.damage(&mut self.damage);
            }
        }
        if self.mode != ShellMode::Desktop {
            self.windows.forget_damage();
            self.dock.forget();
        }
    }

    fn spawn_ripple(&mut self, x: f32, y: f32) {
        self.spawn_ripple_sized(x, y, 16.0, 180.0, RIPPLE_LIFETIME);
    }

    fn spawn_ripple_sized(&mut self, x: f32, y: f32, start_r: f32, grow: f32, life: f32) {
        self.ripples[self.next_ripple] = Ripple { x, y, age: 0.0, alive: true, start_r, grow, life };
        self.next_ripple = (self.next_ripple + 1) % MAX_RIPPLES;
    }

    pub fn draw_background(&self, fb: &mut Framebuffer) {
        shapes::vertical_gradient(fb, Color::LUMEN_BG_TOP, Color::LUMEN_BG_MID, Color::LUMEN_BG_BOTTOM);

        shapes::radial_glow(fb, self.sun_x as i32, self.sun_y as i32, 240, Color::LUMEN_GLOW.with_alpha(160), 0);
        shapes::radial_glow(fb, self.sun_x as i32, self.sun_y as i32, 95,  Color::LUMEN_ACCENT.with_alpha(220), 0);

        let w = self.width as i32;
        let h = self.height as i32;
        let clouds = [
            (w * 1 / 8,  h * 3 / 16, 18),
            (w * 4 / 7,  h * 5 / 16, 14),
            (w * 2 / 5,  h * 1 / 7,  20),
            (w * 11 / 12, h * 8 / 15, 12),
            (w / 14,      h * 5 / 8,  16),
        ];
        for (cx, cy, scale) in clouds {
            shapes::cloud(fb, cx, cy, scale, Color::LUMEN_CLOUD.with_alpha(180));
        }

        let floor_y = (self.height - FLOOR_FROM_BOTTOM) as i32;
        shapes::fill_rect(fb, 0, floor_y, w, h - floor_y, Color::rgba(255, 255, 255, 70));
        shapes::fill_rect(fb, 0, floor_y, w, 1, Color::rgba(255, 255, 255, 200));
    }

    fn top_bar_rect(&self) -> (i32, i32, i32, i32) {
        let w = self.width as i32;
        let bar_w = (self.width * 0.32) as i32;
        let bar_h = 56;
        ((w - bar_w) / 2, 18, bar_w, bar_h)
    }


    fn chrome_t(&self) -> f32 {
        match self.mode {
            ShellMode::Locked => 0.0,
            ShellMode::Unlocking => easing::ease_out_quad(self.unlock.t()),
            ShellMode::Desktop => 1.0,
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
        let bar_lift = ((1.0 - t) * 22.0) as i32;
        if Rect::from_size(bx, by - bar_lift, bw, bh)
            .union(&shapes::shadow_bounds(bx, by - bar_lift, bw, bh))
            .intersects(&clip)
        {
            shapes::drop_shadow(frame, bx, by - bar_lift, bw, bh, 22, alpha(255));
            frame.glass_fill(bx, by - bar_lift, bw, bh, 22, Color::LUMEN_CARD.with_alpha(130), alpha(255));
            shapes::glass_highlights(frame, bx, by - bar_lift, bw, bh, 22, alpha(255));
        }
    }

    fn draw_top_clock<C: Canvas>(&self, fb: &mut C) {
        let t_in = self.clock_entrance.t();
        if t_in <= 0.0 {
            return;
        }
        let (bx, by, bw, bh) = self.top_bar_rect();
        let master = easing::ease_out_quad(t_in);
        let rise = ((1.0 - easing::ease_out_back(t_in)) * 14.0) as i32;
        let baseline = by + (bh + self.top_clock.digit_height()) / 2 + rise;
        let pulse = 4.0 * self.clock_phase * (1.0 - self.clock_phase);
        self.top_clock.draw(fb, bx + bw / 2, baseline, master, pulse);
    }

    fn draw_lock<C: Canvas>(&self, fb: &mut C) {
        let t_in = self.lock_entrance.t();
        let t_out = self.unlock.t();
        let master = easing::ease_out_quad(t_in) * (1.0 - t_out);
        if master <= 0.01 {
            return;
        }
        let rise = ((1.0 - easing::ease_out_back(t_in)) * 24.0) as i32;
        let slide = (easing::ease_in_quad(t_out) * self.height * 0.45) as i32;
        let cx = (self.width * 0.5) as i32;
        let big_baseline = (self.height * 0.382) as i32 + rise - slide;
        let pulse = 4.0 * self.clock_phase * (1.0 - self.clock_phase);

        self.big_clock.draw(fb, cx, big_baseline, master, pulse);

        if self.date_len > 0 {
            if let Ok(date) = core::str::from_utf8(&self.date_buf[..self.date_len]) {
                widgets::text_embossed(fb, &font_data::FONT_UI, date, cx, big_baseline + 66, (master * 220.0) as u8);
            }
        }

        let hint_alpha = master * (110.0 + 70.0 * pulse);
        let hint_y = (self.height - 110.0) as i32 - slide / 3;
        widgets::text_embossed(fb, &font_data::FONT_UI, "Leertaste oder Klick zum Entsperren", cx, hint_y, hint_alpha as u8);
    }

    pub fn draw(&self, fb: &mut Frame) {
        if self.mode != ShellMode::Locked {
            self.windows.draw(fb);
        }
        self.draw_chrome(fb);
        self.dock.draw_panel(fb);
        if self.mode != ShellMode::Locked {
            self.windows.draw_pouring(fb, self.dock.panel_top());
        }
        self.dock.draw_icons(fb);
        if self.mode != ShellMode::Locked {
            self.draw_top_clock(fb);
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

        let cx = self.cursor_x.current as i32;
        let cy = self.cursor_y.current as i32;
        let tint = self.cursor_tint();
        shapes::fill_circle(fb, cx, cy, 22, tint.with_alpha(35));
        shapes::fill_circle(fb, cx, cy, 14, tint.with_alpha(110));
        shapes::fill_circle(fb, cx, cy, 7,  Color::WHITE.with_alpha(220));
        shapes::fill_circle(fb, cx, cy, 3,  Color::WHITE);
    }

}

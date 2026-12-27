use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::anim::{easing, Spring, Tween};
use crate::apps::{App, AppInput, AppKind};
use crate::display::{Frame, GlassCache};
use core::cell::RefCell;
use crate::input::KeyBatch;
use crate::gfx::{font_data, shapes, text, Canvas, Color, Damage, Rect, Surface};

const TITLE_BAR: i32 = 38;
const CORNER: i32 = 20;
const CONTENT_INSET: i32 = 8;
const OPEN_SECONDS: f32 = 0.42;
const CLOSE_SECONDS: f32 = 0.24;
const MINIMIZE_SECONDS: f32 = 0.24;
const CLOSE_DOT: i32 = 11;
const DOT_GAP: i32 = 30;
const TOP_BAR_FLOOR: f32 = 86.0;
const CASCADE_STEP: (f32, f32) = (34.0, 30.0);
const CASCADE_TRIES: usize = 6;
const KEY_MOVE_STEP: f32 = 40.0;
const KEY_MOVE_FINE_STEP: f32 = 8.0;
const SNAP_MARGIN: f32 = 24.0;
const GRIP_SIZE: f32 = 26.0;
const FILL_BOTTOM: f32 = 120.0;
const KEY_RESIZE_STEP: i32 = 40;
const BOUNCE_KICK: f32 = 36.0;

pub struct Window {
    id: u32,
    kind: AppKind,
    app: Box<dyn App>,
    surface: Surface,
    x: f32,
    y: f32,
    home: (f32, f32),
    width: i32,
    height: i32,
    open: Tween,
    closing: Option<Tween>,
    minimizing: Option<Tween>,
    minimized: bool,
    lift: Spring,
    moved: bool,
    content_damage: Rect,
    last_ink: Rect,
    was_focused: bool,
    first_frame: bool,
    glass: RefCell<GlassCache>,
}

impl Window {
    fn presentation(&self) -> (f32, u8) {
        let t = self.open.t();
        let scale = 0.86 + 0.14 * easing::ease_out_back(t);
        let opacity = easing::ease_out_quad(t);
        let Some(leave) = self.closing.as_ref().or(self.minimizing.as_ref()) else {
            return (scale, (opacity * 255.0) as u8);
        };
        let c = leave.t();
        (
            scale * (1.0 - 0.12 * easing::ease_in_quad(c)),
            (opacity * (1.0 - c) * 255.0) as u8,
        )
    }

    fn is_present(&self) -> bool {
        self.closing.is_none() && self.minimizing.is_none() && !self.minimized
    }

    fn is_interactive(&self) -> bool {
        self.is_present() && self.presentation().1 >= 8
    }

    fn begin_minimize(&mut self) {
        self.minimizing = Some(Tween::new(MINIMIZE_SECONDS, 0.0));
        crate::serial_println!("[wm] window {} minimizing", self.id);
    }

    fn restore(&mut self) {
        self.minimizing = None;
        self.minimized = false;
        self.open = Tween::new(OPEN_SECONDS, 0.0);
        self.first_frame = true;
        self.moved = true;
        crate::serial_println!("[wm] window {} restored", self.id);
    }

    fn frame_rect(&self) -> (i32, i32, i32, i32) {
        let (scale, _) = self.presentation();
        let lift = 1.0 + 0.02 * self.lift.current.clamp(0.0, 1.5);
        let scale = scale * lift;
        let w = (self.width as f32 * scale) as i32;
        let h = (self.height as f32 * scale) as i32;
        let cx = self.x + self.width as f32 * 0.5;
        let cy = self.y + self.height as f32 * 0.5;
        ((cx - w as f32 * 0.5) as i32, (cy - h as f32 * 0.5) as i32, w, h)
    }

    fn hit_rect(&self) -> (i32, i32, i32, i32) {
        (self.x as i32, self.y as i32, self.width, self.height)
    }

    fn contains(&self, px: f32, py: f32) -> bool {
        let (x, y, w, h) = self.hit_rect();
        px >= x as f32 && py >= y as f32 && px < (x + w) as f32 && py < (y + h) as f32
    }

    fn on_title_bar(&self, px: f32, py: f32) -> bool {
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

    fn on_grip(&self, px: f32, py: f32) -> bool {
        let (x, y, w, h) = self.hit_rect();
        self.contains(px, py) && px >= (x + w) as f32 - GRIP_SIZE && py >= (y + h) as f32 - GRIP_SIZE
    }

    fn resize_content(&mut self, content_w: i32, content_h: i32, screen: (f32, f32)) {
        let (min_w, min_h) = self.kind.min_content_size();
        let max_w = ((screen.0 - self.x) as i32 - CONTENT_INSET * 2).max(min_w as i32);
        let max_h = ((screen.1 - self.y) as i32 - TITLE_BAR - CONTENT_INSET).max(min_h as i32);
        let content_w = content_w.clamp(min_w as i32, max_w);
        let content_h = content_h.clamp(min_h as i32, max_h);
        if content_w as usize == self.surface.width() && content_h as usize == self.surface.height() {
            return;
        }
        let before = self.painted();
        self.width = content_w + CONTENT_INSET * 2;
        self.height = content_h + TITLE_BAR + CONTENT_INSET;
        self.surface.resize(content_w as usize, content_h as usize);
        self.app.resize(content_w as usize, content_h as usize);
        self.first_frame = true;
        self.last_ink = Rect::EMPTY;
        self.moved = true;
        self.content_damage = self.content_damage.union(&before).union(&self.painted());
    }

    fn reset_size(&mut self, screen: (f32, f32)) {
        let (content_w, content_h) = self.kind.content_size();
        self.resize_content(content_w as i32, content_h as i32, screen);
    }

    fn near_dot(px: f32, py: f32, (cx, cy): (i32, i32)) -> bool {
        let dx = px - cx as f32;
        let dy = py - cy as f32;
        dx * dx + dy * dy < ((CLOSE_DOT + 5) * (CLOSE_DOT + 5)) as f32
    }

    fn on_close(&self, px: f32, py: f32) -> bool {
        Self::near_dot(px, py, self.close_dot())
    }

    fn on_minimize(&self, px: f32, py: f32) -> bool {
        Self::near_dot(px, py, self.minimize_dot())
    }

    fn content_origin(&self) -> (f32, f32) {
        (
            self.x + CONTENT_INSET as f32,
            self.y + TITLE_BAR as f32,
        )
    }

    fn painted(&self) -> Rect {
        let (x, y, w, h) = self.frame_rect();
        Rect::from_size(x, y, w, h).union(&shapes::shadow_bounds(x, y, w, h))
    }

    fn relocate(&mut self, (x, y): (f32, f32), screen: (f32, f32)) {
        let before = self.painted();
        self.place(x, y, screen);
        self.moved = true;
        self.content_damage = self.content_damage.union(&before).union(&self.painted());
    }

    fn place(&mut self, x: f32, y: f32, screen: (f32, f32)) {
        let max_x = (screen.0 - self.width as f32 * 0.4).max(0.0);
        let max_y = (screen.1 - TITLE_BAR as f32 - 8.0).max(TOP_BAR_FLOOR);
        self.x = x.clamp(-self.width as f32 * 0.6, max_x);
        self.y = y.clamp(TOP_BAR_FLOOR, max_y);
    }
}

pub struct WindowManager {
    windows: Vec<Window>,
    dragging: Option<(u32, f32, f32)>,
    resizing: Option<(u32, f32, f32)>,
    next_id: u32,
    screen: (f32, f32),
    layout_memory: Vec<(u32, (f32, f32), (i32, i32))>,
}

impl WindowManager {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            windows: Vec::new(),
            dragging: None,
            resizing: None,
            next_id: 1,
            screen: (width, height),
            layout_memory: Vec::new(),
        }
    }

    fn index_of_kind(&self, kind: AppKind) -> Option<usize> {
        self.windows
            .iter()
            .position(|w| w.kind == kind && w.closing.is_none())
    }

    pub fn is_open(&self, kind: AppKind) -> bool {
        self.index_of_kind(kind).is_some()
    }

    pub fn focused_kind(&self) -> Option<AppKind> {
        self.windows.iter().rev().find(|w| w.is_present()).map(|w| w.kind)
    }

    pub fn drop_drag(&mut self) {
        self.dragging = None;
        self.resizing = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some() || self.resizing.is_some()
    }

    pub fn open(&mut self, kind: AppKind, x: f32, y: f32, delay: f32) {
        if let Some(idx) = self.index_of_kind(kind) {
            let mut win = self.windows.remove(idx);
            if !win.is_present() {
                win.restore();
            }
            self.windows.push(win);
            return;
        }

        let (cw, ch) = kind.content_size();
        let width = cw as i32 + CONTENT_INSET * 2;
        let height = ch as i32 + TITLE_BAR + CONTENT_INSET;
        let id = self.next_id;
        self.next_id += 1;

        let (mut x, mut y) = (x, y);
        for _ in 0..CASCADE_TRIES {
            let taken = self
                .windows
                .iter()
                .any(|w| (w.x - x).abs() < 12.0 && (w.y - y).abs() < 12.0);
            if !taken {
                break;
            }
            x += CASCADE_STEP.0;
            y += CASCADE_STEP.1;
        }

        let x = x.clamp(8.0, (self.screen.0 - width as f32 - 8.0).max(8.0));
        let y = y.clamp(TOP_BAR_FLOOR, (self.screen.1 - height as f32 - 8.0).max(TOP_BAR_FLOOR));

        self.windows.push(Window {
            id,
            kind,
            app: kind.spawn(cw, ch),
            surface: Surface::new(cw, ch),
            x,
            y,
            home: (x, y),
            width,
            height,
            open: Tween::new(OPEN_SECONDS, delay),
            closing: None,
            minimizing: None,
            minimized: false,
            lift: Spring::new(0.0, 190.0, 22.0),
            moved: true,
            content_damage: Rect::EMPTY,
            last_ink: Rect::EMPTY,
            was_focused: false,
            first_frame: true,
            glass: RefCell::new(GlassCache::new()),
        });
        crate::serial_println!("[wm] window {} opened ({}x{})", id, width, height);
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

    fn press(&mut self, px: f32, py: f32) -> bool {
        let Some(idx) = self
            .windows
            .iter()
            .rposition(|w| w.is_interactive() && w.contains(px, py))
        else {
            return false;
        };

        let win = self.windows.remove(idx);
        self.windows.push(win);
        let win = self.windows.last_mut().unwrap();

        if win.on_close(px, py) {
            win.closing = Some(Tween::new(CLOSE_SECONDS, 0.0));
            crate::serial_println!("[wm] window {} closing", win.id);
        } else if win.on_minimize(px, py) {
            win.begin_minimize();
        } else if win.on_grip(px, py) {
            self.resizing = Some((
                win.id,
                win.x + win.width as f32 - px,
                win.y + win.height as f32 - py,
            ));
        } else if win.on_title_bar(px, py) {
            self.dragging = Some((win.id, px - win.x, py - win.y));
        }
        true
    }

    pub fn close_focused(&mut self) {
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.closing = Some(Tween::new(CLOSE_SECONDS, 0.0));
            crate::serial_println!("[wm] window {} closing", win.id);
        }
    }

    pub fn close_all(&mut self) {
        self.windows.retain(|w| !w.minimized);
        for win in self.windows.iter_mut().filter(|w| w.closing.is_none()) {
            win.closing = win.minimizing.take().or(Some(Tween::new(CLOSE_SECONDS, 0.0)));
            crate::serial_println!("[wm] window {} closing", win.id);
        }
    }

    pub fn close_others(&mut self) {
        let Some(keep) = self.focused_id() else { return };
        self.windows.retain(|w| w.id == keep || !w.minimized);
        for win in self.windows.iter_mut().filter(|w| w.id != keep && w.closing.is_none()) {
            win.closing = win.minimizing.take().or(Some(Tween::new(CLOSE_SECONDS, 0.0)));
            crate::serial_println!("[wm] window {} closing", win.id);
        }
    }

    pub fn minimize_focused(&mut self) {
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            if self.dragging.is_some_and(|(id, _, _)| id == win.id) {
                self.dragging = None;
            }
            if self.resizing.is_some_and(|(id, _, _)| id == win.id) {
                self.resizing = None;
            }
            win.begin_minimize();
        }
    }

    pub fn minimize_all(&mut self) {
        self.dragging = None;
        self.resizing = None;
        for win in self.windows.iter_mut().filter(|w| w.is_present()) {
            win.begin_minimize();
        }
    }

    pub fn minimize_others(&mut self) {
        let Some(keep) = self.focused_id() else { return };
        if self.dragging.is_some_and(|(id, _, _)| id != keep) {
            self.dragging = None;
        }
        if self.resizing.is_some_and(|(id, _, _)| id != keep) {
            self.resizing = None;
        }
        for win in self.windows.iter_mut().filter(|w| w.id != keep && w.is_present()) {
            win.begin_minimize();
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
        for win in self.windows.iter_mut().filter(|w| w.closing.is_none() && (w.minimized || w.minimizing.is_some())) {
            win.restore();
        }
    }

    fn relocate_focused(&mut self, target: impl Fn(&Window) -> (f32, f32)) {
        let screen = self.screen;
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.relocate(target(win), screen);
        }
    }

    pub fn home_all(&mut self) {
        let screen = self.screen;
        for win in self.windows.iter_mut().filter(|w| w.is_present()) {
            win.relocate(win.home, screen);
        }
    }

    pub fn cascade_all(&mut self) {
        self.remember_layout();
        let screen = self.screen;
        for (step, win) in self.windows.iter_mut().filter(|w| w.is_present()).enumerate() {
            let step = step as f32;
            win.relocate((SNAP_MARGIN + step * CASCADE_STEP.0, TOP_BAR_FLOOR + step * CASCADE_STEP.1), screen);
        }
    }

    pub fn nudge_focused(&mut self, dx: i32, dy: i32, fine: bool) {
        let step = if fine { KEY_MOVE_FINE_STEP } else { KEY_MOVE_STEP };
        self.relocate_focused(|win| (win.x + dx as f32 * step, win.y + dy as f32 * step));
    }

    pub fn snap_focused(&mut self, dx: i32, dy: i32) {
        let (sw, sh) = self.screen;
        self.relocate_focused(|win| {
            let x = match dx {
                -1 => SNAP_MARGIN,
                1 => sw - win.width as f32 - SNAP_MARGIN,
                _ => win.x,
            };
            let y = match dy {
                -1 => TOP_BAR_FLOOR,
                1 => sh - win.height as f32 - SNAP_MARGIN,
                _ => win.y,
            };
            (x, y)
        });
    }

    pub fn resize_focused(&mut self, dw: i32, dh: i32) {
        let screen = self.screen;
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            let content_w = win.surface.width() as i32 + dw * KEY_RESIZE_STEP;
            let content_h = win.surface.height() as i32 + dh * KEY_RESIZE_STEP;
            win.resize_content(content_w, content_h, screen);
        }
    }

    pub fn reset_size_focused(&mut self) {
        let screen = self.screen;
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.reset_size(screen);
        }
    }

    pub fn fill_focused(&mut self) {
        let screen = self.screen;
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.relocate((SNAP_MARGIN, TOP_BAR_FLOOR), screen);
            let content_w = (screen.0 - SNAP_MARGIN * 2.0) as i32 - CONTENT_INSET * 2;
            let content_h = (screen.1 - TOP_BAR_FLOOR - FILL_BOTTOM) as i32 - TITLE_BAR - CONTENT_INSET;
            win.resize_content(content_w, content_h, screen);
        }
    }

    pub fn tile_all(&mut self) {
        self.tile(|count| count);
    }

    pub fn tile_rows(&mut self) {
        self.tile(|_| 1);
    }

    pub fn tile_grid(&mut self) {
        self.tile(|count| (1..=count).find(|cols| cols * cols >= count).unwrap_or(count));
    }

    fn tile(&mut self, columns: impl Fn(usize) -> usize) {
        let screen = self.screen;
        let count = self.windows.iter().filter(|w| w.is_present()).count();
        if count == 0 {
            return;
        }
        self.remember_layout();
        let cols = columns(count);
        let rows = count.div_ceil(cols);
        let span = screen.1 - TOP_BAR_FLOOR - FILL_BOTTOM;
        let slot_w = (screen.0 - SNAP_MARGIN * (cols as f32 + 1.0)) / cols as f32;
        let slot_h = (span - SNAP_MARGIN * (rows as f32 - 1.0)) / rows as f32;
        let content_w = slot_w as i32 - CONTENT_INSET * 2;
        let content_h = slot_h as i32 - TITLE_BAR - CONTENT_INSET;
        for (step, win) in self.windows.iter_mut().filter(|w| w.is_present()).enumerate() {
            let (col, row) = ((step % cols) as f32, (step / cols) as f32);
            win.relocate(
                (SNAP_MARGIN + col * (slot_w + SNAP_MARGIN), TOP_BAR_FLOOR + row * (slot_h + SNAP_MARGIN)),
                screen,
            );
            win.resize_content(content_w, content_h, screen);
        }
    }

    pub fn bounce_focused(&mut self) {
        if let Some(win) = self.windows.iter_mut().rev().find(|w| w.is_present()) {
            win.lift.nudge(BOUNCE_KICK);
        }
    }

    pub fn bounce_all(&mut self) {
        for win in self.windows.iter_mut().filter(|w| w.is_present()) {
            win.lift.nudge(BOUNCE_KICK);
        }
    }

    pub fn match_size_all(&mut self) {
        self.remember_layout();
        let screen = self.screen;
        if let Some((content_w, content_h)) = self
            .windows
            .iter()
            .rev()
            .find(|w| w.is_present())
            .map(|w| (w.surface.width() as i32, w.surface.height() as i32))
        {
            for win in self.windows.iter_mut().filter(|w| w.is_present()) {
                win.resize_content(content_w, content_h, screen);
            }
        }
    }

    pub fn scatter_all(&mut self) {
        self.remember_layout();
        let (sw, sh) = self.screen;
        for win in self.windows.iter_mut().filter(|w| w.is_present()) {
            let x = SNAP_MARGIN + crate::rng::unit() * (sw - win.width as f32 - SNAP_MARGIN * 2.0).max(0.0);
            let y = TOP_BAR_FLOOR + crate::rng::unit() * (sh - win.height as f32 - TOP_BAR_FLOOR - SNAP_MARGIN).max(0.0);
            win.relocate((x, y), (sw, sh));
        }
    }

    pub fn undo_layout(&mut self) {
        let screen = self.screen;
        for (id, (x, y), (content_w, content_h)) in core::mem::take(&mut self.layout_memory) {
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == id && w.is_present()) {
                win.relocate((x, y), screen);
                win.resize_content(content_w, content_h, screen);
            }
        }
    }

    fn remember_layout(&mut self) {
        self.layout_memory = self
            .windows
            .iter()
            .filter(|w| w.is_present())
            .map(|w| (w.id, (w.x, w.y), (w.surface.width() as i32, w.surface.height() as i32)))
            .collect();
    }

    pub fn reset_size_all(&mut self) {
        let screen = self.screen;
        for win in self.windows.iter_mut().filter(|w| w.is_present()) {
            win.reset_size(screen);
        }
    }

    pub fn swap_focused(&mut self) {
        let screen = self.screen;
        let mut present = self.windows.iter_mut().rev().filter(|w| w.is_present());
        if let (Some(top), Some(below)) = (present.next(), present.next()) {
            let top_spot = (top.x, top.y);
            top.relocate((below.x, below.y), screen);
            below.relocate(top_spot, screen);
        }
    }

    pub fn home_focused(&mut self) {
        self.relocate_focused(|win| win.home);
    }

    pub fn center_focused(&mut self) {
        let (sw, sh) = self.screen;
        self.relocate_focused(|win| {
            ((sw - win.width as f32) * 0.5, (sh - win.height as f32) * 0.5)
        });
    }

    pub fn cycle_focus(&mut self) {
        if self.windows.iter().filter(|w| w.is_present()).count() < 2 {
            return;
        }
        if let Some(idx) = self.windows.iter().position(|w| w.is_present()) {
            let win = self.windows.remove(idx);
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
    }

    pub fn update(
        &mut self,
        dt: f32,
        cursor: (f32, f32),
        just_pressed: bool,
        held: bool,
        keys: &KeyBatch,
    ) -> bool {
        let mut consumed = false;
        if just_pressed {
            consumed = self.press(cursor.0, cursor.1);
        }
        if !held {
            self.dragging = None;
            self.resizing = None;
        }

        if let Some((id, grab_x, grab_y)) = self.resizing {
            let screen = self.screen;
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == id && w.is_present()) {
                let content_w = (cursor.0 + grab_x - win.x) as i32 - CONTENT_INSET * 2;
                let content_h = (cursor.1 + grab_y - win.y) as i32 - TITLE_BAR - CONTENT_INSET;
                win.resize_content(content_w, content_h, screen);
            }
        }

        if let Some((id, grab_x, grab_y)) = self.dragging {
            let (sw, sh) = self.screen;
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                win.place(cursor.0 - grab_x, cursor.1 - grab_y, (sw, sh));
            }
        }

        let focused_id = self.focused_id();
        let dragging_id = self.dragging.map(|(id, _, _)| id);

        for win in self.windows.iter_mut() {
            let focused = Some(win.id) == focused_id;
            let before = win.painted();
            let open_before = win.open.t();

            win.lift
                .set_target(if Some(win.id) == dragging_id { 1.0 } else { 0.0 });
            win.lift.step(dt);
            win.open.step(dt);
            if let Some(close) = win.closing.as_mut() {
                close.step(dt);
                win.moved = true;
                win.content_damage = win.content_damage.union(&before).union(&win.painted());
                continue;
            }
            if win.minimized {
                let idle = AppInput { cursor: (0.0, 0.0), clicked: false, keys: &KeyBatch::EMPTY };
                win.app.update(dt, &idle);
                continue;
            }
            if let Some(minimize) = win.minimizing.as_mut() {
                minimize.step(dt);
            }

            win.moved = win.moved
                || win.first_frame
                || win.minimizing.is_some()
                || focused != win.was_focused
                || open_before < 1.0
                || Some(win.id) == dragging_id
                || !win.lift.is_settled(0.001)
                || before != win.painted();
            win.was_focused = focused;

            let (ox, oy) = win.content_origin();
            let local = (cursor.0 - ox, cursor.1 - oy);
            let inside = local.0 >= 0.0
                && local.1 >= 0.0
                && local.0 < win.surface.width() as f32
                && local.1 < win.surface.height() as f32;
            let input = AppInput {
                cursor: local,
                clicked: just_pressed && inside && focused && !win.on_grip(cursor.0, cursor.1),
                keys: if focused { keys } else { &KeyBatch::EMPTY },
            };
            win.app.update(dt, &input);
            if win.moved {
                win.content_damage = win.content_damage.union(&before).union(&win.painted());
            }
            if win.minimizing.as_ref().is_some_and(|m| m.is_done()) {
                win.minimizing = None;
                win.minimized = true;
                crate::serial_println!("[wm] window {} minimized", win.id);
            }
        }

        self.windows
            .retain(|w| w.closing.as_ref().map_or(true, |c| !c.is_done()));
        consumed
    }

    pub fn render_surfaces(&mut self) {
        for win in self.windows.iter_mut() {
            if win.closing.is_some() || win.minimized {
                continue;
            }
            let full = Rect::from_size(
                0,
                0,
                win.surface.width() as i32,
                win.surface.height() as i32,
            );
            let ink = if win.first_frame { Some(full) } else { win.app.painted() };
            win.first_frame = false;
            let Some(ink) = ink else { continue };

            let (ox, oy) = win.content_origin();
            let changed = ink.union(&win.last_ink).intersect(&full);
            win.last_ink = ink;

            win.surface.clear_rect(changed, Color::TRANSPARENT);
            win.surface.set_clip(changed);
            win.app.draw(&mut win.surface);
            win.surface.round_corners(CORNER - CONTENT_INSET, false, true);
            let whole = win.surface.full_rect();
            win.surface.set_clip(whole);
            win.content_damage = win
                .content_damage
                .union(&changed.translate(ox as i32, oy as i32));
        }
    }

    pub fn damage_into(&mut self, into: &mut Damage) {
        for win in self.windows.iter_mut() {
            if !win.content_damage.is_empty() {
                into.add(win.content_damage);
            }
            win.content_damage = Rect::EMPTY;
            win.moved = false;
        }
    }

    pub fn forget_damage(&mut self) {
        for win in self.windows.iter_mut() {
            win.content_damage = Rect::EMPTY;
            win.moved = false;
        }
    }

    pub fn draw(&self, frame: &mut Frame) {
        let clip = frame.clip();
        let focused_id = self.focused_id();
        for win in &self.windows {
            if win.minimized || !win.painted().intersects(&clip) {
                continue;
            }
            self.draw_window(frame, win, Some(win.id) == focused_id);
        }
    }

    fn draw_window(&self, frame: &mut Frame, win: &Window, focused: bool) {
        let (_, opacity) = win.presentation();
        if opacity < 4 {
            return;
        }
        let (x, y, w, h) = win.frame_rect();
        let scale = w as f32 / win.width as f32;
        let radius = (CORNER as f32 * scale) as i32;
        let fade = |a: u32| ((a * opacity as u32) / 255) as u8;

        if opacity >= 150 {
            shapes::drop_shadow(frame, x, y, w, h, radius);
        }

        let tint = if focused { 112 } else { 92 };
        frame.glass_fill_cached(&mut win.glass.borrow_mut(), x, y, w, h, radius, Color::LUMEN_CARD.with_alpha(tint), opacity);
        shapes::glass_highlights(frame, x, y, w, h, radius, fade(255));

        let bar_h = (TITLE_BAR as f32 * scale) as i32;
        shapes::fill_rect(
            frame,
            x + 10,
            y + bar_h - 1,
            w - 20,
            1,
            Color::rgba(255, 255, 255, fade(90)),
        );

        let dot_y = y + bar_h / 2;
        let dot_r = (CLOSE_DOT as f32 * scale) as i32;
        let dots = [(20, Color::rgb(255, 120, 130)), (20 + DOT_GAP, Color::rgb(255, 190, 90))];
        for (offset, accent) in dots {
            let dot_x = x + (offset as f32 * scale) as i32;
            let dot_color = if focused { accent } else { Color::rgba(255, 255, 255, 150) };
            shapes::fill_circle(frame, dot_x, dot_y, dot_r, dot_color.with_alpha(fade(dot_color.a as u32)));
            shapes::fill_circle(
                frame,
                dot_x - dot_r / 4,
                dot_y - dot_r / 4,
                (dot_r / 3).max(1),
                Color::rgba(255, 255, 255, fade(150)),
            );
        }

        let title = win.app.title();
        let title_x = x + w / 2 - text::measure(&font_data::FONT_UI, title) / 2;
        let title_baseline = y + bar_h / 2 + 7;
        let ink = if focused { fade(230) } else { fade(150) };
        text::draw_text(frame, &font_data::FONT_UI, title, title_x, title_baseline + 1, Color::WHITE.with_alpha(fade(70)));
        text::draw_text(frame, &font_data::FONT_UI, title, title_x, title_baseline, Color::LUMEN_INK.with_alpha(ink));

        let content_cx = x as f32 + (CONTENT_INSET as f32 * scale) + (win.surface.width() as f32 * scale) * 0.5;
        let content_cy = y as f32 + bar_h as f32 + (win.surface.height() as f32 * scale) * 0.5;
        win.surface
            .blit_scaled(frame, content_cx, content_cy, scale, opacity);

        let grip_color = Color::WHITE.with_alpha(fade(if focused { 170 } else { 100 }));
        let grip_dot = ((2.0 * scale) as i32).max(1);
        let (grip_x, grip_y) = (x + w - (13.0 * scale) as i32, y + h - (13.0 * scale) as i32);
        let grip_gap = (6.0 * scale) as i32;
        for row in 0..3 {
            for col in 0..=row {
                shapes::fill_circle(frame, grip_x - col * grip_gap, grip_y - (row - col) * grip_gap, grip_dot, grip_color);
            }
        }

        if focused {
            shapes::stroke_rounded_rect(
                frame,
                x,
                y,
                w,
                h,
                radius,
                Color::WHITE.with_alpha(fade(120)),
            );
        }
    }
}

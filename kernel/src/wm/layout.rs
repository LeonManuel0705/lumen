use alloc::vec::Vec;

use super::snap::Zone;
use super::window::{Placement, Window};
use super::{WindowManager, FILL_BOTTOM, SNAP_MARGIN, TOP_BAR_FLOOR};

const CASCADE_STEP: (f32, f32) = (34.0, 30.0);
const KEY_MOVE_STEP: f32 = 40.0;
const KEY_MOVE_FINE_STEP: f32 = 8.0;
const KEY_RESIZE_STEP: i32 = 40;
const BOUNCE_KICK: f32 = 36.0;
const STAGGER_SECONDS: f32 = 0.035;

impl WindowManager {
    fn focused_mut(&mut self) -> Option<&mut Window> {
        self.windows.iter_mut().rev().find(|w| w.is_present())
    }

    fn present_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Window> {
        self.windows.iter_mut().filter(|w| w.is_present())
    }

    fn glide_focused(&mut self, target: impl Fn(&Window) -> (f32, f32)) {
        let screen = self.screen;
        if let Some(win) = self.focused_mut() {
            let at = target(win);
            win.glide_to(at, screen);
        }
    }

    pub fn home_all(&mut self) {
        let screen = self.screen;
        for win in self.present_mut() {
            win.glide_to(win.home, screen);
        }
    }

    pub fn home_focused(&mut self) {
        self.glide_focused(|win| win.home);
    }

    pub fn center_focused(&mut self) {
        let (sw, sh) = self.screen;
        self.glide_focused(|win| ((sw - win.width as f32) * 0.5, (sh - win.height as f32) * 0.5));
    }

    pub fn cascade_all(&mut self) {
        self.remember_layout();
        let screen = self.screen;
        for (step, win) in self.present_mut().enumerate() {
            let step = step as f32;
            win.glide_to((SNAP_MARGIN + step * CASCADE_STEP.0, TOP_BAR_FLOOR + step * CASCADE_STEP.1), screen);
            win.glide.hold_for(step * STAGGER_SECONDS);
        }
    }

    pub fn nudge_focused(&mut self, dx: i32, dy: i32, fine: bool) {
        let step = if fine { KEY_MOVE_FINE_STEP } else { KEY_MOVE_STEP };
        self.glide_focused(|win| (win.x + dx as f32 * step, win.y + dy as f32 * step));
    }

    pub fn snap_focused(&mut self, dx: i32, dy: i32) {
        let (sw, sh) = self.screen;
        self.glide_focused(|win| {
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
        if let Some(win) = self.focused_mut() {
            let (content_w, content_h) = win.content_size();
            let from = win.outline();
            win.grow((content_w + dw * KEY_RESIZE_STEP, content_h + dh * KEY_RESIZE_STEP), screen);
            win.glide_from(from);
        }
    }

    pub fn reset_size_focused(&mut self) {
        let screen = self.screen;
        if let Some(win) = self.focused_mut() {
            win.reset_size(screen);
        }
    }

    pub fn reset_size_all(&mut self) {
        let screen = self.screen;
        for win in self.present_mut() {
            win.reset_size(screen);
        }
    }

    pub fn fill_focused(&mut self) {
        let screen = self.screen;
        let area = Zone::Full.area(screen);
        self.drop_drag();
        if let Some(win) = self.focused_mut() {
            if win.fills(area) {
                let size = win.content_size();
                let earlier = win.before_snap.take().filter(|w| w.content != size).unwrap_or(win.opening());
                win.glide_onto(earlier, screen);
            } else {
                win.before_snap = win.before_snap.or(Some(win.placement()));
                win.glide_into(area, screen);
            }
            crate::sound::tock(win.center_x(), 0.16);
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
        let spread = |free: f32, step: usize, steps: usize| free * step as f32 / (steps - 1).max(1) as f32;
        for (step, win) in self.present_mut().enumerate() {
            let content = Window::inner_size(slot_w, slot_h);
            let (width, height) = win.fitted(content, screen);
            let at = (
                SNAP_MARGIN + spread(screen.0 - SNAP_MARGIN * 2.0 - width as f32, step % cols, cols),
                TOP_BAR_FLOOR + spread(span - height as f32, step / cols, rows),
            );
            win.before_snap = None;
            win.glide_onto(Placement { at, content }, screen);
            win.glide.hold_for(step as f32 * STAGGER_SECONDS);
        }
    }

    pub fn bounce_focused(&mut self) {
        if let Some(win) = self.focused_mut() {
            win.lift.nudge(BOUNCE_KICK);
        }
    }

    pub fn bounce_all(&mut self) {
        for win in self.present_mut() {
            win.lift.nudge(BOUNCE_KICK);
        }
    }

    pub fn match_size_all(&mut self) {
        self.remember_layout();
        let screen = self.screen;
        let Some(content) = self.focused_mut().map(|w| w.content_size()) else { return };
        for win in self.present_mut() {
            win.glide_to_size(content, screen);
        }
    }

    pub fn scatter_all(&mut self) {
        self.remember_layout();
        let screen = self.screen;
        for (step, win) in self.present_mut().enumerate() {
            let free_w = (screen.0 - win.width as f32 - SNAP_MARGIN * 2.0).max(0.0);
            let free_h = (screen.1 - win.height as f32 - TOP_BAR_FLOOR - SNAP_MARGIN).max(0.0);
            let at = (SNAP_MARGIN + crate::rng::unit() * free_w, TOP_BAR_FLOOR + crate::rng::unit() * free_h);
            win.glide_to(at, screen);
            win.glide.hold_for(step as f32 * STAGGER_SECONDS);
        }
    }

    pub fn undo_layout(&mut self) {
        let screen = self.screen;
        let windows = &mut self.windows;
        self.layout_memory.retain(|(id, earlier, before_snap)| {
            let Some(win) = windows.iter_mut().find(|w| w.id == *id) else { return false };
            if win.is_present() {
                win.glide_onto(*earlier, screen);
                win.before_snap = *before_snap;
            }
            win.away
        });
    }

    fn remember_layout(&mut self) {
        let present = self.windows.iter().filter(|w| w.is_present());
        let fresh: Vec<_> = present.map(|w| (w.id, w.placement(), w.before_snap)).collect();
        let elsewhere = |id: u32| self.windows.iter().any(|w| w.id == id && w.away);
        self.layout_memory.retain(|(id, ..)| elsewhere(*id));
        self.layout_memory.extend(fresh);
    }

    pub fn swap_focused(&mut self) {
        let screen = self.screen;
        let mut present = self.present_mut().rev();
        if let (Some(top), Some(below)) = (present.next(), present.next()) {
            let top_spot = (top.x, top.y);
            top.glide_to((below.x, below.y), screen);
            below.glide_to(top_spot, screen);
        }
    }
}

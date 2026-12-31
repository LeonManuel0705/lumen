use crate::anim::{easing, Spring};
use crate::sound;
use crate::theme;

use super::{Pointer, WindowManager, FILL_BOTTOM, TOP_BAR_FLOOR};

const STIFFNESS: f32 = 170.0;
const FIRM: f32 = 26.0;
const LOOSE: f32 = 15.0;
const MARGIN: f32 = 44.0;
const GAP: f32 = 34.0;
const REST: f32 = 0.0015;

#[derive(Copy, Clone)]
pub struct Cell {
    pub center: (f32, f32),
    pub scale: f32,
}

pub struct Overview {
    share: Spring,
    chosen: Option<u32>,
    pointer: (f32, f32),
}

impl Overview {
    pub const fn new() -> Self {
        Self { share: Spring::new(0.0, STIFFNESS, FIRM), chosen: None, pointer: (0.0, 0.0) }
    }

    pub fn is_open(&self) -> bool {
        self.share.target > 0.0
    }

    pub fn chosen(&self) -> Option<u32> {
        self.chosen.filter(|_| self.is_open())
    }

    pub fn share(&self) -> f32 {
        self.share.current
    }

    fn step(&mut self, dt: f32) {
        self.share.damping = easing::lerp(FIRM, LOOSE, theme::bounce());
        self.share.step(dt);
        if self.share.is_settled(REST) {
            self.share.rest();
        }
    }
}

impl WindowManager {
    pub fn is_overview(&self) -> bool {
        self.overview.is_open()
    }

    pub fn toggle_overview(&mut self) {
        if self.is_overview() {
            self.leave_overview();
        } else {
            self.enter_overview();
        }
    }

    pub fn leave_overview(&mut self) {
        if self.is_overview() {
            self.overview.share.set_target(0.0);
            sound::gather(true);
        }
    }

    fn enter_overview(&mut self) {
        self.drop_drag();
        let mut shown: alloc::vec::Vec<(usize, u32)> =
            self.windows.iter().filter(|w| w.is_on_show()).map(|w| (w.space, w.id)).collect();
        if shown.is_empty() {
            return;
        }
        shown.sort_unstable();
        self.overview.chosen = self.focused_id().or(Some(shown[0].1));
        self.overview.pointer = self.pointer_at;
        self.overview.share.set_target(1.0);
        crate::serial_println!("[wm] overview of {} windows", shown.len());
        sound::gather(false);

        let rows = if shown.len() > 3 { 2 } else { 1 };
        let columns = shown.len().div_ceil(rows);
        let room = (self.screen.0 - MARGIN * 2.0, self.screen.1 - TOP_BAR_FLOOR - FILL_BOTTOM);
        let height = (room.1 - GAP * (rows - 1) as f32) / rows as f32;
        for (place, (_, id)) in shown.iter().enumerate() {
            let (row, column) = (place / columns, place % columns);
            let in_row = columns.min(shown.len() - row * columns);
            let width = (room.0 - GAP * (in_row - 1) as f32) / in_row as f32;
            let center = (
                MARGIN + (width + GAP) * column as f32 + width * 0.5,
                TOP_BAR_FLOOR + (height + GAP) * row as f32 + height * 0.5,
            );
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == *id) {
                win.finish_genie();
                win.redraw();
                let scale = (width / win.width as f32).min(height / win.height as f32).min(1.0);
                win.cell = Some(Cell { center, scale });
            }
        }
    }

    pub fn choose_beside(&mut self, dx: i32, dy: i32) {
        let center = |id: Option<u32>| self.windows.iter().find(|w| Some(w.id) == id).and_then(|w| w.cell).map(|c| c.center);
        let Some(from) = center(self.overview.chosen) else { return };
        let nearest = self
            .windows
            .iter()
            .filter(|w| w.is_on_show())
            .filter_map(|w| {
                let to = w.cell?.center;
                let (along, across) = if dx != 0 {
                    ((to.0 - from.0) * dx as f32, (to.1 - from.1).abs())
                } else {
                    ((to.1 - from.1) * dy as f32, (to.0 - from.0).abs())
                };
                (along > 1.0).then_some((w.id, along + across * 3.0))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = nearest {
            self.overview.chosen = Some(id);
        }
    }

    pub fn choose_next(&mut self, back: bool) {
        let mut order: alloc::vec::Vec<(usize, u32)> =
            self.windows.iter().filter(|w| w.cell.is_some() && w.is_on_show()).map(|w| (w.space, w.id)).collect();
        order.sort_unstable();
        let Some(at) = order.iter().position(|(_, id)| Some(*id) == self.overview.chosen) else { return };
        let step = if back { order.len() - 1 } else { 1 };
        self.overview.chosen = Some(order[(at + step) % order.len()].1);
    }

    pub fn pick_chosen(&mut self) {
        let Some(id) = self.overview.chosen() else { return };
        crate::serial_println!("[wm] picked window {}", id);
        self.leave_overview();
        let Some(index) = self.windows.iter().position(|w| w.id == id) else { return };
        self.go_to_space(self.windows[index].space);
        let mut win = self.windows.remove(index);
        win.lift.nudge(super::RAISE_KICK);
        self.windows.push(win);
    }

    pub(super) fn update_overview(&mut self, dt: f32, pointer: &Pointer) {
        if !self.is_overview() && self.overview.share() == 0.0 {
            return;
        }
        self.overview.step(dt);
        let share = self.overview.share();
        let gone = !self.is_overview() && share == 0.0;
        for win in self.windows.iter_mut() {
            win.set_zoom(share, self.overview.share.is_resting());
            if gone {
                win.cell = None;
            }
        }
        if !self.is_overview() {
            return;
        }
        let under = |at: (f32, f32)| {
            self.windows.iter().rfind(|w| w.cell.is_some() && w.is_on_show() && w.frame_contains(at)).map(|w| w.id)
        };
        if pointer.at != self.overview.pointer {
            self.overview.pointer = pointer.at;
            self.overview.chosen = under(pointer.at).or(self.overview.chosen);
        }
        if pointer.clicked {
            match under(pointer.at) {
                Some(id) => {
                    self.overview.chosen = Some(id);
                    self.pick_chosen();
                }
                None => self.leave_overview(),
            }
        }
    }
}

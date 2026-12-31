use crate::gfx::{shapes, Canvas, Color, Rect};
use crate::wm::SPACES;

const PITCH: f32 = 20.0;
const RIGHT_INSET: f32 = 34.0;
const DOT: i32 = 4;
const PILL_HALF: f32 = 9.0;
const STRETCH: f32 = 2.4;
const LONGEST_STRETCH: f32 = 9.0;
const EMPTY_ALPHA: u8 = 62;
const USED_ALPHA: u8 = 130;
const PILL_ALPHA: u8 = 215;

#[derive(Copy, Clone, PartialEq, Eq)]
struct Look {
    right: i32,
    middle: i32,
    from: i32,
    to: i32,
    used: [bool; SPACES],
    alpha: u8,
}

pub struct Pager {
    look: Option<Look>,
    drawn: Option<Look>,
}

impl Pager {
    pub const fn new() -> Self {
        Self { look: None, drawn: None }
    }

    pub fn space_at((x, y, w, h): (i32, i32, i32, i32), px: f32, py: f32) -> Option<usize> {
        if py < y as f32 || py >= (y + h) as f32 {
            return None;
        }
        let right = (x + w) as f32 - RIGHT_INSET;
        (0..SPACES).find(|space| (px - Self::dot_x(right, *space)).abs() <= PITCH * 0.5)
    }

    fn dot_x(right: f32, space: usize) -> f32 {
        right - (SPACES - 1 - space) as f32 * PITCH
    }

    pub fn update(&mut self, bar: (i32, i32, i32, i32), position: f32, haste: f32, used: [bool; SPACES], alpha: u8) {
        let (x, y, w, h) = bar;
        let right = (x + w) as f32 - RIGHT_INSET;
        let center = right - ((SPACES - 1) as f32 - position) * PITCH;
        let half = PILL_HALF + (haste * STRETCH).min(LONGEST_STRETCH);
        self.look = (alpha > 0).then_some(Look {
            right: right as i32,
            middle: y + h / 2,
            from: (center - half + 0.5) as i32,
            to: (center + half + 0.5) as i32,
            used,
            alpha,
        });
    }

    fn bounds(look: &Look) -> Rect {
        let left = Self::dot_x(look.right as f32, 0) as i32 - DOT - 1;
        Rect::new(left.min(look.from), look.middle - DOT - 2, (look.right + DOT + 2).max(look.to), look.middle + DOT + 2)
    }

    pub fn take_damage(&mut self) -> Rect {
        if self.look == self.drawn {
            return Rect::EMPTY;
        }
        let both = [self.drawn, self.look].iter().flatten().fold(Rect::EMPTY, |all, look| all.union(&Self::bounds(look)));
        self.drawn = self.look;
        both
    }

    pub fn draw<C: Canvas>(&self, canvas: &mut C) {
        let Some(look) = self.look else { return };
        for (space, used) in look.used.iter().enumerate() {
            let x = Self::dot_x(look.right as f32, space) as i32;
            let ink = Color::LUMEN_INK.with_alpha(if *used { USED_ALPHA } else { EMPTY_ALPHA });
            shapes::fill_circle(canvas, x, look.middle, DOT, ink.fade(look.alpha));
        }
        let pill = Color::LUMEN_INK.with_alpha(PILL_ALPHA).fade(look.alpha);
        shapes::fill_rounded_rect(canvas, look.from, look.middle - DOT, look.to - look.from, DOT * 2, DOT, pill);
    }
}

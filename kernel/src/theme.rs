use core::sync::atomic::{AtomicU32, Ordering};

use crate::gfx::Color;

pub const AMBER: Color = Color::LUMEN_ACCENT;

const EASE_SHARE: i32 = 6;

static ACCENT: AtomicU32 = AtomicU32::new(pack(AMBER));
static ACCENT_GOAL: AtomicU32 = AtomicU32::new(pack(AMBER));

const fn pack(c: Color) -> u32 {
    (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
}

fn unpack(bits: u32) -> Color {
    Color::rgb((bits >> 16) as u8, (bits >> 8) as u8, bits as u8)
}

pub fn accent() -> Color {
    unpack(ACCENT.load(Ordering::Relaxed))
}

pub fn accent_goal() -> Color {
    unpack(ACCENT_GOAL.load(Ordering::Relaxed))
}

pub fn set_accent(c: Color) {
    ACCENT_GOAL.store(pack(c), Ordering::Relaxed);
}

pub fn step() {
    let (now, goal) = (accent(), accent_goal());
    if now == goal {
        return;
    }
    let ease = |from: u8, to: u8| {
        let gap = to as i32 - from as i32;
        (from as i32 + (gap + gap.signum() * (EASE_SHARE - 1)) / EASE_SHARE) as u8
    };
    ACCENT.store(
        pack(Color::rgb(ease(now.r, goal.r), ease(now.g, goal.g), ease(now.b, goal.b))),
        Ordering::Relaxed,
    );
}

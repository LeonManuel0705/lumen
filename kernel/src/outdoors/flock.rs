use alloc::vec::Vec;

use crate::gfx::{Color, Rect};
use crate::veil::Veil;

const REACH: i32 = 6;
const SIDE: i32 = REACH * 2 + 1;
const PHASES: i32 = 4;
const SAMPLES: i32 = 4;
const GRAIN: i32 = PHASES * SAMPLES * 2;
const RADII: [f32; SIZES] = [0.9, 1.4, 2.0, 2.7, 3.5, 4.5, 5.5];

pub const SIZES: usize = 7;

pub struct Flock {
    grains: Vec<u8>,
}

impl Flock {
    pub fn new() -> Self {
        let mut grains = Vec::with_capacity(SIZES * (PHASES * PHASES * SIDE * SIDE) as usize);
        for radius in RADII {
            let reach = (radius * GRAIN as f32) as i32;
            for phase in 0..PHASES * PHASES {
                let center = |phase: i32| REACH * GRAIN + (phase * 2 + 1) * GRAIN / (PHASES * 2);
                let (cx, cy) = (center(phase % PHASES), center(phase / PHASES));
                for pixel in 0..SIDE * SIDE {
                    let sample = |at: i32, i: i32| at * GRAIN + (i * 2 + 1) * GRAIN / (SAMPLES * 2);
                    let inside = (0..SAMPLES * SAMPLES)
                        .filter(|i| {
                            let dx = sample(pixel % SIDE, i % SAMPLES) - cx;
                            let dy = sample(pixel / SIDE, i / SAMPLES) - cy;
                            dx * dx + dy * dy <= reach * reach
                        })
                        .count();
                    grains.push((inside * 255 / (SAMPLES * SAMPLES) as usize) as u8);
                }
            }
        }
        Self { grains }
    }

    pub fn draw(&self, veil: &mut Veil, (x, y): (f32, f32), size: usize, color: Color) {
        let fine = |v: f32| (v * PHASES as f32 + 65_536.0) as i32 - 65_536;
        let (fx, fy) = (fine(x), fine(y));
        let (px, py) = (fx.div_euclid(PHASES), fy.div_euclid(PHASES));
        let phase = fy.rem_euclid(PHASES) * PHASES + fx.rem_euclid(PHASES);
        let near = RADII[size] as i32 + 1;
        if !veil.claim(Rect::new(px - near, py - near, px + near + 1, py + near + 1)) {
            return;
        }
        let first = ((size as i32 * PHASES * PHASES + phase) * SIDE * SIDE) as usize;
        for dy in -near..=near {
            for dx in -near..=near {
                let grain = self.grains[first + ((dy + REACH) * SIDE + dx + REACH) as usize];
                if grain > 0 {
                    veil.touch(px + dx, py + dy, color.fade(grain));
                }
            }
        }
    }
}

use alloc::vec::Vec;

use bootloader_api::info::{FrameBufferInfo, PixelFormat};

use crate::gfx::color::mul255;
use crate::gfx::{Color, Rect};

const FINE: i32 = 256;

#[derive(Copy, Clone)]
pub struct Cover {
    pub area: Rect,
    pub corner: i32,
}

impl Cover {
    fn holds(&self, x: i32, y: i32) -> bool {
        let Rect { x0, y0, x1, y1 } = self.area;
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return false;
        }
        let (dx, dy) = (self.corner - (x - x0).min(x1 - 1 - x), self.corner - (y - y0).min(y1 - 1 - y));
        dx <= 0 || dy <= 0 || dx * dx + dy * dy <= self.corner * self.corner
    }

    fn holds_all(&self, part: &Rect) -> bool {
        let last = (part.x1 - 1, part.y1 - 1);
        [(part.x0, part.y0), (last.0, part.y0), (part.x0, last.1), last].iter().all(|(x, y)| self.holds(*x, *y))
    }
}

pub struct Veil<'a> {
    front: *mut u8,
    back: &'a [u8],
    info: FrameBufferInfo,
    screen: Rect,
    covers: &'a [Cover],
    trail: &'a mut Vec<Rect>,
    crowded: bool,
}

impl<'a> Veil<'a> {
    pub fn over(front: *mut u8, back: &'a [u8], info: FrameBufferInfo, covers: &'a [Cover], trail: &'a mut Vec<Rect>) -> Self {
        let stride = (info.stride * info.bytes_per_pixel).max(1);
        let screen = Rect::new(0, 0, info.width as i32, info.height.min(back.len() / stride) as i32);
        Self { front, back, info, screen, covers, trail, crowded: false }
    }

    pub fn lift(&mut self) {
        let bpp = self.info.bytes_per_pixel;
        let stride = self.info.stride * bpp;
        for spot in self.trail.drain(..) {
            let len = (spot.x1 - spot.x0) as usize * bpp;
            for y in spot.y0 as usize..spot.y1 as usize {
                let from = y * stride + spot.x0 as usize * bpp;
                unsafe { core::ptr::copy_nonoverlapping(self.back.as_ptr().add(from), self.front.add(from), len) };
            }
        }
    }

    pub fn behind(&mut self, covers: &'a [Cover]) {
        self.covers = covers;
    }

    pub fn claim(&mut self, spot: Rect) -> bool {
        let spot = spot.intersect(&self.screen);
        if spot.is_empty() || self.info.bytes_per_pixel < 3 {
            return false;
        }
        self.crowded = false;
        for cover in self.covers {
            if cover.area.intersects(&spot) {
                if cover.holds_all(&spot) {
                    return false;
                }
                self.crowded = true;
            }
        }
        self.trail.push(spot);
        true
    }

    pub fn touch(&mut self, x: i32, y: i32, color: Color) {
        if color.a == 0 || !self.screen.contains(x.max(0) as usize, y.max(0) as usize) || x < 0 || y < 0 {
            return;
        }
        if self.crowded && self.covers.iter().any(|cover| cover.holds(x, y)) {
            return;
        }
        let bpp = self.info.bytes_per_pixel;
        let at = y as usize * self.info.stride * bpp + x as usize * bpp;
        let over = match self.info.pixel_format {
            PixelFormat::Rgb => [color.r, color.g, color.b],
            _ => [color.b, color.g, color.r],
        };
        for (i, channel) in over.into_iter().enumerate() {
            unsafe {
                let slot = self.front.add(at + i);
                slot.write(mul255(channel, color.a) + mul255(slot.read(), 255 - color.a));
            }
        }
    }

    pub fn streak(&mut self, (x, y): (f32, f32), lean: f32, rows: i32, color: Color) {
        let (head, step) = ((x * FINE as f32) as i32, (lean * FINE as f32) as i32);
        let (y, tail) = (y as i32, head - step * (rows - 1));
        let spot = Rect::new(head.min(tail).div_euclid(FINE), y - rows + 1, head.max(tail).div_euclid(FINE) + 2, y + 1);
        if !self.claim(spot) {
            return;
        }
        for row in 0..rows {
            let at = head - step * row;
            let (px, part) = (at.div_euclid(FINE), at.rem_euclid(FINE));
            let alpha = color.a as i32 * (rows - row) / rows;
            self.touch(px, y - row, color.with_alpha((alpha * (FINE - part) / FINE) as u8));
            self.touch(px + 1, y - row, color.with_alpha((alpha * part / FINE) as u8));
        }
    }
}

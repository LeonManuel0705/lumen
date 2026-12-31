use alloc::vec;
use alloc::vec::Vec;

use super::{Canvas, Color, Rect};

const SCRATCH_ROW: usize = 2048;

pub struct Surface {
    width: usize,
    height: usize,
    clip: Rect,
    pixels: Vec<Color>,
    inked: Vec<(u16, u16)>,
}

const NO_INK: (u16, u16) = (u16::MAX, 0);

impl Surface {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            clip: Rect::new(0, 0, width as i32, height as i32),
            pixels: vec![Color::TRANSPARENT; width * height],
            inked: vec![NO_INK; height],
        }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        let need = width * height;
        self.width = width;
        self.height = height;
        self.pixels.clear();
        if self.pixels.capacity() < need {
            self.pixels = Vec::new();
            self.pixels.reserve_exact(need + need / 4);
        }
        self.pixels.resize(need, Color::TRANSPARENT);
        self.inked.clear();
        self.inked.resize(height, NO_INK);
        self.clip = self.full_rect();
    }

    pub fn grow(&mut self, width: usize, height: usize) {
        let mut larger = Surface::new(width.max(self.width), height.max(self.height));
        for (row, old) in self.pixels.chunks_exact(self.width.max(1)).enumerate() {
            larger.pixels[row * larger.width..][..self.width].copy_from_slice(old);
        }
        larger.inked[..self.height].copy_from_slice(&self.inked);
        *self = larger;
    }

    pub fn full_rect(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32)
    }

    pub fn set_clip(&mut self, rect: Rect) {
        self.clip = rect.intersect(&self.full_rect());
    }

    pub fn round_corners(&mut self, radius: i32, top: bool, bottom: bool) {
        if radius <= 0 {
            return;
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let radius = radius.min(w / 2).min(h / 2);
        for y in self.clip.y0.max(0)..self.clip.y1.min(h) {
            let in_top = y < radius;
            let in_bottom = y >= h - radius;
            if !(in_top && top) && !(in_bottom && bottom) {
                continue;
            }
            for x in self.clip.x0.max(0)..self.clip.x1.min(w) {
                if x >= radius && x < w - radius {
                    continue;
                }
                let cov = super::shapes::rounded_coverage(x, y, w, h, radius);
                if cov == 255 {
                    continue;
                }
                let idx = y as usize * self.width + x as usize;
                let a = self.pixels[idx].a as u32 * cov as u32 / 255;
                self.pixels[idx].a = a as u8;
            }
        }
    }

    pub fn clear_rect(&mut self, rect: Rect, c: Color) {
        let rect = rect.intersect(&self.full_rect());
        if rect.is_empty() {
            return;
        }
        for y in rect.y0 as usize..rect.y1 as usize {
            let start = y * self.width + rect.x0 as usize;
            let end = y * self.width + rect.x1 as usize;
            self.pixels[start..end].fill(c);
            if c.a > 0 {
                self.touch(y, rect.x0 as usize, rect.x1 as usize);
            } else {
                let (from, to) = self.inked[y];
                if from as i32 >= rect.x0 && to as i32 <= rect.x1 {
                    self.inked[y] = NO_INK;
                }
            }
        }
    }

    #[inline(always)]
    fn touch(&mut self, y: usize, x0: usize, x1: usize) {
        let span = &mut self.inked[y];
        if (x0 as u16) < span.0 {
            span.0 = x0 as u16;
        }
        if (x1 as u16) > span.1 {
            span.1 = x1 as u16;
        }
    }

    pub fn first_difference(&self, other: &Surface) -> Option<(usize, usize)> {
        let differs = |(a, b): (&Color, &Color)| a != b && (a.a > 0 || b.a > 0);
        let index = self.pixels.iter().zip(&other.pixels).position(differs)?;
        Some((index % self.width, index / self.width))
    }

    #[inline(always)]
    fn at(&self, x: usize, y: usize) -> Color {
        self.pixels[y * self.width + x]
    }

    pub fn blit<C: Canvas>(&self, dst: &mut C, x: i32, y: i32, opacity: u8) {
        if opacity == 0 {
            return;
        }
        let (cx0, cy0, cx1, cy1) = dst.bounds();
        let x0 = x.max(cx0);
        let y0 = y.max(cy0);
        let x1 = (x + self.width as i32).min(cx1);
        let y1 = (y + self.height as i32).min(cy1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        for py in y0..y1 {
            let sy = (py - y) as usize;
            let (from, to) = self.inked[sy];
            let left = x0.max(x + from as i32);
            let right = x1.min(x + to as i32);
            if right <= left {
                continue;
            }
            let start = sy * self.width + (left - x) as usize;
            let run = (right - left) as usize;
            dst.blend_row(left as usize, py as usize, &self.pixels[start..start + run], opacity);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit_into<C: Canvas>(&self, dst: &mut C, x: i32, y: i32, w: i32, h: i32, opacity: u8, smooth: bool) {
        if w == self.width as i32 && h == self.height as i32 {
            return self.blit(dst, x, y, opacity);
        }
        if opacity == 0 || w <= 0 || h <= 0 || self.pixels.is_empty() {
            return;
        }
        let (cx0, cy0, cx1, cy1) = dst.bounds();
        let x0 = x.max(cx0);
        let y0 = y.max(cy0);
        let x1 = (x + w).min(cx1).min(x0 + SCRATCH_ROW as i32);
        let y1 = (y + h).min(cy1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let n = (x1 - x0) as usize;
        let step_x = ((self.width as i64) << 16) / w as i64;
        let step_y = ((self.height as i64) << 16) / h as i64;
        let mut columns = [0u16; SCRATCH_ROW];
        for (k, column) in columns[..n].iter_mut().enumerate() {
            let sx = (((x0 - x) as i64 + k as i64) * step_x >> 16) as usize;
            *column = sx.min(self.width - 1) as u16;
        }
        let mut row = [Color::TRANSPARENT; SCRATCH_ROW];
        let smooth = smooth && w < self.width as i32;
        for py in y0..y1 {
            let sy = (((py - y) as i64 * step_y >> 16) as usize).min(self.height - 1);
            let below = (sy + smooth as usize).min(self.height - 1);
            if self.inked[sy] == NO_INK && self.inked[below] == NO_INK {
                continue;
            }
            let source = &self.pixels[sy * self.width..(sy + 1) * self.width];
            if smooth {
                let under = &self.pixels[below * self.width..(below + 1) * self.width];
                for (slot, column) in row[..n].iter_mut().zip(&columns[..n]) {
                    let left = *column as usize;
                    let right = (left + 1).min(self.width - 1);
                    *slot = source[left].halfway(source[right]).halfway(under[left].halfway(under[right]));
                }
            } else {
                for (slot, column) in row[..n].iter_mut().zip(&columns[..n]) {
                    *slot = source[*column as usize];
                }
            }
            dst.blend_row(x0 as usize, py as usize, &row[..n], opacity);
        }
    }
}

impl Surface {
    pub fn row_mut(&mut self, y: usize) -> &mut [Color] {
        self.touch(y, 0, self.width);
        &mut self.pixels[y * self.width..(y + 1) * self.width]
    }

    pub fn soak(&mut self, x: usize, y: usize, c: Color) {
        if !self.clip.contains(x, y) {
            return;
        }
        let under = self.at(x, y);
        if (under.r, under.g, under.b) == (c.r, c.g, c.b) {
            if c.a > under.a {
                self.put_pixel(x, y, c);
            }
        } else {
            self.blend_pixel(x, y, c);
        }
    }

    pub fn blit_rows<C: Canvas>(&self, dst: &mut C, y0: i32, y1: i32, span: impl Fn(i32) -> (f32, f32, f32)) {
        let (cx0, cy0, cx1, cy1) = dst.bounds();
        let mut row = [Color::TRANSPARENT; SCRATCH_ROW];
        for py in y0.max(cy0)..y1.min(cy1) {
            let (left, right, v) = span(py);
            let out_w = right - left;
            let x0 = (left as i32).max(cx0);
            let x1 = (right as i32 + 1).min(cx1).min(x0 + SCRATCH_ROW as i32);
            if out_w < 1.0 || x1 <= x0 {
                continue;
            }
            let sy = ((v * self.height as f32) as usize).min(self.height - 1);
            let source = &self.pixels[sy * self.width..(sy + 1) * self.width];
            let step = (self.width as f32 / out_w * 65536.0) as i64;
            let first = ((left as i32 as f32 + 0.5 - left) * self.width as f32 / out_w * 65536.0) as i64;
            let mut at = first + (x0 - left as i32) as i64 * step;
            let n = (x1 - x0) as usize;
            for slot in row[..n].iter_mut() {
                *slot = source[((at.max(0) >> 16) as usize).min(self.width - 1)];
                at += step;
            }
            if x0 == left as i32 {
                row[0] = row[0].fade(((1.0 - (left - x0 as f32)).clamp(0.0, 1.0) * 255.0) as u8);
            }
            if x1 == right as i32 + 1 {
                row[n - 1] = row[n - 1].fade(((right - (x1 - 1) as f32).clamp(0.0, 1.0) * 255.0) as u8);
            }
            dst.blend_row(x0 as usize, py as usize, &row[..n], 255);
        }
    }
}

impl Canvas for Surface {
    #[inline(always)]
    fn width(&self) -> usize {
        self.width
    }

    #[inline(always)]
    fn height(&self) -> usize {
        self.height
    }

    #[inline(always)]
    fn clip(&self) -> Rect {
        self.clip
    }

    #[inline(always)]
    fn put_pixel(&mut self, x: usize, y: usize, c: Color) {
        if !self.clip.contains(x, y) {
            return;
        }
        self.touch(y, x, x + 1);
        self.pixels[y * self.width + x] = c;
    }

    fn fill_row(&mut self, x: usize, y: usize, len: usize, c: Color) {
        if c.a == 0 || (y as i32) < self.clip.y0 || y as i32 >= self.clip.y1 {
            return;
        }
        let x0 = (x as i32).max(self.clip.x0);
        let x1 = ((x + len) as i32).min(self.clip.x1);
        if x1 <= x0 {
            return;
        }
        let (x, n) = (x0 as usize, (x1 - x0) as usize);
        self.touch(y, x, x + n);
        let start = y * self.width + x;
        if c.a == 255 {
            self.pixels[start..start + n].fill(c);
            return;
        }
        for slot in self.pixels[start..start + n].iter_mut() {
            *slot = c.over_straight(*slot);
        }
    }

    fn blend_row(&mut self, x: usize, y: usize, src: &[Color], opacity: u8) {
        if (y as i32) < self.clip.y0 || y as i32 >= self.clip.y1 {
            return;
        }
        let x0 = (x as i32).max(self.clip.x0);
        let x1 = ((x + src.len()) as i32).min(self.clip.x1);
        if x1 <= x0 {
            return;
        }
        let (from, to) = (x0 as usize, x1 as usize);
        self.touch(y, from, to);
        let start = y * self.width;
        for (slot, c) in self.pixels[start + from..start + to].iter_mut().zip(&src[from - x..to - x]) {
            let c = if opacity == 255 { *c } else { c.fade(opacity) };
            if c.a > 0 {
                *slot = c.over_straight(*slot);
            }
        }
    }

    fn blend_pixel(&mut self, x: usize, y: usize, c: Color) {
        if c.a == 0 || !self.clip.contains(x, y) {
            return;
        }
        self.touch(y, x, x + 1);
        let idx = y * self.width + x;
        self.pixels[idx] = c.over_straight(self.pixels[idx]);
    }

    fn read_pixel(&self, x: usize, y: usize) -> Color {
        if x >= self.width || y >= self.height {
            return Color::TRANSPARENT;
        }
        self.at(x, y)
    }
}

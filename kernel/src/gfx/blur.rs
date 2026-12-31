#![allow(static_mut_refs)]

use core::ops::Range;

use super::{Canvas, Color};

const MAX_LINE: usize = 2048;

static mut SCRATCH_R: [u32; MAX_LINE] = [0; MAX_LINE];
static mut SCRATCH_G: [u32; MAX_LINE] = [0; MAX_LINE];
static mut SCRATCH_B: [u32; MAX_LINE] = [0; MAX_LINE];

pub fn blur_rows<C: Canvas>(fb: &mut C, rows: Range<usize>, radius: usize) {
    let width = fb.width().min(MAX_LINE);
    for y in rows {
        horizontal_pass(fb, 0, y, width, radius);
    }
}

pub fn blur_columns<C: Canvas>(fb: &mut C, columns: Range<usize>, radius: usize) {
    let height = fb.height().min(MAX_LINE);
    for x in columns {
        vertical_pass(fb, x, 0, height, radius);
    }
}

fn horizontal_pass<C: Canvas>(fb: &mut C, x_start: usize, y: usize, n: usize, radius: usize) {
    unsafe {
        for i in 0..n {
            let c = fb.read_pixel(x_start + i, y);
            SCRATCH_R[i] = c.r as u32;
            SCRATCH_G[i] = c.g as u32;
            SCRATCH_B[i] = c.b as u32;
        }
        run_blur(n, radius, |i, r, g, b| {
            fb.put_pixel(x_start + i, y, Color::rgb(r, g, b));
        });
    }
}

fn vertical_pass<C: Canvas>(fb: &mut C, x: usize, y_start: usize, n: usize, radius: usize) {
    unsafe {
        for i in 0..n {
            let c = fb.read_pixel(x, y_start + i);
            SCRATCH_R[i] = c.r as u32;
            SCRATCH_G[i] = c.g as u32;
            SCRATCH_B[i] = c.b as u32;
        }
        run_blur(n, radius, |i, r, g, b| {
            fb.put_pixel(x, y_start + i, Color::rgb(r, g, b));
        });
    }
}

unsafe fn run_blur<F: FnMut(usize, u8, u8, u8)>(n: usize, radius: usize, mut write: F) {
    let r = radius;
    let mut sum_r = 0u32;
    let mut sum_g = 0u32;
    let mut sum_b = 0u32;
    let mut count = 0u32;
    let prefill = r.min(n.saturating_sub(1));
    for i in 0..=prefill {
        sum_r += SCRATCH_R[i];
        sum_g += SCRATCH_G[i];
        sum_b += SCRATCH_B[i];
        count += 1;
    }
    for i in 0..n {
        let avg_r = (sum_r / count) as u8;
        let avg_g = (sum_g / count) as u8;
        let avg_b = (sum_b / count) as u8;
        write(i, avg_r, avg_g, avg_b);
        let add_idx = i + r + 1;
        if add_idx < n {
            sum_r += SCRATCH_R[add_idx];
            sum_g += SCRATCH_G[add_idx];
            sum_b += SCRATCH_B[add_idx];
            count += 1;
        }
        if i >= r {
            let rem_idx = i - r;
            sum_r -= SCRATCH_R[rem_idx];
            sum_g -= SCRATCH_G[rem_idx];
            sum_b -= SCRATCH_B[rem_idx];
            count -= 1;
        }
    }
}

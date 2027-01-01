use alloc::vec;
use alloc::vec::Vec;
use bootloader_api::info::{FrameBuffer as BootFb, FrameBufferInfo, PixelFormat as FbFormat};
use spin::Mutex;

use crate::gfx::color::mul255;
use crate::anim::easing;
use crate::arch;
use crate::gfx::framebuffer::decode;
use crate::gfx::{blur, shapes, Canvas, Color, Damage, Framebuffer, Rect, Surface};
use crate::sky::Backdrop;
use crate::veil::{Cover, Veil};

const GLASS_RADIUS: usize = 16;
const GLASS_PASSES: usize = 2;
const PAINT_ROWS: usize = 16;
const BLUR_ROWS: usize = 16;
const BLUR_COLUMNS: usize = 24;
const TINT_PARTS: usize = 4;
const REVEAL_FRAMES: usize = 40;
const IRIS_FRAMES: usize = 50;
const IRIS_RIM: i32 = 16;
const BAKE_BUDGET_PERCENT: u64 = 55;
const FIRST_BAKE_BUDGET_PERCENT: u64 = 66;
const GLASS_ALPHAS: [u8; 7] = [92, 97, 102, 107, 112, 130, 150];

struct Display {
    front: *mut u8,
    info: FrameBufferInfo,
    back: Vec<u8>,
    background: Vec<u8>,
    blurred: Vec<u8>,
    check: Vec<u8>,
    planes: Vec<GlassPlane>,
    glass_boost: u8,
    oven: Option<Oven>,
    trail: Vec<Rect>,
}

#[derive(Copy, Clone)]
enum Stage {
    Paint(usize),
    BlurRows(usize, usize),
    BlurColumns(usize, usize),
    Tint(usize, usize),
    Reveal(usize),
}

#[derive(Copy, Clone)]
pub struct Iris {
    pub center: (i32, i32),
    pub radius: i32,
    pub reach: i32,
}

struct Oven {
    view: Backdrop,
    slices: usize,
    iris: Option<Iris>,
    background: Vec<u8>,
    blurred: Vec<u8>,
    planes: Vec<GlassPlane>,
    stage: Stage,
}

impl Oven {
    fn new(view: Backdrop, len: usize) -> Self {
        let planes = GLASS_ALPHAS
            .iter()
            .map(|alpha| GlassPlane { tint: Color::LUMEN_CARD.with_alpha(*alpha), pixels: vec![0; len] })
            .collect();
        Self {
            view,
            slices: 0,
            iris: None,
            background: vec![0; len],
            blurred: vec![0; len],
            planes,
            stage: Stage::Paint(0),
        }
    }

    fn share(&self, info: FrameBufferInfo) -> f32 {
        let blurring = info.height.div_ceil(BLUR_ROWS) + info.width.div_ceil(BLUR_COLUMNS);
        let all = info.height.div_ceil(PAINT_ROWS) + blurring * GLASS_PASSES + GLASS_ALPHAS.len() * TINT_PARTS;
        (self.slices as f32 / all as f32).min(1.0)
    }

    fn is_ready(&self) -> bool {
        matches!(self.stage, Stage::Reveal(_))
    }

    fn bake_slice(&mut self, info: FrameBufferInfo) {
        self.slices += 1;
        self.stage = match self.stage {
            Stage::Paint(row) => {
                let mut fb = Framebuffer::from_raw(&mut self.background, info);
                let end = (row + PAINT_ROWS).min(fb.height());
                fb.set_clip(Rect::new(0, row as i32, info.width as i32, end as i32));
                self.view.draw(&mut fb);
                if end < fb.height() {
                    Stage::Paint(end)
                } else {
                    self.blurred.copy_from_slice(&self.background);
                    Stage::BlurRows(0, 0)
                }
            }
            Stage::BlurRows(pass, row) => {
                let mut fb = Framebuffer::from_raw(&mut self.blurred, info);
                let end = (row + BLUR_ROWS).min(fb.height());
                blur::blur_rows(&mut fb, row..end, GLASS_RADIUS);
                if end < fb.height() { Stage::BlurRows(pass, end) } else { Stage::BlurColumns(pass, 0) }
            }
            Stage::BlurColumns(pass, column) => {
                let mut fb = Framebuffer::from_raw(&mut self.blurred, info);
                let end = (column + BLUR_COLUMNS).min(fb.width());
                blur::blur_columns(&mut fb, column..end, GLASS_RADIUS);
                if end < fb.width() {
                    Stage::BlurColumns(pass, end)
                } else if pass + 1 < GLASS_PASSES {
                    Stage::BlurRows(pass + 1, 0)
                } else {
                    Stage::Tint(0, 0)
                }
            }
            Stage::Tint(index, part) => {
                let stride = info.stride * info.bytes_per_pixel;
                let rows = self.blurred.len() / stride.max(1);
                let (from, to) = (rows * part / TINT_PARTS * stride, rows * (part + 1) / TINT_PARTS * stride);
                let plane = &mut self.planes[index];
                let tint = boosted(plane.tint, self.view.palette().glass_boost);
                TintTable::new(tint, info.pixel_format).apply(
                    &self.blurred[from..to],
                    &mut plane.pixels[from..to],
                    info.bytes_per_pixel,
                );
                if part + 1 < TINT_PARTS {
                    Stage::Tint(index, part + 1)
                } else if index + 1 < self.planes.len() {
                    Stage::Tint(index + 1, 0)
                } else {
                    Stage::Reveal(0)
                }
            }
            ready => ready,
        };
    }
}

impl Iris {
    fn around(center: (i32, i32), (w, h): (i32, i32)) -> Self {
        let dx = center.0.max(w - center.0) as i64;
        let dy = center.1.max(h - center.1) as i64;
        Self { center, radius: 0, reach: (dx * dx + dy * dy).isqrt() as i32 + IRIS_RIM }
    }

    fn at(&self, frame: usize) -> Self {
        let t = easing::ease_in_out_cubic(frame as f32 / IRIS_FRAMES as f32);
        Self { radius: (self.reach as f32 * t) as i32, ..*self }
    }

    fn bounds(&self) -> Rect {
        let half = self.radius + IRIS_RIM;
        Rect::from_size(self.center.0 - half, self.center.1 - half, half * 2, half * 2)
    }

    fn chord(&self, y: i32) -> i32 {
        let dy = (y - self.center.1) as i64;
        let left = self.radius as i64 * self.radius as i64 - dy * dy;
        if left > 0 { left.isqrt() as i32 } else { 0 }
    }

    fn uncover(&self, wider: &Iris, onto: &mut [u8], fresh: &[u8], info: FrameBufferInfo) {
        let bpp = info.bytes_per_pixel;
        let stride = info.stride * bpp;
        let rows = (onto.len() / stride.max(1)) as i32;
        let (cx, cy) = self.center;
        for y in (cy - wider.radius).max(0)..(cy + wider.radius).min(rows) {
            let (inner, outer) = (self.chord(y), wider.chord(y));
            for (from, to) in [(cx - outer, cx - inner), (cx + inner, cx + outer)] {
                let from = from.clamp(0, info.width as i32) as usize;
                let to = to.clamp(0, info.width as i32) as usize;
                let row = y as usize * stride;
                let run = row + from * bpp..row + to.max(from) * bpp;
                onto[run.clone()].copy_from_slice(&fresh[run]);
            }
        }
    }
}

fn boosted(tint: Color, boost: u8) -> Color {
    tint.with_alpha(tint.a.saturating_add(boost))
}

unsafe impl Send for Display {}

static DISPLAY: Mutex<Option<Display>> = Mutex::new(None);

struct GlassPlane {
    tint: Color,
    pixels: Vec<u8>,
}

pub struct Frame<'a> {
    target: Framebuffer<'a>,
    blurred: Framebuffer<'a>,
    planes: &'a [GlassPlane],
    stride: usize,
    glass_boost: u8,
    thorough: bool,
}

impl Frame<'_> {
    pub fn set_clip(&mut self, clip: Rect) {
        self.target.set_clip(clip);
    }

    pub fn is_thorough(&self) -> bool {
        self.thorough
    }

    #[allow(clippy::too_many_arguments)]
    pub fn glass_fill(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        tint: Color,
        opacity: u8,
    ) {
        if opacity == 0 {
            return;
        }
        if w <= 0 || h <= 0 {
            return;
        }
        let r = r.max(0).min(w / 2).min(h / 2);
        let clip = self.target.clip();
        let x0 = x.max(clip.x0);
        let y0 = y.max(clip.y0);
        let x1 = (x + w).min(clip.x1);
        let y1 = (y + h).min(clip.y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let planes = self.planes;
        let plane = planes.iter().find(|p| opacity == 255 && p.tint == tint);
        let tint = boosted(tint, self.glass_boost);
        let lut = plane.is_none().then(|| TintTable::new(tint, self.target.format()));
        let faded = lut.as_ref().filter(|_| opacity < 255).map(|lut| lut.faded(opacity));
        let bpp = self.target.bytes_per_pixel();

        for py in y0..y1 {
            let ly = py - y;
            let (run_start, run_end) = if ly >= r && ly < h - r {
                (x0, x1)
            } else {
                let inset = shapes::corner_inset(ly, h, r);
                ((x + inset).max(x0), (x + w - inset).min(x1))
            };

            for px in x0..run_start {
                self.glass_pixel(px, py, x, y, w, h, r, tint, opacity);
            }
            if run_end > run_start {
                let from = run_start as usize * bpp;
                let to = run_end as usize * bpp;
                let dst = &mut self.target.row_mut(py as usize)[from..to];
                if let Some(plane) = plane {
                    let row = py as usize * self.stride;
                    dst.copy_from_slice(&plane.pixels[row + from..row + to]);
                } else {
                    let src = &self.blurred.row(py as usize)[from..to];
                    match (&faded, &lut) {
                        (Some(faded), _) => faded.apply(src, dst, bpp),
                        (None, Some(lut)) => lut.apply(src, dst, bpp),
                        (None, None) => {}
                    }
                }
            }
            for px in run_end.max(run_start)..x1 {
                self.glass_pixel(px, py, x, y, w, h, r, tint, opacity);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn glass_pixel(
        &mut self,
        px: i32,
        py: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        tint: Color,
        opacity: u8,
    ) {
        let cov = shapes::rounded_coverage(px - x, py - y, w, h, r);
        if cov == 0 {
            return;
        }
        let alpha = crate::gfx::color::mul255(cov, opacity);
        if alpha == 0 {
            return;
        }
        let sample = self.blurred.read_pixel(px as usize, py as usize);
        let glass = tint.over(sample);
        self.target.paint(px as usize, py as usize, glass.fade(alpha));
    }
}

struct FadedTable {
    glass: [[u8; 256]; 3],
    keep: [u8; 256],
}

impl FadedTable {
    #[inline(always)]
    fn apply(&self, src: &[u8], dst: &mut [u8], bpp: usize) {
        if bpp == 3 {
            let n = src.len().min(dst.len()) / 3;
            for (d, s) in dst[..n * 3].chunks_exact_mut(3).zip(src[..n * 3].chunks_exact(3)) {
                d[0] = self.glass[0][s[0] as usize] + self.keep[d[0] as usize];
                d[1] = self.glass[1][s[1] as usize] + self.keep[d[1] as usize];
                d[2] = self.glass[2][s[2] as usize] + self.keep[d[2] as usize];
            }
            return;
        }
        let n = src.len().min(dst.len()) / bpp;
        for i in 0..n {
            let o = i * bpp;
            for c in 0..3 {
                dst[o + c] = self.glass[c][src[o + c] as usize] + self.keep[dst[o + c] as usize];
            }
        }
    }
}

struct TintTable {
    table: [[u8; 256]; 3],
}

impl TintTable {
    fn new(tint: Color, format: FbFormat) -> Self {
        let channels = match format {
            FbFormat::Rgb => [tint.r, tint.g, tint.b],
            _ => [tint.b, tint.g, tint.r],
        };
        let mut table = [[0u8; 256]; 3];
        let a = tint.a;
        let inv = 255 - a;
        for (slot, channel) in table.iter_mut().zip(channels) {
            let base = crate::gfx::color::mul255(channel, a);
            for (v, out) in slot.iter_mut().enumerate() {
                *out = base + crate::gfx::color::mul255(v as u8, inv);
            }
        }
        Self { table }
    }

    fn faded(&self, opacity: u8) -> FadedTable {
        let inv = 255 - opacity;
        let mut glass = [[0u8; 256]; 3];
        let mut keep = [0u8; 256];
        for v in 0..256 {
            keep[v] = mul255(v as u8, inv);
            for c in 0..3 {
                glass[c][v] = mul255(self.table[c][v], opacity);
            }
        }
        FadedTable { glass, keep }
    }

    #[inline(always)]
    fn apply(&self, src: &[u8], dst: &mut [u8], bpp: usize) {
        if bpp == 3 {
            let n = src.len().min(dst.len()) / 3;
            for (d, s) in dst[..n * 3].chunks_exact_mut(3).zip(src[..n * 3].chunks_exact(3)) {
                d[0] = self.table[0][s[0] as usize];
                d[1] = self.table[1][s[1] as usize];
                d[2] = self.table[2][s[2] as usize];
            }
            return;
        }
        let n = src.len().min(dst.len()) / bpp;
        for i in 0..n {
            let o = i * bpp;
            dst[o] = self.table[0][src[o] as usize];
            dst[o + 1] = self.table[1][src[o + 1] as usize];
            dst[o + 2] = self.table[2][src[o + 2] as usize];
        }
    }
}

impl Canvas for Frame<'_> {
    fn width(&self) -> usize {
        self.target.width()
    }

    fn clip(&self) -> Rect {
        self.target.clip()
    }

    fn height(&self) -> usize {
        self.target.height()
    }

    fn put_pixel(&mut self, x: usize, y: usize, c: Color) {
        self.target.put_pixel(x, y, c);
    }

    fn blend_pixel(&mut self, x: usize, y: usize, c: Color) {
        self.target.blend_pixel(x, y, c);
    }

    fn blend_row(&mut self, x: usize, y: usize, src: &[Color], opacity: u8) {
        self.target.blend_row(x, y, src, opacity);
    }

    fn fill_row(&mut self, x: usize, y: usize, len: usize, c: Color) {
        self.target.fill_row(x, y, len, c);
    }

    fn read_pixel(&self, x: usize, y: usize) -> Color {
        self.target.read_pixel(x, y)
    }
}

pub fn init(fb: &'static mut BootFb) {
    let info = fb.info();
    let buf = fb.buffer_mut();
    let len = buf.len();
    buf.fill(0);
    let front = buf.as_mut_ptr();

    *DISPLAY.lock() = Some(Display {
        front,
        info,
        back: vec![0; len],
        background: vec![0; len],
        blurred: vec![0; len],
        check: vec![0; len],
        planes: Vec::new(),
        glass_boost: 0,
        oven: None,
        trail: Vec::new(),
    });
    crate::serial_println!(
        "[display] {} KiB of buffers on the heap ({} bytes per frame)",
        len * 4 / 1024,
        len
    );
}

pub fn dimensions() -> Option<(usize, usize)> {
    DISPLAY.lock().as_ref().map(|d| {
        let stride = d.info.stride * d.info.bytes_per_pixel;
        (d.info.width, d.info.height.min(d.back.len() / stride.max(1)))
    })
}

pub fn copy_glass(into: &mut Surface, x: i32, y: i32, tint: Color) {
    let guard = DISPLAY.lock();
    let Some(display) = guard.as_ref() else { return };
    let Some(plane) = display.planes.iter().find(|p| p.tint == tint) else { return };
    let info = display.info;
    let bpp = info.bytes_per_pixel;
    let stride = info.stride * bpp;
    let last_col = info.width as i32 - 1;
    let last_row = (plane.pixels.len() / stride.max(1)) as i32 - 1;
    for row in 0..into.height() {
        let sy = (y + row as i32).clamp(0, last_row) as usize;
        let source = &plane.pixels[sy * stride..(sy + 1) * stride];
        for (col, slot) in into.row_mut(row).iter_mut().enumerate() {
            let sx = (x + col as i32).clamp(0, last_col) as usize;
            *slot = decode(&source[sx * bpp..(sx + 1) * bpp], info.pixel_format);
        }
    }
}

pub fn verify<F: Fn(&mut Frame)>(f: F) -> Option<(usize, usize)> {
    let mut guard = DISPLAY.lock();
    let display = guard.as_mut()?;
    let info = display.info;
    let stride = info.stride * info.bytes_per_pixel;

    display.check.copy_from_slice(&display.background);
    {
        let mut target = Framebuffer::from_raw(&mut display.check, info);
        target.set_clip(Rect::new(0, 0, info.width as i32, info.height as i32));
        let mut frame = Frame {
            target,
            blurred: Framebuffer::from_raw(&mut display.blurred, info),
            planes: &display.planes,
            stride,
            glass_boost: display.glass_boost,
            thorough: true,
        };
        f(&mut frame);
    }

    let bpp = info.bytes_per_pixel.max(1);
    for (i, (a, b)) in display.check.iter().zip(display.back.iter()).enumerate() {
        if a != b {
            return Some(((i % stride) / bpp, i / stride));
        }
    }
    None
}

pub fn begin_baking(view: Backdrop) {
    if let Some(display) = DISPLAY.lock().as_mut() {
        display.oven = Some(Oven::new(view, display.back.len()));
    }
}

pub fn keep_baking(spark: (i32, i32)) -> Option<Rect> {
    let mut guard = DISPLAY.lock();
    let display = guard.as_mut()?;
    let info = display.info;
    let oven = display.oven.as_mut()?;

    let started = arch::cycles();
    let first = display.planes.is_empty();
    let percent = if first { FIRST_BAKE_BUDGET_PERCENT } else { BAKE_BUDGET_PERCENT };
    let budget = arch::cycles_per_tick() * percent / 100;
    while !oven.is_ready() {
        oven.bake_slice(info);
        if arch::cycles() - started > budget {
            return None;
        }
    }
    let Stage::Reveal(frame) = oven.stage else { return None };

    let stride = info.stride * info.bytes_per_pixel;
    let rows = display.back.len() / stride.max(1);
    if first {
        let size = (info.width as i32, rows as i32);
        let before = oven.iris.unwrap_or(Iris::around(spark, size));
        let now = before.at(frame + 1);
        before.uncover(&now, &mut display.background, &oven.background, info);
        oven.iris = Some(now);
        oven.stage = Stage::Reveal(frame + 1);
        if frame + 1 == IRIS_FRAMES {
            if let Some(oven) = display.oven.take() {
                display.glass_boost = oven.view.palette().glass_boost;
                display.background = oven.background;
                display.blurred = oven.blurred;
                display.planes = oven.planes;
            }
        }
        return Some(now.bounds());
    }
    let edge = |frame: usize| {
        let t = easing::ease_in_out_cubic(frame as f32 / REVEAL_FRAMES as f32);
        ((rows as f32 * t) as usize).min(rows)
    };
    let (from, to) = (edge(frame), edge(frame + 1));
    let band = from * stride..to * stride;
    display.background[band.clone()].copy_from_slice(&oven.background[band.clone()]);
    display.blurred[band.clone()].copy_from_slice(&oven.blurred[band.clone()]);
    for (plane, fresh) in display.planes.iter_mut().zip(&oven.planes) {
        plane.pixels[band.clone()].copy_from_slice(&fresh.pixels[band.clone()]);
    }
    if frame + 1 < REVEAL_FRAMES {
        oven.stage = Stage::Reveal(frame + 1);
        Some(Rect::new(0, from as i32, info.width as i32, to as i32))
    } else {
        display.glass_boost = oven.view.palette().glass_boost;
        display.oven = None;
        Some(Rect::new(0, 0, info.width as i32, rows as i32))
    }
}

pub fn iris() -> Option<Iris> {
    DISPLAY.lock().as_ref()?.oven.as_ref()?.iris
}

pub fn baked_share() -> f32 {
    DISPLAY.lock().as_ref().map_or(1.0, |d| d.oven.as_ref().map_or(1.0, |oven| oven.share(d.info)))
}

pub fn is_baking() -> bool {
    DISPLAY.lock().as_ref().is_some_and(|d| d.oven.is_some())
}

fn each_run(region: &Rect, info: FrameBufferInfo, len: usize, mut act: impl FnMut(core::ops::Range<usize>)) {
    let bpp = info.bytes_per_pixel;
    let stride = info.stride * bpp;
    for y in region.y0 as usize..region.y1 as usize {
        let row = y * stride;
        let run = row + region.x0 as usize * bpp..row + region.x1 as usize * bpp;
        if run.end > len {
            break;
        }
        act(run);
    }
}

pub fn render<F: Fn(&mut Frame)>(damage: &Damage, f: F) {
    let mut guard = DISPLAY.lock();
    let Some(display) = guard.as_mut() else { return };
    let info = display.info;
    let len = display.back.len();
    let regions = damage.regions().iter().filter(|region| !region.is_empty());

    for region in regions.clone() {
        each_run(region, info, len, |run| display.back[run.clone()].copy_from_slice(&display.background[run]));
        let mut target = Framebuffer::from_raw(&mut display.back, info);
        target.set_clip(*region);
        f(&mut Frame {
            target,
            blurred: Framebuffer::from_raw(&mut display.blurred, info),
            planes: &display.planes,
            stride: info.stride * info.bytes_per_pixel,
            glass_boost: display.glass_boost,
            thorough: false,
        });
    }
    for region in regions {
        each_run(region, info, len, |run| unsafe {
            core::ptr::copy_nonoverlapping(display.back.as_ptr().add(run.start), display.front.add(run.start), run.len());
        });
    }
}

pub fn veil(covers: &[Cover], draw: impl FnOnce(&mut Veil)) {
    let mut guard = DISPLAY.lock();
    let Some(display) = guard.as_mut() else { return };
    let mut veil = Veil::over(display.front, &display.back, display.info, covers, &mut display.trail);
    veil.lift();
    draw(&mut veil);
}

pub fn verify_front() -> Option<(usize, usize)> {
    veil(&[], |_| {});
    let guard = DISPLAY.lock();
    let display = guard.as_ref()?;
    let bpp = display.info.bytes_per_pixel.max(1);
    let stride = display.info.stride * bpp;
    let front = unsafe { core::slice::from_raw_parts(display.front, display.back.len()) };
    let at = front.iter().zip(&display.back).position(|(shown, meant)| shown != meant)?;
    Some(((at % stride) / bpp, at / stride))
}

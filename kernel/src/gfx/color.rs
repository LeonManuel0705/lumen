#[inline(always)]
pub fn mul255(a: u8, b: u8) -> u8 {
    let t = a as u32 * b as u32 + 128;
    ((t + (t >> 8)) >> 8) as u8
}

const LANES: u64 = 0x00FF_00FF_00FF_00FF;
const HALVES: u64 = 0x0080_0080_0080_0080;

#[inline(always)]
fn scale_lanes(lanes: u64, by: u8) -> u64 {
    let t = lanes * by as u64 + HALVES;
    ((t + ((t >> 8) & LANES)) >> 8) & LANES
}

#[inline(always)]
pub fn mix_triple(over: [u8; 3], under: [u8; 3], alpha: u8) -> [u8; 3] {
    let spread = |c: [u8; 3]| c[0] as u64 | (c[1] as u64) << 16 | (c[2] as u64) << 32;
    let mixed = scale_lanes(spread(over), alpha) + scale_lanes(spread(under), 255 - alpha);
    [mixed as u8, (mixed >> 16) as u8, (mixed >> 32) as u8]
}

pub fn tint_triples(row: &mut [u8], over: [u8; 3], alpha: u8) {
    let ready = over.map(|channel| mul255(channel, alpha));
    let keep = 255 - alpha;
    let pattern: [u8; 24] = core::array::from_fn(|i| ready[i % 3]);
    let pattern: [u64; 3] = core::array::from_fn(|i| word_at(&pattern, i * 8));
    let mut chunks = row.chunks_exact_mut(24);
    for chunk in &mut chunks {
        for (i, ready) in pattern.iter().enumerate() {
            let word = word_at(chunk, i * 8);
            let kept = scale_lanes(word & LANES, keep) | scale_lanes((word >> 8) & LANES, keep) << 8;
            chunk[i * 8..i * 8 + 8].copy_from_slice(&(kept + ready).to_le_bytes());
        }
    }
    for (i, slot) in chunks.into_remainder().iter_mut().enumerate() {
        *slot = ready[i % 3] + mul255(*slot, keep);
    }
}

#[inline(always)]
fn word_at(bytes: &[u8], at: usize) -> u64 {
    let mut word = [0u8; 8];
    word.copy_from_slice(&bytes[at..at + 8]);
    u64::from_le_bytes(word)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    #[allow(dead_code)]
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    #[allow(dead_code)]
    pub const BLACK:       Color = Color::rgb(0, 0, 0);
    pub const WHITE:       Color = Color::rgb(255, 255, 255);

    pub const LUMEN_BG_TOP:    Color = Color::rgb(58, 130, 200);
    pub const LUMEN_BG_MID:    Color = Color::rgb(140, 195, 235);
    pub const LUMEN_BG_BOTTOM: Color = Color::rgb(225, 240, 250);
    pub const LUMEN_ACCENT:    Color = Color::rgb(255, 220, 130);
    pub const LUMEN_GLOW:      Color = Color::rgb(255, 245, 205);
    pub const LUMEN_CARD:      Color = Color::rgba(255, 255, 255, 130);
    pub const LUMEN_INK:       Color = Color::rgb(20, 50, 90);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    #[inline(always)]
    pub fn fade(self, factor: u8) -> Self {
        Self { a: mul255(self.a, factor), ..self }
    }

    #[inline(always)]
    pub fn halfway(self, other: Color) -> Color {
        if self == other {
            return self;
        }
        if self.a == 0 || other.a == 0 {
            let inked = if self.a == 0 { other } else { self };
            return inked.with_alpha(inked.a / 2);
        }
        let pack = |c: Color| u32::from_le_bytes([c.r, c.g, c.b, c.a]);
        let (one, two) = (pack(self), pack(other));
        let [r, g, b, a] = ((one & two) + (((one ^ two) >> 1) & 0x7F7F_7F7F)).to_le_bytes();
        Color { r, g, b, a }
    }

    pub fn lerp(a: Color, b: Color, t: u8) -> Color {
        let mix = |x: u8, y: u8| -> u8 {
            let xi = x as u16;
            let yi = y as u16;
            let ti = t as u16;
            ((xi * (255 - ti) + yi * ti) / 255) as u8
        };
        Color {
            r: mix(a.r, b.r),
            g: mix(a.g, b.g),
            b: mix(a.b, b.b),
            a: mix(a.a, b.a),
        }
    }

    pub fn over(self, dst: Color) -> Color {
        if self.a == 255 { return self; }
        if self.a == 0   { return dst; }
        let sa = self.a;
        let inv = 255 - sa;
        let blend = |s: u8, d: u8| -> u8 { mul255(s, sa) + mul255(d, inv) };
        Color {
            r: blend(self.r, dst.r),
            g: blend(self.g, dst.g),
            b: blend(self.b, dst.b),
            a: 255,
        }
    }

    #[allow(dead_code)]
    pub fn over_straight(self, dst: Color) -> Color {
        if self.a == 255 || dst.a == 0 { return self; }
        if self.a == 0 { return dst; }
        if dst.a == 255 { return self.over(dst); }
        let sa = self.a as u32;
        let da = dst.a as u32;
        let keep = da * (255 - sa);
        let total = sa * 255 + keep;
        let mix = |s: u8, d: u8| -> u8 {
            ((s as u32 * sa * 255 + d as u32 * keep) / total) as u8
        };
        Color {
            r: mix(self.r, dst.r),
            g: mix(self.g, dst.g),
            b: mix(self.b, dst.b),
            a: (total / 255) as u8,
        }
    }
}

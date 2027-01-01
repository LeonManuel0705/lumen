use crate::gfx::color::mul255;
use crate::gfx::{shapes, Canvas, Color, Framebuffer};
use crate::outdoors::Weather;

const FLOOR_FROM_BOTTOM: i32 = 110;
const STARS: u32 = 130;
const MOON_RADIUS: i32 = 44;
const SUN_REACH: i32 = 125;
const HALO_REACH: i32 = 16;
const FAR_PUFFS: [(i32, i32, i32); 12] = [
    (4, 10, 84), (13, 26, 62), (21, 4, 116), (31, 30, 60), (38, 20, 84), (47, 34, 58),
    (56, 2, 118), (66, 28, 64), (74, 16, 92), (83, 34, 56), (91, 6, 108), (100, 24, 70),
];
const NEAR_PUFFS: [(i32, i32, i32); 14] = [
    (2, -30, 96), (9, 8, 48), (16, -10, 84), (24, 10, 52), (33, -40, 120), (41, 6, 50), (47, -6, 70),
    (54, 4, 54), (63, -34, 116), (71, 8, 50), (78, -8, 80), (86, 6, 52), (94, -30, 104), (100, 0, 60),
];
const FAR_BANK: u8 = 130;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Sky {
    Morning,
    Day,
    Evening,
    Night,
}

#[derive(Copy, Clone)]
pub struct Palette {
    pub top: Color,
    pub mid: Color,
    pub bottom: Color,
    pub ink: Color,
    pub glass_boost: u8,
    glow: Color,
    core: Color,
    sun: (i32, i32),
    halo: i32,
    cloud: Color,
    ground: u8,
    clear: u8,
}

struct Overcast {
    top: Color,
    mid: Color,
    bottom: Color,
    cloud: Color,
    share: u8,
    clear: u8,
    ground: u8,
    glass_boost: u8,
    ink: Option<Color>,
}

const RAINY: Overcast = Overcast {
    top: Color::rgb(92, 112, 146),
    mid: Color::rgb(142, 162, 190),
    bottom: Color::rgb(190, 204, 220),
    cloud: Color::rgba(222, 230, 242, 130),
    share: 190,
    clear: 34,
    ground: 56,
    glass_boost: 10,
    ink: None,
};

const SNOWY: Overcast = Overcast {
    top: Color::rgb(120, 144, 184),
    mid: Color::rgb(168, 188, 216),
    bottom: Color::rgb(214, 224, 238),
    cloud: Color::rgba(240, 245, 252, 150),
    share: 180,
    clear: 60,
    ground: 150,
    glass_boost: 4,
    ink: None,
};

const STORMY: Overcast = Overcast {
    top: Color::rgb(38, 48, 78),
    mid: Color::rgb(70, 86, 122),
    bottom: Color::rgb(122, 138, 168),
    cloud: Color::rgba(136, 152, 186, 120),
    share: 215,
    clear: 10,
    ground: 30,
    glass_boost: 44,
    ink: Some(Color::rgb(234, 241, 255)),
};

const DAY: Palette = Palette {
    top: Color::LUMEN_BG_TOP,
    mid: Color::LUMEN_BG_MID,
    bottom: Color::LUMEN_BG_BOTTOM,
    ink: Color::LUMEN_INK,
    glass_boost: 0,
    glow: Color::rgba(255, 245, 205, 160),
    core: Color::rgba(255, 220, 130, 220),
    sun: (82, 22),
    halo: 240,
    cloud: Color::rgba(255, 255, 255, 180),
    ground: 70,
    clear: 255,
};

const MORNING: Palette = Palette {
    top: Color::rgb(108, 152, 214),
    mid: Color::rgb(246, 196, 190),
    bottom: Color::rgb(255, 236, 214),
    ink: Color::rgb(44, 48, 96),
    glass_boost: 8,
    glow: Color::rgba(255, 226, 178, 190),
    core: Color::rgba(255, 206, 140, 225),
    sun: (24, 58),
    halo: 300,
    cloud: Color::rgba(255, 240, 238, 170),
    ground: 60,
    clear: 255,
};

const EVENING: Palette = Palette {
    top: Color::rgb(58, 52, 122),
    mid: Color::rgb(206, 104, 134),
    bottom: Color::rgb(255, 190, 134),
    ink: Color::rgb(255, 246, 240),
    glass_boost: 34,
    glow: Color::rgba(255, 176, 120, 190),
    core: Color::rgba(255, 150, 104, 230),
    sun: (76, 66),
    halo: 320,
    cloud: Color::rgba(255, 196, 196, 120),
    ground: 40,
    clear: 255,
};

const NIGHT: Palette = Palette {
    top: Color::rgb(12, 18, 48),
    mid: Color::rgb(34, 48, 98),
    bottom: Color::rgb(82, 98, 152),
    ink: Color::rgb(232, 240, 255),
    glass_boost: 52,
    glow: Color::rgba(170, 196, 255, 90),
    core: Color::rgba(238, 242, 255, 255),
    sun: (80, 24),
    halo: 190,
    cloud: Color::rgba(150, 168, 216, 70),
    ground: 26,
    clear: 255,
};

impl Sky {
    pub const ALL: [Sky; 4] = [Sky::Morning, Sky::Day, Sky::Evening, Sky::Night];

    pub fn at_hour(hour: u32) -> Self {
        match hour {
            6..=9 => Sky::Morning,
            10..=16 => Sky::Day,
            17..=20 => Sky::Evening,
            _ => Sky::Night,
        }
    }

    pub fn palette(self) -> &'static Palette {
        match self {
            Sky::Morning => &MORNING,
            Sky::Day => &DAY,
            Sky::Evening => &EVENING,
            Sky::Night => &NIGHT,
        }
    }

    fn daylight(self) -> Color {
        match self {
            Sky::Morning => Color::rgb(250, 232, 232),
            Sky::Day => Color::rgb(255, 255, 255),
            Sky::Evening => Color::rgb(170, 138, 162),
            Sky::Night => Color::rgb(70, 86, 134),
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub struct Backdrop {
    pub sky: Sky,
    pub weather: Weather,
}

impl Backdrop {
    fn overcast(self) -> Option<&'static Overcast> {
        match self.weather {
            Weather::Sun => None,
            Weather::Rain => Some(&RAINY),
            Weather::Snow => Some(&SNOWY),
            Weather::Storm => Some(&STORMY),
        }
    }

    pub fn palette(self) -> Palette {
        let look = *self.sky.palette();
        let Some(over) = self.overcast() else { return look };
        let daylight = self.sky.daylight();
        let dim = |c: Color| Color::rgba(mul255(c.r, daylight.r), mul255(c.g, daylight.g), mul255(c.b, daylight.b), c.a);
        let pull = |clear: Color, gray: Color| Color::lerp(clear, dim(gray), over.share);
        Palette {
            top: pull(look.top, over.top),
            mid: pull(look.mid, over.mid),
            bottom: pull(look.bottom, over.bottom),
            ink: over.ink.unwrap_or(look.ink),
            glass_boost: look.glass_boost.max(over.glass_boost),
            glow: look.glow.fade(over.clear),
            core: look.core.fade(over.clear),
            cloud: dim(over.cloud),
            ground: mul255(over.ground, daylight.g),
            clear: over.clear,
            ..look
        }
    }

    pub fn draw(self, fb: &mut Framebuffer) {
        let look = self.palette();
        let (w, h) = (fb.width() as i32, fb.height() as i32);
        shapes::vertical_gradient(fb, look.top, look.mid, look.bottom);
        if self.sky == Sky::Night {
            stars(fb, w, h, look.clear);
        }

        let (sun_x, sun_y) = (w * look.sun.0 / 100, h * look.sun.1 / 100);
        shapes::soft_glow(fb, sun_x, sun_y, look.halo * HALO_REACH / 10, look.glow);
        if self.sky == Sky::Night {
            moon(fb, sun_x, sun_y, look.core);
        } else {
            shapes::soft_glow(fb, sun_x, sun_y, SUN_REACH, look.core);
            shapes::soft_glow(fb, sun_x, sun_y, SUN_REACH / 2, look.core);
        }

        let clouds = [
            (w / 8, h * 3 / 16, 18),
            (w * 21 / 32, h * 9 / 32, 14),
            (w * 2 / 5, h / 7, 20),
            (w * 11 / 12, h * 8 / 15, 12),
            (w / 14, h * 5 / 8, 16),
        ];
        for (x, y, scale) in clouds {
            shapes::cloud(fb, x, y, scale, look.cloud);
        }
        if self.weather != Weather::Sun {
            cloud_bank(fb, w, &FAR_PUFFS, look.cloud.fade(FAR_BANK));
            cloud_bank(fb, w, &NEAR_PUFFS, look.cloud);
        }

        let floor = h - FLOOR_FROM_BOTTOM;
        shapes::fill_rect(fb, 0, floor, w, h - floor, Color::WHITE.with_alpha(look.ground));
        shapes::fill_rect(fb, 0, floor, w, 1, Color::WHITE.with_alpha(look.ground.saturating_mul(2)));
    }
}

fn cloud_bank(fb: &mut Framebuffer, w: i32, puffs: &[(i32, i32, i32)], color: Color) {
    const FINE: i32 = 16;
    let clip = fb.clip();
    if puffs.iter().all(|(_, y, r)| y + r < clip.y0) {
        return;
    }
    for x in clip.x0..clip.x1 {
        let edge = puffs
            .iter()
            .map(|(share, y, r)| {
                let dx = x - w * share / 100;
                y * FINE + ((r * r - dx * dx).max(0) * FINE * FINE).isqrt()
            })
            .max()
            .unwrap_or(0);
        for y in clip.y0..clip.y1.min(edge / FINE + 1) {
            let cover = (edge - y * FINE).clamp(0, FINE);
            fb.blend_pixel(x as usize, y as usize, color.fade((cover * 255 / FINE) as u8));
        }
    }
}

fn stars(fb: &mut Framebuffer, w: i32, h: i32, clear: u8) {
    let mut seed = 0x9E37_79B9u32;
    let mut roll = |below: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % below as u32) as i32
    };
    for i in 0..STARS {
        let (x, y) = (roll(w), roll(h - FLOOR_FROM_BOTTOM));
        let alpha = mul255((60 + roll(170)) as u8, clear);
        let light = Color::rgb(226, 234, 255).with_alpha(alpha);
        if i % 9 == 0 {
            shapes::radial_glow(fb, x, y, 7, light.with_alpha(alpha / 2), 0);
            shapes::fill_circle(fb, x, y, 2, light);
        } else {
            shapes::fill_rect(fb, x, y, 1 + (i % 4 == 0) as i32, 1 + (i % 4 == 0) as i32, light);
        }
    }
}

fn moon(fb: &mut Framebuffer, x: i32, y: i32, light: Color) {
    shapes::soft_glow(fb, x, y, MOON_RADIUS * 3, light.with_alpha(130));
    shapes::fill_circle(fb, x, y, MOON_RADIUS, light);
    for (dx, dy, r) in [(-14, -10, 9), (12, 6, 12), (-6, 18, 6), (16, -18, 5)] {
        shapes::fill_circle(fb, x + dx, y + dy, r, Color::rgba(176, 190, 228, mul255(120, light.a)));
    }
}

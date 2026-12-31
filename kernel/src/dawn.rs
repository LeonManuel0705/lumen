use crate::anim::{easing, Spring};
use crate::display::{self, Iris};
use crate::gfx::{shapes, Canvas, Color, Rect};

const BLACK_SECONDS: f32 = 0.15;
const EMBER: Color = Color::rgb(255, 176, 84);
const LIGHT: Color = Color::rgb(255, 240, 214);
const SMALLEST_GLOW: f32 = 34.0;
const WIDEST_GLOW: f32 = 270.0;
const GLOW_ALPHA: f32 = 190.0;
const BREATH_SECONDS: f32 = 0.9;
const BREATH_DEPTH: f32 = 0.07;
const GLOW_GONE_AT: f32 = 0.35;
const TEXT_ROOM: f32 = 0.15;
const RIM: [(i32, i32, f32); 3] = [(7, 12, 46.0), (2, 7, 110.0), (0, 3, 235.0)];

pub struct Dawn {
    age: f32,
    warmth: Spring,
    iris: Option<Iris>,
    shown: Rect,
}

impl Dawn {
    pub fn new() -> Self {
        Self { age: 0.0, warmth: Spring::new(0.0, 60.0, 12.0), iris: None, shown: Rect::EMPTY }
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        if self.age > BLACK_SECONDS {
            self.warmth.set_target(0.25 + 0.75 * display::baked_share());
        }
        self.warmth.step(dt);
    }

    pub fn follow_iris(&mut self) {
        self.iris = display::iris();
    }

    pub fn is_opening(&self) -> bool {
        self.iris.is_some()
    }

    pub fn has_room(&self) -> bool {
        self.opened() > TEXT_ROOM
    }

    pub fn spark_size(&self) -> f32 {
        (self.warmth.current * 2.2).clamp(0.0, 1.0)
    }

    fn opened(&self) -> f32 {
        self.iris.map_or(0.0, |iris| iris.radius as f32 / iris.reach as f32)
    }

    fn glow(&self) -> (i32, u8) {
        let breath = 1.0 + BREATH_DEPTH * easing::wave(self.age / BREATH_SECONDS);
        let warmth = self.warmth.current.max(0.0);
        let left = (1.0 - self.opened() / GLOW_GONE_AT).max(0.0);
        let radius = (SMALLEST_GLOW + (WIDEST_GLOW - SMALLEST_GLOW) * warmth) * breath;
        (radius as i32, (GLOW_ALPHA * warmth.min(1.0) * left) as u8)
    }

    pub fn take_damage(&mut self, at: (i32, i32)) -> Rect {
        let (radius, _) = self.glow();
        let now = Rect::from_size(at.0 - radius, at.1 - radius, radius * 2 + 1, radius * 2 + 1);
        core::mem::replace(&mut self.shown, now).union(&now)
    }

    pub fn draw<C: Canvas>(&self, canvas: &mut C, at: (i32, i32)) {
        let (radius, alpha) = self.glow();
        if alpha > 0 {
            shapes::soft_glow(canvas, at.0, at.1, radius, EMBER.with_alpha(alpha));
            shapes::soft_glow(canvas, at.0, at.1, radius / 2, LIGHT.with_alpha(alpha));
        }
        let Some(iris) = self.iris else { return };
        let strength = (1.0 - self.opened() * 0.7).clamp(0.0, 1.0);
        for (offset, thickness, alpha) in RIM {
            let color = if offset == 0 { LIGHT } else { EMBER };
            let (x, y) = iris.center;
            shapes::stroke_circle(canvas, x, y, iris.radius + offset, thickness, color.with_alpha((alpha * strength) as u8));
        }
    }
}

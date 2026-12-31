use crate::anim::{easing, Spring};
use crate::theme;

pub const SPACES: usize = 3;

const GAP: f32 = 90.0;
const STIFFNESS: f32 = 150.0;
const FIRM: f32 = 25.0;
const LOOSE: f32 = 14.0;
const REST_DISTANCE: f32 = 0.4;
const REST_SPEED: f32 = 10.0;

pub struct Spaces {
    current: usize,
    span: f32,
    view: Spring,
}

impl Spaces {
    pub fn new(screen_width: f32) -> Self {
        Self { current: 0, span: screen_width + GAP, view: Spring::new(0.0, STIFFNESS, FIRM) }
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn go_to(&mut self, space: usize) {
        self.current = space;
        self.view.set_target(space as f32 * self.span);
    }

    pub fn appear_at(&mut self, space: usize) {
        self.go_to(space);
        self.view.current = self.view.target;
        self.view.rest();
    }

    pub fn step(&mut self, dt: f32) {
        if self.is_resting() {
            return;
        }
        self.view.damping = easing::lerp(FIRM, LOOSE, theme::bounce());
        self.view.step(dt);
        let gap = (self.view.current - self.view.target).abs();
        if gap < REST_DISTANCE && self.view.velocity.abs() < REST_SPEED {
            self.view.rest();
        }
    }

    pub fn is_resting(&self) -> bool {
        self.view.is_resting()
    }

    pub fn offset_of(&self, space: usize) -> f32 {
        space as f32 * self.span - self.view.current
    }

    pub fn position(&self) -> f32 {
        self.view.current / self.span
    }

    pub fn haste(&self) -> f32 {
        self.view.velocity.abs() / self.span
    }
}

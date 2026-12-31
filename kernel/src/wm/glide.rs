use crate::anim::{easing, Spring};
use crate::theme;

const STIFFNESS: f32 = 210.0;
const FIRM: f32 = 30.0;
const LOOSE: f32 = 9.0;
const REST_DISTANCE: f32 = 0.35;
const REST_SPEED: f32 = 8.0;

pub struct Glide {
    axes: [Spring; 4],
    hold: f32,
    resting: bool,
}

impl Glide {
    pub const fn new() -> Self {
        const AXIS: Spring = Spring::new(0.0, STIFFNESS, FIRM);
        Self { axes: [AXIS; 4], hold: 0.0, resting: true }
    }

    pub fn is_resting(&self) -> bool {
        self.resting
    }

    pub fn offset(&self) -> [f32; 4] {
        [self.axes[0].current, self.axes[1].current, self.axes[2].current, self.axes[3].current]
    }

    pub fn shift(&mut self, by: [f32; 4]) {
        for (axis, d) in self.axes.iter_mut().zip(by) {
            axis.current += d;
            if d != 0.0 {
                self.resting = false;
            }
        }
    }

    pub fn throw(&mut self, (vx, vy): (f32, f32)) {
        self.axes[0].velocity = vx;
        self.axes[1].velocity = vy;
        self.resting = false;
    }

    pub fn hold_for(&mut self, seconds: f32) {
        if !self.resting {
            self.hold = seconds;
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.resting {
            return;
        }
        if self.hold > 0.0 {
            self.hold -= dt;
            return;
        }
        let damping = easing::lerp(FIRM, LOOSE, theme::bounce());
        let mut settled = true;
        for axis in self.axes.iter_mut() {
            axis.damping = damping;
            axis.step(dt);
            settled &= axis.current.abs() < REST_DISTANCE && axis.velocity.abs() < REST_SPEED;
        }
        if settled {
            for axis in self.axes.iter_mut() {
                axis.rest();
            }
            self.resting = true;
        }
    }
}

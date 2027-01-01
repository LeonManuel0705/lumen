pub mod ball;
pub mod clock;
pub mod colours;
pub mod notes;
pub mod settings;
pub mod sketch;
pub mod tones;
pub mod weather;

use alloc::boxed::Box;

use crate::gfx::{Rect, Surface};
use crate::input::KeyBatch;
use crate::pack::{Packer, Unpacker};

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum AppKind {
    Ball,
    Clock,
    Colours,
    Sketch,
    Settings,
    Weather,
    Tones,
    Notes,
}

pub struct AppInput<'a> {
    pub cursor: (f32, f32),
    pub clicked: bool,
    pub held: bool,
    pub hovering: bool,
    pub focused: bool,
    pub wheel: i32,
    pub keys: &'a KeyBatch,
}

impl AppInput<'_> {
    pub const IDLE: AppInput<'static> = AppInput {
        cursor: (0.0, 0.0),
        clicked: false,
        held: false,
        hovering: false,
        focused: false,
        wheel: 0,
        keys: &KeyBatch::EMPTY,
    };
}

pub trait App {
    fn title(&self) -> &'static str;
    fn update(&mut self, dt: f32, input: &AppInput<'_>);

    fn takes_text(&self) -> bool {
        false
    }

    fn painted(&mut self) -> Option<Rect>;

    fn set_clock(&mut self, _day_seconds: u32) {}
    fn resize(&mut self, _width: usize, _height: usize) {}
    fn draw(&self, surface: &mut Surface);

    fn pack(&self, _into: &mut Packer) {}

    fn unpack(&mut self, _from: &mut Unpacker) -> Option<()> {
        Some(())
    }
}

impl AppKind {
    pub fn slot(self) -> usize {
        match self {
            AppKind::Ball => 0,
            AppKind::Clock => 1,
            AppKind::Colours => 2,
            AppKind::Sketch => 3,
            AppKind::Settings => 4,
            AppKind::Weather => 5,
            AppKind::Tones => 6,
            AppKind::Notes => 7,
        }
    }

    pub fn content_size(self) -> (usize, usize) {
        match self {
            AppKind::Ball => (460, 300),
            AppKind::Clock => (300, 130),
            AppKind::Colours => (404, 256),
            AppKind::Sketch => (540, 330),
            AppKind::Settings => (420, 312),
            AppKind::Weather => (430, 280),
            AppKind::Tones => (440, 284),
            AppKind::Notes => (400, 320),
        }
    }

    pub fn min_content_size(self) -> (usize, usize) {
        match self {
            AppKind::Ball => (280, 200),
            AppKind::Clock => (240, 110),
            AppKind::Colours => (300, 216),
            AppKind::Sketch => (310, 200),
            AppKind::Settings => (370, 262),
            AppKind::Weather => (300, 200),
            AppKind::Tones => (300, 210),
            AppKind::Notes => (240, 150),
        }
    }

    pub fn spawn(self, width: usize, height: usize) -> Box<dyn App> {
        match self {
            AppKind::Ball => Box::new(ball::BallApp::new(width, height)),
            AppKind::Clock => Box::new(clock::ClockApp::new(width, height)),
            AppKind::Colours => Box::new(colours::ColoursApp::new(width, height)),
            AppKind::Sketch => Box::new(sketch::SketchApp::new(width, height)),
            AppKind::Settings => Box::new(settings::SettingsApp::new(width, height)),
            AppKind::Weather => Box::new(weather::WeatherApp::new(width, height)),
            AppKind::Tones => Box::new(tones::TonesApp::new(width, height)),
            AppKind::Notes => Box::new(notes::NotesApp::new(width, height)),
        }
    }
}

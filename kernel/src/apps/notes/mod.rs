mod letters;
mod page;

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use crate::anim::{easing, Spring};
use crate::controls;
use crate::gfx::{font_data, shapes, text, Canvas, Color, Rect, Surface};
use crate::input::{Key, KeyEvent};
use crate::pack::{Packer, Unpacker};
use crate::{sound, theme, widgets};

use super::{App, AppInput};
use letters::{Letters, Place, BASELINE, LINE};
use page::{Edit, Page, Spot, DONE};

const PAPER: Color = Color::rgba(255, 255, 255, 160);
const RULE: Color = Color::rgba(20, 50, 90, 18);
const PAPER_INSET: i32 = 4;
const PAPER_CORNER: i32 = 12;
const MARGIN: i32 = 20;
const TOP: i32 = 12;
const BOTTOM: i32 = 14;
const RULE_DROP: i32 = 7;
const MARK_ADVANCE: i32 = 21;
const ITEM_INDENT: i32 = 26;
const HINT: &str = "Schreib einfach los";
const DOUBLE_CLICK_SECONDS: f32 = 0.36;
const CARET_HEIGHT: f32 = 21.0;
const CARET_WIDTH: f32 = 2.6;
const CALM_SECONDS: f32 = 0.5;
const BREATH_SECONDS: f32 = 1.1;
const BREATHS: f32 = 3.0;
const WHEEL_LINES: i32 = 2;
const SCROLL_REST: f32 = 0.3;
const THUMB_WIDTH: i32 = 4;
const SMALLEST_THUMB: i32 = 24;
const NOTES: i32 = 5;
const LOWEST_NOTE: i32 = 10;

#[derive(Copy, Clone, PartialEq, Eq)]
struct CaretLook {
    bounds: Rect,
    alpha: u8,
}

pub struct NotesApp {
    width: i32,
    height: i32,
    page: Page,
    letters: Letters,
    spots: Vec<Spot>,
    scroll: Spring,
    caret: (Spring, Spring),
    presence: Spring,
    hint: Spring,
    thumb: Spring,
    look: CaretLook,
    calm: f32,
    wished_x: Option<i32>,
    selecting: bool,
    enter_is_held: bool,
    last_click: (usize, f32),
    selected: Range<usize>,
    accent: Color,
    dirty: Rect,
}

fn can_show(letter: char) -> bool {
    matches!(letter, '\n' | DONE) || font_data::FONT_UI.glyph(letter).is_some_and(|glyph| glyph.advance > 0)
}

impl NotesApp {
    pub fn new(width: usize, height: usize) -> Self {
        let mut app = Self {
            width: width as i32,
            height: height as i32,
            page: Page::default(),
            letters: Letters::default(),
            spots: Vec::new(),
            scroll: Spring::new(0.0, 210.0, 27.0),
            caret: (Spring::new(0.0, 900.0, 46.0), Spring::new(BASELINE as f32, 900.0, 46.0)),
            presence: Spring::new(0.0, 260.0, 26.0),
            hint: Spring::new(1.0, 160.0, 22.0),
            thumb: Spring::new(0.0, 60.0, 16.0),
            look: CaretLook { bounds: Rect::EMPTY, alpha: 0 },
            calm: 0.0,
            wished_x: None,
            selecting: false,
            enter_is_held: false,
            last_click: (0, DOUBLE_CLICK_SECONDS),
            selected: 0..0,
            accent: theme::accent(),
            dirty: Rect::EMPTY,
        };
        app.lay_out();
        app
    }

    fn paper(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height).expand(-PAPER_INSET)
    }

    fn view_height(&self) -> i32 {
        self.height - TOP - BOTTOM
    }

    fn page_height(&self) -> i32 {
        self.spots.last().map_or(1, |spot| spot.line as i32 + 1) * LINE
    }

    fn deepest(&self) -> f32 {
        (self.page_height() - self.view_height()).max(0) as f32
    }

    fn origin(&self) -> (i32, i32) {
        (MARGIN, TOP - (self.scroll.current + 0.5) as i32)
    }

    fn on_screen(&self, area: Rect) -> Rect {
        let (x, y) = self.origin();
        area.translate(x, y).intersect(&self.paper())
    }

    fn touch(&mut self, area: Rect) {
        self.dirty = self.dirty.union(&area);
    }

    fn lines_in_view(&self) -> Range<usize> {
        let first = ((self.scroll.current.min(self.scroll.target) as i32 - TOP) / LINE - 1).max(0);
        let last = (self.scroll.current.max(self.scroll.target) as i32 + self.height) / LINE + 2;
        first as usize..last.max(1) as usize
    }

    fn on_lines(&self, lines: &Range<usize>) -> Range<usize> {
        let first = self.spots.partition_point(|spot| spot.line < lines.start);
        let last = self.spots.partition_point(|spot| spot.line < lines.end);
        first..last.min(self.page.letters().len())
    }

    fn is_mark(&self, at: usize) -> bool {
        let letters = self.page.letters();
        letters.get(at) == Some(&DONE) || (at == 0 || letters[at - 1] == '\n') && self.page.is_item(at)
    }

    fn advance(&self, at: usize) -> i32 {
        if self.is_mark(at) {
            return MARK_ADVANCE;
        }
        font_data::FONT_UI.glyph(self.page.letters()[at]).map_or(0, |glyph| glyph.advance as i32)
    }

    fn line_width(&self) -> i32 {
        self.width - MARGIN * 2
    }

    fn measure(&mut self) {
        self.spots = self.page.lay_out(self.line_width(), ITEM_INDENT, |at| self.advance(at));
        self.scroll.set_target(self.scroll.target.clamp(0.0, self.deepest()));
    }

    fn lay_out(&mut self) {
        self.measure();
        self.settle_letters();
    }

    fn settle_letters(&mut self) {
        let in_view = self.lines_in_view();
        let (mut start, mut done) = (0, false);
        let mut places = Vec::with_capacity(self.page.letters().len());
        for (at, letter) in self.page.letters().iter().enumerate() {
            if at == 0 || self.page.letters()[at - 1] == '\n' {
                (start, done) = (at, *letter == DONE && self.page.is_item(at));
            }
            places.push(Place {
                spot: self.spots[at],
                advance: self.advance(at),
                mark: self.is_mark(at),
                done: done && *letter != '\n' && at > start + 1,
                from_mark: at - start,
            });
        }
        let left_behind = self.letters.place(places.into_iter(), &in_view);
        self.touch(self.on_screen(left_behind));
        self.aim_caret();
        self.hint.set_target(if self.page.letters().is_empty() { 1.0 } else { 0.0 });
    }

    fn aim_caret(&mut self) {
        let spot = self.spots[self.page.caret()];
        self.caret.0.set_target(spot.x.min(self.line_width()) as f32);
        self.caret.1.set_target((spot.line as i32 * LINE + BASELINE) as f32);
    }

    fn show_caret(&mut self) {
        let top = self.spots[self.page.caret()].line as i32 * LINE;
        let lowest = (top + LINE - self.view_height()) as f32;
        let wanted = self.scroll.target.min(top as f32).max(lowest);
        self.scroll.set_target(wanted.clamp(0.0, self.deepest()));
    }

    fn after_moving(&mut self) {
        self.calm = 0.0;
        self.aim_caret();
        self.show_caret();
    }

    fn show_edit(&mut self, edit: Edit) {
        let gone = self.letters.apply(edit, self.page.letters());
        self.touch(self.on_screen(gone));
        self.lay_out();
    }

    fn after_edit(&mut self, edit: Option<Edit>) -> bool {
        let Some(edit) = edit else { return false };
        self.show_edit(edit);
        self.wished_x = None;
        self.after_moving();
        true
    }

    fn nearest(&self, line: usize, x: i32) -> usize {
        let first = self.spots.partition_point(|spot| spot.line < line);
        let last = self.spots.partition_point(|spot| spot.line <= line);
        (first..last).min_by_key(|at| (self.spots[*at].x - x).abs()).unwrap_or(self.page.letters().len())
    }

    fn spot_under(&self, (px, py): (f32, f32)) -> usize {
        let (ox, oy) = self.origin();
        let last_line = self.spots.last().map_or(0, |spot| spot.line);
        let line = ((py as i32 - oy).max(0) / LINE) as usize;
        self.nearest(line.min(last_line), px as i32 - ox)
    }

    fn mark_under(&self, (px, py): (f32, f32)) -> Option<usize> {
        let (ox, oy) = self.origin();
        let (x, y) = (px as i32 - ox, py as i32 - oy);
        let line = usize::try_from(y / LINE).ok().filter(|_| y >= 0)?;
        let at = self.spots.partition_point(|spot| spot.line < line);
        let is_there = self.spots.get(at).is_some_and(|spot| spot.line == line) && at < self.page.letters().len();
        (is_there && self.is_mark(at) && (-6..MARK_ADVANCE).contains(&x)).then_some(at)
    }

    fn move_caret(&mut self, to: usize, extend: bool) {
        self.page.move_to(to, extend);
        self.wished_x = None;
        self.after_moving();
    }

    fn step_line(&mut self, down: bool, extend: bool) {
        let spot = self.spots[self.page.caret()];
        let x = self.wished_x.unwrap_or(spot.x);
        let last_line = self.spots.last().map_or(0, |spot| spot.line);
        let to = match (down, spot.line) {
            (false, 0) => 0,
            (true, line) if line == last_line => self.page.letters().len(),
            (true, line) => self.nearest(line + 1, x),
            (false, line) => self.nearest(line - 1, x),
        };
        self.move_caret(to, extend);
        self.wished_x = Some(x);
    }

    fn step_letter(&mut self, back: bool, extend: bool) {
        let chosen = self.page.selection();
        let to = match (extend || chosen.is_empty(), back) {
            (false, true) => chosen.start,
            (false, false) => chosen.end,
            (true, true) => self.page.before_caret(),
            (true, false) => self.page.caret() + 1,
        };
        self.move_caret(to, extend);
    }

    fn toggle(&mut self, at: usize) {
        if let Some(edit) = self.page.toggle(at) {
            self.show_edit(edit);
        }
        if self.page.letters()[at] == DONE {
            sound::sweep(8, 13);
        } else {
            sound::sweep(12, 8);
        }
    }

    fn tick_off(&mut self, item: usize) {
        if !self.enter_is_held {
            self.toggle(item);
            self.after_moving();
        }
    }

    fn write(&mut self, letter: char) {
        let edit = self.page.type_letter(letter);
        if self.after_edit(edit) {
            self.letters.hop_beside(self.page.caret() - 1);
            let note = if letter == ' ' { LOWEST_NOTE - 2 } else { LOWEST_NOTE + letter as i32 % NOTES };
            sound::drip(note, 0.8);
        }
    }

    fn handle_key(&mut self, event: &KeyEvent) {
        let (shift, ctrl) = (event.mods.shift, event.mods.ctrl);
        let edit = match event.key {
            Key::Char('a') if ctrl => {
                self.page.select_all();
                self.after_moving();
                return;
            }
            Key::Char('c') if ctrl => {
                self.page.copy();
                return;
            }
            Key::Char('x') if ctrl => self.page.cut(),
            Key::Char('v') if ctrl => self.page.paste(),
            Key::Char('z') if ctrl && shift => self.page.redo(),
            Key::Char('z') if ctrl => self.page.undo(),
            Key::Char('y') if ctrl => self.page.redo(),
            Key::Enter => match self.page.current_item().filter(|_| ctrl) {
                Some(item) => return self.tick_off(item),
                None => self.page.break_line(),
            },
            Key::Backspace => self.page.erase_back(ctrl || event.mods.alt),
            Key::Delete => self.page.erase_forward(),
            Key::Left => return self.step_letter(true, shift),
            Key::Right => return self.step_letter(false, shift),
            Key::Up => return self.step_line(false, shift),
            Key::Down => return self.step_line(true, shift),
            Key::Home => return self.move_caret(self.edge_of_line(false), shift),
            Key::End => return self.move_caret(self.edge_of_line(true), shift),
            _ => {
                if let Some(letter) = event.text.filter(|letter| can_show(*letter)) {
                    self.write(letter);
                }
                return;
            }
        };
        let grew = edit.is_some_and(|edit| edit.inserted > edit.removed);
        if self.after_edit(edit) {
            sound::drip(if grew { LOWEST_NOTE + NOTES } else { LOWEST_NOTE - 4 }, 1.0);
        }
    }

    fn edge_of_line(&self, right: bool) -> usize {
        let line = self.spots[self.page.caret()].line;
        let first = self.spots.partition_point(|spot| spot.line < line);
        let last = self.spots.partition_point(|spot| spot.line <= line);
        if right { last - 1 } else { first }
    }

    fn handle_pointer(&mut self, input: &AppInput<'_>) {
        if input.clicked {
            if let Some(mark) = self.mark_under(input.cursor) {
                self.toggle(mark);
                return;
            }
            let at = self.spot_under(input.cursor);
            if self.last_click.0 == at && self.last_click.1 < DOUBLE_CLICK_SECONDS {
                self.page.select_word(at);
                self.after_moving();
            } else {
                self.move_caret(at, false);
                self.selecting = true;
            }
            self.last_click = (at, 0.0);
        } else if self.selecting && input.held {
            let at = self.spot_under(input.cursor);
            if at != self.page.caret() {
                self.move_caret(at, true);
            }
        }
        self.selecting &= input.held;
        if input.wheel != 0 {
            let by = (input.wheel * WHEEL_LINES * LINE) as f32;
            self.scroll.set_target((self.scroll.target - by).clamp(0.0, self.deepest()));
            self.lay_out();
        }
    }

    fn animate(&mut self, dt: f32, input: &AppInput<'_>) {
        self.presence.set_target(if input.focused { 1.0 } else { 0.0 });
        controls::advance(&mut self.presence, dt);
        let mut everything = controls::advance(&mut self.hint, dt);
        if !self.scroll.is_resting() {
            self.scroll.step(dt);
            if self.scroll.is_settled(SCROLL_REST) {
                self.scroll.rest();
            }
            self.thumb.current = 1.0;
            everything = true;
        }
        everything |= controls::advance(&mut self.thumb, dt);
        let selected = Some(self.page.selection()).filter(|range| !range.is_empty()).unwrap_or(0..0);
        if self.selected != selected {
            self.selected = selected;
            everything = true;
        }
        if self.accent != theme::accent() {
            self.accent = theme::accent();
            everything = true;
        }
        if everything {
            self.touch(self.paper());
        }

        let moved = self.letters.step(dt);
        self.touch(self.on_screen(moved));

        for spring in [&mut self.caret.0, &mut self.caret.1] {
            controls::advance(spring, dt);
        }
        self.calm += dt;
        let look = self.caret_look();
        if look != self.look {
            self.touch(self.look.bounds.union(&look.bounds));
            self.look = look;
        }
    }

    fn caret_look(&self) -> CaretLook {
        let (x, y) = (&self.caret.0, &self.caret.1);
        let w = CARET_WIDTH + (x.velocity.abs() / 60.0).min(9.0);
        let h = CARET_HEIGHT - (x.velocity.abs() / 160.0).min(5.0) + (y.velocity.abs() / 50.0).min(12.0);
        let h = h * self.presence.current.clamp(0.0, 1.2);
        let breath = (self.calm - CALM_SECONDS) / BREATH_SECONDS;
        let glow = if (0.0..BREATHS).contains(&breath) { 0.62 - 0.38 * easing::wave(breath) } else { 1.0 };
        let (ox, oy) = self.origin();
        let center = (x.current + ox as f32 - 0.5, y.current + oy as f32 - 6.5);
        let left = (center.0 - w * 0.5) as i32;
        let top = (center.1 - h * 0.5) as i32;
        CaretLook {
            bounds: Rect::from_size(left, top, (w + 0.5) as i32, (h + 0.5) as i32).intersect(&self.paper()),
            alpha: (glow * self.presence.current.clamp(0.0, 1.0) * 230.0) as u8,
        }
    }

    fn draw_selection(&self, surface: &mut Surface, shown: &Range<usize>) {
        let (ox, oy) = self.origin();
        let chosen = self.selected.start.max(shown.start)..self.selected.end.min(shown.end);
        let mut at = chosen.start;
        while at < chosen.end {
            let Spot { x, line } = self.spots[at];
            let end = self.spots.partition_point(|spot| spot.line <= line).min(chosen.end);
            let last = end - 1;
            let width = self.spots[last].x + self.advance(last).max(6) - x;
            let top = oy + line as i32 * LINE;
            shapes::fill_rounded_rect(surface, ox + x - 2, top + 2, width + 4, LINE - 4, 6, self.accent.with_alpha(170));
            at = end;
        }
    }

    fn draw_thumb(&self, surface: &mut Surface) {
        let (view, whole) = (self.view_height(), self.page_height());
        let alpha = (self.thumb.current.clamp(0.0, 1.0) * 90.0) as u8;
        if whole <= view || alpha == 0 {
            return;
        }
        let height = (view * view / whole).max(SMALLEST_THUMB);
        let along = (self.scroll.current / self.deepest()).clamp(0.0, 1.0);
        let top = TOP + (along * (view - height) as f32) as i32;
        let left = self.width - PAPER_INSET - THUMB_WIDTH - 4;
        shapes::fill_rounded_rect(surface, left, top, THUMB_WIDTH, height, THUMB_WIDTH / 2, Color::LUMEN_INK.with_alpha(alpha));
    }
}

impl App for NotesApp {
    fn title(&self) -> &'static str {
        "Notiz"
    }

    fn takes_text(&self) -> bool {
        true
    }

    fn pack(&self, into: &mut Packer) {
        into.word(self.page.caret() as u32);
        into.parcel(self.page.letters().iter().collect::<String>().as_bytes());
    }

    fn unpack(&mut self, from: &mut Unpacker) -> Option<()> {
        let caret = from.word()? as usize;
        let written = core::str::from_utf8(from.parcel()?).ok()?;
        self.page.fill(written.chars().filter(|letter| can_show(*letter)), caret);
        self.letters = Letters::default();
        self.letters.apply(Edit { at: 0, removed: 0, inserted: self.page.letters().len() }, self.page.letters());
        self.measure();
        self.show_caret();
        self.scroll.rest();
        self.letters.rain(self.on_lines(&self.lines_in_view()));
        self.settle_letters();
        self.caret.0.rest();
        self.caret.1.rest();
        self.hint.rest();
        Some(())
    }

    fn painted(&mut self) -> Option<Rect> {
        let dirty = core::mem::replace(&mut self.dirty, Rect::EMPTY);
        (!dirty.is_empty()).then_some(dirty)
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width as i32;
        self.height = height as i32;
        self.lay_out();
        self.show_caret();
        self.touch(Rect::new(0, 0, self.width, self.height));
    }

    fn update(&mut self, dt: f32, input: &AppInput<'_>) {
        self.last_click.1 += dt / theme::tempo();
        self.handle_pointer(input);
        self.enter_is_held &= input.focused;
        for event in input.keys.iter() {
            if event.pressed {
                self.handle_key(event);
            }
            if event.key == Key::Enter {
                self.enter_is_held = event.pressed;
            }
        }
        self.animate(dt, input);
    }

    fn draw(&self, surface: &mut Surface) {
        let paper = self.paper();
        let (w, h) = (paper.x1 - paper.x0, paper.y1 - paper.y0);
        shapes::fill_rounded_rect(surface, paper.x0, paper.y0, w, h, PAPER_CORNER, PAPER);

        let clip = surface.clip();
        surface.set_clip(clip.intersect(&paper));
        let (ox, oy) = self.origin();
        let lines = self.lines_in_view();
        for line in lines.clone() {
            shapes::fill_rect(surface, ox - 6, oy + line as i32 * LINE + BASELINE + RULE_DROP, self.width - ox * 2 + 12, 1, RULE);
        }
        let shown = self.on_lines(&lines);
        self.draw_selection(surface, &shown);
        self.letters.draw(surface, shown, (ox, oy));

        let hint = (self.hint.current.clamp(0.0, 1.0) * 110.0) as u8;
        if hint > 0 {
            let center = ox + text::measure(&font_data::FONT_UI, HINT) / 2 + 4;
            widgets::text_tinted(surface, &font_data::FONT_UI, HINT, center, oy + BASELINE, Color::LUMEN_INK.with_alpha(hint));
        }
        let CaretLook { bounds, alpha } = self.look;
        if alpha > 0 && !bounds.is_empty() {
            let (w, h) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
            shapes::fill_rounded_rect(surface, bounds.x0, bounds.y0, w, h, w.min(h) / 2, Color::LUMEN_INK.with_alpha(alpha));
        }
        self.draw_thumb(surface);
        surface.set_clip(clip);
    }
}

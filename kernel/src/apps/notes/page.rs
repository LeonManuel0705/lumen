use alloc::vec::Vec;
use core::ops::Range;

pub const OPEN: char = '-';
pub const DONE: char = '✓';
pub const MOST_LETTERS: usize = 6_000;

const MARK_LENGTH: usize = 2;
const MOST_CHANGES: usize = 300;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Edit {
    pub at: usize,
    pub removed: usize,
    pub inserted: usize,
}

#[derive(Clone)]
struct Change {
    at: usize,
    removed: Vec<char>,
    inserted: Vec<char>,
    caret: usize,
    anchor: usize,
    caret_after: usize,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Spot {
    pub x: i32,
    pub line: usize,
}

#[derive(Default)]
pub struct Page {
    letters: Vec<char>,
    caret: usize,
    anchor: usize,
    past: Vec<Change>,
    future: Vec<Change>,
    clip: Vec<char>,
    typing: bool,
}

impl Page {
    pub fn letters(&self) -> &[char] {
        &self.letters
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn fill(&mut self, letters: impl Iterator<Item = char>, caret: usize) {
        self.letters = letters.take(MOST_LETTERS).collect();
        self.move_to(caret, false);
    }

    fn beside_mark(&self, at: usize) -> usize {
        let start = self.line_start(at);
        if self.is_item(start) { at.max(start + MARK_LENGTH) } else { at }
    }

    pub fn before_caret(&self) -> usize {
        if !self.after_mark() {
            return self.caret.saturating_sub(1);
        }
        self.line_start(self.caret).checked_sub(1).unwrap_or(self.caret)
    }

    pub fn move_to(&mut self, caret: usize, extend: bool) {
        self.caret = self.beside_mark(caret.min(self.letters.len()));
        if !extend {
            self.anchor = self.caret;
        }
        self.typing = false;
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.letters.len();
        self.typing = false;
    }

    pub fn select_word(&mut self, at: usize) {
        let part_of = |c: &char| c.is_alphanumeric();
        let before = self.letters[..at].iter().rev().take_while(|c| part_of(c)).count();
        let after = self.letters[at..].iter().take_while(|c| part_of(c)).count();
        self.anchor = at - before;
        self.caret = at + after;
        self.typing = false;
    }

    pub fn line_start(&self, at: usize) -> usize {
        self.letters[..at].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1)
    }

    pub fn line_end(&self, at: usize) -> usize {
        self.letters[at..].iter().position(|c| *c == '\n').map_or(self.letters.len(), |i| at + i)
    }

    pub fn is_item(&self, start: usize) -> bool {
        matches!(self.letters.get(start), Some(&OPEN | &DONE)) && self.letters.get(start + 1) == Some(&' ')
    }

    pub fn current_item(&self) -> Option<usize> {
        Some(self.line_start(self.caret)).filter(|start| self.is_item(*start))
    }

    fn after_mark(&self) -> bool {
        self.current_item().is_some_and(|start| self.caret == start + MARK_LENGTH)
    }

    fn apply(&mut self, at: usize, removed: usize, inserted: &[char]) -> Edit {
        self.letters.splice(at..at + removed, inserted.iter().copied());
        Edit { at, removed, inserted: inserted.len() }
    }

    fn replace(&mut self, range: Range<usize>, inserted: &[char]) -> Option<Edit> {
        let room = MOST_LETTERS - (self.letters.len() - range.len());
        let inserted = &inserted[..inserted.len().min(room)];
        if range.is_empty() && inserted.is_empty() {
            return None;
        }
        let change = Change {
            at: range.start,
            removed: self.letters[range.clone()].to_vec(),
            inserted: inserted.to_vec(),
            caret: self.caret,
            anchor: self.anchor,
            caret_after: self.caret,
        };
        self.future.clear();
        match self.past.last_mut() {
            Some(last) if self.typing && change.removed.is_empty() && last.at + last.inserted.len() == change.at => {
                last.inserted.extend_from_slice(inserted);
            }
            _ => self.past.push(change),
        }
        if self.past.len() > MOST_CHANGES {
            self.past.remove(0);
        }
        self.typing = false;
        Some(self.apply(range.start, range.len(), inserted))
    }

    fn land(&mut self, edit: Edit) -> Edit {
        self.move_to(edit.at + edit.inserted, false);
        if let Some(change) = self.past.last_mut() {
            change.caret_after = self.caret;
        }
        edit
    }

    fn write(&mut self, inserted: &[char]) -> Option<Edit> {
        let edit = self.replace(self.selection(), inserted)?;
        Some(self.land(edit))
    }

    pub fn type_letter(&mut self, letter: char) -> Option<Edit> {
        let repeats_mark = matches!(letter, OPEN | ' ') && self.after_mark() && self.line_end(self.caret) == self.caret;
        if repeats_mark && self.selection().is_empty() {
            return None;
        }
        let edit = self.write(&[letter]);
        self.typing = letter != ' ';
        edit
    }

    pub fn break_line(&mut self) -> Option<Edit> {
        let start = self.line_start(self.caret);
        if !self.selection().is_empty() || !self.is_item(start) || self.caret < start + MARK_LENGTH {
            return self.write(&['\n']);
        }
        if self.line_end(self.caret) == start + MARK_LENGTH {
            return self.erase(start..start + MARK_LENGTH);
        }
        self.write(&['\n', OPEN, ' '])
    }

    fn erase(&mut self, range: Range<usize>) -> Option<Edit> {
        let edit = self.replace(range, &[])?;
        Some(self.land(edit))
    }

    pub fn erase_back(&mut self, whole_word: bool) -> Option<Edit> {
        if !self.selection().is_empty() {
            return self.erase(self.selection());
        }
        let line = &self.letters[self.beside_mark(self.line_start(self.caret)).min(self.caret)..self.caret];
        let length = if self.after_mark() {
            MARK_LENGTH
        } else if whole_word && !line.is_empty() {
            let gap = line.iter().rev().take_while(|c| !c.is_alphanumeric()).count();
            gap + line[..line.len() - gap].iter().rev().take_while(|c| c.is_alphanumeric()).count()
        } else {
            self.caret.min(1)
        };
        self.erase(self.caret - length..self.caret)
    }

    pub fn erase_forward(&mut self) -> Option<Edit> {
        if !self.selection().is_empty() {
            return self.erase(self.selection());
        }
        let joins_item = self.letters.get(self.caret) == Some(&'\n') && self.is_item(self.caret + 1);
        let length = if joins_item { 1 + MARK_LENGTH } else { 1 };
        self.erase(self.caret..(self.caret + length).min(self.letters.len()))
    }

    pub fn toggle(&mut self, start: usize) -> Option<Edit> {
        let mark = if self.letters[start] == DONE { OPEN } else { DONE };
        self.replace(start..start + 1, &[mark])
    }

    pub fn copy(&mut self) {
        if !self.selection().is_empty() {
            self.clip = self.letters[self.selection()].to_vec();
        }
    }

    pub fn cut(&mut self) -> Option<Edit> {
        self.copy();
        self.erase(self.selection())
    }

    pub fn paste(&mut self) -> Option<Edit> {
        self.typing = false;
        if self.clip.is_empty() {
            return None;
        }
        let clip = core::mem::take(&mut self.clip);
        let edit = self.write(&clip);
        self.clip = clip;
        edit
    }

    pub fn undo(&mut self) -> Option<Edit> {
        let change = self.past.pop()?;
        let edit = self.apply(change.at, change.inserted.len(), &change.removed);
        self.move_to(change.caret, false);
        self.anchor = change.anchor;
        self.future.push(change);
        Some(edit)
    }

    pub fn redo(&mut self) -> Option<Edit> {
        let change = self.future.pop()?;
        let edit = self.apply(change.at, change.removed.len(), &change.inserted);
        self.move_to(change.caret_after, false);
        self.past.push(change);
        Some(edit)
    }

    pub fn lay_out(&self, width: i32, item_indent: i32, advance: impl Fn(usize) -> i32) -> Vec<Spot> {
        let mut spots: Vec<Spot> = Vec::with_capacity(self.letters.len() + 1);
        let (mut x, mut line, mut indent) = (0, 0, 0);
        let (mut line_first, mut word) = (0, 0);
        for (i, letter) in self.letters.iter().enumerate() {
            if i == 0 || self.letters[i - 1] == '\n' {
                indent = if self.is_item(i) { item_indent } else { 0 };
            }
            let step = advance(i);
            while !matches!(letter, '\n' | ' ') && x + step > width && i > line_first {
                line += 1;
                line_first = if word > line_first { word } else { i };
                let back = spots.get(line_first).map_or(x, |spot| spot.x) - indent;
                for spot in &mut spots[line_first..] {
                    *spot = Spot { x: spot.x - back, line };
                }
                x -= back;
            }
            spots.push(Spot { x, line });
            if *letter == '\n' {
                (x, line, line_first, word) = (0, line + 1, i + 1, i + 1);
            } else {
                x += step;
                if *letter == ' ' {
                    word = i + 1;
                }
            }
        }
        spots.push(Spot { x, line });
        spots
    }
}

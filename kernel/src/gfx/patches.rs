use super::Rect;

const MOST: usize = 16;

pub struct Patches {
    rects: [Rect; MOST],
    len: usize,
}

impl Patches {
    pub fn new(rect: Rect) -> Self {
        let mut rects = [Rect::EMPTY; MOST];
        rects[0] = rect;
        Self { rects, len: !rect.is_empty() as usize }
    }

    pub fn iter(&self) -> core::slice::Iter<'_, Rect> {
        self.rects[..self.len].iter()
    }

    pub fn area(&self) -> i64 {
        self.iter().map(Rect::area).sum()
    }

    pub fn cut(&mut self, hole: &Rect) {
        let mut i = 0;
        while i < self.len {
            let rect = self.rects[i];
            let hole = rect.intersect(hole);
            if hole.is_empty() {
                i += 1;
                continue;
            }
            let around = [
                Rect::new(rect.x0, rect.y0, rect.x1, hole.y0),
                Rect::new(rect.x0, hole.y1, rect.x1, rect.y1),
                Rect::new(rect.x0, hole.y0, hole.x0, hole.y1),
                Rect::new(hole.x1, hole.y0, rect.x1, hole.y1),
            ];
            let left = around.iter().filter(|part| !part.is_empty()).count();
            if self.len - 1 + left > MOST {
                i += 1;
                continue;
            }
            self.len -= 1;
            self.rects[i] = self.rects[self.len];
            for part in around.into_iter().filter(|part| !part.is_empty()) {
                self.rects[self.len] = part;
                self.len += 1;
            }
        }
    }
}

//! Where the pieces of a view go. Columns, rows and grids share out what there is; a width goes down the tree and a height
//! comes back up, so everything is measured once.
use super::node::{Align, Justify, Kind, Node, Tree};
use crate::{rect, Rect};
use std::collections::HashMap;

/// How large a text is, in one line or wrapped.
pub trait Measure {
    fn text(&self, s: &str, size: f32, weight: u16, wrap: Option<f32>) -> (f32, f32);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub node: usize,
    pub r: Rect,
    /// In the part that scrolls, and counted from its beginning.
    pub inside: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub w: f32,
    pub h: f32,
    /// In the order they are painted.
    pub placed: Vec<Placed>,
    /// Where the part that scrolls is seen, and how tall it is.
    pub body: Option<(Rect, f32)>,
}

/// A view of this width, as tall as it needs to be. What does not fit scrolls.
pub fn panel(t: &Tree, m: &dyn Measure, w: f32, most: f32, pad: f32) -> Page {
    let mut l = Lay::new(t, m);
    l.pad = pad;
    l.scroll = t.nodes.iter().position(|n| n.kind == Kind::Scroll);
    let need = l.tall(0, w);
    if need > most && l.scroll.is_none() {
        l.scroll = Some(0);
    }
    l.find_way();
    l.finish(w, need.min(most))
}

/// A view that is as large as what is in it. On an upright bar its row stands, and so do those in it that are too wide.
pub fn island(t: &Tree, m: &dyn Measure, most: f32, across: f32, upright: bool) -> Page {
    let mut l = Lay::new(t, m);
    if upright {
        let wide = |i: usize| i == 0 || Lay::new(t, m).wide(i, f32::MAX) > across;
        l.turned = (0..t.nodes.len()).filter(|i| t.nodes[*i].kind == Kind::Row && wide(*i)).collect();
        let h = l.tall(0, across).min(most);
        l.finish(across, h)
    } else {
        let w = l.wide(0, most);
        l.finish(w, across)
    }
}

/// Between the children, unless it is said.
const GAP: f32 = 8.0;

struct Lay<'a> {
    t: &'a Tree,
    m: &'a dyn Measure,
    /// Around everything, unless the first piece has its own.
    pad: f32,
    /// The rows that stand.
    turned: Vec<usize>,
    /// The one that scrolls, and those it is in.
    scroll: Option<usize>,
    way: Vec<usize>,
    inside: bool,
    widths: HashMap<(usize, u32), f32>,
    heights: HashMap<(usize, u32), f32>,
    out: Page,
}
impl<'a> Lay<'a> {
    fn new(t: &'a Tree, m: &'a dyn Measure) -> Self {
        Lay { t, m, pad: 0.0, turned: vec![], scroll: None, way: vec![], inside: false, widths: HashMap::new(), heights: HashMap::new(), out: Page::default() }
    }
    fn finish(mut self, w: f32, h: f32) -> Page {
        (self.out.w, self.out.h) = (w, h);
        self.place(0, rect(0.0, 0.0, w, h));
        self.out
    }
    fn find_way(&mut self) {
        let Some(mut at) = self.scroll else { return };
        self.way.push(at);
        // Parents come before their children.
        for i in (0..at).rev() {
            if self.t.kids[i].contains(&(at as u32)) {
                self.way.push(i);
                at = i;
            }
        }
    }
    fn node(&self, i: usize) -> &'a Node {
        &self.t.nodes[i]
    }
    fn kids(&self, i: usize) -> impl ExactSizeIterator<Item = usize> + 'a {
        self.t.kids[i].iter().map(|k| *k as usize)
    }
    fn kind(&self, i: usize) -> Kind {
        if self.turned.contains(&i) {
            return Kind::Column;
        }
        self.node(i).kind
    }
    /// Left and right, above and below.
    fn pads(&self, i: usize) -> (f32, f32) {
        let n = self.node(i);
        match n.pad {
            Some(p) => (p, p),
            None if i == 0 && self.pad > 0.0 => (self.pad, self.pad),
            None => match n.kind {
                Kind::Card => (14.0, 14.0),
                Kind::ListRow => (10.0, 0.0),
                _ => (0.0, 0.0),
            },
        }
    }
    fn gaps(&self, i: usize) -> f32 {
        self.node(i).gap.unwrap_or(GAP)
    }
    fn letters(&self, n: &Node, s: &str) -> f32 {
        let (size, weight) = n.font();
        // A hair more, or the last letter would give way to dots.
        self.m.text(s, size, weight, None).0.ceil() + 1.0
    }

    /// How wide it would like to be.
    fn wide(&mut self, i: usize, most: f32) -> f32 {
        let key = (i, most.to_bits());
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        let n = self.node(i);
        let (pad, gap) = (self.pads(i).0 * 2.0, self.gaps(i));
        let room = (most - pad).max(0.0);
        let side = n.size.unwrap_or(0.0);
        let w = n.width.unwrap_or_else(|| match self.kind(i) {
            Kind::Column | Kind::Card | Kind::Scroll => pad + self.kids(i).map(|k| self.wide(k, room)).fold(0.0, f32::max),
            Kind::Row => pad + gap * self.kids(i).len().saturating_sub(1) as f32 + self.kids(i).map(|k| self.wide(k, room)).sum::<f32>(),
            Kind::Grid => {
                let c = n.columns.unwrap_or(2) as f32;
                pad + gap * (c - 1.0) + c * self.kids(i).map(|k| self.wide(k, room)).fold(0.0, f32::max)
            }
            Kind::ListRow => {
                let text = self.letters(n, &n.text).max(self.letters(n, &n.sub));
                let icon = if n.icon.is_some() { 28.0 } else { 0.0 };
                pad + icon + text + self.kids(i).map(|k| gap + self.wide(k, room)).sum::<f32>()
            }
            Kind::Text | Kind::Heading => self.letters(n, &n.text),
            Kind::Button => self.letters(n, &n.text) + 28.0 + if n.icon.is_some() { 22.0 } else { 0.0 },
            Kind::Badge => (self.letters(n, &n.text) + 12.0).max(18.0),
            Kind::Segments => 6.0 + n.items.iter().map(|o| self.m.text(&o.label, 12.5, 600, None).0.ceil() + 27.0).sum::<f32>(),
            Kind::Toggle if !n.text.is_empty() => self.letters(n, &n.text) + 58.0,
            Kind::Toggle => 42.0,
            Kind::Icon => (if side > 0.0 { side } else { 16.0 } * 1.25).round(),
            Kind::IconButton => {
                if side > 0.0 {
                    side
                } else {
                    32.0
                }
            }
            Kind::Image | Kind::Ring => {
                if side > 0.0 {
                    side
                } else {
                    40.0
                }
            }
            Kind::AppIcon => {
                if side > 0.0 {
                    side
                } else {
                    32.0
                }
            }
            Kind::Canvas => 100.0,
            Kind::Window => 240.0,
            Kind::Slider => 160.0,
            Kind::Field | Kind::Empty => 200.0,
            Kind::Progress | Kind::Chart => 120.0,
            Kind::Divider => 1.0,
            Kind::Spacer | Kind::Unknown => 0.0,
        });
        let w = w.min(most);
        self.widths.insert(key, w);
        w
    }

    /// How tall it is when it is this wide.
    fn tall(&mut self, i: usize, w: f32) -> f32 {
        let key = (i, w.to_bits());
        if let Some(h) = self.heights.get(&key) {
            return *h;
        }
        let n = self.node(i);
        let ((px, py), gap) = (self.pads(i), self.gaps(i));
        let (pad, room) = (py * 2.0, (w - px * 2.0).max(0.0));
        let h = n.height.unwrap_or_else(|| match self.kind(i) {
            Kind::Column | Kind::Card | Kind::Scroll => {
                let all: f32 = self
                    .kids(i)
                    .map(|k| {
                        let w = self.across(i, k, room);
                        self.tall(k, w)
                    })
                    .sum();
                pad + gap * self.kids(i).len().saturating_sub(1) as f32 + all
            }
            Kind::Row => {
                let parts = self.share(i, room);
                pad + self.kids(i).zip(parts).map(|(k, w)| self.tall(k, w)).fold(0.0, f32::max)
            }
            Kind::Grid => {
                let rows = self.rows(i, room);
                pad + rows.iter().sum::<f32>() + gap * rows.len().saturating_sub(1) as f32
            }
            Kind::ListRow => {
                let own = if n.sub.is_empty() { 40.0 } else { 50.0 };
                self.kids(i)
                    .map(|k| {
                        let w = self.wide(k, room);
                        self.tall(k, w) + 8.0
                    })
                    .fold(own, f32::max)
            }
            Kind::Text | Kind::Heading => {
                let (size, weight) = n.font();
                let line = self.m.text("Ag", size, weight, None).1;
                match n.lines.unwrap_or(1) {
                    1 => line.ceil(),
                    l => self.m.text(&n.text, size, weight, Some(w.max(1.0))).1.min(line * l as f32).ceil(),
                }
            }
            Kind::Button | Kind::Segments => 34.0,
            Kind::Toggle if !n.text.is_empty() => 34.0,
            Kind::Toggle => 24.0,
            Kind::Slider => 30.0,
            Kind::Field => 38.0,
            Kind::Badge => 18.0,
            Kind::Progress => 6.0,
            Kind::Chart => 56.0,
            Kind::Divider => 1.0,
            Kind::Window => (w * 0.625).round(),
            Kind::Empty => 120.0,
            Kind::Icon | Kind::IconButton | Kind::Ring | Kind::AppIcon => {
                let own = self.wide(i, f32::MAX);
                own.min(w)
            }
            Kind::Image => n.size.unwrap_or(w),
            Kind::Canvas => w,
            Kind::Spacer | Kind::Unknown => 0.0,
        });
        self.heights.insert(key, h);
        h
    }

    /// How wide a child of a column is.
    fn across(&mut self, parent: usize, k: usize, room: f32) -> f32 {
        let n = self.node(k);
        let aligned = self.node(parent).align.is_some();
        let fills = match n.kind {
            Kind::Slider | Kind::Field | Kind::Segments | Kind::Divider | Kind::Progress | Kind::Chart | Kind::Empty | Kind::Grid | Kind::Scroll | Kind::ListRow => true,
            Kind::Window | Kind::Column | Kind::Row | Kind::Card | Kind::Text | Kind::Heading | Kind::Button | Kind::Toggle => !aligned,
            _ => false,
        };
        if fills && n.width.is_none() {
            room
        } else {
            self.wide(k, room)
        }
    }

    /// How wide the children of a row are.
    fn share(&mut self, i: usize, room: f32) -> Vec<f32> {
        let kids: Vec<usize> = self.kids(i).collect();
        let room = (room - self.gaps(i) * kids.len().saturating_sub(1) as f32).max(0.0);
        let grow: Vec<f32> = kids.iter().map(|k| self.grows(*k)).collect();
        let mut all: Vec<f32> = kids.iter().zip(&grow).map(|(k, g)| if *g > 0.0 { 0.0 } else { self.wide(*k, room) }).collect();
        let left = room - all.iter().sum::<f32>();
        let shares: f32 = grow.iter().sum();
        if left < 0.0 {
            // Words can be cut, pictures cannot.
            let soft = |k: usize| !matches!(self.node(k).kind, Kind::Icon | Kind::IconButton | Kind::Image | Kind::Toggle | Kind::Ring | Kind::AppIcon | Kind::Canvas | Kind::Divider | Kind::Badge);
            let give: f32 = kids.iter().zip(&all).filter(|(k, _)| soft(**k)).map(|(_, w)| w).sum();
            if give > 0.0 {
                let keep = (1.0 + left / give).max(0.0);
                kids.iter().zip(&mut all).filter(|(k, _)| soft(**k)).for_each(|(_, w)| *w *= keep);
            }
        } else if shares > 0.0 {
            all.iter_mut().zip(&grow).for_each(|(w, g)| *w += left * g / shares);
        }
        all
    }
    fn grows(&self, k: usize) -> f32 {
        let n = self.node(k);
        n.grow.unwrap_or(if n.kind == Kind::Spacer && n.width.is_none() && n.height.is_none() { 1.0 } else { 0.0 })
    }
    fn cell(&self, i: usize, room: f32) -> (usize, f32) {
        let c = self.node(i).columns.unwrap_or(2) as usize;
        (c, ((room - self.gaps(i) * (c - 1) as f32) / c as f32).max(0.0))
    }
    /// How tall the rows of a grid are.
    fn rows(&mut self, i: usize, room: f32) -> Vec<f32> {
        let (c, w) = self.cell(i, room);
        let kids: Vec<usize> = self.kids(i).collect();
        kids.chunks(c).map(|row| row.iter().map(|k| self.tall(*k, w)).fold(0.0, f32::max)).collect()
    }

    fn place(&mut self, i: usize, r: Rect) {
        if self.scroll == Some(i) && !self.inside {
            let all = self.tall(i, r.w).max(r.h);
            self.out.body = Some((r, all));
            self.inside = true;
            self.put(i, rect(0.0, 0.0, r.w, all));
            self.inside = false;
        } else {
            self.put(i, r);
        }
    }
    fn put(&mut self, i: usize, r: Rect) {
        self.out.placed.push(Placed { node: i, r, inside: self.inside });
        let n = self.node(i);
        let ((px, py), gap) = (self.pads(i), self.gaps(i));
        let a = rect(r.x + px, r.y + py, (r.w - px * 2.0).max(0.0), (r.h - py * 2.0).max(0.0));
        let kids: Vec<usize> = self.kids(i).collect();
        let gaps = gap * kids.len().saturating_sub(1) as f32;
        // Where the first one begins, and what is added between them.
        let spread = |left: f32| match n.justify {
            _ if left <= 0.0 => (0.0, 0.0),
            Justify::Start => (0.0, 0.0),
            Justify::Center => (left / 2.0, 0.0),
            Justify::End => (left, 0.0),
            Justify::Between => (0.0, left / kids.len().saturating_sub(1).max(1) as f32),
        };
        let aside = |align: Align, from: f32, room: f32, need: f32| match align {
            Align::Start => from,
            Align::Center => from + ((room - need) / 2.0).max(0.0),
            Align::End => from + (room - need).max(0.0),
        };
        match self.kind(i) {
            Kind::Column | Kind::Card | Kind::Scroll => {
                let widths: Vec<f32> = kids.iter().map(|k| self.across(i, *k, a.w)).collect();
                let mut heights: Vec<f32> = kids.iter().zip(&widths).map(|(k, w)| self.tall(*k, *w)).collect();
                let mut left = a.h - gaps - heights.iter().sum::<f32>();
                let grow: Vec<f32> = kids.iter().map(|k| self.grows(*k)).collect();
                let shares: f32 = grow.iter().sum();
                let way = kids.iter().position(|k| self.way.contains(k) && !self.inside);
                if let Some(w) = way.filter(|_| left < 0.0 || shares == 0.0) {
                    // The part that scrolls takes what there is.
                    heights[w] = (heights[w] + left).max(0.0);
                    left = 0.0;
                } else if left > 0.0 && shares > 0.0 {
                    heights.iter_mut().zip(&grow).for_each(|(h, g)| *h += left * g / shares);
                    left = 0.0;
                }
                let (first, more) = spread(left);
                let mut y = a.y + first;
                // A row that stands has its things in the middle, as it has them lying.
                let align = if self.turned.contains(&i) { Align::Center } else { n.align.unwrap_or_default() };
                for ((k, w), h) in kids.iter().zip(widths).zip(heights) {
                    let w = if self.turned.contains(&i) { self.wide(*k, a.w) } else { w };
                    self.place(*k, rect(aside(align, a.x, a.w, w), y, w, h));
                    y += h + gap + more;
                }
            }
            Kind::Row => {
                let widths = self.share(i, a.w);
                let (first, more) = spread(a.w - gaps - widths.iter().sum::<f32>());
                let mut x = a.x + first;
                for (k, w) in kids.iter().zip(widths) {
                    let c = self.node(*k);
                    let stretched = n.align.is_none() && c.height.is_none() && (matches!(c.kind, Kind::Card | Kind::Divider | Kind::Scroll) || c.background.is_some() || self.way.contains(k));
                    let h = if stretched { a.h } else { self.tall(*k, w).min(a.h) };
                    self.place(*k, rect(x, aside(n.align.unwrap_or(Align::Center), a.y, a.h, h), w, h));
                    x += w + gap + more;
                }
            }
            Kind::Grid => {
                let (c, w) = self.cell(i, a.w);
                let rows = self.rows(i, a.w);
                let mut y = a.y;
                for (row, h) in kids.chunks(c).zip(rows) {
                    for (j, k) in row.iter().enumerate() {
                        self.place(*k, rect(a.x + j as f32 * (w + gap), y, w, h));
                    }
                    y += h + gap;
                }
            }
            // The words are on one side and what it holds is on the other.
            Kind::ListRow => {
                let widths: Vec<f32> = kids.iter().map(|k| self.wide(*k, a.w * 0.7)).collect();
                let mut x = a.right() - gaps - widths.iter().sum::<f32>();
                for (k, w) in kids.iter().zip(widths) {
                    let h = self.tall(*k, w).min(a.h);
                    self.place(*k, rect(x, a.y + (a.h - h) / 2.0, w, h));
                    x += w + gap;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json, Value};
    /// Every letter is half as wide as it is tall.
    struct Even;
    impl Measure for Even {
        fn text(&self, s: &str, size: f32, _: u16, wrap: Option<f32>) -> (f32, f32) {
            let w = s.chars().count() as f32 * size * 0.5;
            match wrap {
                Some(m) => (w.min(m), (w / m).ceil().max(1.0) * size * 1.4),
                None => (w, size * 1.4),
            }
        }
    }
    fn tree(v: Value) -> Tree {
        Tree::new(from_value(v).unwrap()).unwrap()
    }
    fn of(p: &Page, node: usize) -> Rect {
        p.placed.iter().find(|q| q.node == node).unwrap().r
    }
    fn box_of(w: f32, h: f32) -> Value {
        json!({"type": "canvas", "width": w, "height": h})
    }
    #[test]
    fn a_column_stacks() {
        let p = panel(&tree(json!({"type": "column", "gap": 10, "children": [box_of(50.0, 20.0), {"type": "slider"}]})), &Even, 300.0, 600.0, 16.0);
        assert_eq!((p.w, p.h), (300.0, 20.0 + 10.0 + 30.0 + 32.0));
        assert_eq!((of(&p, 1), of(&p, 2)), (rect(16.0, 16.0, 50.0, 20.0), rect(16.0, 46.0, 268.0, 30.0)));
    }
    #[test]
    fn a_row_shares_what_is_left() {
        let p = panel(
            &tree(json!({"type": "row", "gap": 0, "children": [box_of(50.0, 20.0), {"type": "column", "grow": 1}, {"type": "column", "grow": 3}, box_of(50.0, 40.0)]})),
            &Even,
            300.0,
            600.0,
            0.0,
        );
        assert_eq!((of(&p, 2).w, of(&p, 3).w), (50.0, 150.0));
        assert_eq!((of(&p, 1).y, of(&p, 4).x), (10.0, 250.0));
    }
    #[test]
    fn words_give_way_and_pictures_stay() {
        let p = panel(&tree(json!({"type": "row", "gap": 0, "children": [{"type": "text", "text": "x".repeat(200)}, box_of(50.0, 20.0)]})), &Even, 300.0, 600.0, 0.0);
        assert_eq!((of(&p, 1).w, of(&p, 2).x), (250.0, 250.0));
    }
    #[test]
    fn a_text_takes_as_many_lines_as_it_may() {
        let h = |lines: u32| panel(&tree(json!({"type": "text", "size": 10, "text": "x".repeat(200), "lines": lines})), &Even, 100.0, 600.0, 0.0).h;
        assert_eq!((h(1), h(3), h(50)), (14.0, 42.0, 140.0));
    }
    #[test]
    fn what_does_not_fit_scrolls() {
        let many = json!({"type": "column", "gap": 0, "children": vec![box_of(50.0, 100.0); 10]});
        let p = panel(&tree(many.clone()), &Even, 300.0, 400.0, 0.0);
        assert_eq!((p.h, p.body), (400.0, Some((rect(0.0, 0.0, 300.0, 400.0), 1000.0))));
        assert!(p.placed.iter().all(|q| q.inside));
        // With a part that is meant to, only that does.
        let mut inner = many;
        inner["type"] = json!("scroll");
        let p = panel(&tree(json!({"type": "column", "gap": 0, "children": [box_of(50.0, 60.0), {"type": "column", "children": [inner]}, box_of(50.0, 40.0)]})), &Even, 300.0, 400.0, 0.0);
        assert_eq!((p.h, p.body), (400.0, Some((rect(0.0, 60.0, 300.0, 300.0), 1000.0))));
        assert_eq!(p.placed.last().unwrap().r, rect(0.0, 360.0, 50.0, 40.0));
    }
    #[test]
    fn a_grid_has_even_cells() {
        let p = panel(&tree(json!({"type": "grid", "columns": 3, "gap": 10, "children": vec![json!({"type": "card", "pad": 0, "height": 30}); 4]})), &Even, 320.0, 600.0, 0.0);
        assert_eq!((of(&p, 3), of(&p, 4)), (rect(220.0, 0.0, 100.0, 30.0), rect(0.0, 40.0, 100.0, 30.0)));
    }
    #[test]
    fn an_island_is_as_wide_as_what_is_in_it() {
        let t = tree(json!({"type": "row", "gap": 6, "children": [{"type": "icon", "icon": "play"}, {"type": "text", "size": 10, "text": "1234"}]}));
        let p = island(&t, &Even, 400.0, 40.0, false);
        assert_eq!((p.w, p.h), (20.0 + 6.0 + 21.0, 40.0));
        let p = island(&t, &Even, 400.0, 40.0, true);
        assert_eq!((p.w, p.h), (40.0, 20.0 + 6.0 + 14.0));
        assert_eq!(of(&p, 1).x, 10.0);
    }
    #[test]
    fn nothing_odd_comes_out_of_odd_trees() {
        // Every kind in every other one, in far too little space.
        let kinds =
            ["column", "row", "grid", "card", "scroll", "list-row", "text", "button", "toggle", "slider", "field", "segments", "divider", "window", "empty", "spacer", "canvas", "image", "ring"];
        for outer in &kinds[..6] {
            for middle in &kinds[..6] {
                let inner: Vec<Value> = kinds.iter().map(|k| json!({"type": k, "text": "abc", "grow": 0.5})).collect();
                let t = tree(json!({"type": outer, "children": [{"type": middle, "children": inner}, {"type": "text", "text": "x"}]}));
                for (w, h) in [(0.0, 0.0), (10.0, 10.0), (360.0, 200.0), (360.0, 9000.0)] {
                    let p = panel(&t, &Even, w, h, 16.0);
                    assert!(p.placed.iter().all(|q| [q.r.x, q.r.y, q.r.w, q.r.h].iter().all(|v| v.is_finite()) && q.r.w >= 0.0 && q.r.h >= 0.0), "{outer} {middle} {w}");
                    assert!(p.h <= h);
                }
            }
        }
    }
    #[test]
    fn a_deep_tree_is_quick() {
        let deep = (0..super::super::node::DEEPEST).fold(json!({"type": "text", "text": "x"}), |n, i| json!({"type": if i % 2 == 0 { "row" } else { "column" }, "children": [n.clone()]}));
        let started = std::time::Instant::now();
        panel(&tree(deep), &Even, 360.0, 600.0, 16.0);
        assert!(started.elapsed().as_millis() < 200);
    }
    #[test]
    fn on_an_upright_bar_rows_that_are_too_wide_stand() {
        let t = tree(json!({"type": "row", "gap": 4, "children": [
            {"type": "row", "gap": 0, "children": [box_of(20.0, 10.0), box_of(30.0, 10.0)]},
            {"type": "row", "gap": 0, "children": [box_of(10.0, 10.0), box_of(10.0, 10.0)]},
        ]}));
        let p = island(&t, &Even, 400.0, 32.0, true);
        assert_eq!((p.w, p.h), (32.0, 34.0));
        assert_eq!((of(&p, 2), of(&p, 3)), (rect(6.0, 0.0, 20.0, 10.0), rect(1.0, 10.0, 30.0, 10.0)));
        assert_eq!((of(&p, 5), of(&p, 6)), (rect(6.0, 24.0, 10.0, 10.0), rect(16.0, 24.0, 10.0, 10.0)));
    }
}

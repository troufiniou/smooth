//! What an extension shows: a tree of the same pieces that the views of Smooth are made of. It says what there is, and never
//! where a pixel goes, except on a canvas.
use super::tame;
use crate::color::{Color, Palette};
use serde::Deserialize;

/// Above this a view is refused as a whole, with a line in the log for its author.
pub const MOST: usize = 2000;
pub const DEEPEST: usize = 24;
const TEXT: usize = 4000;
const STROKES: usize = 4000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Column,
    Row,
    Grid,
    Card,
    Scroll,
    Text,
    Heading,
    Icon,
    Image,
    Button,
    IconButton,
    Toggle,
    Slider,
    Field,
    Segments,
    ListRow,
    Divider,
    Progress,
    Ring,
    Chart,
    Badge,
    Canvas,
    AppIcon,
    /// The live picture of a window.
    Window,
    Empty,
    Spacer,
    /// Something of a later version. It is left out and the rest is shown.
    #[serde(other)]
    Unknown,
}
impl Kind {
    pub fn holds(self) -> bool {
        matches!(self, Kind::Column | Kind::Row | Kind::Grid | Kind::Card | Kind::Scroll | Kind::ListRow)
    }
}

/// A colour by what it is for, so that it fits every theme, or one like `#ff8800`. Both can be made fainter: `accent@0.4`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    of: Of,
    alpha: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Text,
    Dim,
    Faint,
    Accent,
    OnAccent,
    Good,
    Warn,
    Bad,
    Card,
    Track,
    Exactly(Color),
}
impl Ink {
    pub fn parse(s: &str) -> Option<Ink> {
        let (name, alpha) = match s.split_once('@') {
            Some((n, a)) => (n, a.parse::<f32>().ok().filter(|a| (0.0..=1.0).contains(a))?),
            None => (s, 1.0),
        };
        let of = match name {
            "text" => Of::Text,
            "dim" => Of::Dim,
            "faint" => Of::Faint,
            "accent" => Of::Accent,
            "on-accent" => Of::OnAccent,
            "good" => Of::Good,
            "warn" => Of::Warn,
            "bad" => Of::Bad,
            "card" => Of::Card,
            "track" => Of::Track,
            hex => Of::Exactly(Color::parse(hex).filter(|_| hex.starts_with('#'))?),
        };
        Some(Ink { of, alpha })
    }
    pub fn color(self, p: &Palette) -> Color {
        let c = match self.of {
            Of::Text => p.text,
            Of::Dim => p.dim,
            Of::Faint => p.faint,
            Of::Accent => p.accent,
            Of::OnAccent => p.on_accent,
            Of::Good => p.good,
            Of::Warn => p.warn,
            Of::Bad => p.bad,
            Of::Card => p.card,
            Of::Track => p.track,
            // In a contrast theme only the colours of that theme are sure to be seen.
            Of::Exactly(_) if p.edge.is_some() => p.text,
            Of::Exactly(c) => c,
        };
        c.alpha(c.a * self.alpha)
    }
}
impl<'de> Deserialize<'de> for Ink {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Ink, D::Error> {
        let s = String::deserialize(d)?;
        Ink::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("\"{}\" is not a colour", tame(&s, 40))))
    }
}

/// A sign of the icon font of Windows, by name or as its number: `play`, `e768`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph(pub char);
/// The names, in the order of the alphabet.
pub const GLYPHS: [(&str, char); 72] = [
    ("add", '\u{E710}'),
    ("apps", '\u{E71D}'),
    ("back", '\u{E72B}'),
    ("battery", '\u{E83F}'),
    ("bell", '\u{EA8F}'),
    ("bluetooth", '\u{E702}'),
    ("bolt", '\u{E945}'),
    ("brush", '\u{E771}'),
    ("calculator", '\u{E8EF}'),
    ("calendar", '\u{E787}'),
    ("camera", '\u{E722}'),
    ("check", '\u{E73E}'),
    ("clock", '\u{E823}'),
    ("close", '\u{E711}'),
    ("code", '\u{E943}'),
    ("copy", '\u{E8C8}'),
    ("cpu", '\u{E950}'),
    ("delete", '\u{E74D}'),
    ("disk", '\u{EDA2}'),
    ("down", '\u{E70D}'),
    ("download", '\u{E896}'),
    ("edit", '\u{E70F}'),
    ("file", '\u{E8A5}'),
    ("folder", '\u{E8B7}'),
    ("gamepad", '\u{E7FC}'),
    ("globe", '\u{E774}'),
    ("headphones", '\u{E7F6}'),
    ("heart", '\u{EB51}'),
    ("hide", '\u{ED1A}'),
    ("home", '\u{E80F}'),
    ("info", '\u{E946}'),
    ("key", '\u{E8D7}'),
    ("keyboard", '\u{E765}'),
    ("leaf", '\u{EC0A}'),
    ("left", '\u{E76B}'),
    ("link", '\u{E71B}'),
    ("lock", '\u{E72E}'),
    ("mail", '\u{E715}'),
    ("memory", '\u{EEA0}'),
    ("message", '\u{E8BD}'),
    ("microphone", '\u{E720}'),
    ("moon", '\u{E708}'),
    ("more", '\u{E712}'),
    ("mouse", '\u{E962}'),
    ("music", '\u{E8D6}'),
    ("mute", '\u{E74F}'),
    ("network", '\u{E968}'),
    ("next", '\u{F8AD}'),
    ("pause", '\u{F8AE}'),
    ("person", '\u{E77B}'),
    ("phone", '\u{E8EA}'),
    ("picture", '\u{E8B9}'),
    ("pin", '\u{E718}'),
    ("place", '\u{E707}'),
    ("play", '\u{F5B0}'),
    ("power", '\u{E7E8}'),
    ("previous", '\u{F8AC}'),
    ("refresh", '\u{E72C}'),
    ("right", '\u{E76C}'),
    ("screen", '\u{E7F4}'),
    ("search", '\u{E721}'),
    ("settings", '\u{E713}'),
    ("shield", '\u{EA18}'),
    ("sliders", '\u{E9E9}'),
    ("speed", '\u{EC4A}'),
    ("star", '\u{E734}'),
    ("stop", '\u{E71A}'),
    ("sun", '\u{E706}'),
    ("timer", '\u{E916}'),
    ("up", '\u{E70E}'),
    ("volume", '\u{E995}'),
    ("warning", '\u{E7BA}'),
];
impl Glyph {
    pub fn parse(s: &str) -> Option<Glyph> {
        if let Ok(i) = GLYPHS.binary_search_by(|g| g.0.cmp(s)) {
            return Some(Glyph(GLYPHS[i].1));
        }
        // Only the area that fonts of signs use, so that this never becomes a letter.
        let c = (s.len() == 4).then(|| u32::from_str_radix(s, 16).ok()).flatten().filter(|c| (0xE000..=0xF8FF).contains(c));
        c.and_then(char::from_u32).map(Glyph)
    }
}
impl<'de> Deserialize<'de> for Glyph {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Glyph, D::Error> {
        let s = String::deserialize(d)?;
        Glyph::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("there is no icon \"{}\"", tame(&s, 40))))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    /// What is left over goes between the children.
    Between,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Look {
    Primary,
    #[default]
    Normal,
    Quiet,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Weight {
    Light,
    #[default]
    Regular,
    Semibold,
    Bold,
}
impl Weight {
    pub fn number(self) -> u16 {
        match self {
            Weight::Light => 300,
            Weight::Regular => 400,
            Weight::Semibold => 600,
            Weight::Bold => 700,
        }
    }
}

/// One of several things to choose from.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Item {
    pub label: String,
    pub chosen: bool,
}

/// A stroke on a canvas, counted from its upper left corner.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Stroke {
    Line {
        from: [f32; 2],
        to: [f32; 2],
        #[serde(default = "one")]
        width: f32,
        color: Ink,
    },
    /// Filled, or an outline if it has a width.
    Rect {
        at: [f32; 4],
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        width: f32,
        color: Ink,
    },
    Circle {
        at: [f32; 2],
        r: f32,
        #[serde(default)]
        width: f32,
        color: Ink,
    },
    /// Between two angles in degrees, clockwise from the top.
    Arc {
        at: [f32; 2],
        r: f32,
        from: f32,
        to: f32,
        #[serde(default = "one")]
        width: f32,
        color: Ink,
    },
    /// A filled shape with these corners.
    Shape { points: Vec<[f32; 2]>, color: Ink },
    Text {
        at: [f32; 2],
        text: String,
        #[serde(default = "usual")]
        size: f32,
        #[serde(default)]
        weight: Weight,
        #[serde(default)]
        align: Align,
        color: Ink,
    },
}
fn one() -> f32 {
    1.0
}
fn usual() -> f32 {
    13.0
}
impl Stroke {
    fn numbers(&self) -> Vec<f32> {
        match self {
            Stroke::Line { from, to, width, .. } => [&from[..], &to[..], &[*width]].concat(),
            Stroke::Rect { at, radius, width, .. } => [&at[..], &[*radius, *width]].concat(),
            Stroke::Circle { at, r, width, .. } => vec![at[0], at[1], *r, *width],
            Stroke::Arc { at, r, from, to, width, .. } => vec![at[0], at[1], *r, *from, *to, *width],
            Stroke::Shape { points, .. } => points.concat(),
            Stroke::Text { at, size, .. } => vec![at[0], at[1], *size],
        }
    }
}

/// One piece with everything any piece can have. What does not belong to its kind is ignored.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Node {
    #[serde(rename = "type")]
    pub kind: Kind,
    /// Stays the same while the rest changes, so that Smooth knows it again: what is typed stays in its field.
    pub key: String,
    pub text: String,
    /// The second line, in small.
    pub sub: String,
    /// For screen readers, and in a bubble under the pointer.
    pub label: String,
    pub icon: Option<Glyph>,
    /// A picture in the folder of the extension, or at an address it may ask.
    pub src: String,
    pub size: Option<f32>,
    pub weight: Option<Weight>,
    pub color: Option<Ink>,
    pub align: Option<Align>,
    /// How many lines a text may take.
    pub lines: Option<u32>,
    pub gap: Option<f32>,
    pub pad: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    /// The share of what is left over.
    pub grow: Option<f32>,
    pub justify: Justify,
    pub columns: Option<u32>,
    pub background: Option<Ink>,
    pub radius: Option<f32>,
    pub look: Look,
    /// From 0 to 1.
    pub value: f32,
    pub on: bool,
    /// It has the frame that glides from one chosen thing to the next.
    pub chosen: bool,
    pub values: Vec<f32>,
    pub items: Vec<Item>,
    pub strokes: Vec<Stroke>,
    pub placeholder: String,
    /// What the script wants to be told. The number is its own.
    pub click: Option<u32>,
    pub change: Option<u32>,
    pub submit: Option<u32>,
    /// A click goes to this window; for the kind `Window`, the one it is a picture of.
    pub window: Option<i64>,
    /// The program whose icon this is.
    pub app: String,
    pub children: Vec<Node>,
}

/// A view that has been checked: everything in one row, the parents before their children.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// The children of each, as places in `nodes`.
    pub kids: Vec<Vec<u32>>,
}
impl Tree {
    pub fn new(root: Node) -> Result<Tree, String> {
        let mut t = Tree::default();
        t.add(root, 0)?;
        Ok(t)
    }
    fn add(&mut self, mut n: Node, deep: usize) -> Result<u32, String> {
        if deep > DEEPEST {
            return Err(format!("the view is more than {DEEPEST} levels deep"));
        }
        let at = self.nodes.len();
        if at >= MOST {
            return Err(format!("the view has more than {MOST} pieces"));
        }
        n.tidy()?;
        let children = std::mem::take(&mut n.children);
        let holds = n.kind.holds();
        self.nodes.push(n);
        self.kids.push(vec![]);
        for c in children.into_iter().filter(|c| holds && c.kind != Kind::Unknown) {
            let c = self.add(c, deep + 1)?;
            self.kids[at].push(c);
        }
        Ok(at as u32)
    }
    /// Whether it still listens to this number, so that a click that comes late hits nothing else.
    pub fn listens(&self, handler: u32) -> bool {
        self.nodes.iter().any(|n| [n.click, n.change, n.submit].contains(&Some(handler)))
    }
    pub fn windows(&self) -> impl Iterator<Item = i64> + '_ {
        self.nodes.iter().filter_map(|n| n.window)
    }
}

/// A number that can be drawn with.
fn sane(v: f32, most: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, most)
    } else {
        0.0
    }
}
impl Node {
    /// The size and weight of its letters.
    pub fn font(&self) -> (f32, u16) {
        let (size, weight) = match self.kind {
            Kind::Heading => (15.0, Weight::Semibold),
            Kind::Button => (13.0, Weight::Semibold),
            Kind::Badge => (11.0, Weight::Semibold),
            _ => (13.0, Weight::Regular),
        };
        (self.size.unwrap_or(size).max(1.0), self.weight.unwrap_or(weight).number())
    }
    fn tidy(&mut self) -> Result<(), String> {
        for t in [&mut self.text, &mut self.sub, &mut self.label, &mut self.placeholder] {
            *t = tame(t, TEXT);
        }
        for (v, most) in
            [(&mut self.size, 200.0), (&mut self.gap, 200.0), (&mut self.pad, 200.0), (&mut self.width, 2000.0), (&mut self.height, 4000.0), (&mut self.grow, 100.0), (&mut self.radius, 200.0)]
        {
            *v = v.map(|v| sane(v, most));
        }
        self.value = sane(self.value, 1.0);
        self.columns = self.columns.map(|c| c.clamp(1, 12));
        self.lines = self.lines.map(|l| l.clamp(1, 200));
        if self.values.len() > 1000 || self.items.len() > 12 {
            return Err("a chart has at most 1000 values, and there are at most 12 things to choose from in a row".into());
        }
        self.values.iter_mut().for_each(|v| *v = if v.is_finite() { v.clamp(-1e9, 1e9) } else { 0.0 });
        self.items.iter_mut().for_each(|i| i.label = tame(&i.label, 60));
        let points: usize = self.strokes.iter().map(|s| if let Stroke::Shape { points, .. } = s { 1 + points.len() / 8 } else { 1 }).sum();
        if points > STROKES {
            return Err(format!("a canvas has at most {STROKES} strokes"));
        }
        if self.strokes.iter().any(|s| s.numbers().iter().any(|v| !v.is_finite() || v.abs() > 1e5)) {
            return Err("a stroke on a canvas has a number that is none".into());
        }
        for s in &mut self.strokes {
            if let Stroke::Text { text, size, .. } = s {
                *text = tame(text, 200);
                *size = size.clamp(1.0, 400.0);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};
    fn tree(v: serde_json::Value) -> Result<Tree, String> {
        Tree::new(from_value(v).map_err(|e| e.to_string())?)
    }
    #[test]
    fn a_tree_in_a_row() {
        let t = tree(json!({"type": "column", "gap": 8, "children": [
            {"type": "row", "children": [{"type": "text", "text": "a", "color": "accent@0.5"}, {"type": "spacer"}]},
            {"type": "hologram", "children": [{"type": "text"}]},
            {"type": "icon-button", "icon": "play", "click": 3},
        ]}))
        .unwrap();
        assert_eq!(t.nodes.iter().map(|n| n.kind).collect::<Vec<_>>(), [Kind::Column, Kind::Row, Kind::Text, Kind::Spacer, Kind::IconButton]);
        assert_eq!((&t.kids[0], &t.kids[1]), (&vec![1, 4], &vec![2, 3]));
        assert!(t.listens(3) && !t.listens(4));
    }
    #[test]
    fn the_types_for_authors_know_every_icon() {
        let types = include_str!("../../../../extensions/smooth.d.ts");
        let list = types.split_once("type GlyphName =").unwrap().1.split_once(';').unwrap().0;
        let names: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
        assert_eq!(names, GLYPHS.map(|g| g.0));
        assert!(GLYPHS.is_sorted_by_key(|g| g.0), "they are looked up by halves");
    }
    #[test]
    fn mistakes_are_named() {
        for (v, says) in [
            (json!({"type": "text", "color": "redish"}), "redish"),
            (json!({"type": "text", "color": "accent@2"}), "accent@2"),
            (json!({"type": "icon", "icon": "nothing"}), "nothing"),
            (json!({"type": "icon", "icon": "0041"}), "0041"),
            (json!({"type": "chart", "values": vec![0; 1001]}), "1000"),
            (json!({"type": "canvas", "strokes": [{"op": "circle", "at": [0, 1e9], "r": 3, "color": "text"}]}), "number"),
        ] {
            let e = tree(v).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
    }
    #[test]
    fn too_much_is_refused() {
        let wide = json!({"type": "column", "children": vec![json!({"type": "text"}); MOST]});
        assert!(tree(wide).unwrap_err().contains("pieces"));
        let deep = (0..DEEPEST + 1).fold(json!({"type": "text"}), |n, _| json!({"type": "column", "children": [n]}));
        assert!(tree(deep).unwrap_err().contains("deep"));
    }
    #[test]
    fn numbers_are_kept_in_bounds() {
        let t = tree(json!({"type": "grid", "columns": 0, "gap": -5, "width": 1e30, "value": 7})).unwrap();
        let n = &t.nodes[0];
        assert_eq!((n.columns, n.gap, n.width, n.value), (Some(1), Some(0.0), Some(2000.0), 1.0));
    }
    #[test]
    fn the_names_of_the_signs_are_in_order() {
        assert!(GLYPHS.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(Glyph::parse("play"), Glyph::parse("f5b0"));
    }
    #[test]
    fn a_contrast_theme_keeps_its_colours() {
        let c = crate::color::Contrast { window: Color::BLACK, text: Color::WHITE, highlight: Color::WHITE, highlight_text: Color::BLACK, link: Color::WHITE };
        assert_eq!(Ink::parse("#123456").unwrap().color(&Palette::contrast(c)), Color::WHITE);
    }
}

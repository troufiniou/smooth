//! What extensions show. Theirs is a list of pieces, and here it becomes the same buttons, rows and letters as everywhere else.
use super::bar;
use crate::ext::{mark, Ext, Tap, View};
use crate::state::*;
use crate::ui::{g, letter, Kind as Button, Role, Ui, *};
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::color::{rgb, Color};
use smooth_core::config::Island;
use smooth_core::ext::node::{self, Look, Stroke};
use smooth_core::ext::page::{self, Measure, Page as Laid};
use smooth_core::ext::{manifest, Kind, Manifest, Node, Part, Tree};
use smooth_core::{rect, Rect};
use std::path::Path;
use std::rc::Rc;

const PAD: f32 = 16.0;
/// At both ends of an island.
const ENDS: f32 = 13.0;
/// An island takes no more of the bar than that.
const LONGEST: f32 = 420.0;
/// Pictures in the folder of an extension, among all pictures.
pub const PICTURE: &str = "ext:";
pub const BANNER: &str = "ext-banner:";

struct Letters<'a>(&'a Shared);
impl Measure for Letters<'_> {
    fn text(&self, s: &str, size: f32, weight: u16, wrap: Option<f32>) -> (f32, f32) {
        self.0.measure(s, size, weight, wrap)
    }
}

/// Where everything goes, worked out once for every view and room.
fn laid(v: &View, key: [f32; 4], make: impl FnOnce() -> Laid) -> Rc<Laid> {
    let key = key.map(f32::to_bits);
    let mut old = v.laid.borrow_mut();
    match &*old {
        Some((k, l)) if *k == key => l.clone(),
        _ => old.insert((key, make().into())).1.clone(),
    }
}
fn panel(st: &State, sh: &Shared, ctx: Ctx, w: &What, v: &View) -> Rc<Laid> {
    let usual = match w {
        What::Switcher => 820.0,
        What::Home => 440.0,
        _ => 340.0,
    };
    let wide = v.tree.nodes[0].width.unwrap_or(usual).clamp(120.0, (ctx.w * 0.92).max(120.0));
    let most = match w {
        What::Switcher => ctx.h * 0.86,
        _ => crate::layout::room(st, ctx).min(ctx.h - 90.0),
    };
    laid(v, [wide, most, 0.0, 0.0], || page::panel(&v.tree, &Letters(sh), wide, most.max(80.0), PAD))
}

/// A surface that an extension draws: how large it is. `None` if Smooth does it itself.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> Option<(f32, f32)> {
    let found = st.exts.of(w);
    match found.as_ref().and_then(|(e, name)| e.view(name)) {
        Some(v) => {
            let p = panel(st, sh, ctx, w, v);
            Some((p.w, p.h))
        }
        None => matches!(w, What::Widget(Island::Extension(_))).then_some((320.0, 150.0)),
    }
}
pub fn draw(ui: &mut Ui, w: &What) -> bool {
    let st = ui.st;
    let Some((e, name)) = st.exts.of(w) else {
        return matches!(w, What::Widget(Island::Extension(_)));
    };
    let Some(v) = e.view(&name) else {
        // It was there a moment ago, or it will be.
        if let Some(t) = &e.trouble {
            ui.empty(ui.p.area(), g::WARN, &e.manifest.name, t);
        }
        return true;
    };
    let p = panel(st, ui.p.shared(), ui.ctx, w, v);
    ui.out.body = p.body;
    paint(ui, e, &name, v, &p, false, w);
    true
}
pub fn body(ui: &mut Ui, w: &What) -> bool {
    let st = ui.st;
    let Some((e, name)) = st.exts.of(w) else { return false };
    let Some(v) = e.view(&name) else { return true };
    let p = panel(st, ui.p.shared(), ui.ctx, w, v);
    paint(ui, e, &name, v, &p, true, w);
    true
}
fn paint(ui: &mut Ui, e: &Ext, name: &str, v: &View, p: &Laid, inside: bool, w: &What) {
    for x in p.placed.iter().filter(|x| x.inside == inside && x.r.w > 0.0 && x.r.h > 0.0) {
        piece(&mut Piece { ui, e, name, v, inside, w }, x.node, x.r);
    }
}

// On the bar.

fn upright(st: &State) -> bool {
    st.cfg.bar.edge.upright()
}
/// The place of its pieces within the island, and how large that is as a whole.
fn on_bar(st: &State, sh: &Shared, v: &View) -> (Rc<Laid>, (f32, f32), (f32, f32)) {
    let up = upright(st);
    let own = v.tree.nodes[0].pad.is_some();
    let ends = if own { 0.0 } else { ENDS };
    let across = if up { bar::H - 6.0 } else { bar::H };
    let l = laid(v, [LONGEST, across, up as u8 as f32, 1.0], || page::island(&v.tree, &Letters(sh), LONGEST, across, up));
    let long = if up { l.h } else { l.w };
    let whole = if long > 0.0 { (long + 2.0 * ends).ceil().max(bar::H) } else { 0.0 };
    let at = (whole - long) / 2.0;
    let (at, whole) = if up { ((3.0, at), (bar::H, whole)) } else { ((at, 0.0), (whole, bar::H)) };
    (l, at, whole)
}
pub fn island_size(st: &State, sh: &Shared, p: Part) -> (f32, f32) {
    let none = if upright(st) { (bar::H, 0.0) } else { (0.0, bar::H) };
    let Some((e, _)) = st.exts.island(p).filter(|x| x.0.record.on) else { return none };
    match e.view(&format!("island:{}", p.id.as_str())) {
        Some(v) => on_bar(st, sh, v).2,
        // A sign that something is wrong, instead of an island that is missing for no reason.
        None if e.trouble.is_some() => (bar::H, bar::H),
        None => none,
    }
}
pub fn island(ui: &mut Ui, p: Part) {
    let st = ui.st;
    let Some((e, i)) = st.exts.island(p) else { return };
    let (a, name, what) = (ui.p.area(), format!("island:{}", p.id.as_str()), What::Island(Island::Extension(p)));
    let round = super::radius(st, &what, (a.w, a.h));
    let Some(v) = e.view(&name) else {
        if e.trouble.is_some() {
            ui.p.icon(g::WARN, a, 16.0, ui.c.warn);
            let s = ui.spot(a, &i.name, round, Act::Open(What::Settings(Page::Extensions)));
            (s.tip, s.alt) = (Some(title(e, i)), Act::Open(What::Menu(Menu::Bar)));
        }
        return;
    };
    let root = &v.tree.nodes[0];
    let act = match root.click {
        Some(h) => tap(e, &name, v, h, None),
        None if i.panel => Act::Toggle(What::Widget(Island::Extension(p))),
        None => Act::None,
    };
    let idle = matches!(act, Act::None);
    let s = ui.spot(a, &i.name, round, act);
    s.alt = Act::Open(What::Menu(Menu::Bar));
    s.detail = words(&v.tree, 0);
    s.tip = (!root.label.is_empty()).then(|| root.label.clone());
    if idle {
        s.glow = None;
    }
    let (l, at, _) = on_bar(st, ui.p.shared(), v);
    for x in &l.placed {
        // The first one is the island itself, which has its button already.
        let r = x.r.offset(at.0, at.1);
        piece(&mut Piece { ui, e, name: &name, v, inside: false, w: &what }, x.node, r);
    }
}
/// The island by its name, and by that of the extension where that says more.
pub fn title(e: &Ext, i: &manifest::Island) -> String {
    if i.name == e.manifest.name {
        i.name.clone()
    } else {
        format!("{} · {}", i.name, e.manifest.name)
    }
}

// The pieces.

struct Piece<'x, 'a, 'p> {
    ui: &'x mut Ui<'a, 'p>,
    e: &'x Ext,
    name: &'x str,
    v: &'x View,
    inside: bool,
    w: &'x What,
}
fn tap(e: &Ext, view: &str, v: &View, handler: u32, value: Option<serde_json::Value>) -> Act {
    Act::Tap(Tap { of: e.name, view: view.into(), rev: v.rev, handler, value })
}
/// Everything that is written in a piece, for those who cannot see it.
fn words(t: &Tree, i: usize) -> String {
    let n = &t.nodes[i];
    if !n.label.is_empty() && i > 0 {
        return n.label.clone();
    }
    let own = [&n.text, &n.sub].into_iter().filter(|s| !s.is_empty()).cloned();
    let all: Vec<String> = own.chain(t.kids[i].iter().map(|k| words(t, *k as usize))).filter(|s| !s.is_empty()).collect();
    all.join(" ")
}
fn side(a: node::Align) -> Align {
    match a {
        node::Align::Start => Align::Left,
        node::Align::Center => Align::Center,
        node::Align::End => Align::Right,
    }
}

fn piece(x: &mut Piece, i: usize, r: Rect) {
    let (e, v) = (x.e, x.v);
    let n: &Node = &v.tree.nodes[i];
    let (st, c) = (x.ui.st, x.ui.c);
    let ink = |or| n.color.map_or(or, |k| k.color(&c));
    let act = |h: Option<u32>, value: Option<serde_json::Value>| h.map_or(Act::None, |h| tap(e, x.name, v, h, value));
    let label = || if n.label.is_empty() { words(&v.tree, i) } else { n.label.clone() };
    let ui = &mut *x.ui;
    let round = n.radius.unwrap_or(match n.kind {
        Kind::Card => 16.0,
        Kind::Window => 11.0,
        Kind::Image => 8.0,
        _ => 10.0,
    });
    // Its ground.
    match (n.background, n.kind) {
        (Some(b), _) => ui.p.fill(r, round, b.color(&c)),
        (None, Kind::Card) => ui.plate(r, round, c.card),
        _ => {}
    }
    // Which window is chosen in the switcher is known here before any script hears of it.
    let window = n.window.map(|w| w as isize).filter(|w| st.wins.iter().any(|x| x.hwnd == *w));
    let chosen = match x.w {
        What::Switcher if n.kind != Kind::Window => n.window.is_some_and(|w| st.switch.get(st.selected).is_some_and(|s| *s as i64 == w)),
        _ => n.chosen,
    };
    if chosen {
        ui.out.ring = Some((r, round));
    }
    // What a click on all of it does. The controls have theirs below, and that of an island is there already.
    let whole = matches!(
        n.kind,
        Kind::Column
            | Kind::Row
            | Kind::Grid
            | Kind::Card
            | Kind::ListRow
            | Kind::Text
            | Kind::Heading
            | Kind::Icon
            | Kind::Image
            | Kind::Canvas
            | Kind::AppIcon
            | Kind::Ring
            | Kind::Window
            | Kind::Badge
    );
    if whole && !(i == 0 && matches!(x.w, What::Island(_))) {
        let to = match (window, n.click) {
            (_, Some(_)) => Some(act(n.click, None)),
            (Some(w), None) if n.kind != Kind::Window => Some(Act::Window(w)),
            _ => None,
        };
        if let Some(to) = to {
            let s = ui.spot(r, &label(), round, to);
            if window.is_some() {
                s.role = Role::Radio(chosen);
            }
            s.tip = (!n.label.is_empty() && n.label != n.text).then(|| n.label.clone());
        }
    }
    match n.kind {
        Kind::Text | Kind::Heading => text(ui, n, r, ink(c.text), matches!(x.w, What::Island(_)) && upright(st)),
        Kind::Icon => {
            if let Some(gl) = n.icon {
                ui.p.icon(gl.0, r, n.size.unwrap_or(16.0), ink(c.text));
            }
        }
        Kind::Badge => {
            let (size, weight) = n.font();
            if n.background.is_none() {
                ui.p.fill(r, r.h / 2.0, c.accent);
            }
            ui.center(&n.text, r, size, weight, ink(if n.background.is_none() { c.on_accent } else { c.text }));
        }
        Kind::Divider => ui.p.fill(r, 0.0, ink(c.track)),
        Kind::Progress => {
            ui.p.fill(r, r.h / 2.0, c.track);
            if n.value > 0.0 {
                ui.p.fill(rect(r.x, r.y, (r.w * n.value).max(r.h).min(r.w), r.h), r.h / 2.0, ink(c.accent));
            }
        }
        Kind::Ring => {
            let d = r.w.min(r.h);
            let width = (d * 0.11).max(2.4);
            ui.p.ring(r.cx(), r.cy(), (d - width) / 2.0, width, n.value, ink(c.accent), c.track);
            match n.icon {
                Some(gl) => ui.p.icon(gl.0, r, d * 0.4, c.text),
                None => ui.center(&n.text, r.inset(width, 0.0), (d * 0.27).clamp(8.0, 30.0), 600, c.text),
            }
        }
        Kind::Chart => ui.p.chart(r.inset(0.0, 2.0), &scaled(&n.values), 1.8, ink(c.accent), true),
        Kind::Image => match picture(&e.dir, &n.src, PICTURE).map(|k| st.icon(&k)) {
            Some(Some(b)) => ui.p.image(&b, r, round.min(r.w / 2.0).min(r.h / 2.0), 1.0),
            Some(None) => ui.p.fill(r, round, c.track),
            None => ui.p.icon('\u{E8B9}', r, (r.h * 0.5).min(24.0), c.faint),
        },
        // Only what is known anyway. Anything else could be a file on somebody else's server.
        Kind::AppIcon if st.apps.iter().any(|a| a.id == n.app) || st.owner.values().any(|o| *o == n.app) => ui.picture(&IconRef::App(n.app.clone()), r),
        Kind::AppIcon => letter(ui.p, &c, &n.app, r),
        Kind::Window => {
            ui.plate(r, round, c.card);
            if let Some(w) = window {
                let live = !x.inside && st.wins.iter().any(|x| x.hwnd == w && !x.minimized);
                if !live {
                    let id = st.owner.get(&w).cloned().unwrap_or_default();
                    ui.picture(&IconRef::App(id), r.center(48.0f32.min(r.w * 0.6), 48.0f32.min(r.h * 0.6)));
                }
                if !x.inside {
                    ui.out.thumbs.push((w, r));
                }
            }
        }
        Kind::Canvas => canvas(ui, n, r),
        Kind::Empty => ui.empty(r, n.icon.map_or(g::INFO, |i| i.0), &n.text, &n.sub),
        Kind::ListRow => {
            let pad = n.pad.unwrap_or(10.0);
            let mut a = r.inset(pad, 0.0);
            // What it holds stands at the right, and the words end before it.
            if let Some(first) = v.tree.kids[i].iter().filter_map(|k| x_of(x.v, *k as usize)).reduce(f32::min) {
                let shift = r.x - x_of(x.v, i).unwrap_or(r.x);
                a.w = (first + shift - 8.0 - a.x).max(0.0);
            }
            if let Some(gl) = n.icon {
                ui.p.icon(gl.0, a.cut_left(18.0), 16.0, ink(c.dim));
                a.cut_left(10.0);
            }
            let (size, weight) = n.font();
            if n.sub.is_empty() {
                ui.text(&n.text, a, size, weight, c.text);
            } else {
                let m = a.cy();
                ui.text(&n.text, rect(a.x, m - 18.0, a.w, 19.0), size, weight.max(500), c.text);
                ui.text(&n.sub, rect(a.x, m + 1.0, a.w, 17.0), 12.0, 400, c.dim);
            }
        }
        Kind::Button => {
            let look = match n.look {
                Look::Primary => Button::Primary,
                Look::Normal => Button::Normal,
                Look::Quiet => Button::Quiet,
            };
            let to = window.map_or_else(|| act(n.click, None), |w| if n.click.is_some() { act(n.click, None) } else { Act::Window(w) });
            let s = ui.button(r, n.icon.map(|i| i.0), &n.text, look, to);
            if !n.label.is_empty() {
                (s.label, s.tip) = (n.label.clone(), Some(n.label.clone()));
            }
        }
        Kind::IconButton => {
            let to = act(n.click, None);
            if let Some(gl) = n.icon {
                ui.p.icon(gl.0, r, (r.h * 0.47).round(), ink(c.dim));
            }
            let s = ui.spot(r, &n.label, n.radius.unwrap_or(r.h / 2.0), to);
            s.tip = (!n.label.is_empty()).then(|| n.label.clone());
        }
        Kind::Toggle => {
            let to = act(n.change.or(n.click), Some((!n.on).into()));
            if !n.text.is_empty() {
                let (size, weight) = n.font();
                ui.text(&n.text, rect(r.x, r.y, r.w - 52.0, r.h), size, weight, ink(c.text));
            }
            ui.toggle(r, 0.0, 12.0, n.on, &label(), to);
        }
        Kind::Slider => {
            let id = mark(x.name, i, n);
            let value = st.exts.slid.filter(|s| (s.0, s.1) == (e.name, id)).map_or(n.value, |s| s.2);
            ui.slider(r, value, n.icon.map(|i| i.0), &label(), Slide::Ext(e.name, id));
        }
        Kind::Field => ui.field(r, Field::Ext(e.name, mark(x.name, i, n)), &n.placeholder, n.icon.map(|i| i.0), n.font().0),
        Kind::Segments => {
            let items: Vec<_> = n.items.iter().enumerate().map(|(k, o)| (o.label.clone(), o.chosen, act(n.change, Some(k.into())))).collect();
            if !items.is_empty() {
                ui.segments(r, &items);
            }
        }
        Kind::Column | Kind::Row | Kind::Grid | Kind::Card | Kind::Scroll | Kind::Spacer | Kind::Unknown => {}
    }
}
/// How far from the left a piece was put.
fn x_of(v: &View, i: usize) -> Option<f32> {
    v.laid.borrow().as_ref()?.1.placed.iter().find(|p| p.node == i).map(|p| p.r.x)
}
fn text(ui: &Ui, n: &Node, r: Rect, color: smooth_core::color::Color, narrow: bool) {
    let (mut size, weight) = n.font();
    let wrap = n.lines.unwrap_or(1) > 1;
    if narrow && !wrap {
        // Small letters say more than half of the word.
        size = (size * r.w / ui.p.measure(&n.text, size, weight).max(1.0)).min(size).max(size.min(9.0));
    }
    ui.p.text(&n.text, if wrap { rect(r.x, r.y, r.w, r.h + 1.0) } else { r }, TextStyle { size, weight, align: side(n.align.unwrap_or_default()), color, wrap });
}
/// Any numbers, as parts of the highest one. Those that are parts already stay what they are.
fn scaled(v: &[f32]) -> Vec<f32> {
    let (low, high) = v.iter().fold((0.0f32, 1.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
    v.iter().map(|v| (v - low) / (high - low)).collect()
}
/// The key of a picture that lies in the folder of the extension.
fn picture(dir: &Path, src: &str, kind: &str) -> Option<String> {
    manifest::is_picture(src).then(|| format!("{kind}{}", dir.join(src.replace('/', "\\")).display()))
}
/// By what people know it again: its icon, or else the first letter of its name on a colour that it always has.
pub fn sign(ui: &Ui, dir: &Path, m: &Manifest, r: Rect) {
    face(ui, m.icon.as_deref().filter(|f| manifest::is_picture(f)).map(|f| dir.join(f.replace('/', "\\"))).as_deref(), &m.id, &m.name, r);
}
/// The same for one that is only in the list, whose picture may not be here yet.
pub fn face(ui: &Ui, icon: Option<&Path>, id: &str, name: &str, r: Rect) {
    let round = r.h * 0.24;
    if let Some(Some(b)) = icon.map(|f| ui.st.icon(&format!("{PICTURE}{}", f.display()))) {
        return ui.p.image(&b, r, round, 1.0);
    }
    const COLOURS: [u32; 8] = [0x4f7cff, 0x8b5cf6, 0xd9469c, 0xe0533d, 0xc97a10, 0x2f9e5b, 0x128c9c, 0x64748b];
    let sum = id.bytes().fold(0usize, |s, b| s.wrapping_mul(31).wrapping_add(b as usize));
    let c = rgb(COLOURS[sum % COLOURS.len()]);
    ui.p.fill_gradient(r, round, &[(0.0, c.mix(Color::WHITE, 0.16)), (1.0, c)], false);
    let first = name.chars().next().unwrap_or('?').to_uppercase().collect::<String>();
    ui.center(&first, r, r.h * 0.5, 600, Color::WHITE);
}
/// The wide picture, if it has one and that is there by now. What is too much above and below is left out.
pub fn banner(ui: &Ui, dir: &Path, m: &Manifest, r: Rect) {
    if let Some(k) = m.banner.as_deref().and_then(|f| picture(dir, f, BANNER)) {
        match ui.st.icon(&k) {
            Some(b) => ui.p.image(&b, r, 14.0, 1.0),
            None => ui.p.fill(r, 14.0, ui.c.card),
        }
    }
}

/// Drawn by hand, so nobody turns it around where one reads from right to left.
fn canvas(ui: &mut Ui, n: &Node, r: Rect) {
    let c = ui.c;
    ui.p.clip(r);
    ui.p.inner(r, |p| {
        p.mirror(false);
        for s in &n.strokes {
            match s {
                Stroke::Line { from, to, width, color } => p.line(*from, *to, *width, color.color(&c)),
                Stroke::Rect { at: [x, y, w, h], radius, width, color } if *width > 0.0 => p.stroke(rect(*x, *y, *w, *h), *radius, *width, color.color(&c)),
                Stroke::Rect { at: [x, y, w, h], radius, color, .. } => p.fill(rect(*x, *y, *w, *h), *radius, color.color(&c)),
                Stroke::Circle { at, r, width, color } if *width > 0.0 => p.arc(at[0], at[1], r - width / 2.0, *width, 0.0, 1.0, color.color(&c)),
                Stroke::Circle { at, r, color, .. } => p.circle(at[0], at[1], *r, color.color(&c)),
                Stroke::Arc { at, r, from, to, width, color } => p.arc(at[0], at[1], *r, *width, from / 360.0, to / 360.0, color.color(&c)),
                Stroke::Shape { points, color } => p.contours(&[points.iter().map(|q| (q[0], q[1])).collect()], p.area(), color.color(&c)),
                Stroke::Text { at, text, size, weight, align, color } => {
                    // As wide as it needs, around the point or to one side of it.
                    let w = p.measure(text, *size, weight.number()).ceil() + 2.0;
                    let x = match align {
                        node::Align::Start => at[0],
                        node::Align::Center => at[0] - w / 2.0,
                        node::Align::End => at[0] - w,
                    };
                    p.text(text, rect(x, at[1] - size, w, size * 2.0), Ui::style(*size, weight.number(), color.color(&c), side(*align)));
                }
            }
        }
    });
    ui.p.unclip();
}

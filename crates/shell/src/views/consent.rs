//! Before an extension comes in: who made it, what it will be able to do, and that nobody has looked at it. One that could learn
//! a lot about somebody is asked about twice.
use crate::ext::{rights, Offer};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const W: f32 = 460.0;
const PAD: f32 = 22.0;
const HEAD: f32 = 46.0;
const FOOT: f32 = 38.0;
/// The picture above everything, if it has one.
const BANNER: f32 = 156.0;
/// What an extension can do scrolls when there is more of it.
const MOST: f32 = 380.0;

enum Line {
    Text(String),
    Head(&'static str),
    /// Its sign, and whether it is one to think about.
    Right(char, String, bool),
    /// On a ground of its own.
    Warning(String),
    /// Somebody has read it.
    Read(String),
}

fn lines(o: &Offer) -> Vec<Line> {
    let m = &o.manifest;
    let all = rights(m);
    if o.sure {
        let mut v = vec![Line::Text(tr("After this, {} can do all of this at any time, without asking again:").replace("{}", &m.name))];
        v.extend(all.into_iter().filter(|r| r.2).map(|(g, t, bad)| Line::Right(g, t, bad)));
        v.push(Line::Warning(tr("Nobody at Smooth has checked it. What it learns could end up with a stranger. Add it only if you know who made it and trust them.").into()));
        return v;
    }
    let mut v = vec![];
    if !m.description.is_empty() {
        v.push(Line::Text(m.description.clone()));
    }
    if all.is_empty() {
        let nothing = if m.main.is_none() { tr("It only changes how things look.") } else { tr("It asks for nothing: it sees only what you do with it.") };
        v.push(Line::Text(nothing.into()));
    } else {
        v.push(Line::Head(tr("It can:")));
        v.extend(all.into_iter().map(|(g, t, bad)| Line::Right(g, t, bad)));
    }
    if o.verified == Some(true) {
        v.push(Line::Read(tr("Verified: we have read the code of this version. That is no promise that it has no mistakes.").into()));
        return v;
    }
    v.push(Line::Warning(tr("This extension has not been checked. It cannot open your files or start programs, but it may not work as it should, or do something you do not want.").into()));
    v
}
/// Each line with its place in a column of this width, and the height of them all.
fn places(sh: &Shared, o: &Offer, w: f32) -> (Vec<(Line, Rect)>, f32) {
    let (mut y, mut after_text) = (0.0, false);
    let tall = |t: &str, size, weight, w| sh.measure(t, size, weight, Some(w)).1.ceil();
    let all = lines(o).into_iter().enumerate().map(|(i, l)| {
        let (gap, h) = match &l {
            Line::Text(t) => (10.0, tall(t, 13.0, 400, w)),
            Line::Head(_) => (16.0, 18.0),
            Line::Right(_, t, _) => (if after_text { 12.0 } else { 4.0 }, tall(t, 13.0, 400, w - 52.0) + 16.0),
            Line::Warning(t) | Line::Read(t) => (14.0, tall(t, 12.5, 400, w - 54.0) + 22.0),
        };
        after_text = matches!(l, Line::Text(_));
        y += if i > 0 { gap } else { 0.0 };
        let at = rect(0.0, y, w, h);
        y += h;
        (l, at)
    });
    (all.collect(), y)
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let h = st.exts.offer.as_ref().map_or(0.0, |o| places(sh, o, W - 2.0 * PAD).1);
    (W, (PAD + banner(st) + HEAD + 16.0 + h.min(MOST) + 20.0 + FOOT + PAD - 2.0).min(ctx.h - 24.0))
}

/// How much room that takes. The second question has none: there it is about something else.
fn banner(st: &State) -> f32 {
    st.exts.offer.as_ref().filter(|o| !o.sure && o.manifest.banner.is_some()).map_or(0.0, |_| BANNER + 16.0)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(o) = &st.exts.offer else { return };
    let m = &o.manifest;
    let mut a = ui.p.area().inset(PAD, PAD);
    if banner(st) > 0.0 {
        super::ext::banner(ui, &o.dir, m, a.cut_top(BANNER));
        a.cut_top(16.0);
    }
    let mut head = a.cut_top(HEAD);
    let sign = head.cut_left(46.0).center(44.0, 44.0);
    if o.sure {
        ui.p.fill(sign, 14.0, c.warn.alpha(0.2));
        ui.p.icon(g::WARN, sign, 21.0, c.warn);
    } else {
        super::ext::sign(ui, &o.dir, m, sign);
    }
    head.cut_left(14.0);
    let title = match (o.sure, o.more) {
        (true, _) => tr("Are you sure?").to_string(),
        (_, true) => tr("Let {} in again?").replace("{}", &m.name),
        _ => tr("Add {}?").replace("{}", &m.name),
    };
    ui.text(&title, rect(head.x, head.y + 1.0, head.w, 25.0), 19.0, 600, c.text);
    // The id says more than a name that anybody can write there.
    let by = [m.author.as_str(), &m.id, &m.version].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    ui.text(&by, rect(head.x, head.y + 26.0, head.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(16.0);
    let mut foot = a.cut_bottom(FOOT - 2.0);
    a.cut_bottom(20.0);
    let h = places(ui.p.shared(), o, a.w).1;
    ui.out.body = Some((a, h));
    let mut last = |label: &str, kind, act| {
        let w = (ui.p.measure(label, 13.0, 600) + 36.0).max(96.0);
        ui.button(foot.cut_right(w), None, label, kind, act);
        foot.cut_right(6.0);
    };
    // The safe way out is the one that catches the eye when it matters.
    if o.sure {
        last(tr("Cancel"), Kind::Primary, Act::Close);
        last(tr("Add it anyway"), Kind::Quiet, Act::Consent);
    } else {
        last(tr("Add"), Kind::Primary, Act::Consent);
        last(tr("Cancel"), Kind::Normal, Act::Close);
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(o) = &st.exts.offer else { return };
    let w = ui.p.area().w;
    for (l, at) in places(ui.p.shared(), o, w).0 {
        match l {
            Line::Text(t) => drop(ui.para(&t, at, 13.0, c.text)),
            Line::Head(t) => ui.text(t, at, 12.5, 600, c.dim),
            Line::Right(glyph, t, bad) => {
                ui.plate(at, 11.0, c.card);
                ui.p.icon(glyph, rect(at.x + 12.0, at.y, 18.0, at.h), 15.0, if bad { c.warn } else { c.accent });
                ui.para(&t, rect(at.x + 42.0, at.y + 8.0, at.w - 52.0, at.h - 16.0), 13.0, c.text);
            }
            Line::Warning(ref t) | Line::Read(ref t) => {
                let (glyph, color) = if matches!(l, Line::Read(_)) { (g::CHECK, c.good) } else { (g::WARN, c.warn) };
                ui.plate(at, 12.0, color.alpha(0.13));
                ui.p.icon(glyph, rect(at.x + 12.0, at.y + 11.0, 18.0, 18.0), 15.0, color);
                ui.para(t, rect(at.x + 42.0, at.y + 11.0, at.w - 54.0, at.h - 22.0), 12.5, c.text);
            }
        }
    }
}

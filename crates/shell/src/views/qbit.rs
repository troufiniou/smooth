//! qBittorrent, as qui tells it: the panel above its island.
use super::bar::speed;
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::{decimal_comma, plural, span, tr};
use smooth_core::qui::{Flow, Instance, Lists, Torrent, Trouble, ROWS};
use smooth_core::{rect, Rect};

const W: f32 = 420.0;
const CHART: f32 = 104.0;
const CARDS: f32 = 66.0;
const PART: f32 = 26.0;
/// So many instances have a line of their own.
const PARTS: usize = 6;
const ROW: f32 = 54.0;
/// The bar of a torrent that is not complete.
const DONE: f32 = 12.0;
const GAP: f32 = 10.0;

pub fn size(st: &State, max: f32) -> (f32, f32) {
    if !known(st) {
        return (W, 300.0f32.min(max));
    }
    let list = 4.0 * (ROW + DONE);
    (W, (PAD * 2.0 + 30.0 + CHART + GAP + CARDS + GAP + parts_height(st) + 34.0 + GAP + list + GAP + 34.0).min(max))
}
/// Whether there are numbers to show, even if they are still on their way.
fn known(st: &State) -> bool {
    st.has_qui() && st.qui.trouble.is_none()
}
/// One line for each instance; with only one there is nothing to tell apart.
fn parts(st: &State) -> Vec<&(Instance, Option<Flow>)> {
    let mut v: Vec<_> = st.qui.now.iter().flat_map(|l| &l.parts).collect();
    if v.len() < 2 {
        return vec![];
    }
    // The ones in trouble are not left out.
    if v.len() > PARTS {
        v.sort_by_key(|p| p.1.is_some());
        v.truncate(PARTS);
    }
    v
}
fn parts_height(st: &State) -> f32 {
    match parts(st).len() {
        0 => 0.0,
        n => n as f32 * PART + 14.0 + GAP,
    }
}

/// What is wrong, in words.
pub fn reason(t: Trouble) -> String {
    match t {
        Trouble::Silent => tr("Nobody answers at this address"),
        Trouble::Certificate => tr("Windows does not trust its certificate"),
        Trouble::Key => tr("The API key was refused"),
        Trouble::Forbidden => tr("The API key may not read enough"),
        Trouble::Stranger => tr("This is not the address of qui"),
        Trouble::Nothing => tr("qui has no active instance"),
        Trouble::Down => tr("qui does not reach qBittorrent"),
        Trouble::Code(n) => return tr("qui answered with error {}").replace("{}", &n.to_string()),
    }
    .into()
}
/// How the connection is, for the settings.
pub fn state(st: &State) -> String {
    let there = st.qui.now.as_ref().map_or(0, |l| l.parts.iter().filter(|p| p.1.is_some()).count());
    match st.qui.trouble {
        Some(t) => reason(t),
        None if there > 0 => format!("{} · {}", tr("Connected"), plural(there as u64, "instance", "instances")),
        None => tr("Asking…").into(),
    }
}
/// What the island says, in words.
pub fn detail(st: &State) -> String {
    match (&st.qui.now, st.qui.trouble) {
        _ if !st.has_qui() => tr("Not connected").into(),
        (_, Some(t)) => reason(t),
        (Some(l), _) => format!("{} {}, {} {}", tr("Download"), speed(&st.cfg.bar, l.sum.down as f64), tr("Upload"), speed(&st.cfg.bar, l.sum.up as f64)),
        _ => String::new(),
    }
}
pub fn ratio(v: Option<f64>) -> String {
    let Some(v) = v else { return "–".into() };
    let s = if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.2}") };
    if decimal_comma() {
        s.replace('.', ",")
    } else {
        s
    }
}

pub fn draw(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let settings = Act::Open(What::Settings(Page::Feeds));
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let look = st.qui.now.as_ref().filter(|_| known(st));
    let lists = look.and_then(|l| l.lists.as_ref());
    if let Some(l) = lists.filter(|l| l.total > 0) {
        let mut s = plural(l.total, "torrent", "torrents");
        if l.broken > 0 {
            s = format!("{s} · {}", plural(l.broken, "with an error", "with errors"));
        }
        ui.right(&s, rect(a.x + 110.0, a.y, a.w - 110.0 - 34.0, 24.0), 12.5, 400, if l.broken > 0 { c.warn } else { c.dim });
    }
    title(ui, &mut a, "qBittorrent", "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), settings.clone());
    if !known(st) {
        let foot = a.cut_bottom(36.0);
        match st.qui.trouble.filter(|_| st.has_qui()) {
            Some(t) => {
                ui.empty(a, g::OFFLINE, tr("No numbers from qui"), &reason(t));
                ui.button(foot, None, tr("Try again"), Kind::Normal, Act::AskQui);
            }
            None => {
                ui.empty(a, g::TRAFFIC, tr("Not connected"), tr("Enter the address of qui and an API key"));
                ui.button(foot, None, tr("Open settings"), Kind::Normal, settings);
            }
        }
        return;
    }
    let sum = look.map(|l| l.sum).unwrap_or_default();

    let r = a.cut_top(CHART);
    a.cut_top(GAP);
    ui.card(r);
    let points = st.qui.history.points();
    let peak = points.iter().flat_map(|p| [p.0, p.1]).max().unwrap_or(0).max(64 * 1024) as f32;
    for (v, col, fill) in [(points.iter().map(|p| p.0 as f32 / peak).collect::<Vec<_>>(), c.accent, true), (points.iter().map(|p| p.1 as f32 / peak).collect(), c.good, false)] {
        ui.p.chart(rect(r.x + 12.0, r.y + 22.0, r.w - 24.0, r.h - 34.0), &v, 2.0, col, fill);
    }
    ui.right(&format!("{} · {}", span(300), speed(&st.cfg.bar, peak as f64)), rect(r.x, r.y + 5.0, r.w - 12.0, 14.0), 10.5, 400, c.faint);

    let row = a.cut_top(CARDS).columns(3, 8.0);
    a.cut_top(GAP);
    let session = |ui: &Ui, n: u64| {
        let s = format!("{} {}", tr("Session"), bytes(n));
        // Where the word is long, the number matters more.
        if ui.p.measure(&s, 10.5, 400) > row[0].w - 18.0 {
            bytes(n)
        } else {
            s
        }
    };
    let cards = [
        (tr("Download"), speed(&st.cfg.bar, sum.down as f64), session(ui, sum.session.0), Some(c.accent)),
        (tr("Upload"), speed(&st.cfg.bar, sum.up as f64), session(ui, sum.session.1), Some(c.good)),
        (tr("Ratio"), ratio(sum.ratio()), if sum.ever.is_some() { tr("Total") } else { tr("Session") }.into(), None),
    ];
    for (r, (l, v, sub, col)) in row.into_iter().zip(cards) {
        ui.card(r);
        let mut x = r.x + 12.0;
        if let Some(col) = col {
            ui.p.circle(x + 3.5, r.y + 17.0, 3.5, col);
            x += 13.0;
        }
        ui.text(l, rect(x, r.y + 9.0, r.right() - x - 6.0, 16.0), 11.5, 400, c.dim);
        ui.text(&v, rect(r.x + 12.0, r.y + 25.0, r.w - 18.0, 20.0), 14.5, 600, c.text);
        ui.text(&sub, rect(r.x + 12.0, r.y + 46.0, r.w - 18.0, 14.0), 10.5, 400, c.faint);
    }

    let parts = parts(st);
    if !parts.is_empty() {
        let r = a.cut_top(parts_height(st) - GAP);
        a.cut_top(GAP);
        ui.card(r);
        let mut q = r.inset(14.0, 7.0);
        for (i, f) in parts {
            let mut l = q.cut_top(PART);
            let (s, col) = match f {
                Some(f) => (format!("↓ {}   ↑ {}", speed(&st.cfg.bar, f.down as f64), speed(&st.cfg.bar, f.up as f64)), c.dim),
                None => (tr("Does not answer").into(), c.warn),
            };
            let w = ui.p.measure(&s, 12.0, 400) + 4.0;
            ui.right(&s, l.cut_right(w), 12.0, 400, col);
            l.cut_right(8.0);
            ui.text(&i.name, l, 12.5, 600, c.text);
        }
    }

    let down = st.qui.downloads;
    let tab = |on: bool, label: &str, v: Option<&Vec<Torrent>>| {
        let n = v.map_or(String::new(), |v| if v.len() >= ROWS { format!(" {ROWS}+") } else { format!(" {}", v.len()) });
        (format!("{label}{n}"), down == on, Act::Torrents(on))
    };
    ui.segments(a.cut_top(34.0), &[tab(false, tr("Uploads"), lists.map(|l| &l.uploads)), tab(true, tr("Downloads"), lists.map(|l| &l.downloads))]);
    a.cut_top(GAP);

    let mut foot = a.cut_bottom(34.0);
    a.cut_bottom(GAP);
    let w = ui.p.measure(tr("Open qui"), 13.0, 600) + 50.0;
    ui.button(foot.cut_right(w), Some(g::GLOBE), tr("Open qui"), Kind::Normal, Act::Url(st.cfg.qui.url.clone()));
    foot.cut_right(8.0);
    if let Some((d, u)) = sum.ever {
        ui.text(&format!("{}   ↓ {}   ↑ {}", tr("Total"), bytes(d), bytes(u)), foot, 11.5, 400, c.dim);
    }

    let rows = lists.map(|l| shown(st, l));
    match rows {
        Some([]) => ui.center(if down { tr("Nothing is coming in") } else { tr("Nothing is going out") }, a, 12.5, 400, c.faint),
        Some(v) => ui.out.body = Some((a, v.len() as f32 * row_height(down))),
        None => {}
    }
}
fn shown<'a>(st: &State, l: &'a Lists) -> &'a [Torrent] {
    if st.qui.downloads {
        &l.downloads
    } else {
        &l.uploads
    }
}
fn row_height(downloads: bool) -> f32 {
    if downloads {
        ROW + DONE
    } else {
        ROW
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c, mut a) = (ui.st, ui.c, ui.p.area());
    let Some(look) = &st.qui.now else { return };
    let Some(lists) = &look.lists else { return };
    let down = st.qui.downloads;
    for t in shown(st, lists) {
        let r = a.cut_top(row_height(down)).inset(0.0, 3.0);
        let place = look.parts.iter().find(|p| p.0.id == t.instance).filter(|_| look.parts.len() > 1).map(|p| p.0.name.clone());
        let mut facts = if down {
            vec![super::bar::percent(t.done), t.left.map_or(String::new(), span), plural(t.seeds, "seed", "seeds")]
        } else {
            vec![format!("{} {}", tr("Ratio"), ratio(Some(t.ratio))), tr("{} sent").replace("{}", &bytes(t.sent)), plural(t.peers, "peer", "peers")]
        };
        facts.extend(place);
        facts.retain(|f| !f.is_empty());
        let (v, col) = if down { (t.down, c.accent) } else { (t.up, c.good) };
        let v = speed(&st.cfg.bar, v as f64);
        let s = ui.spot(r, &t.name, 12.0, Act::Url(format!("{}/instances/{}", st.cfg.qui.url, t.instance)));
        s.detail = format!("{v}, {}", facts.join(", "));
        let q = r.inset(10.0, 5.0);
        let mut l = rect(q.x, q.y, q.w, 20.0);
        let w = ui.p.measure(&v, 12.5, 600) + 4.0;
        ui.right(&v, l.cut_right(w), 12.5, 600, col);
        l.cut_right(10.0);
        ui.text(&t.name, l, 13.0, 400, c.text);
        ui.text(&facts.join(" · "), rect(q.x, q.y + 20.0, q.w, 17.0), 11.5, 400, c.faint);
        if down {
            let b = rect(q.x, q.bottom() - 7.0, q.w, 5.0);
            ui.p.fill(b, 2.5, c.track);
            ui.p.fill(rect(b.x, b.y, (b.w * t.done).max(5.0), b.h), 2.5, c.accent);
        }
    }
}

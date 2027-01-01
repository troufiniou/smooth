//! The call in Discord: what its island and the panel above it show.
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::date::countdown;
use smooth_core::i18n::{comma, tr};
use smooth_core::{rect, Rect};
use smooth_platform::audio::Device;
use smooth_platform::call::{Now, STEPS};

const W: f32 = 384.0;
const HEAD: f32 = 44.0;
const METER: f32 = 26.0;
const KEYS: f32 = 56.0;
/// The card with the call itself.
const CARD: f32 = 14.0 * 2.0 + HEAD + 12.0 + 2.0 * METER + 12.0 + KEYS;
const GAP: f32 = 8.0;
const HEADING: f32 = 26.0;
const ROW: f32 = 44.0;
const NOTE: f32 = 40.0;

/// What is written on the red of something that is off.
pub fn on_red(ui: &Ui) -> Color {
    if ui.c.edge.is_some() {
        return ui.c.on_accent;
    }
    if ui.c.dark {
        smooth_core::color::rgb(0x2a0a0a)
    } else {
        Color::WHITE
    }
}
/// Discord, whatever other programs there are.
pub fn picture(ui: &Ui, call: &Now, r: Rect) {
    ui.picture(&IconRef::App(app_of(ui.st, call)), r);
}
/// The app whose windows the program has, or the program itself.
fn app_of(st: &State, call: &Now) -> String {
    let owner = st.wins.iter().find(|w| w.exe == call.exe).and_then(|w| st.owner.get(&w.hwnd));
    owner.unwrap_or(&call.exe).clone()
}
/// The switch for the microphone or the sound: its sign, whether it is off, what it is called, and what a click does.
pub fn switch(call: &Now, input: bool) -> (char, bool, &'static str, Act) {
    if input {
        let off = call.muted.microphone;
        (if off { g::MIC_OFF } else { g::MIC }, off, tr("Microphone"), Act::CallMicrophone(!off))
    } else {
        (g::HEADPHONES, call.muted.sound, tr("Sound"), Act::CallSound(!call.muted.sound))
    }
}
/// A sign, with a line through it if there is none for the opposite.
pub fn sign(ui: &Ui, glyph: char, crossed: bool, r: Rect, size: f32, col: Color) {
    ui.p.icon(glyph, r, size, col);
    if crossed {
        let (h, w) = (size * 0.56, size * 0.055);
        let line = [(-h - w, -h + w), (-h + w, -h - w), (h + w, h - w), (h - w, h + w)];
        ui.p.contours(&[line.map(|(x, y)| (x + size, y + size)).to_vec()], r.center(size * 2.0, size * 2.0), col);
    }
}
/// What the island says, in words.
pub fn detail(st: &State) -> String {
    let Some(call) = &st.call else { return String::new() };
    let mut v = vec![call.name.to_string(), countdown(call.seconds)];
    v.extend(call.muted.microphone.then(|| tr("Microphone off").into()));
    v.extend(call.muted.sound.then(|| tr("Sound off").into()));
    v.join(comma())
}

fn rows(all: &[Device]) -> f32 {
    HEADING + all.len().max(1) as f32 * ROW + GAP
}
pub fn size(st: &State, max: f32) -> (f32, f32) {
    let Some(call) = &st.call else { return (W, 200.0) };
    let note = if call.stubborn { NOTE } else { 0.0 };
    (W, (PAD * 2.0 + 30.0 + CARD + GAP + rows(&call.microphones) + rows(&call.outputs) - GAP + note).min(max))
}

pub fn draw(ui: &mut Ui, mut a: Rect) {
    title(ui, &mut a, tr("Call"), "");
    let Some(call) = &ui.st.call else { return };
    let c = ui.c;
    let r = a.cut_top(CARD);
    a.cut_top(GAP);
    ui.card(r);
    let mut q = r.inset(14.0, 14.0);
    let mut head = q.cut_top(HEAD);
    picture(ui, call, head.cut_left(HEAD));
    head.cut_left(12.0);
    ui.text(call.name, head.cut_top(23.0), 15.0, 600, c.text);
    let says = if call.leaving { tr("Hanging up…").to_string() } else { countdown(call.seconds) };
    ui.text(&says, head.cut_top(19.0), 13.0, 600, if call.leaving { c.dim } else { c.good });
    q.cut_top(12.0);
    for (name, off, n) in [
        (if call.muted.microphone { tr("Microphone off") } else { tr("You") }, call.muted.microphone, call.you),
        (if call.muted.sound { tr("Sound off") } else { tr("Others") }, call.muted.sound, call.others),
    ] {
        let mut l = q.cut_top(METER);
        ui.text(name, l.cut_left(110.0).inset(0.0, 3.0), 12.5, 400, if off { c.bad } else { c.text });
        l.cut_left(6.0);
        let step = l.w / STEPS as f32;
        for i in 0..STEPS {
            ui.p.fill(rect(l.x + i as f32 * step, l.cy() - 6.0, 2.5, 12.0), 1.25, if i < n { c.good } else { c.track });
        }
    }
    q.cut_top(12.0);
    let keys = q.columns(4, 8.0);
    for (r, input) in [(keys[0], true), (keys[1], false)] {
        let (glyph, off, label, act) = switch(call, input);
        let word = if off { tr("Off") } else { label };
        key(ui, r, (glyph, off && !input), word, off, act).role = Role::Toggle(!off);
        if let Some(s) = ui.out.spots.last_mut() {
            s.label = label.into();
        }
    }
    key(ui, keys[2], (g::WINDOW, false), tr("Open"), false, Act::CallOpen);
    key(ui, keys[3], (g::HANG_UP, false), tr("Hang up"), true, if call.leaving { Act::None } else { Act::HangUp });

    if call.stubborn {
        let r = a.cut_bottom(NOTE);
        ui.para(tr("Discord is set to a certain device. Choose its default device there, and it follows what you choose here."), rect(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 4.0), 11.5, c.warn);
    }
    ui.out.body = Some((a, rows(&call.microphones) + rows(&call.outputs) - GAP));
}
/// One of the large keys, with a word below its sign.
fn key<'u>(ui: &'u mut Ui, r: Rect, (glyph, crossed): (char, bool), word: &str, red: bool, act: Act) -> &'u mut Spot {
    let col = if red { on_red(ui) } else { ui.c.text };
    if red {
        ui.p.fill(r, 14.0, ui.c.bad);
    } else {
        ui.plate(r, 14.0, ui.c.track);
    }
    sign(ui, glyph, crossed, rect(r.x, r.y + 9.0, r.w, 20.0), 17.0, col);
    ui.center(word, rect(r.x + 3.0, r.bottom() - 24.0, r.w - 6.0, 16.0), 11.5, 600, col);
    ui.spot(r, word, 14.0, act)
}

/// The devices to speak into and to listen on.
pub fn body(ui: &mut Ui) {
    let Some(call) = &ui.st.call else { return };
    let (c, mut a) = (ui.c, ui.p.area());
    for (name, all, used, input) in [(tr("Speak into"), &call.microphones, &call.microphone, true), (tr("Listen on"), &call.outputs, &call.output, false)] {
        ui.text(name, a.cut_top(HEADING).inset(4.0, 3.0), 12.5, 600, c.dim);
        let card = a.cut_top(all.len().max(1) as f32 * ROW);
        a.cut_top(GAP);
        ui.card(card);
        let mut list = card;
        for d in all {
            let r = list.cut_top(ROW);
            let (on, mut l) = (d.id == *used, r.inset(14.0, 0.0));
            let glyph = match () {
                _ if input => g::MIC,
                _ if d.headphones => g::HEADPHONES,
                _ => g::SPEAKER,
            };
            ui.p.icon(glyph, l.cut_left(18.0), 15.0, if on { c.accent } else { c.text });
            l.cut_left(12.0);
            let check = l.cut_right(20.0);
            if on {
                ui.p.fill(check.center(18.0, 18.0), 9.0, c.accent);
                ui.p.icon(g::CHECK, check, 10.0, c.on_accent);
            }
            l.cut_right(8.0);
            ui.text(&d.name, l, 13.0, if on { 600 } else { 400 }, c.text);
            ui.spot(r.inset(3.0, 3.0), &d.name, 13.0, Act::CallDevice(d.id.clone())).role = Role::Radio(on);
        }
    }
}

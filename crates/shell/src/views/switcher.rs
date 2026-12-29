//! Alt+Tab: live pictures of every window, numbered, filtered by typing.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::SwitcherLook;
use smooth_core::deck::{self, around_all, Card, Deck, Pose};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 16.0;
const HEAD: f32 = 32.0;
/// Below the cards that stand in depth: which one is chosen.
const FOOT: f32 = 44.0;

/// Columns and tile size for `n` windows on this screen.
fn grid(n: usize, ctx: Ctx) -> (usize, f32, f32) {
    let n = n.max(1);
    let room = (ctx.w * 0.86 - 2.0 * PAD, ctx.h * 0.74 - 2.0 * PAD);
    let tile = |cols: usize| (room.0 / cols as f32).min(330.0).min((room.1 / n.div_ceil(cols) as f32 - HEAD) * 1.6);
    // Allow a small reduction in tile width to avoid an unnecessarily tall grid.
    // E.g. nine windows on a 1920x1080 screen fit 5+4 almost as large as 3+3+3.
    let most = (1..=n.min(9)).map(tile).fold(0.0, f32::max);
    let shape = |cols: usize| {
        let rows = n.div_ceil(cols);
        let w = tile(cols);
        let wide = cols as f32 * w / (rows as f32 * (w / 1.6 + HEAD));
        let empty = (cols * rows - n) as f32 / cols as f32;
        (wide / 2.6).ln().abs() + 0.75 * empty
    };
    let cols = (1..=n.min(9)).filter(|c| tile(*c) >= most * 0.95).min_by(|a, b| shape(*a).total_cmp(&shape(*b))).unwrap_or(1);
    let w = tile(cols);
    (cols, w, w / 1.6 + HEAD)
}

/// Column and row of the `i`th of `n` windows. A last row that is not full stands in the middle.
fn cell(i: usize, n: usize, cols: usize) -> (f32, f32) {
    let row = i / cols;
    let free = cols - (n - row * cols).min(cols);
    ((i % cols) as f32 + free as f32 / 2.0, row as f32)
}

/// Where all windows would stand whose cards can be seen, whichever is chosen, so that the panel keeps its size.
fn stage(n: usize, look: SwitcherLook, w: f32) -> Vec<Pose> {
    if look == SwitcherLook::Stack {
        return (0..n.min(deck::BEHIND)).map(|i| deck::stack(i, w)).collect();
    }
    let side = n.saturating_sub(1).min(deck::BESIDE) as isize;
    (-side..=side).map(|i| deck::flow(i, w)).collect()
}
/// The room of one card, how far away the eye is, and the space all of them need around the middle of the stage.
fn depth(n: usize, look: SwitcherLook, ctx: Ctx) -> ((f32, f32), f32, Rect) {
    let w = (ctx.w * if look == SwitcherLook::Stack { 0.36 } else { 0.29 }).min(ctx.h * 0.48 * 1.6).min(820.0).round();
    let (card, eye) = ((w, (w / 1.6).round()), 2.2 * w);
    let all: Vec<(f32, f32)> = stage(n, look, w).iter().flat_map(|p| p.corners(card, (0.0, 0.0), eye)).collect();
    (card, eye, around_all(&all))
}
/// The cards of `windows` when the one at `chosen` is in front.
fn cards(windows: &[isize], chosen: usize, look: SwitcherLook, w: f32) -> Vec<Card> {
    let n = windows.len();
    let card = |(i, window): (usize, &isize)| {
        if look == SwitcherLook::Stack {
            let place = (i + n - chosen % n) % n;
            // The last one is there even if it cannot be seen: the first one goes around to its place.
            return (place <= deck::BEHIND || place == n - 1).then(|| Card { window: *window, place, pose: deck::stack(place, w) });
        }
        let by = i as isize - chosen as isize;
        (by.unsigned_abs() <= deck::BESIDE + 1).then(|| Card { window: *window, place: by.unsigned_abs(), pose: deck::flow(by, w) })
    };
    windows.iter().enumerate().filter_map(card).collect()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let n = st.switch.len();
    let filter = if st.draft(Field::Filter).is_empty() { 0.0 } else { 40.0 };
    if n == 0 {
        return (380.0, 130.0 + filter);
    }
    if st.cfg.switcher.look != SwitcherLook::Grid {
        let (_, _, all) = depth(n, st.cfg.switcher.look, ctx);
        return ((all.w + 2.0 * PAD).max(260.0).ceil(), (all.h + 2.0 * PAD + FOOT + filter).ceil());
    }
    let (cols, w, h) = grid(n, ctx);
    ((cols as f32 * w + 2.0 * PAD).max(260.0), n.div_ceil(cols) as f32 * h + 2.0 * PAD + filter)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    if !st.draft(Field::Filter).is_empty() {
        let mut f = a.cut_top(34.0);
        a.cut_top(6.0);
        ui.p.icon(g::SEARCH, f.cut_left(28.0), 14.0, c.dim);
        ui.edit(f, Field::Filter, "", 14.0);
    }
    if st.switch.is_empty() {
        return ui.empty(a, g::WINDOW, tr("No windows"), if st.draft(Field::Filter).is_empty() { "" } else { tr("Nothing matches") });
    }
    if st.cfg.switcher.look != SwitcherLook::Grid {
        return in_depth(ui, a);
    }
    let (cols, w, h) = grid(st.switch.len(), ui.ctx);
    let left = a.cx() - cols as f32 * w / 2.0;
    let mut close = None;
    for (i, hwnd) in st.switch.iter().enumerate() {
        let Some(win) = st.wins.iter().find(|x| x.hwnd == *hwnd) else { continue };
        let id = st.owner.get(hwnd).cloned().unwrap_or_default();
        let (x, y) = cell(i, st.switch.len(), cols);
        let r = rect(left + x * w, a.y + y * h, w, h).inset(4.0, 4.0);
        let on = i == st.selected;
        if on {
            ui.out.ring = Some((r, 16.0));
        }
        let s = ui.spot(r, &win.title, 16.0, Act::Window(*hwnd));
        s.role = Role::Radio(on);
        // Where pointing does not choose, it still has to show what a click would hit.
        s.glow = st.cfg.switcher.by_click.then_some(16.0);
        let mut t = rect(r.x + 10.0, r.y + 5.0, r.w - 14.0, 22.0);
        ui.picture(&IconRef::App(id.clone()), t.cut_left(18.0).center(17.0, 17.0));
        t.cut_left(7.0);
        if st.pointed == Some(*hwnd) {
            close = Some((t.cut_right(24.0).center(24.0, 24.0), format!("{} {}", tr("Close"), win.title), *hwnd));
        } else if i < 9 {
            ui.center(&(i + 1).to_string(), t.cut_right(18.0), 11.0, 600, c.faint);
        }
        ui.text(&win.title, t, 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        let shot = rect(r.x + 7.0, r.y + 30.0, r.w - 14.0, r.h - 37.0);
        ui.plate(shot, 11.0, c.card);
        if win.minimized {
            // The window manager keeps the last picture of it, which covers this. One that was never open has none.
            ui.picture(&IconRef::App(id), shot.center(48.0, 48.0));
        }
        ui.out.thumbs.push((*hwnd, shot));
    }
    // Behind all the others, which keep their numbers while the pointer goes from one to the next.
    if let Some((r, label, hwnd)) = close {
        ui.icon_button(r, g::CLOSE, &label, Act::CloseWindow(hwnd));
    }
}

/// The windows as cards in perspective. The pictures are turned by the compositor and lie above all that is painted here.
fn in_depth(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let look = st.cfg.switcher.look;
    let chosen = st.selected.min(st.switch.len() - 1);
    let (card, eye, all) = depth(st.switch.len(), look, ui.ctx);
    let mut foot = a.cut_bottom(FOOT);
    foot.cut_top(12.0);
    let middle = (a.cx() - all.cx(), a.cy() - all.cy());
    let mut deck = Deck { middle, eye, size: card, cards: cards(&st.switch, chosen, look, card.0), count: st.switch.len(), round: look == SwitcherLook::Stack };
    deck.sort();
    // The nearest comes last and gets the click where two of them overlap.
    for k in deck.cards.iter().filter(|k| k.pose.opacity > 0.0) {
        let Some(win) = st.wins.iter().find(|x| x.hwnd == k.window) else { continue };
        let r = k.pose.bounds(card, middle, eye);
        if k.place == 0 && win.minimized {
            // The window manager keeps the last picture of it, which covers this. One that was never open has none.
            ui.picture(&IconRef::App(st.owner.get(&k.window).cloned().unwrap_or_default()), r.center(64.0, 64.0));
        }
        let s = ui.spot(r, &win.title, 9.0, Act::Window(k.window));
        s.role = Role::Radio(k.place == 0);
        // It would be hidden by the pictures.
        s.glow = None;
    }
    ui.out.deck = Some(deck);
    let hwnd = st.switch[chosen];
    let Some(win) = st.wins.iter().find(|x| x.hwnd == hwnd) else { return };
    let close = foot.cut_right(28.0).center(28.0, 28.0);
    // As much on the other side, so that the title stands in the middle.
    foot.cut_left(28.0);
    let wide = (ui.p.measure(&win.title, 14.0, 600).ceil() + 1.0 + 28.0).min(foot.w);
    let mut t = foot.center(wide, foot.h);
    let id = st.owner.get(&hwnd).cloned().unwrap_or_default();
    ui.picture(&IconRef::App(id), t.cut_left(20.0).center(20.0, 20.0));
    t.cut_left(8.0);
    ui.text(&win.title, t, 14.0, 600, c.text);
    ui.icon_button(close, g::CLOSE, &format!("{} {}", tr("Close"), win.title), Act::CloseWindow(hwnd));
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Draw the windows given as (window, app, minimized), and say which have a live picture.
    fn drawn(st: &mut State, windows: &[(isize, &str, bool)]) -> Vec<isize> {
        out(st, windows).thumbs.iter().map(|t| t.0).collect()
    }
    fn out(st: &mut State, windows: &[(isize, &str, bool)]) -> Out {
        use windows::Win32::System::WinRT::*;
        // The compositor wants one on its thread.
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
        for &(hwnd, id, minimized) in windows {
            st.wins.push(smooth_platform::wins::Win { hwnd, title: "Files".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized, monitor: 0 });
            st.owner.insert(hwnd, id.into());
            st.switch.push(hwnd);
        }
        let st = &*st;
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let (w, h) = size(st, ctx);
        let mut out = Out::default();
        let gfx = smooth_compose::Gfx::new().unwrap();
        gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
            p.inner(rect(0.0, 0.0, w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                draw(&mut ui);
                out = ui.done();
            })
        })
        .unwrap();
        out
    }
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        State::new(Default::default(), look)
    }
    #[test]
    fn minimized_windows_have_a_picture_too() {
        assert_eq!(drawn(&mut state(), &[(1, "", false), (2, "", true)]), [1, 2]);
    }
    #[test]
    fn the_window_under_the_pointer_can_be_closed() {
        let mut st = state();
        st.pointed = Some(1);
        let is = out(&mut st, &[(1, "", false), (2, "", false)]).spots.into_iter().map(|s| s.act).collect::<Vec<_>>();
        assert!(matches!(is[..], [Act::Window(1), Act::Window(2), Act::CloseWindow(1)]), "the windows keep their places");
    }
    #[test]
    fn a_chosen_icon_is_shown_here_too() {
        let mut st = state();
        st.cfg.bar.icons.insert("a".into(), r"C:\a.png".into());
        drawn(&mut st, &[(1, "a", false), (2, "b", false)]);
        let mut asked: Vec<String> = st.wanted.borrow_mut().drain().collect();
        asked.sort();
        assert_eq!(asked, [r"C:\a.png", "a", "b"], "its own one as well, until the chosen one is there");
    }

    #[test]
    fn windows_in_depth_fit_the_screen_and_the_panel() {
        for look in [SwitcherLook::Flow, SwitcherLook::Stack] {
            for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (3440.0, 1440.0), (960.0, 540.0)] {
                let ctx = Ctx { apps: 0, monitor: 0, w, h };
                for n in 1..30 {
                    let (card, eye, all) = depth(n, look, ctx);
                    assert!(all.w + 2.0 * PAD <= w * 0.92 && all.h + 2.0 * PAD + FOOT + 40.0 <= h * 0.8, "{look:?} {n} on {w}x{h}: {all:?}");
                    let windows: Vec<isize> = (1..=n as isize).collect();
                    for chosen in 0..n {
                        let cards = cards(&windows, chosen, look, card.0);
                        assert_eq!(cards.iter().find(|c| c.place == 0).map(|c| c.window), Some(windows[chosen]));
                        for c in cards.iter().filter(|c| c.pose.opacity > 0.0) {
                            let b = c.pose.bounds(card, (0.0, 0.0), eye);
                            assert!(b.x >= all.x - 0.1 && b.right() <= all.right() + 0.1 && b.y >= all.y - 0.1 && b.bottom() <= all.bottom() + 0.1, "{look:?} {n} {chosen}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_stack_goes_around_and_a_row_does_not() {
        let places = |chosen, look| cards(&[1, 2, 3, 4], chosen, look, 600.0).iter().map(|c| (c.window, c.place)).collect::<Vec<_>>();
        assert_eq!(places(1, SwitcherLook::Stack), [(1, 3), (2, 0), (3, 1), (4, 2)]);
        assert_eq!(places(1, SwitcherLook::Flow), [(1, 1), (2, 0), (3, 1), (4, 2)]);
    }

    #[test]
    fn in_depth_a_click_takes_the_card_in_front() {
        for look in [SwitcherLook::Flow, SwitcherLook::Stack] {
            let mut st = state();
            st.cfg.switcher.look = look;
            st.selected = 1;
            let out = out(&mut st, &[(1, "", false), (2, "", true), (3, "", false)]);
            let deck = out.deck.expect("cards");
            assert!(out.thumbs.is_empty() && deck.cards.len() == 3);
            let (x, y) = deck.front().unwrap().pose.bounds(deck.size, deck.middle, deck.eye).center_point();
            let hit = out.spots.iter().rev().find(|s| s.r.contains(x, y)).map(|s| s.act.clone());
            assert!(matches!(hit, Some(Act::Window(2))), "{look:?}");
            assert!(matches!(out.spots.last().unwrap().act, Act::CloseWindow(2)));
        }
    }

    #[test]
    fn any_number_of_windows_fits_the_screen() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (2560.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            for n in 1..60 {
                let (cols, tw, th) = grid(n, ctx);
                assert!(cols as f32 * tw + 2.0 * PAD <= w && n.div_ceil(cols) as f32 * th + 2.0 * PAD <= h * 0.8, "{n} on {w}x{h}");
                assert!(tw > 40.0, "{n} on {w}x{h}: {tw}");
            }
        }
    }

    #[test]
    fn a_short_last_row_stands_in_the_middle() {
        let cells = |n, cols| (0..n).map(|i| cell(i, n, cols)).collect::<Vec<_>>();
        assert_eq!(cells(5, 3), [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.5, 1.0), (1.5, 1.0)]);
        assert_eq!(cells(4, 2), [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]);
        assert_eq!(cells(1, 1), [(0.0, 0.0)]);
    }

    #[test]
    fn nine_windows_use_two_centered_rows_on_landscape_screens() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (2560.0, 1440.0), (3840.0, 2160.0)] {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            assert_eq!(grid(8, ctx).0, 4);
            let (cols, tw, th) = grid(9, ctx);
            assert_eq!(cols, 5);
            assert_eq!(cell(5, 9, cols), (0.5, 1.0));
            assert_eq!(cell(8, 9, cols), (3.5, 1.0));
            assert!(cols as f32 * tw + 2.0 * PAD <= w * 0.86 + 0.01);
            assert!(2.0 * th + 2.0 * PAD <= h * 0.74 + 0.01);
            assert_eq!(grid(10, ctx).0, 5);
        }
    }

    #[test]
    fn wide_rather_than_tall() {
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let cols = |n| grid(n, ctx).0;
        assert_eq!((cols(1), cols(2), cols(3), cols(4)), (1, 2, 3, 2));
        assert_eq!((cols(5), cols(6), cols(7), cols(8), cols(9)), (3, 3, 4, 4, 5));
    }
}

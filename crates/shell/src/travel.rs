//! Windows on their way to their icon on the bar and back, in pictures of ours instead of the movement of Windows. All of it
//! happens on the thread of the shell hook (`win::listener`): Windows asks there where a window goes *before* it goes, and
//! waits for the answer. By then our picture lies exactly over the window, which can vanish below it.
//!
//! If anything does not work, the movement is the one of Windows.
use smooth_compose::flight::{Flight, Strip};
use smooth_core::config::Minimize;
use smooth_core::genie::{project, Way};
use smooth_core::{rect, Rect};
use smooth_platform::util::{hwnd, id};
use smooth_platform::wins;
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Messages to the listener: get ready, and bring this window back.
pub const READY: u32 = WM_APP + 3;
pub const BACK: u32 = WM_APP + 4;

/// What was chosen, and how long it takes in ms. 0: leave it to Windows.
static HOW: Mutex<Minimize> = Mutex::new(Minimize::Windows);
static TIME: AtomicU32 = AtomicU32::new(0);
/// The window of the listener.
static HEARS: AtomicIsize = AtomicIsize::new(0);
/// A window that went, and where it was: it is where Windows puts it again, also one at the side of a screen.
#[derive(Clone, Copy)]
struct Was {
    window: isize,
    at: Rect,
    /// How large what Windows has of it is, and where the picture begins in there.
    size: (i32, i32),
    inset: (i32, i32),
}
static WERE: Mutex<Vec<Was>> = Mutex::new(vec![]);

/// The window below our picture is gone after this. Until then nothing moves.
const HOLD: Duration = Duration::from_millis(48);
/// By now it is minimised. Windows also asks where a window goes when it is maximised, and that is not for us.
const SURE: u32 = 20;
const STEP: Duration = Duration::from_millis(12);
/// Of windows that go all at once, only the first one gets a picture.
const ALONE: Duration = Duration::from_millis(150);
/// How often to look whether a window is back, and how many times at most.
const LOOK: u32 = 16;
const LOOKS: u32 = 25;

fn how() -> Minimize {
    *HOW.lock().unwrap_or_else(|e| e.into_inner())
}
fn were() -> std::sync::MutexGuard<'static, Vec<Was>> {
    WERE.lock().unwrap_or_else(|e| e.into_inner())
}
fn listens(h: isize, m: u32, w: isize) -> bool {
    h != 0 && unsafe { PostMessageW(Some(hwnd(h)), m, WPARAM(w as usize), LPARAM(0)) }.is_ok()
}

/// How windows go from now on, and how long it takes.
pub fn choose(new: Minimize, time: Duration) {
    let time = if new == Minimize::Windows { 0 } else { time.as_millis() as u32 };
    *HOW.lock().unwrap_or_else(|e| e.into_inner()) = new;
    if TIME.swap(time, Relaxed) != time {
        listens(HEARS.load(Relaxed), READY, 0);
    }
}
/// The screens have changed, so nothing is where it was.
pub fn forget() {
    were().clear();
}
/// Bring a window to the front. A minimised one comes out of its icon first.
pub fn activate(h: isize) {
    let comes = TIME.load(Relaxed) != 0 && wins::iconic(h) && !wins::elsewhere(h) && were().iter().any(|w| w.window == h) && crate::win::icon(h).is_some();
    if !comes || !listens(HEARS.load(Relaxed), BACK, h) {
        wins::activate(h);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// Windows has asked. Whether it really goes shows in a moment; then it takes so many ms more.
    Asked(u32),
    Leaves,
    Comes,
    /// It was told to be there again. How often we have looked, and how often it was there.
    Lands(u32, u32),
}
struct Going {
    window: isize,
    stage: Stage,
    since: Instant,
}
struct Travel {
    win: isize,
    flight: Option<Flight>,
    now: Option<Going>,
}
thread_local!(static TRAVEL: RefCell<Option<Travel>> = const { RefCell::new(None) });

/// Only from the thread of the listener. Nothing happens if it is called in the middle of itself: a window of ours can be
/// asked something while it waits.
fn with(f: impl FnOnce(&mut Travel)) {
    TRAVEL.with(|t| {
        if let Ok(mut t) = t.try_borrow_mut() {
            if t.is_none() {
                *t = Travel::new();
            }
            if let Some(t) = t.as_mut() {
                f(t);
            }
        }
    });
}

/// The listener is there. `READY`, `BACK` and `WM_TIMER` go to `heard`.
pub fn begin(listener: isize) {
    HEARS.store(listener, Relaxed);
    listens(listener, READY, 0);
}
pub fn heard(m: u32, w: usize) {
    match m {
        // What takes long the first time is done before it is needed.
        READY if TIME.load(Relaxed) != 0 => with(|t| {
            t.prepare();
        }),
        READY => TRAVEL.with(|t| {
            if let Some(mut t) = t.try_borrow_mut().ok().and_then(|mut t| t.take()) {
                t.finish();
                unsafe { drop(DestroyWindow(hwnd(t.win))) };
            }
        }),
        BACK => with(|t| t.comes(w as isize)),
        WM_TIMER => with(|t| t.tick()),
        _ => {}
    }
}
/// Windows asks where this window goes. It may also be on its way back, which is none of our business here.
pub fn leaves(h: isize, icon: [i16; 4]) {
    if TIME.load(Relaxed) != 0 {
        with(|t| t.leaves(h, icon));
    }
}

fn place(i: [i16; 4]) -> Rect {
    let [l, t, r, b] = i.map(f32::from);
    rect(l, t, r - l, b - t)
}
/// Where the picture of the window begins in what Windows has of it, which may or may not contain the invisible edges.
fn inset(size: (i32, i32), seen: Rect, whole: Rect) -> Option<(i32, i32)> {
    let like = |r: Rect| (size.0 - r.w as i32).abs() <= 2 && (size.1 - r.h as i32).abs() <= 2;
    if like(seen) {
        Some((0, 0))
    } else {
        like(whole).then_some(((seen.x - whole.x) as i32, (seen.y - whole.y) as i32))
    }
}

impl Travel {
    fn new() -> Option<Travel> {
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            match m {
                WM_CLOSE => LRESULT(0),
                WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
                _ => unsafe { DefWindowProcW(h, m, w, l) },
            }
        }
        unsafe {
            let hi = GetModuleHandleW(None).ok()?;
            let name = w!("SmoothShellTravel");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, ..Default::default() });
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            let w = CreateWindowExW(ex, name, None, WS_POPUP, 0, 0, 1, 1, None, None, Some(hi.into()), None).ok()?;
            let _ = SetLayeredWindowAttributes(w, COLORREF(0), 255, LWA_ALPHA);
            crate::win::stay_out(w);
            Some(Travel { win: id(w), flight: None, now: None })
        }
    }
    fn prepare(&mut self) -> bool {
        if self.flight.as_ref().is_none_or(|f| !f.healthy()) {
            self.flight = None;
            self.flight = Flight::new(self.win);
        }
        self.flight.is_some()
    }
    /// Show the way. Says how long it takes, or `None` if it cannot be shown.
    fn go(&mut self, was: Was, icon: Rect, back: bool) -> Option<Duration> {
        let (h, from) = (was.window, was.at);
        if !self.prepare() || from.w < 80.0 || from.h < 60.0 {
            return None;
        }
        let flight = self.flight.as_mut()?;
        if back && flight.size(h)? != was.size {
            return None;
        }
        let way = Way::new(how(), from, icon);
        let time = TIME.load(Relaxed) as f32 * if back { 0.85 } else { 1.0 };
        let n = (time / STEP.as_millis() as f32).round().max(2.0) as usize;
        let at = |i: usize| if back { 1.0 - i as f32 / n as f32 } else { i as f32 / n as f32 };
        let room = way.room();
        let strips: Vec<Strip> = way
            .cuts()
            .into_iter()
            .map(|cut| {
                let to = |t| way.quad(cut, t).map(|p| (p.0 - room.x, p.1 - room.y));
                Strip { cut, ways: (0..=n).map(|i| project(cut.w, cut.h, to(at(i)), way.upright())).collect() }
            })
            .collect();
        let opacity: Vec<f32> = (0..=n).map(|i| way.opacity(at(i))).collect();
        let hold = if back { Duration::ZERO } else { HOLD };
        unsafe {
            let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
            let _ = SetWindowPos(hwnd(self.win), Some(HWND_TOPMOST), room.x as i32, room.y as i32, room.w.ceil() as i32, room.h.ceil() as i32, flags);
        }
        if flight.start(h, was.inset, &strips, &opacity, hold, STEP).is_err() {
            self.hide();
            return None;
        }
        Some(hold + STEP * n as u32)
    }
    fn hide(&mut self) {
        if let Some(f) = &mut self.flight {
            f.clear();
        }
        unsafe {
            let _ = ShowWindow(hwnd(self.win), SW_HIDE);
        }
    }
    fn wait(&self, ms: u32) {
        let to = HEARS.load(Relaxed);
        unsafe { SetTimer(Some(hwnd(to)), 1, ms, None) };
    }
    fn leaves(&mut self, h: isize, icon: [i16; 4]) {
        if self.now.as_ref().is_some_and(|n| n.window == h || n.since.elapsed() < ALONE) {
            return;
        }
        let Some((at, whole)) = wins::outline(h).filter(|_| wins::on_screen(h)) else { return };
        self.finish();
        // Programs that run as administrator do not let us. They go the way of Windows.
        if !wins::still(h, true) {
            return;
        }
        let was = self.look(h, at, whole);
        let Some(time) = was.and_then(|w| self.go(w, place(icon), false)) else {
            wins::still(h, false);
            return;
        };
        {
            let mut all = were();
            all.retain(|w| w.window != h && wins::exists(w.window));
            all.extend(was);
        }
        let left = (time.as_millis() as u32 + 20).saturating_sub(SURE);
        self.now = Some(Going { window: h, stage: Stage::Asked(left), since: Instant::now() });
        self.wait(SURE);
    }
    fn look(&mut self, window: isize, at: Rect, whole: Rect) -> Option<Was> {
        if !self.prepare() {
            return None;
        }
        let size = self.flight.as_ref()?.size(window)?;
        inset(size, at, whole).map(|inset| Was { window, at, size, inset })
    }
    fn comes(&mut self, h: isize) {
        if self.now.as_ref().is_some_and(|n| n.window == h && matches!(n.stage, Stage::Comes | Stage::Lands(..))) {
            return;
        }
        self.finish();
        let was = were().iter().find(|w| w.window == h).copied();
        let way = was.filter(|_| wins::iconic(h)).zip(crate::win::icon(h));
        let time = way.filter(|_| wins::still(h, true)).and_then(|(was, icon)| self.go(was, place(icon), true));
        match time {
            Some(time) => {
                self.now = Some(Going { window: h, stage: Stage::Comes, since: Instant::now() });
                self.wait(time.as_millis() as u32);
            }
            None => {
                wins::still(h, false);
                wins::activate(h);
            }
        }
    }
    fn tick(&mut self) {
        let Some(g) = &mut self.now else { return self.finish() };
        match g.stage {
            Stage::Asked(left) if wins::iconic(g.window) => {
                g.stage = Stage::Leaves;
                self.wait(left);
            }
            Stage::Asked(_) | Stage::Leaves => self.finish(),
            Stage::Comes => {
                g.stage = Stage::Lands(0, 0);
                wins::activate(g.window);
                self.wait(LOOK);
            }
            Stage::Lands(looked, there) => {
                let there = there + !wins::iconic(g.window) as u32;
                g.stage = Stage::Lands(looked + 1, there);
                // It needs a moment to be painted.
                if there >= 4 || looked >= LOOKS || !wins::exists(g.window) {
                    self.finish();
                }
            }
        }
    }
    /// Bring what is on its way to its end, at once.
    fn finish(&mut self) {
        let to = HEARS.load(Relaxed);
        unsafe {
            let _ = KillTimer(Some(hwnd(to)), 1);
        }
        if let Some(g) = self.now.take() {
            if g.stage == Stage::Comes {
                wins::activate(g.window);
            }
            self.hide();
            wins::still(g.window, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_picture_may_have_invisible_edges() {
        let (seen, whole) = (rect(107.0, 100.0, 800.0, 600.0), rect(100.0, 100.0, 814.0, 607.0));
        assert_eq!(inset((800, 600), seen, whole), Some((0, 0)));
        assert_eq!(inset((814, 607), seen, whole), Some((7, 0)));
        assert_eq!(inset((160, 28), seen, whole), None, "it is something else");
    }
}

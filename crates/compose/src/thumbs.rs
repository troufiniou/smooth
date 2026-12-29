//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use crate::cards::Travel;
use smooth_motion::Spring;
use smooth_shapes::deck::{self, Card, Deck};
use smooth_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::{Matrix3x2, Matrix4x4};

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

impl Tree {
    fn new(win: HWND) -> Option<Tree> {
        unsafe {
            (|| -> Result<Tree> {
                let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                let _target = dev.CreateTargetForHwnd(win, true)?;
                let host = dev.CreateVisual()?;
                _target.SetRoot(&host)?;
                Ok(Tree { dev, host, _target })
            })()
            .ok()
        }
    }
    fn valid(&self) -> bool {
        unsafe {
            match self.dev.cast::<IDCompositionDevice>() {
                Ok(d) => d.CheckDeviceState().is_ok_and(|ok| ok.as_bool()),
                Err(_) => true,
            }
        }
    }
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// The last list applied on the current tree, including windows DWM refused to register.
    wanted: Vec<(isize, Rect)>,
    /// Those that stand in depth. There are either these or the flat ones.
    cards: Vec<Stood>,
    dealt: Option<Deck>,
    /// Pictures in depth did not work here, so only the first one is shown, and flat.
    flat: bool,
}

/// A picture that stands in depth.
struct Stood {
    card: Card,
    id: isize,
    /// Holds the one with the round corners, so that they are turned with it.
    visual: IDCompositionVisual2,
    size: (f32, f32),
    travel: Travel,
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    id: isize,
    /// Only with rounded corners.
    page: Option<IDCompositionVisual2>,
}

#[derive(Debug, PartialEq)]
enum Recovery {
    /// Committed cleanly, or nothing needed DirectComposition.
    Done,
    /// Device failed on first try: drop it, build a fresh one, and try rounded thumbnails again.
    Rebuild,
    /// Still failing after a rebuild: drop it and fall back to plain DWM thumbnails.
    Plain,
}

fn after_commit(ok: bool, rebuilt: bool) -> Recovery {
    if ok {
        Recovery::Done
    } else if !rebuilt {
        Recovery::Rebuild
    } else {
        Recovery::Plain
    }
}

fn settled(tree_valid: bool, wanted: &[(isize, Rect)], list: &[(isize, Rect)]) -> bool {
    tree_valid && wanted == list
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], wanted: vec![], cards: vec![], dealt: None, flat: false }
    }
    /// Whether the composition device, if created, is still valid.
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    fn tree(&mut self) -> Option<&Tree> {
        if !self.healthy() {
            self.tree = None;
        }
        if self.tree.is_none() {
            self.tree = Tree::new(self.win);
        }
        self.tree.as_ref()
    }
    /// Whether this exact list has already been applied on a healthy device.
    pub fn shows(&self, list: &[(isize, Rect)]) -> bool {
        settled(self.healthy(), &self.wanted, list)
    }
    /// Drop the composition device so the next preview builds a fresh one after a display or DWM reset.
    pub fn recover(&mut self) {
        self.clear();
        self.tree = None;
    }
    /// Whether a deck is on show, whatever is on it.
    pub fn any_deck(&self) -> bool {
        self.dealt.is_some()
    }
    /// Show windows as cards that stand in depth, in pixels of our window. The compositor takes them from where they are to
    /// where they belong. `None`: at once.
    pub fn deal(&mut self, deck: &Deck, radius: f32, spring: Option<Spring>) {
        if !self.healthy() {
            self.recover();
        }
        if self.dealt.as_ref() == Some(deck) {
            return;
        }
        if !self.flat {
            for _ in 0..2 {
                if self.stand(deck, radius, spring).is_ok() {
                    self.dealt = Some(deck.clone());
                    return;
                }
                self.recover();
            }
        }
        self.flat = true;
        let first = deck.front().map(|c| (c.window, c.pose.bounds(deck.size, deck.middle, deck.eye)));
        self.show(first.as_slice(), radius);
        self.dealt = Some(deck.clone());
    }
    fn stand(&mut self, deck: &Deck, radius: f32, spring: Option<Spring>) -> Result<()> {
        // Before anything is taken apart.
        if shared().is_none() || self.tree().is_none() {
            return Err(Error::empty());
        }
        for p in std::mem::take(&mut self.shown) {
            self.drop_pic(p);
        }
        self.wanted.clear();
        let (win, now) = (self.win, Instant::now());
        let mut old = std::mem::take(&mut self.cards);
        let other = self.dealt.as_ref().is_some_and(|d| d.size != deck.size || d.eye != deck.eye);
        // Fewer windows need a smaller panel, whose middle is elsewhere.
        let by = self.dealt.as_ref().map_or((0.0, 0.0), |d| (d.middle.0 - deck.middle.0, d.middle.1 - deck.middle.1));
        let mut refused = false;
        // From an empty stage they spread out of the middle.
        let begins = old.is_empty();
        let front = old.iter().find(|o| deck.front().is_some_and(|f| f.window == o.card.window)).map_or(0, |o| o.card.place);
        let same = self.dealt.as_ref().is_some_and(|d| d.count == deck.count);
        let f = shared().ok_or_else(Error::empty)?;
        let t = self.tree().ok_or_else(Error::empty)?;
        let mut cards: Vec<Stood> = vec![];
        let result = (|| -> Result<()> {
            unsafe {
                for card in &deck.cards {
                    let w = deck.size.0;
                    match old.iter().position(|o| o.card.window == card.window && !other) {
                        Some(i) => {
                            let mut s = old.remove(i);
                            let way = if deck.round && same { deck::around(s.card.place, card.place, front, deck.count) } else { None };
                            if s.card.pose != card.pose || by != (0.0, 0.0) {
                                s.travel.shift(now, by);
                                s.travel.go(now, card.pose, way, w, spring);
                                s.card = *card;
                                cards.push(s);
                                cards.last().unwrap().set(t, deck, now)?;
                            } else {
                                s.card = *card;
                                cards.push(s);
                            }
                        }
                        None => {
                            let Some((picture, id, size)) = turned(f, t, win, card.window, deck.size).unwrap_or_else(|_| {
                                refused = true;
                                None
                            }) else {
                                continue;
                            };
                            let visual = (|| -> Result<_> {
                                let page = cut_out(t, &picture, rect(0.0, 0.0, size.0, size.1), radius)?;
                                let visual = t.dev.CreateVisual()?;
                                visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
                                visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                                visual.AddVisual(&page, true, None)?;
                                Ok(visual)
                            })();
                            let visual = visual.inspect_err(|_| {
                                let _ = DwmUnregisterThumbnail(id);
                            })?;
                            let from = if begins { deck::Pose { x: card.pose.x * 0.35, turn: card.pose.turn * 0.35, opacity: 0.0, ..card.pose } } else { deck::beyond(card.pose, w) };
                            let mut travel = Travel::new(from);
                            travel.go(now, card.pose, None, w, spring);
                            cards.push(Stood { card: *card, id, visual, size, travel });
                            cards.last().unwrap().set(t, deck, now)?;
                        }
                    }
                }
                // The furthest comes first. All anew: that is one change to the compositor, which sees only the result.
                t.host.RemoveAllVisuals()?;
                let mut below: Option<&IDCompositionVisual2> = None;
                for c in &cards {
                    match below {
                        Some(b) => t.host.AddVisual(&c.visual, true, b)?,
                        None => t.host.AddVisual(&c.visual, true, None)?,
                    }
                    below = Some(&c.visual);
                }
                t.dev.Commit()
            }
        })();
        for s in old {
            unsafe {
                let _ = DwmUnregisterThumbnail(s.id);
            }
        }
        let nothing = cards.is_empty() && refused;
        self.cards = cards;
        // A window that was never open has no picture. When Windows gives out none at all, it cannot be done.
        result.and(if nothing { Err(Error::empty()) } else { Ok(()) })
    }
    fn gather(&mut self) {
        self.dealt = None;
        for s in std::mem::take(&mut self.cards) {
            unsafe {
                let _ = DwmUnregisterThumbnail(s.id);
                if let Some(t) = &self.tree {
                    let _ = t.host.RemoveVisual(&s.visual);
                }
            }
        }
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place.
    pub fn show(&mut self, list: &[(isize, Rect)], radius: f32) {
        if !self.healthy() {
            self.recover();
        }
        if self.wanted == list {
            return;
        }
        self.gather();
        self.apply(list, radius, true);
        let mut rebuilt = false;
        loop {
            let ok = self.tree.as_ref().is_none_or(|t| unsafe { t.dev.Commit() }.is_ok());
            match after_commit(ok, rebuilt) {
                Recovery::Done => break,
                Recovery::Rebuild => {
                    rebuilt = true;
                    self.recover();
                    self.apply(list, radius, true);
                }
                Recovery::Plain => {
                    self.recover();
                    self.apply(list, radius, false);
                    break;
                }
            }
        }
        self.wanted.clear();
        self.wanted.extend_from_slice(list);
    }
    fn apply(&mut self, list: &[(isize, Rect)], radius: f32, rounded: bool) {
        let mut old = std::mem::take(&mut self.shown);
        for (source, at) in list {
            // Starting over makes it blink, so one that has only moved is moved. Rounding to whole
            // pixels may have changed its size by one.
            let same = |p: &Pic| p.source == *source && (p.at.w - at.w).abs() < 1.5 && (p.at.h - at.h).abs() < 1.5;
            let pic = match old.iter().position(same) {
                Some(i) => Some(old.remove(i).moved(*at)),
                None => self.add(*source, *at, radius, rounded),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.drop_pic(p);
        }
    }
    /// Whether any of these windows is on show.
    pub fn any(&self, list: &[(isize, Rect)]) -> bool {
        self.shown.iter().any(|p| list.iter().any(|l| l.0 == p.source))
    }
    pub fn clear(&mut self) {
        // The next time it is tried again.
        self.flat = false;
        self.wanted.clear();
        if self.shown.is_empty() && self.cards.is_empty() {
            self.dealt = None;
            if !self.healthy() {
                self.tree = None;
            }
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.drop_pic(p);
        }
        self.gather();
        if let Some(t) = &self.tree {
            if !t.valid() || unsafe { t.dev.Commit() }.is_err() {
                self.tree = None;
            }
        }
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some(v), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32, rounded: bool) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = fitted(size, (at.w, at.h));
            let q = at.center(w, h);
            let q = rect(q.x.round(), q.y.round(), q.w, q.h);
            if rounded {
                if let (Some(f), Some(t)) = (shared(), self.tree()) {
                    if let Some((v, id)) = picture(f, t, win, source, size, (q.w, q.h)) {
                        if let Ok(page) = place(t, &v, q, radius) {
                            let _ = DwmUnregisterThumbnail(plain);
                            return Some(Pic { source: src, at, fills: q, id, page: Some(page) });
                        }
                        let _ = DwmUnregisterThumbnail(id);
                    }
                }
            }
            let p = Pic { source: src, at, fills: q, id: plain, page: None };
            p.put();
            Some(p)
        }
    }
}

impl Pic {
    fn moved(mut self, at: Rect) -> Pic {
        let q = at.center(self.fills.w, self.fills.h);
        // Between two pixels it would be blurred.
        self.fills = rect(q.x.round(), q.y.round(), q.w, q.h);
        self.at = at;
        self.put();
        self
    }
    fn put(&self) {
        let q = self.fills;
        unsafe {
            let _ = match &self.page {
                Some(v) => v.SetTransform2(&Matrix3x2::translation(q.x, q.y)),
                None => {
                    let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
        }
    }
}

impl Stood {
    /// Tell the compositor where the card goes from now on. It does all of the way by itself.
    fn set(&self, t: &Tree, deck: &Deck, now: Instant) -> Result<()> {
        let film = self.travel.film(now, self.size, deck.middle, deck.eye);
        unsafe {
            let group = t.dev.CreateEffectGroup()?;
            let turn = t.dev.CreateMatrixTransform3D()?;
            let m = self.travel.target().matrix(self.size, deck.middle, deck.eye);
            // The same sixteen numbers, row by row.
            turn.SetMatrix(&std::mem::transmute::<[[f32; 4]; 4], Matrix4x4>(m))?;
            group.SetOpacity2(self.travel.target().opacity)?;
            for (value, curve) in film.curves() {
                let a = t.dev.CreateAnimation()?;
                for c in &curve.parts {
                    a.AddCubic(c.begin as f64, c.at[0], c.at[1], c.at[2], c.at[3])?;
                }
                a.End(curve.end as f64, curve.last)?;
                match value {
                    Some((row, column)) => turn.SetMatrixElement(row, column, &a)?,
                    None => group.SetOpacity(&a)?,
                }
            }
            group.SetTransform3D(&turn)?;
            self.visual.SetEffect(&group)
        }
    }
}

/// How large a window of this size is shown in that room.
fn fitted(size: SIZE, room: (f32, f32)) -> (f32, f32) {
    let (w, h) = (size.cx as f32, size.cy as f32);
    let k = (room.0 / w).min(room.1 / h).min(1.0);
    ((w * k).round().max(1.0), (h * k).round().max(1.0))
}

/// A picture, its number and how large it is.
type Turned = (IUnknown, isize, (f32, f32));

/// The picture of a window for a card. `None` if the window has none, an error if there is one that cannot be turned.
fn turned(f: Shared, t: &Tree, win: HWND, source: isize, room: (f32, f32)) -> Result<Option<Turned>> {
    let source = HWND(source as _);
    let size = unsafe {
        let Ok(plain) = DwmRegisterThumbnail(win, source) else { return Ok(None) };
        let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
        let _ = DwmUnregisterThumbnail(plain);
        size
    };
    if size.cx <= 0 || size.cy <= 0 {
        return Ok(None);
    }
    let to = fitted(size, room);
    picture(f, t, win, source, size, to).map(|(v, id)| Some((v, id, to))).ok_or_else(Error::empty)
}

/// A picture of a window as a part of our tree, and its number.
fn picture(f: Shared, t: &Tree, win: HWND, source: HWND, size: SIZE, to: (f32, f32)) -> Option<(IUnknown, isize)> {
    const ENABLE_3D: u32 = 0x400_0000;
    // Windows makes it small. Shrunk by the compositor, text loses whole rows of pixels.
    let p = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
        rcDestination: RECT { left: 0, top: 0, right: to.0 as i32, bottom: to.1 as i32 },
        rcSource: RECT { left: 0, top: 0, right: size.cx, bottom: size.cy },
        opacity: 255,
        fVisible: true.into(),
        ..Default::default()
    };
    let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
    unsafe { (f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null()).then(|| (IUnknown::from_raw(v), id)) }
}

fn place(t: &Tree, v: &IUnknown, at: Rect, radius: f32) -> Result<IDCompositionVisual2> {
    let page = cut_out(t, v, at, radius)?;
    unsafe { t.host.AddVisual(&page, false, None)? };
    Ok(page)
}

/// With round corners, and not in the tree yet.
fn cut_out(t: &Tree, v: &IUnknown, at: Rect, radius: f32) -> Result<IDCompositionVisual2> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(at.w)?;
        clip.SetBottom2(at.h)?;
        clip.SetTopLeftRadiusX2(radius)?;
        clip.SetTopLeftRadiusY2(radius)?;
        clip.SetTopRightRadiusX2(radius)?;
        clip.SetTopRightRadiusY2(radius)?;
        clip.SetBottomLeftRadiusX2(radius)?;
        clip.SetBottomLeftRadiusY2(radius)?;
        clip.SetBottomRightRadiusX2(radius)?;
        clip.SetBottomRightRadiusY2(radius)?;
        let page = t.dev.CreateVisual()?;
        page.SetTransform2(&Matrix3x2::translation(at.x, at.y))?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        Ok(page)
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_failure_rebuilds_once_then_falls_back_to_plain() {
        assert_eq!(after_commit(true, false), Recovery::Done);
        assert_eq!(after_commit(true, true), Recovery::Done);
        assert_eq!(after_commit(false, false), Recovery::Rebuild);
        assert_eq!(after_commit(false, true), Recovery::Plain);
    }

    #[test]
    fn settled_list_requires_a_healthy_device_and_matching_targets() {
        let a = [(1, rect(0.0, 0.0, 100.0, 60.0))];
        let b = [(2, rect(0.0, 0.0, 100.0, 60.0))];
        assert!(settled(true, &a, &a));
        assert!(!settled(false, &a, &a), "a lost device must rebuild even for the same list");
        assert!(!settled(true, &a, &b));
        assert!(!settled(true, &[], &a));
    }
}

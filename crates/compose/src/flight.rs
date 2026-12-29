//! The picture of another window, cut into strips that each go their own way. The compositor gets the whole way at once, so
//! nothing of ours runs while it moves.
use crate::thumbs::{shared, Tree};
use smooth_shapes::Rect;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;

/// A piece of the picture, and its projection at each step: the elements 11, 12, 14, 21, 22, 24, 41 and 42.
pub struct Strip {
    pub cut: Rect,
    pub ways: Vec<[f32; 8]>,
}
/// Where those eight are, counted from 0.
const PLACES: [(i32, i32); 8] = [(0, 0), (0, 1), (0, 3), (1, 0), (1, 1), (1, 3), (3, 0), (3, 1)];

pub struct Flight {
    win: HWND,
    tree: Tree,
    shown: Vec<(isize, IDCompositionVisual2)>,
}

impl Flight {
    /// In this window, which has to belong to the thread that calls. `None` if Windows cannot do it.
    pub fn new(win: isize) -> Option<Flight> {
        shared()?;
        let win = HWND(win as _);
        Some(Flight { win, tree: Tree::new(win)?, shown: vec![] })
    }
    pub fn healthy(&self) -> bool {
        self.tree.valid()
    }
    /// How large the picture of a window is.
    pub fn size(&self, source: isize) -> Option<(i32, i32)> {
        unsafe {
            let id = DwmRegisterThumbnail(self.win, HWND(source as _)).ok()?;
            let size = DwmQueryThumbnailSourceSize(id);
            let _ = DwmUnregisterThumbnail(id);
            size.ok().map(|s| (s.cx, s.cy))
        }
    }
    /// Begin. `from` is where the picture of the window starts in what Windows has of it, `opacity` has as many steps as the
    /// strips. The first step stays for `hold`. Comes back when the first one can be seen.
    pub fn start(&mut self, source: isize, from: (i32, i32), strips: &[Strip], opacity: &[f32], hold: Duration, step: Duration) -> Result<()> {
        self.clear();
        let done = self.fill(source, from, strips, opacity, hold, step);
        if done.is_err() {
            self.clear();
        }
        done
    }
    fn fill(&mut self, source: isize, from: (i32, i32), strips: &[Strip], opacity: &[f32], hold: Duration, step: Duration) -> Result<()> {
        let make = shared().ok_or(Error::from(E_NOTIMPL))?;
        let (hold, step) = (hold.as_secs_f64(), step.as_secs_f64());
        unsafe {
            for s in strips {
                let c = s.cut;
                let (left, top) = (from.0 + c.x as i32, from.1 + c.y as i32);
                const ENABLE_3D: u32 = 0x400_0000;
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                    rcDestination: RECT { left: 0, top: 0, right: c.w as i32, bottom: c.h as i32 },
                    rcSource: RECT { left, top, right: left + c.w as i32, bottom: top + c.h as i32 },
                    opacity: 255,
                    fVisible: true.into(),
                    ..Default::default()
                };
                let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                make(self.win, HWND(source as _), 2, &p, self.tree.dev.as_raw(), &mut v, &mut id).ok()?;
                if v.is_null() {
                    return Err(E_FAIL.into());
                }
                let picture = IUnknown::from_raw(v);
                let page = self.tree.dev.CreateVisual().inspect_err(|_| drop(DwmUnregisterThumbnail(id)))?;
                self.shown.push((id, page.clone()));
                // Softened edges would let a line through between two strips.
                page.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
                page.AddVisual(&picture.cast::<IDCompositionVisual2>()?, false, None)?;
                let m = self.tree.dev.CreateMatrixTransform3D()?;
                m.SetMatrix(&windows_numerics::Matrix4x4 { M11: 1.0, M22: 1.0, M33: 1.0, M44: 1.0, ..Default::default() })?;
                for (n, (row, column)) in PLACES.into_iter().enumerate() {
                    let all: Vec<f32> = s.ways.iter().map(|w| w[n]).collect();
                    match self.over_time(&all, hold, step)? {
                        Some(a) => m.SetMatrixElement(row, column, &a)?,
                        None => m.SetMatrixElement2(row, column, all.first().copied().unwrap_or(0.0))?,
                    }
                }
                let look = self.tree.dev.CreateEffectGroup()?;
                look.SetTransform3D(&m)?;
                match self.over_time(opacity, hold, step)? {
                    Some(a) => look.SetOpacity(&a)?,
                    None => look.SetOpacity2(1.0)?,
                }
                page.SetEffect(&look)?;
                self.tree.host.AddVisual(&page, false, None)?;
            }
            self.tree.dev.Commit()?;
            self.tree.dev.WaitForCommitCompletion()
        }
    }
    /// `None` if it stays the same.
    fn over_time(&self, v: &[f32], hold: f64, step: f64) -> Result<Option<IDCompositionAnimation>> {
        let (Some(first), Some(last)) = (v.first(), v.last()) else { return Ok(None) };
        if v.iter().all(|x| x == first) {
            return Ok(None);
        }
        unsafe {
            let a = self.tree.dev.CreateAnimation()?;
            if hold > 0.0 {
                a.AddCubic(0.0, *first, 0.0, 0.0, 0.0)?;
            }
            for (i, p) in v.windows(2).enumerate() {
                a.AddCubic(hold + i as f64 * step, p[0], ((p[1] - p[0]) as f64 / step) as f32, 0.0, 0.0)?;
            }
            a.End(hold + (v.len() - 1) as f64 * step, *last)?;
            Ok(Some(a))
        }
    }
    /// Take it all away.
    pub fn clear(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        unsafe {
            for (id, page) in self.shown.drain(..) {
                let _ = self.tree.host.RemoveVisual(&page);
                let _ = DwmUnregisterThumbnail(id);
            }
            let _ = self.tree.dev.Commit();
        }
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.clear();
    }
}

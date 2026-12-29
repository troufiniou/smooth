//! How a window flows into its icon and back out: like a cloth that is pulled through a ring, or simply getting smaller. The
//! picture of the window is cut into strips across the way it goes. Here is where each strip is at any moment; the
//! compositor does the rest.
use crate::config::Minimize;
use crate::{rect, Rect};

/// How many strips there are. More are smoother, and each costs a picture of its own.
pub const STRIPS: usize = 28;
/// How much later the far end sets off than the near one, as part of the whole time.
const LAG: f32 = 0.45;
/// The sides have bent towards the icon after this part of the time.
const BENT: f32 = 0.5;

/// From one corner to the other: top left, top right, bottom left, bottom right.
pub type Quad = [(f32, f32); 4];

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The way from a window to its icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    how: Minimize,
    from: Rect,
    to: Rect,
    /// It goes up or down, rather than to a side.
    upright: bool,
    /// Towards smaller numbers: up, or to the left.
    back: bool,
}

impl Way {
    pub fn new(how: Minimize, from: Rect, to: Rect) -> Way {
        // The icon lies beyond the side that leaves the most room to it.
        let (down, up) = (to.y - from.bottom(), from.y - to.bottom());
        let (right, left) = (to.x - from.right(), from.x - to.right());
        let upright = down.max(up) >= right.max(left);
        Way { how, from, to, upright, back: if upright { up > down } else { left > right } }
    }
    /// The parts of the picture, each as where it begins and ends across the way, in whole pixels. The picture is as large as
    /// the window.
    pub fn cuts(&self) -> Vec<Rect> {
        let (w, h) = (self.from.w.round(), self.from.h.round());
        let long = if self.upright { h } else { w };
        let n = if self.how == Minimize::Genie { STRIPS.min(long as usize).max(1) } else { 1 };
        let at = |i: usize| (long * i as f32 / n as f32).round();
        (0..n)
            .map(|i| {
                let (a, b) = (at(i), at(i + 1));
                if self.upright {
                    rect(0.0, a, w, b - a)
                } else {
                    rect(a, 0.0, b - a, h)
                }
            })
            .collect()
    }
    /// Where a strip is after this part of the time, from 0 (the window) to 1 (the icon).
    pub fn quad(&self, cut: Rect, t: f32) -> Quad {
        let (f, to) = (self.from, self.to);
        if self.how != Minimize::Genie {
            let k = ease(t);
            let r = rect(mix(f.x, to.x, k), mix(f.y, to.y, k), mix(f.w, to.w, k), mix(f.h, to.h, k));
            return [(r.x, r.y), (r.right(), r.y), (r.x, r.bottom()), (r.right(), r.bottom())];
        }
        if self.upright {
            let (a, b) = (self.line(cut.y / f.h, t), self.line(cut.bottom() / f.h, t));
            [(a.1, a.0), (a.2, a.0), (b.1, b.0), (b.2, b.0)]
        } else {
            let (a, b) = (self.line(cut.x / f.w, t), self.line(cut.right() / f.w, t));
            [(a.0, a.1), (b.0, b.1), (a.0, a.2), (b.0, b.2)]
        }
    }
    /// A line across the picture, `v` of its length from the top or the left: how far along the way it is, and its two ends.
    fn line(&self, v: f32, t: f32) -> (f32, f32, f32) {
        let (f, to) = (self.from, self.to);
        // Along the way, and across it.
        let ((start, long), (a, b), (c, d)) = if self.upright { ((f.y, f.h), (f.x, f.right()), (to.x, to.right())) } else { ((f.x, f.w), (f.y, f.bottom()), (to.y, to.bottom())) };
        // The side of the icon the window comes in at.
        let mouth = match (self.upright, self.back) {
            (true, false) => to.y,
            (true, true) => to.bottom(),
            (false, false) => to.x,
            (false, true) => to.right(),
        };
        let far = if self.back { start + long } else { start };
        // 1 at the side next to the icon, which sets off first.
        let near = if self.back { 1.0 - v } else { v };
        let gone = ease((t - LAG * (1.0 - near)) / (1.0 - LAG));
        let at = mix(start + long * v, mouth, gone);
        let deep = if (mouth - far).abs() < 1.0 { 1.0 } else { ease((at - far) / (mouth - far)) };
        let bent = ease(t / BENT) * deep;
        (at, mix(a, c, bent), mix(b, d, bent))
    }
    /// How much of it can be seen. It is gone when it has arrived.
    pub fn opacity(&self, t: f32) -> f32 {
        let from = if self.how == Minimize::Genie { 0.88 } else { 0.35 };
        1.0 - ((t - from) / (1.0 - from)).clamp(0.0, 1.0)
    }
    /// All the room it takes on the way.
    pub fn room(&self) -> Rect {
        let (f, t) = (self.from, self.to);
        let (x, y) = (f.x.min(t.x), f.y.min(t.y));
        rect(x, y, f.right().max(t.right()) - x, f.bottom().max(t.bottom()) - y)
    }
}

/// The numbers of a projection that puts a picture `w` × `h` into this place, whose top and bottom, or whose two sides,
/// are parallel: 11, 12, 14, 21, 22, 24, 41, 42 as the compositor counts them. Beside a strip of the same edge no gap shows,
/// which it would if each was only made narrower.
pub fn project(w: f32, h: f32, q: Quad, upright: bool) -> [f32; 8] {
    if !upright {
        // The same with x and y swapped.
        let turn = |p: (f32, f32)| (p.1, p.0);
        let [m11, m12, m14, m21, m22, m24, m41, m42] = project(h, w, [turn(q[0]), turn(q[2]), turn(q[1]), turn(q[3])], true);
        return [m22, m21, m24, m12, m11, m14, m42, m41];
    }
    let (top, bottom) = ((q[1].0 - q[0].0).max(0.5), (q[3].0 - q[2].0).max(0.5));
    let k = top / bottom;
    [top / w, 0.0, 0.0, (q[2].0 * k - q[0].0) / h, (q[2].1 * k - q[0].1) / h, (k - 1.0) / h, q[0].0, q[0].1]
}

impl Way {
    pub fn upright(&self) -> bool {
        self.upright
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect { x: 200.0, y: 100.0, w: 1000.0, h: 700.0 };
    fn ways() -> Vec<Way> {
        let icons = [rect(900.0, 1040.0, 40.0, 40.0), rect(300.0, 4.0, 40.0, 40.0), rect(4.0, 500.0, 40.0, 40.0), rect(1870.0, 500.0, 40.0, 40.0)];
        icons.map(|i| Way::new(Minimize::Genie, WINDOW, i)).to_vec()
    }
    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.6 && (a.1 - b.1).abs() < 0.6
    }

    #[test]
    fn it_goes_to_the_edge_the_bar_is_at() {
        assert_eq!(ways().iter().map(|w| (w.upright, w.back)).collect::<Vec<_>>(), [(true, false), (true, true), (false, true), (false, false)]);
        // A maximised window can reach below a bar that hides.
        let w = Way::new(Minimize::Genie, rect(0.0, 0.0, 1920.0, 1080.0), rect(900.0, 1030.0, 40.0, 40.0));
        assert_eq!((w.upright, w.back), (true, false));
    }
    #[test]
    fn it_begins_as_the_window_and_ends_in_the_icon() {
        for w in ways() {
            let cuts = w.cuts();
            assert_eq!(cuts.len(), STRIPS);
            for c in cuts {
                let r = c.offset(WINDOW.x, WINDOW.y);
                let q = w.quad(c, 0.0);
                assert!(close(q[0], (r.x, r.y)) && close(q[3], (r.right(), r.bottom())), "{w:?} {q:?}");
                let i = w.to;
                assert!(w.quad(c, 1.0).iter().all(|p| p.0 >= i.x - 0.1 && p.0 <= i.right() + 0.1 && p.1 >= i.y - 0.1 && p.1 <= i.bottom() + 0.1));
            }
            assert_eq!((w.opacity(0.0), w.opacity(0.5), w.opacity(1.0)), (1.0, 1.0, 0.0));
        }
    }
    #[test]
    fn strips_hold_together_and_stay_in_the_room() {
        for w in ways() {
            let (cuts, room) = (w.cuts(), w.room());
            for step in 0..=40 {
                let t = step as f32 / 40.0;
                let all: Vec<Quad> = cuts.iter().map(|c| w.quad(*c, t)).collect();
                for p in all.windows(2) {
                    let (a, b) = if w.upright { ((p[0][2], p[0][3]), (p[1][0], p[1][1])) } else { ((p[0][1], p[0][3]), (p[1][0], p[1][2])) };
                    assert!(close(a.0, b.0) && close(a.1, b.1), "a gap at {t}");
                }
                for q in &all {
                    // Never turned inside out.
                    assert!(q[1].0 >= q[0].0 - 0.01 && q[2].1 >= q[0].1 - 0.01, "{t} {q:?}");
                    assert!(q.iter().all(|p| p.0 >= room.x - 0.1 && p.0 <= room.right() + 0.1 && p.1 >= room.y - 0.1 && p.1 <= room.bottom() + 0.1));
                }
            }
        }
    }
    #[test]
    fn a_projection_hits_all_four_corners() {
        for w in ways() {
            for c in w.cuts() {
                for t in [0.0, 0.2, 0.4, 0.6, 0.8] {
                    let q = w.quad(c, t);
                    let m = project(c.w, c.h, q, w.upright);
                    let at = |x: f32, y: f32| {
                        let k = x * m[2] + y * m[5] + 1.0;
                        ((x * m[0] + y * m[3] + m[6]) / k, (x * m[1] + y * m[4] + m[7]) / k)
                    };
                    let hit = [at(0.0, 0.0), at(c.w, 0.0), at(0.0, c.h), at(c.w, c.h)];
                    assert!(hit.iter().zip(q).all(|(a, b)| close(*a, b)), "{hit:?} {q:?}");
                }
            }
        }
    }
    #[test]
    fn getting_smaller_takes_one_piece() {
        let w = Way::new(Minimize::Shrink, WINDOW, rect(900.0, 1040.0, 40.0, 40.0));
        let c = w.cuts();
        assert_eq!(c, [rect(0.0, 0.0, 1000.0, 700.0)]);
        assert_eq!((w.quad(c[0], 0.0)[3], w.quad(c[0], 1.0)[0]), ((1200.0, 800.0), (900.0, 1040.0)));
    }
}

//! How a card gets from one place in depth to another, as curves that the compositor can follow on its own.
use smooth_motion::{Animated, Spring};
use smooth_shapes::deck::{beyond, past, Around, Pose};
use std::time::{Duration, Instant};

/// Five springs, one for each number of a pose.
#[derive(Clone, Copy)]
struct Springs([Animated; 5]);

impl Springs {
    fn new(p: Pose) -> Springs {
        Springs(numbers(p).map(Animated::new))
    }
    fn go(&mut self, now: Instant, to: Pose, spring: Option<Spring>) {
        for (a, to) in self.0.iter_mut().zip(numbers(to)) {
            a.go(now, to, spring);
        }
    }
    fn at(&self, now: Instant) -> Pose {
        pose(self.0.each_ref().map(|a| a.value(now)))
    }
    fn target(&self) -> Pose {
        pose(self.0.each_ref().map(|a| a.target()))
    }
}

fn numbers(p: Pose) -> [f32; 5] {
    [p.x, p.y, p.z, p.turn, p.opacity]
}
fn pose([x, y, z, turn, opacity]: [f32; 5]) -> Pose {
    // A spring goes a little too far.
    Pose { x, y, z, turn, opacity: opacity.clamp(0.0, 1.0) }
}

pub struct Travel {
    to: Springs,
    /// A card that goes around is first on its way out, from one moment to the next.
    out: Option<(Springs, Instant, Instant)>,
    spring: Option<Spring>,
}

impl Travel {
    pub fn new(at: Pose) -> Travel {
        Travel { to: Springs::new(at), out: None, spring: None }
    }
    pub fn target(&self) -> Pose {
        self.to.target()
    }
    /// The stage has moved the other way, but the card is still where it was on the screen.
    pub fn shift(&mut self, now: Instant, (x, y): (f32, f32)) {
        if (x, y) == (0.0, 0.0) {
            return;
        }
        let p = match self.out.take().filter(|o| now < o.2) {
            Some((out, begun, until)) => self.leaving(&out, now, begun, until),
            None => self.to.at(now),
        };
        self.to = Springs::new(Pose { x: p.x + x, y: p.y + y, ..p });
    }
    /// `w`: how wide a card is.
    pub fn go(&mut self, now: Instant, to: Pose, way: Option<Around>, w: f32, spring: Option<Spring>) {
        // Whoever changes their mind halfway out sees it turn around where it is.
        if let Some((out, begun, until)) = self.out.take() {
            if now < until {
                self.to = Springs::new(self.leaving(&out, now, begun, until));
            }
        }
        self.spring = spring;
        let (Some(way), Some(s)) = (way, spring) else { return self.to.go(now, to, spring) };
        let from = self.to.at(now);
        let (gone, back) = match way {
            Around::Front => (past(from, w), beyond(to, w)),
            Around::Back => (beyond(from, w), past(to, w)),
        };
        let until = now + Duration::from_secs_f32(2.4 / s.omega);
        let mut out = self.to;
        // It keeps its opacity on the spring; what fades it is the time.
        out.go(now, Pose { opacity: from.opacity, ..gone }, spring);
        self.out = Some((out, now, until));
        self.to = Springs::new(back);
        self.to.go(until, to, spring);
    }
    fn leaving(&self, out: &Springs, at: Instant, begun: Instant, until: Instant) -> Pose {
        let p = out.at(at);
        let all = until.saturating_duration_since(begun).as_secs_f32();
        let left = until.saturating_duration_since(at).as_secs_f32();
        Pose { opacity: p.opacity * if all > 0.0 { left / all } else { 1.0 }, ..p }
    }
    /// All of the way from now on, for a picture of this size.
    pub fn film(&self, now: Instant, size: (f32, f32), middle: (f32, f32), eye: f32) -> Film {
        let look = |p: Pose| {
            let m = p.matrix(size, middle, eye);
            let mut v = [0.0; VALUES.len()];
            for (v, at) in v.iter_mut().zip(VALUES) {
                *v = at.map_or(p.opacity, |(r, c)| m[r as usize][c as usize]);
            }
            v
        };
        let mut film = Film::default();
        let Some(spring) = self.spring else { return film };
        let mut from = now;
        if let Some((out, begun, until)) = self.out.as_ref().filter(|o| now < o.2) {
            film.add(now, now, *until, |t| look(self.leaving(out, t, *begun, *until)));
            from = *until;
        }
        let rest = self.to.0.iter().all(|a| a.settled(from));
        if !rest {
            film.add(now, from, from + Duration::from_secs_f32(spring.settle(0.0005)), |t| look(self.to.at(t)));
        }
        film.last = look(self.target());
        film
    }
}

/// The numbers of the matrix that ever change, and at last the opacity.
const VALUES: [Option<(i32, i32)>; 8] = [Some((0, 0)), Some((0, 1)), Some((0, 3)), Some((3, 0)), Some((3, 1)), Some((3, 3)), Some((1, 1)), None];

/// A part of a curve: `at[0] + at[1] t + at[2] t² + at[3] t³`, where `t` counts in seconds from `begin`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cubic {
    pub begin: f32,
    pub at: [f32; 4],
}
pub struct Curve {
    pub parts: Vec<Cubic>,
    pub end: f32,
    pub last: f32,
}
#[derive(Default)]
pub struct Film {
    parts: Vec<(f32, [[f32; 4]; VALUES.len()])>,
    end: f32,
    last: [f32; VALUES.len()],
}

impl Film {
    /// Cut the time into pieces so short that a cubic with the same ends and slopes cannot be told from the real thing.
    fn add(&mut self, zero: Instant, from: Instant, to: Instant, look: impl Fn(Instant) -> [f32; VALUES.len()]) {
        const PIECE: f32 = 1.0 / 40.0;
        const NEAR: f32 = 0.0002;
        let all = (to - from).as_secs_f32();
        let n = (all / PIECE).ceil().max(1.0);
        let h = all / n;
        let at = |t: f32| look(from + Duration::from_secs_f32(t.max(0.0)));
        // Only looks at its own side of each end, since another stretch may begin there.
        let edge = |t: f32| {
            let (a, b) = ((t - NEAR).max(0.0), (t + NEAR).min(all));
            let (va, vb) = (at(a), at(b));
            (at(t), std::array::from_fn::<f32, { VALUES.len() }, _>(|i| (vb[i] - va[i]) / (b - a)))
        };
        let begin = (from - zero).as_secs_f32();
        let mut a = edge(0.0);
        for i in 0..n as usize {
            let b = edge((h * (i + 1) as f32).min(all));
            let one = |i: usize| {
                let (p, q, u, v) = (a.0[i], b.0[i], a.1[i], b.1[i]);
                [p, u, (3.0 * (q - p) / h - 2.0 * u - v) / h, (2.0 * (p - q) / h + u + v) / (h * h)]
            };
            self.parts.push((begin + h * i as f32, std::array::from_fn(one)));
            a = b;
        }
        self.end = begin + all;
    }
    /// One for each number that changes: where it is in the matrix, or `None` for the opacity.
    pub fn curves(&self) -> impl Iterator<Item = (Option<(i32, i32)>, Curve)> + '_ {
        VALUES.into_iter().enumerate().filter_map(|(i, v)| {
            let parts: Vec<Cubic> = self.parts.iter().map(|p| Cubic { begin: p.0, at: p.1[i] }).collect();
            let last = self.last[i];
            let still = parts.iter().all(|c| (c.at[0] - last).abs() < 1e-7 && c.at[1..].iter().all(|x| x.abs() < 1e-7));
            (!still).then_some((v, Curve { parts, end: self.end, last }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_shapes::deck::{flow, stack};
    const SPRING: Spring = Spring::new(22.0, 0.82);
    const W: f32 = 600.0;
    const SIZE: (f32, f32) = (600.0, 375.0);
    const MIDDLE: (f32, f32) = (900.0, 400.0);
    const EYE: f32 = 1320.0;

    /// What the compositor would show, `t` seconds after the film was made.
    fn seen(f: &Film, value: Option<(i32, i32)>, t: f32) -> f32 {
        let Some((_, c)) = f.curves().find(|c| c.0 == value) else { return f.last[VALUES.iter().position(|v| *v == value).unwrap()] };
        if t >= c.end {
            return c.last;
        }
        let p = c.parts.iter().rev().find(|p| p.begin <= t).unwrap();
        let t = t - p.begin;
        p.at[0] + t * (p.at[1] + t * (p.at[2] + t * p.at[3]))
    }

    #[test]
    fn the_curves_follow_the_springs() {
        let now = Instant::now();
        let mut t = Travel::new(flow(1, W));
        t.go(now, flow(0, W), None, W, Some(SPRING));
        let f = t.film(now, SIZE, MIDDLE, EYE);
        for i in 0..100 {
            let s = i as f32 * 0.005;
            let m = t.to.at(now + Duration::from_secs_f32(s)).matrix(SIZE, MIDDLE, EYE);
            let x = seen(&f, Some((3, 0)), s);
            assert!((x - m[3][0]).abs() < 0.5, "{x} is not {} at {s}", m[3][0]);
            let k = seen(&f, Some((0, 3)), s);
            assert!((k - m[0][3]).abs() * W < 0.002, "{k} is not {} at {s}", m[0][3]);
        }
        assert_eq!(seen(&f, Some((3, 0)), 9.0), flow(0, W).matrix(SIZE, MIDDLE, EYE)[3][0], "and end where the card belongs");
    }
    #[test]
    fn a_card_that_changes_its_mind_does_not_jump() {
        let now = Instant::now();
        let mut t = Travel::new(stack(0, W));
        t.go(now, stack(3, W), Some(Around::Front), W, Some(SPRING));
        // Halfway out, halfway in, and long after.
        for ms in [40, 200, 900] {
            let mut t = Travel { to: t.to, out: t.out, spring: t.spring };
            let then = now + Duration::from_millis(ms);
            let film = t.film(now, SIZE, MIDDLE, EYE);
            let was: Vec<f32> = VALUES.iter().map(|v| seen(&film, *v, ms as f32 / 1000.0)).collect();
            t.go(then, stack(0, W), None, W, Some(SPRING));
            let film = t.film(then, SIZE, MIDDLE, EYE);
            for (v, was) in VALUES.iter().zip(was) {
                let is = seen(&film, *v, 0.0);
                assert!((is - was).abs() < 0.02 * was.abs().max(1.0), "{v:?} jumps from {was} to {is} after {ms} ms");
            }
        }
    }
    #[test]
    fn a_card_that_goes_around_is_unseen_where_it_changes_sides() {
        let now = Instant::now();
        for way in [Around::Front, Around::Back] {
            let mut t = Travel::new(stack(0, W));
            t.go(now, stack(3, W), Some(way), W, Some(SPRING));
            let f = t.film(now, SIZE, MIDDLE, EYE);
            let side = t.out.unwrap().2.duration_since(now).as_secs_f32();
            for s in [side - 0.001, side + 0.001] {
                assert!(seen(&f, None, s).abs() < 0.06, "{way:?}");
            }
            assert_eq!(seen(&f, None, 9.0), 1.0);
        }
    }
    #[test]
    fn a_card_stays_where_it_is_when_the_stage_moves() {
        let now = Instant::now();
        let mut t = Travel::new(flow(0, W));
        t.shift(now, (80.0, -20.0));
        t.go(now, flow(0, W), None, W, Some(SPRING));
        let f = t.film(now, SIZE, (MIDDLE.0 - 80.0, MIDDLE.1 + 20.0), EYE);
        let was = flow(0, W).matrix(SIZE, MIDDLE, EYE);
        assert!((seen(&f, Some((3, 0)), 0.0) - was[3][0]).abs() < 0.01 && (seen(&f, Some((3, 1)), 0.0) - was[3][1]).abs() < 0.01);
    }
    #[test]
    fn without_animations_it_is_there_at_once() {
        let now = Instant::now();
        let mut t = Travel::new(stack(0, W));
        t.go(now, stack(3, W), Some(Around::Front), W, None);
        assert_eq!(t.film(now, SIZE, MIDDLE, EYE).curves().count(), 0);
        assert_eq!(t.target(), stack(3, W));
    }
    #[test]
    fn a_card_that_stays_needs_no_curves() {
        let now = Instant::now();
        let mut t = Travel::new(flow(2, W));
        t.go(now, flow(2, W), None, W, Some(SPRING));
        assert_eq!(t.film(now, SIZE, MIDDLE, EYE).curves().count(), 0);
    }
}

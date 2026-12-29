//! Cards that stand in depth: where each of them is, and what that looks like from in front of the screen.
use crate::{rect, Rect};

/// Where the middle of a card is, counted from the middle of the stage, and how it stands there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    /// Away from whoever looks.
    pub z: f32,
    /// Around its upright axis, in radians. Above 0 the right side is further away.
    pub turn: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub window: isize,
    /// How many are in front of it or, in a stack, how many come before it. 0 is the chosen one.
    pub place: usize,
    pub pose: Pose,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    /// The point of the page that everything far away moves towards.
    pub middle: (f32, f32),
    /// How far the eye is from the page.
    pub eye: f32,
    /// The room of a card. What it shows is fitted inside.
    pub size: (f32, f32),
    pub cards: Vec<Card>,
    /// How many there are, with those that are too far away to be in `cards`.
    pub count: usize,
    /// In a stack the first card goes around to the end.
    pub round: bool,
}

/// Which way a card goes around: out in front and in again behind, or the other way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Around {
    Front,
    Back,
}

/// To each side of the chosen one in a row, and one more that cannot be seen yet.
pub const BESIDE: usize = 4;
/// In a stack.
pub const BEHIND: usize = 6;

/// A card of a row, `by` places right of the chosen one. `w`: how wide a card is.
pub fn flow(by: isize, w: f32) -> Pose {
    if by == 0 {
        return Pose { opacity: 1.0, ..Default::default() };
    }
    let (side, far) = (by.signum() as f32, by.unsigned_abs());
    // They face the middle, so the side next to it is the one further away.
    Pose { x: side * w * (0.62 + 0.2 * (far - 1) as f32), y: 0.0, z: 0.45 * w, turn: -side * 0.96, opacity: if far <= BESIDE { 1.0 } else { 0.0 } }
}

/// The card of a stack with `place` others before it.
pub fn stack(place: usize, w: f32) -> Pose {
    let p = place as f32;
    Pose { x: -0.2 * p * w, y: -0.085 * p * w, z: 0.3 * p * w, turn: 0.42, opacity: if place < BEHIND { 1.0 } else { 0.0 } }
}

/// Where the first card of a stack leaves to, past whoever looks.
pub fn past(p: Pose, w: f32) -> Pose {
    Pose { x: p.x + 0.22 * w, y: p.y + 0.12 * w, z: p.z - 0.5 * w, opacity: 0.0, ..p }
}
/// Where a card comes from that joins at the end.
pub fn beyond(p: Pose, w: f32) -> Pose {
    Pose { z: p.z + 0.3 * w, opacity: 0.0, ..p }
}

/// Whether a card of a stack of `count` goes around on its way from one place to the other. `front`: the place that the new
/// first one had.
pub fn around(from: usize, to: usize, front: usize, count: usize) -> Option<Around> {
    if front == 0 {
        None
    } else if front <= count / 2 {
        (to > from).then_some(Around::Front)
    } else {
        (to < from).then_some(Around::Back)
    }
}

impl Pose {
    /// What puts a flat picture of this size, with its corner at 0, where the pose is as seen by an eye in front of `middle`.
    /// In the order of Windows: a point is a row, and it stands on the left.
    pub fn matrix(&self, (w, h): (f32, f32), (cx, cy): (f32, f32), eye: f32) -> [[f32; 4]; 4] {
        let (sin, cos) = self.turn.sin_cos();
        let k = sin / eye;
        // How much smaller it gets at the left side of the picture.
        let far = 1.0 + (self.z - sin * w / 2.0) / eye;
        [[cos + cx * k, cy * k, 0.0, k], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [self.x - cos * w / 2.0 + cx * far, self.y - h / 2.0 + cy * far, 0.0, far]]
    }
    /// The corners on the page, clockwise from the top left one.
    pub fn corners(&self, (w, h): (f32, f32), middle: (f32, f32), eye: f32) -> [(f32, f32); 4] {
        let m = self.matrix((w, h), middle, eye);
        [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(u, v)| {
            let at = |c: usize| u * m[0][c] + v * m[1][c] + m[3][c];
            (at(0) / at(3), at(1) / at(3))
        })
    }
    /// The smallest upright rectangle around it.
    pub fn bounds(&self, size: (f32, f32), middle: (f32, f32), eye: f32) -> Rect {
        around_all(&self.corners(size, middle, eye))
    }
}

pub fn around_all(points: &[(f32, f32)]) -> Rect {
    let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for p in points {
        a = (a.0.min(p.0), a.1.min(p.1));
        b = (b.0.max(p.0), b.1.max(p.1));
    }
    rect(a.0, a.1, b.0 - a.0, b.1 - a.1)
}

impl Deck {
    /// Larger by `k`, on a page whose corner is at `x`, `y`.
    pub fn placed(&self, x: f32, y: f32, k: f32) -> Deck {
        let mut d = self.clone();
        d.middle = ((d.middle.0 + x) * k, (d.middle.1 + y) * k);
        d.eye *= k;
        d.size = (d.size.0 * k, d.size.1 * k);
        for c in &mut d.cards {
            (c.pose.x, c.pose.y, c.pose.z) = (c.pose.x * k, c.pose.y * k, c.pose.z * k);
        }
        d
    }
    /// The same on a page of width `w` that is laid out from right to left.
    pub fn mirror(&mut self, w: f32) {
        self.middle.0 = w - self.middle.0;
        for c in &mut self.cards {
            (c.pose.x, c.pose.turn) = (-c.pose.x, -c.pose.turn);
        }
    }
    /// The furthest first, as they have to be drawn.
    pub fn sort(&mut self) {
        self.cards.sort_by_key(|c| std::cmp::Reverse(c.place));
    }
    pub fn front(&self) -> Option<&Card> {
        self.cards.iter().find(|c| c.place == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZE: (f32, f32) = (400.0, 250.0);
    const MIDDLE: (f32, f32) = (700.0, 300.0);
    const EYE: f32 = 880.0;

    #[test]
    fn the_chosen_one_is_flat_and_as_large_as_its_picture() {
        let c = flow(0, SIZE.0).corners(SIZE, MIDDLE, EYE);
        for (is, want) in c.iter().zip([(500.0, 175.0), (900.0, 175.0), (900.0, 425.0), (500.0, 425.0)]) {
            assert!((is.0 - want.0).abs() < 0.01 && (is.1 - want.1).abs() < 0.01, "{c:?}");
        }
    }
    #[test]
    fn cards_beside_it_are_smaller_towards_the_middle() {
        let tall = |p: Pose| {
            let c = p.corners(SIZE, MIDDLE, EYE);
            (c[3].1 - c[0].1, c[2].1 - c[1].1)
        };
        let (left, right) = (tall(flow(-1, SIZE.0)), tall(flow(1, SIZE.0)));
        assert!(left.0 > left.1 && right.1 > right.0, "{left:?} {right:?}");
        assert!((left.0 - right.1).abs() < 0.01, "both sides alike");
        assert!(left.0 < SIZE.1, "and further away than the chosen one");
    }
    #[test]
    fn the_matrix_agrees_with_an_eye_in_front_of_the_page() {
        let p = Pose { x: 90.0, y: -40.0, z: 130.0, turn: 0.7, opacity: 1.0 };
        let c = p.corners(SIZE, MIDDLE, EYE);
        for (i, (u, v)) in [(-200.0f32, -125.0f32), (200.0, -125.0), (200.0, 125.0), (-200.0, 125.0)].into_iter().enumerate() {
            let k = EYE / (EYE + p.z + u * p.turn.sin());
            let want = (MIDDLE.0 + (p.x + u * p.turn.cos()) * k, MIDDLE.1 + (p.y + v) * k);
            assert!((c[i].0 - want.0).abs() < 0.01 && (c[i].1 - want.1).abs() < 0.01, "{:?} is not {want:?}", c[i]);
        }
    }
    #[test]
    fn nothing_gets_behind_the_eye() {
        let all = (-9..=9).map(|i| flow(i, 1.0)).chain((0..40).map(|i| stack(i, 1.0)));
        for p in all.flat_map(|p| [p, past(p, 1.0), beyond(p, 1.0)]) {
            let m = p.matrix((1.0, 0.6), (0.0, 0.0), 2.2);
            assert!(m[3][3] > 0.3 && m[3][3] + m[0][3] > 0.3, "{p:?}");
        }
    }
    #[test]
    fn a_stack_gets_smaller_towards_its_end() {
        let b: Vec<Rect> = (0..BEHIND).map(|i| stack(i, SIZE.0).bounds(SIZE, MIDDLE, EYE)).collect();
        assert!(b.windows(2).all(|w| w[1].h < w[0].h && w[1].x < w[0].x && w[1].y < w[0].y), "each looks out behind the one before: {b:?}");
    }
    #[test]
    fn the_first_card_goes_around_and_the_others_do_not() {
        let step = |n: usize, by: usize| (0..n).map(|from| around(from, (from + n - by) % n, by, n)).collect::<Vec<_>>();
        assert_eq!(step(4, 1), [Some(Around::Front), None, None, None]);
        assert_eq!(step(4, 3), [None, None, None, Some(Around::Back)]);
        assert_eq!(step(2, 1), [Some(Around::Front), None]);
        assert_eq!(step(6, 2), [Some(Around::Front), Some(Around::Front), None, None, None, None]);
        assert_eq!(step(3, 0), [None; 3]);
    }
    #[test]
    fn a_mirrored_deck_is_the_same_from_the_other_side() {
        let mut d = Deck { middle: (300.0, 100.0), eye: EYE, size: SIZE, cards: vec![Card { window: 1, place: 1, pose: flow(-1, SIZE.0) }], count: 1, round: false };
        let was = d.cards[0].pose.bounds(SIZE, d.middle, EYE);
        d.mirror(1000.0);
        let is = d.cards[0].pose.bounds(SIZE, d.middle, EYE);
        let want = was.mirror(1000.0);
        assert!((is.x - want.x).abs() < 0.01 && (is.w - want.w).abs() < 0.01, "{is:?} {want:?}");
    }
    #[test]
    fn placing_a_deck_scales_what_is_seen() {
        let d = Deck { middle: (300.0, 100.0), eye: EYE, size: SIZE, cards: vec![Card { window: 1, place: 2, pose: stack(2, SIZE.0) }], count: 3, round: true };
        let p = d.placed(50.0, 20.0, 1.5);
        let (a, b) = (d.cards[0].pose.bounds(d.size, d.middle, d.eye).offset(50.0, 20.0).scale(1.5), p.cards[0].pose.bounds(p.size, p.middle, p.eye));
        assert!((a.x - b.x).abs() < 0.1 && (a.y - b.y).abs() < 0.1 && (a.w - b.w).abs() < 0.1, "{a:?} {b:?}");
    }
}

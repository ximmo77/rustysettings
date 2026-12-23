//! The small movements of Windows' own app: pages that come in, the mark that runs along the categories, lists that fold.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::liquid::{Glide, animations};

/// Fast at first, long to settle: Windows' curve for things that come in (0.1, 0.9, 0.2, 1), nearly.
fn settle(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(5)
}

/// Where a new page comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    Below,
    Right,
    Left,
}

const ENTER: Duration = Duration::from_millis(320);
const FADE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug)]
pub struct Enter {
    since: Option<Instant>,
    from: From,
}

impl Enter {
    pub fn still() -> Self {
        Enter { since: None, from: From::Below }
    }

    pub fn now(from: From) -> Self {
        Enter { since: animations().then(Instant::now), from }
    }

    /// How far it is from its place (x, y), how solid, and whether it still moves.
    pub fn at(&self, now: Instant) -> (f32, f32, f32, bool) {
        let Some(d) = self.since.map(|s| now.saturating_duration_since(s)).filter(|d| *d < ENTER) else { return (0., 0., 1., false) };
        let away = 1. - settle(d.as_secs_f32() / ENTER.as_secs_f32());
        let (x, y) = match self.from {
            From::Below => (0., 48. * away),
            From::Right => (64. * away, 0.),
            From::Left => (-64. * away, 0.),
        };
        (x, y, (d.as_secs_f32() / FADE.as_secs_f32()).min(1.), true)
    }
}

/// Settings that Windows answered later fade in instead of popping up.
#[derive(Default)]
pub struct Births {
    all: HashMap<String, Instant>,
    on: bool,
}

impl Births {
    pub fn clear(&mut self) {
        self.all.clear();
        self.on = animations();
    }

    pub fn add(&mut self, key: &str) {
        if self.on && !self.all.contains_key(key) {
            self.all.insert(key.into(), Instant::now());
        }
    }

    pub fn solid(&self, key: &str) -> f32 {
        self.all.get(key).map_or(1., |b| (b.elapsed().as_secs_f32() / FADE.as_secs_f32()).clamp(0., 1.))
    }

    pub fn moves(&self) -> bool {
        self.all.values().any(|b| b.elapsed() < FADE)
    }
}

/// The mark beside the chosen category: its front edge runs ahead, the other follows.
#[derive(Clone, Copy)]
pub struct Mark {
    top: Glide,
    bottom: Glide,
    to: Option<f32>,
}

pub const MARK: f32 = 16.;

impl Mark {
    pub fn new() -> Self {
        Mark { top: Glide::at(0., 200), bottom: Glide::at(MARK, 200), to: None }
    }

    /// Upper edge and height for the target, and whether it still runs.
    pub fn aim(&mut self, to: f32, now: Instant, animate: bool) -> (f32, f32, bool) {
        if self.to != Some(to) {
            // (it does not run in from nowhere)
            let known = self.to.is_some() && animate;
            let (ahead, behind) = (140, 300);
            let down = to > self.to.unwrap_or(to);
            self.top = self.top.within(if down { behind } else { ahead });
            self.bottom = self.bottom.within(if down { ahead } else { behind });
            self.to = Some(to);
            self.top.aim(to, now, known);
            self.bottom.aim(to + MARK, now, known);
        }
        let ((a, m), (b, n)) = (self.top.aim(to, now, animate), self.bottom.aim(to + MARK, now, animate));
        (a, (b - a).max(4.), m || n)
    }

    pub fn forget(&mut self) {
        self.to = None;
    }
}

/// A list in a card that opens and closes.
struct Fold {
    open: bool,
    glide: Glide,
    height: Rc<Cell<f32>>,
}

#[derive(Default)]
pub struct Folds(RefCell<HashMap<String, Fold>>);

/// How much of a list shows.
pub struct Shown {
    /// 0 closed, 1 open.
    pub at: f32,
    pub moves: bool,
    /// The full height as it was last drawn.
    pub height: Rc<Cell<f32>>,
}

impl Folds {
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// `open`: how it is as long as nobody touched it.
    pub fn at(&self, key: &str, open: bool) -> Shown {
        let mut all = self.0.borrow_mut();
        let f = all.entry(key.into()).or_insert_with(|| Fold { open, glide: Glide::at(if open { 1. } else { 0. }, 220), height: Rc::default() });
        let (at, moves) = f.glide.aim(if f.open { 1. } else { 0. }, Instant::now(), animations());
        Shown { at, moves, height: f.height.clone() }
    }

    pub fn flip(&self, key: &str) {
        if let Some(f) = self.0.borrow_mut().get_mut(key) {
            f.open = !f.open;
        }
    }
}

/// The size of a picture that was just clicked: it dips and comes back.
pub fn dip(since: Option<Instant>) -> (f32, bool) {
    const TIME: f32 = 0.28;
    match since.map(|s| s.elapsed().as_secs_f32()).filter(|d| *d < TIME) {
        Some(d) => (1. - 0.22 * (d / TIME * std::f32::consts::PI).sin(), true),
        None => (1., false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_comes_to_rest() {
        let s = Instant::now();
        let e = Enter { since: Some(s), from: From::Right };
        let (a, b) = (e.at(s), e.at(s + Duration::from_millis(100)));
        assert!(a.0 == 64. && a.2 == 0. && a.3 && b.0 < 20. && b.0 > 0.);
        assert_eq!(e.at(s + ENTER), (0., 0., 1., false));
    }

    #[test]
    fn the_mark_stretches_on_its_way() {
        let s = Instant::now();
        let mut m = Mark::new();
        assert_eq!(m.aim(10., s, true), (10., MARK, false));
        m.aim(86., s, true);
        let (_, h, moves) = m.aim(86., s + Duration::from_millis(80), true);
        assert!(moves && h > MARK * 1.5, "{h}");
        assert_eq!(m.aim(86., s + Duration::from_millis(400), true), (86., MARK, false));
    }

    #[test]
    fn a_list_folds() {
        let f = Folds::default();
        assert_eq!(f.at("a", false).at, 0.);
        f.flip("a");
        assert!(f.0.borrow()["a"].open);
    }
}

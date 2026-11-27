//! A steadied stroke: the brush does not sit on the pointer but follows it, so a shaky hand draws
//! a calm line. Two ways: **smoothing** (the brush runs after the pointer, the more smoothing the
//! further behind, and reaches it when the stroke ends, along the way the pointer went) and the
//! **pulled string** (the brush is
//! pulled on a string of a set length and stays where it is while the string is slack, so a
//! corner can be set down and turned on, and the stroke ends where the brush is).
//!
//! Positions are in whatever unit the caller draws in (screen points here, so a string's length
//! is what is seen); times are in milliseconds. Everything is plain arithmetic: the same for a
//! painted stroke and for a vector one.

/// How a stroke is steadied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Steady {
    /// The brush is on the pointer.
    #[default]
    Off,
    /// The brush runs after the pointer: how much, 0 to 1.
    Smooth(f32),
    /// The brush is pulled on a string this long.
    String(f32),
}

/// The longest string there is, and the shortest.
pub const MAX_STRING: f32 = 200.0;
pub const MIN_STRING: f32 = 2.0;
/// How long the brush takes to cover most of its way to the pointer at full smoothing, in
/// milliseconds (the time in which the gap falls to about a third).
const SLOWEST_MS: f32 = 300.0;
/// A step smaller than this is no step.
const LEAST: f32 = 0.01;
/// How many of the pointer's last moves a smoothed stroke keeps to end along (seconds of a pen's).
const MOST_PASSED: usize = 256;
/// How long a step of a smoothed stroke's ending is at the most, about, and how many steps there
/// are at the most.
const END_STEP: f32 = 3.0;
const MOST_END: usize = 48;
/// How far a smoothed stroke's ending leans from the straight way to the pointer towards the way
/// the pointer went: all the way, it ends as the pointer came in but wavers on its way there
/// (the brush was heading straight for the pointer, so it has to turn twice); half way it stays
/// a calm line, which is what smoothing is for.
const END_LEAN: f32 = 0.5;

impl Steady {
    /// Brought into what there is (a number that is none: off).
    pub fn sane(self) -> Steady {
        match self {
            Steady::Off => Steady::Off,
            Steady::Smooth(a) if a.is_finite() && a > 0.0 => Steady::Smooth(a.min(1.0)),
            Steady::String(l) if l.is_finite() => Steady::String(l.clamp(MIN_STRING, MAX_STRING)),
            _ => Steady::Off,
        }
    }
}

/// One time a smoothed brush followed the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Passed {
    /// Where the brush was before.
    from: [f32; 2],
    /// Where the pointer was.
    pointer: [f32; 2],
    /// How long the brush had to follow it, in milliseconds.
    took_ms: f32,
}

/// One stroke being steadied: where its brush is.
#[derive(Clone, Debug, PartialEq)]
pub struct Steadier {
    how: Steady,
    brush: [f32; 2],
    /// When the brush last followed the pointer.
    clock_ms: f64,
    /// A smoothed stroke: the pointer's last moves, oldest first (see [`Steadier::finish`]).
    passed: std::collections::VecDeque<Passed>,
}

impl Steadier {
    /// A stroke that starts with the pointer at `at`: the brush starts there too.
    pub fn start(how: Steady, at: [f32; 2], time_ms: f64) -> Steadier {
        Steadier { how: how.sane(), brush: at, clock_ms: time_ms, passed: Default::default() }
    }

    /// Where the brush is.
    pub fn brush(&self) -> [f32; 2] {
        self.brush
    }

    pub fn how(&self) -> Steady {
        self.how
    }

    /// The pointer is at `pointer` at `time_ms`: where the brush goes (none: it stays).
    pub fn follow(&mut self, pointer: [f32; 2], time_ms: f64) -> Option<[f32; 2]> {
        if !pointer.iter().all(|v| v.is_finite()) || !time_ms.is_finite() {
            return None;
        }
        let passed = (time_ms - self.clock_ms).max(0.0) as f32;
        self.clock_ms = self.clock_ms.max(time_ms);
        let gap = [pointer[0] - self.brush[0], pointer[1] - self.brush[1]];
        let far = gap[0].hypot(gap[1]);
        if matches!(self.how, Steady::Smooth(_)) {
            self.keep(pointer, passed);
        }
        let step = match self.how {
            Steady::Off => 1.0,
            Steady::Smooth(amount) => {
                // (the gap falls to 1/e in `amount² × SLOWEST_MS`: gentle at first, heavy at the end)
                closing(passed, amount * amount * SLOWEST_MS)
            }
            Steady::String(length) => {
                if far <= length {
                    0.0
                } else {
                    (far - length) / far
                }
            }
        };
        if far * step < LEAST {
            return None;
        }
        self.brush = [self.brush[0] + gap[0] * step, self.brush[1] + gap[1] * step];
        Some(self.brush)
    }

    /// Notes that the brush had `took_ms` to follow the pointer at `pointer` from where it is.
    fn keep(&mut self, pointer: [f32; 2], took_ms: f32) {
        match self.passed.back_mut() {
            // (a pointer that rests is one move, however many times it is followed there)
            Some(last) if last.pointer == pointer => last.took_ms += took_ms,
            _ => {
                if self.passed.len() >= MOST_PASSED {
                    self.passed.pop_front();
                }
                self.passed.push_back(Passed { from: self.brush, pointer, took_ms });
            }
        }
    }

    /// Where the brush would be now had it followed the pointer's last moves with the gap falling
    /// to 1/e in `slow_ms`: where it is for the smoothing it has, the pointer for none.
    fn with_smoothing(&self, slow_ms: f32) -> [f32; 2] {
        let Some(first) = self.passed.front() else { return self.brush };
        self.passed.iter().fold(first.from, |brush, p| {
            let step = closing(p.took_ms, slow_ms);
            [brush[0] + (p.pointer[0] - brush[0]) * step, brush[1] + (p.pointer[1] - brush[1]) * step]
        })
    }

    /// The pointer is let go at `pointer`: where the brush still goes to end the stroke, step by
    /// step, each with its time. One on a string ends where the brush is (no step). A smoothed
    /// one reaches the pointer **leaning towards the way the pointer went**: each step leans
    /// further from the straight way there (the way the brush was going) towards where the brush
    /// would be with less and less smoothing, down to none ([`END_LEAN`] of the way). So a stroke
    /// let go in a turn ends round the turn and not straight across it, with no corner where the
    /// ending starts and no waver. The steps take as long as the brush was behind.
    pub fn finish(&mut self, pointer: [f32; 2]) -> Vec<([f32; 2], f64)> {
        let far = (pointer[0] - self.brush[0]).hypot(pointer[1] - self.brush[1]);
        if !pointer.iter().all(|v| v.is_finite()) || far < LEAST {
            return Vec::new();
        }
        let slow = match self.how {
            Steady::String(_) => return Vec::new(),
            Steady::Off => 0.0,
            Steady::Smooth(amount) => amount * amount * SLOWEST_MS,
        };
        let steps = if slow > 0.0 { ((far / END_STEP).ceil() as usize).clamp(1, MOST_END) } else { 1 };
        let mut way: Vec<([f32; 2], f64)> = Vec::with_capacity(steps);
        let from = self.brush;
        let mut last = from;
        for step in 1..=steps {
            let part = step as f32 / steps as f32;
            let at = if step == steps {
                pointer
            } else {
                // (from the straight way, which is the way the brush was going, part of the way
                // over to where less smoothing puts it: no corner where the ending starts)
                let (less, over) = (self.with_smoothing(slow * (1.0 - part)), END_LEAN * part * part * (3.0 - 2.0 * part));
                let straight = [from[0] + (pointer[0] - from[0]) * part, from[1] + (pointer[1] - from[1]) * part];
                [straight[0] + (less[0] - straight[0]) * over, straight[1] + (less[1] - straight[1]) * over]
            };
            let near = (at[0] - last[0]).hypot(at[1] - last[1]) < LEAST;
            match way.last_mut() {
                // (the last step is the pointer itself, however near the one before came)
                Some(before) if near && step == steps => before.0 = pointer,
                _ if near || !at.iter().all(|v| v.is_finite()) => {}
                _ => {
                    way.push((at, self.clock_ms + f64::from(slow * part)));
                    last = at;
                }
            }
        }
        self.brush = pointer;
        self.passed.clear();
        way
    }

    /// Whether the brush is still on its way to a pointer resting at `pointer` (a smoothed
    /// stroke goes on while the hand is still).
    pub fn behind(&self, pointer: [f32; 2]) -> bool {
        matches!(self.how, Steady::Smooth(_)) && (pointer[0] - self.brush[0]).hypot(pointer[1] - self.brush[1]) >= LEAST
    }
}

/// How much of its gap to the pointer a smoothed brush closes in `passed_ms`, the gap falling to
/// 1/e in `slow_ms` (all of it with no smoothing).
fn closing(passed_ms: f32, slow_ms: f32) -> f32 {
    if slow_ms <= 0.0 { 1.0 } else { 1.0 - (-passed_ms / slow_ms).exp() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn off_the_brush_is_on_the_pointer() {
        let mut s = Steadier::start(Steady::Off, [10.0, 10.0], 0.0);
        assert_eq!(s.follow([30.0, 15.0], 4.0), Some([30.0, 15.0]));
        assert_eq!(s.follow([30.0, 15.0], 8.0), None, "it did not move");
        assert_eq!(s.finish([31.0, 15.0]), vec![([31.0, 15.0], 8.0)]);
        assert!(!s.behind([99.0, 99.0]));
    }

    #[test]
    fn a_string_pulls_the_brush_only_when_it_is_taut() {
        let mut s = Steadier::start(Steady::String(20.0), [0.0, 0.0], 0.0);
        // slack: the pointer wanders inside the string's length and the brush stays
        assert_eq!(s.follow([12.0, 0.0], 5.0), None);
        assert_eq!(s.follow([0.0, 19.0], 10.0), None);
        // taut: the brush is pulled to a string's length behind the pointer, on the line to it
        let b = s.follow([50.0, 0.0], 15.0).unwrap();
        assert!(near(b[0], 30.0) && near(b[1], 0.0), "{b:?}");
        // the pointer comes back over the brush: slack again
        assert_eq!(s.follow([35.0, 5.0], 20.0), None);
        // pulled the other way, at an angle (a 3-4-5 triangle scaled: 40 away, 20 of string)
        let b = s.follow([54.0, 32.0], 25.0).unwrap();
        assert!(near(b[0], 42.0) && near(b[1], 16.0), "{b:?}");
        // let go: the stroke ends where the brush is, not at the pointer
        assert_eq!(s.finish([100.0, 100.0]), vec![]);
        assert!(near(s.brush()[0], 42.0) && near(s.brush()[1], 16.0));
        assert!(!s.behind([100.0, 100.0]), "a string does not move by itself");
    }

    #[test]
    fn smoothing_runs_after_the_pointer_and_reaches_it_at_the_end() {
        // full smoothing: after 300 ms the gap is 1/e of what it was
        let mut s = Steadier::start(Steady::Smooth(1.0), [0.0, 0.0], 0.0);
        let b = s.follow([100.0, 0.0], 300.0).unwrap();
        assert!(near(b[0], 63.212), "{b:?}");
        assert!(s.behind([100.0, 0.0]));
        // the hand rests: the brush goes on towards it
        let b = s.follow([100.0, 0.0], 600.0).unwrap();
        assert!(near(b[0], 86.466), "{b:?}");
        // let go: it reaches the pointer
        assert_eq!(s.finish([100.0, 0.0]).last().map(|end| end.0), Some([100.0, 0.0]));
        assert_eq!(s.brush(), [100.0, 0.0]);
        assert!(!s.behind([100.0, 0.0]));
        // half smoothing is four times as quick (75 ms)
        let mut s = Steadier::start(Steady::Smooth(0.5), [0.0, 0.0], 0.0);
        assert!(near(s.follow([100.0, 0.0], 75.0).unwrap()[0], 63.212));
    }

    #[test]
    fn smoothing_is_the_same_in_many_small_steps_as_in_one() {
        let mut one = Steadier::start(Steady::Smooth(0.8), [0.0, 0.0], 0.0);
        let mut many = one.clone();
        let whole = one.follow([40.0, -20.0], 96.0).unwrap();
        let mut last = [0.0, 0.0];
        for i in 1..=24 {
            last = many.follow([40.0, -20.0], f64::from(i) * 4.0).unwrap();
        }
        assert!(near(whole[0], last[0]) && near(whole[1], last[1]), "{whole:?} {last:?}");
    }

    #[test]
    fn a_shaky_line_comes_out_calmer() {
        // the pointer goes right, shaking 6 up and down every 8 ms
        let path = |i: i32| [f32::from(i as i16) * 4.0, if i % 2 == 0 { 6.0 } else { -6.0 }];
        let shake = |how: Steady| {
            let mut s = Steadier::start(how, path(0), 0.0);
            let mut widest: f32 = 0.0;
            for i in 1..60 {
                if let Some(b) = s.follow(path(i), f64::from(i) * 8.0)
                    && i > 20
                {
                    widest = widest.max(b[1].abs());
                }
            }
            widest
        };
        assert!(shake(Steady::Off) > 5.9);
        assert!(shake(Steady::Smooth(0.5)) < 1.0, "{}", shake(Steady::Smooth(0.5)));
        assert!(shake(Steady::String(24.0)) < 1.5, "{}", shake(Steady::String(24.0)));
    }

    /// A pointer that goes right for 200 and then down for 200, 10 every 8 ms, followed at full
    /// smoothing: the brush is still well behind when it is let go at the far corner.
    fn round_a_corner() -> (Steadier, f64) {
        let mut s = Steadier::start(Steady::Smooth(1.0), [0.0, 0.0], 0.0);
        let mut time = 0.0;
        for i in 1..=20u8 {
            time += 8.0;
            s.follow([f32::from(i) * 10.0, 0.0], time);
        }
        for i in 1..=20u8 {
            time += 8.0;
            s.follow([200.0, f32::from(i) * 10.0], time);
        }
        (s, time)
    }

    #[test]
    fn a_smoothed_stroke_ends_along_the_way_the_pointer_went_not_straight_to_it() {
        let (mut s, time) = round_a_corner();
        let from = s.brush();
        assert!(from[0] < 180.0 && from[1] < 120.0, "still behind: {from:?}");
        let end = s.finish([200.0, 200.0]);
        assert!(end.len() >= 8, "a curve, in steps: {}", end.len());
        assert_eq!(end.last().map(|e| e.0), Some([200.0, 200.0]), "it reaches the pointer");
        assert_eq!(s.brush(), [200.0, 200.0]);
        // How far each step is from the straight way to the pointer, on the side the corner is on
        // (the pointer turned at (200, 0)).
        let (dx, dy) = (200.0 - from[0], 200.0 - from[1]);
        let off = |p: [f32; 2]| (dx * (p[1] - from[1]) - dy * (p[0] - from[0])) / dx.hypot(dy);
        let corner = off([200.0, 0.0]);
        let bends: Vec<f32> = end.iter().map(|e| off(e.0) * corner.signum()).collect();
        assert!(bends.iter().all(|b| *b > -0.01), "never on the other side: {bends:?}");
        let most = bends.iter().copied().fold(0.0, f32::max);
        assert!(most > 5.0, "it swings out towards where the pointer went, {most} at the most");
        // no corner where the ending starts (the brush was going straight for the pointer), and it
        // comes in as the pointer did, going down
        let turned = |a: [f32; 2], b: [f32; 2], way: [f32; 2]| {
            let step = [b[0] - a[0], b[1] - a[1]];
            ((step[0] * way[1] - step[1] * way[0]) / (step[0].hypot(step[1]) * way[0].hypot(way[1]))).asin().to_degrees().abs()
        };
        assert!(turned(from, end[0].0, [dx, dy]) < 5.0, "{} degrees off at the start", turned(from, end[0].0, [dx, dy]));
        // and comes in nearer the way the pointer came in (going down) than the straight way does,
        // turning one way only on its way there after the first lean
        let n = end.len();
        let (comes_in, straight) = (turned(end[n - 2].0, end[n - 1].0, [0.0, 1.0]), turned(from, [200.0, 200.0], [0.0, 1.0]));
        assert!(comes_in < straight - 5.0, "{comes_in} degrees off going down at the end, the straight way {straight}");
        // steps a brush can paint through: none long, each further on, each later than the last
        let mut last = (from, time);
        for step in &end {
            let far = (step.0[0] - last.0[0]).hypot(step.0[1] - last.0[1]);
            assert!(far > 0.0 && far < 40.0, "{far} from {last:?} to {step:?}");
            assert!(step.0[1] >= last.0[1] - 0.01, "it goes on down: {last:?} then {step:?}");
            assert!(step.1 >= last.1 && step.1 <= time + 300.0, "{step:?}");
            last = *step;
        }
    }

    #[test]
    fn a_smoothed_straight_stroke_ends_straight() {
        let mut s = Steadier::start(Steady::Smooth(0.7), [0.0, 5.0], 0.0);
        for i in 1..=30u8 {
            s.follow([f32::from(i) * 6.0, 5.0], f64::from(i) * 8.0);
        }
        let from = s.brush();
        let end = s.finish([180.0, 5.0]);
        assert!(end.len() >= 2);
        assert!(end.iter().all(|e| (e.0[1] - 5.0).abs() < 1e-3), "{end:?}");
        let mut last = from[0];
        for step in &end {
            assert!(step.0[0] > last, "{end:?}");
            last = step.0[0];
        }
        assert_eq!(end.last().map(|e| e.0), Some([180.0, 5.0]));
    }

    #[test]
    fn a_long_stroke_keeps_only_so_much_of_where_the_pointer_went() {
        // thousands of samples, round and round: ending it is still a few steps, all finite
        let mut s = Steadier::start(Steady::Smooth(1.0), [100.0, 0.0], 0.0);
        let mut at = [100.0, 0.0];
        for i in 1..=5000u16 {
            let turn = f32::from(i) * 0.05;
            at = [100.0 * turn.cos(), 100.0 * turn.sin()];
            s.follow(at, f64::from(i) * 4.0);
        }
        let end = s.finish(at);
        assert!(!end.is_empty() && end.len() <= 64, "{}", end.len());
        assert!(end.iter().all(|e| e.0.iter().all(|v| v.is_finite()) && e.1.is_finite()));
        assert_eq!(end.last().map(|e| e.0), Some(at));
        // let go where the brush is already: nothing more to draw
        assert_eq!(s.finish(at), vec![]);
    }

    #[test]
    fn junk_is_brought_into_what_there_is() {
        assert_eq!(Steady::Smooth(f32::NAN).sane(), Steady::Off);
        assert_eq!(Steady::Smooth(0.0).sane(), Steady::Off);
        assert_eq!(Steady::Smooth(-2.0).sane(), Steady::Off);
        assert_eq!(Steady::Smooth(9.0).sane(), Steady::Smooth(1.0));
        assert_eq!(Steady::String(f32::INFINITY).sane(), Steady::Off);
        assert_eq!(Steady::String(0.0).sane(), Steady::String(MIN_STRING));
        assert_eq!(Steady::String(1e9).sane(), Steady::String(MAX_STRING));
        let mut s = Steadier::start(Steady::Smooth(0.5), [0.0, 0.0], 0.0);
        assert_eq!(s.follow([f32::NAN, 0.0], 10.0), None);
        assert_eq!(s.follow([5.0, 0.0], f64::NAN), None);
        assert_eq!(s.finish([f32::INFINITY, 0.0]), vec![]);
        assert_eq!(s.brush(), [0.0, 0.0]);
        // time that runs backwards moves nothing and breaks nothing
        let mut s = Steadier::start(Steady::Smooth(0.5), [0.0, 0.0], 100.0);
        assert_eq!(s.follow([50.0, 0.0], 40.0), None);
        assert!(s.follow([50.0, 0.0], 140.0).is_some());
    }
}

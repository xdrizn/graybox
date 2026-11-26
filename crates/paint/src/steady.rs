//! A steadied stroke: the brush does not sit on the pointer but follows it, so a shaky hand draws
//! a calm line. Two ways: **smoothing** (the brush runs after the pointer, the more smoothing the
//! further behind, and reaches it when the stroke ends) and the **pulled string** (the brush is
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

/// One stroke being steadied: where its brush is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steadier {
    how: Steady,
    brush: [f32; 2],
    /// When the brush last followed the pointer.
    clock_ms: f64,
}

impl Steadier {
    /// A stroke that starts with the pointer at `at`: the brush starts there too.
    pub fn start(how: Steady, at: [f32; 2], time_ms: f64) -> Steadier {
        Steadier { how: how.sane(), brush: at, clock_ms: time_ms }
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
        let step = match self.how {
            Steady::Off => 1.0,
            Steady::Smooth(amount) => {
                // (the gap falls to 1/e in `amount² × SLOWEST_MS`: gentle at first, heavy at the end)
                let slow = amount * amount * SLOWEST_MS;
                if slow <= 0.0 { 1.0 } else { 1.0 - (-passed / slow).exp() }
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

    /// The pointer is let go at `pointer`: where the brush still goes to end the stroke. A
    /// smoothed stroke reaches the pointer; one on a string ends where the brush is.
    pub fn finish(&mut self, pointer: [f32; 2]) -> Option<[f32; 2]> {
        let reaches = matches!(self.how, Steady::Off | Steady::Smooth(_)) && pointer.iter().all(|v| v.is_finite());
        if !reaches || (pointer[0] - self.brush[0]).hypot(pointer[1] - self.brush[1]) < LEAST {
            return None;
        }
        self.brush = pointer;
        Some(pointer)
    }

    /// Whether the brush is still on its way to a pointer resting at `pointer` (a smoothed
    /// stroke goes on while the hand is still).
    pub fn behind(&self, pointer: [f32; 2]) -> bool {
        matches!(self.how, Steady::Smooth(_)) && (pointer[0] - self.brush[0]).hypot(pointer[1] - self.brush[1]) >= LEAST
    }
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
        assert_eq!(s.finish([31.0, 15.0]), Some([31.0, 15.0]));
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
        assert_eq!(s.finish([100.0, 100.0]), None);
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
        assert_eq!(s.finish([100.0, 0.0]), Some([100.0, 0.0]));
        assert!(!s.behind([100.0, 0.0]));
        // half smoothing is four times as quick (75 ms)
        let mut s = Steadier::start(Steady::Smooth(0.5), [0.0, 0.0], 0.0);
        assert!(near(s.follow([100.0, 0.0], 75.0).unwrap()[0], 63.212));
    }

    #[test]
    fn smoothing_is_the_same_in_many_small_steps_as_in_one() {
        let mut one = Steadier::start(Steady::Smooth(0.8), [0.0, 0.0], 0.0);
        let mut many = one;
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
        assert_eq!(s.finish([f32::INFINITY, 0.0]), None);
        assert_eq!(s.brush(), [0.0, 0.0]);
        // time that runs backwards moves nothing and breaks nothing
        let mut s = Steadier::start(Steady::Smooth(0.5), [0.0, 0.0], 100.0);
        assert_eq!(s.follow([50.0, 0.0], 40.0), None);
        assert!(s.follow([50.0, 0.0], 140.0).is_some());
    }
}

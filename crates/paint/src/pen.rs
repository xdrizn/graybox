//! The pen's pressure on its way to the brush: the app's own pressure curve, which says how hard
//! the pen has to be pressed. It comes before the brush's own response to pressure (each brush
//! says what pressure does to its size and its opacity).

/// How the tablet's pressure (0 to 1) becomes the pressure the brush is given: one bend, kept as
/// an exponent. 1 gives the tablet's own pressure; below 1 a light hand already gives a strong
/// stroke (softer); above 1 the pen has to be pressed harder (firmer). No pressure is always none
/// and full pressure always full.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    bend: f32,
}

impl Default for Curve {
    fn default() -> Self {
        Curve::LINEAR
    }
}

impl Curve {
    /// The softest and the firmest bend there is.
    pub const SOFTEST: f32 = 0.25;
    pub const FIRMEST: f32 = 4.0;
    /// The tablet's own pressure, unchanged.
    pub const LINEAR: Curve = Curve { bend: 1.0 };

    /// The curve with this bend, brought into what there is (not a number: the tablet's own).
    pub fn new(bend: f32) -> Curve {
        if bend.is_finite() { Curve { bend: bend.clamp(Curve::SOFTEST, Curve::FIRMEST) } } else { Curve::LINEAR }
    }

    pub fn bend(self) -> f32 {
        self.bend
    }

    pub fn is_linear(self) -> bool {
        (self.bend - 1.0).abs() < 0.005
    }

    /// The pressure the brush is given for the tablet's `pressure`.
    pub fn at(self, pressure: f32) -> f32 {
        if !pressure.is_finite() {
            return 0.0;
        }
        pressure.clamp(0.0, 1.0).powf(self.bend).clamp(0.0, 1.0)
    }

    /// What half the tablet's pressure gives: where the curve's handle is.
    pub fn at_half(self) -> f32 {
        self.at(0.5)
    }

    /// The curve that gives `out` at half the tablet's pressure (the handle dragged there).
    pub fn through_half(out: f32) -> Curve {
        if !out.is_finite() || out <= 0.0 {
            return Curve::new(Curve::FIRMEST);
        }
        if out >= 1.0 {
            return Curve::new(Curve::SOFTEST);
        }
        Curve::new(out.ln() / 0.5_f32.ln())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_linear_curve_gives_the_tablets_own_pressure() {
        for p in [0.0, 0.1, 0.5, 0.73, 1.0] {
            assert!(near(Curve::LINEAR.at(p), p), "{p}");
        }
        assert!(Curve::default().is_linear());
    }

    #[test]
    fn a_softer_curve_gives_more_for_a_light_hand_and_a_firmer_one_less() {
        // half pressure: the square root of a half, and a half squared
        assert!(near(Curve::new(0.5).at(0.5), 0.707_106_77));
        assert!(near(Curve::new(2.0).at(0.5), 0.25));
        // none is none and full is full, whatever the bend
        for bend in [0.25, 0.5, 1.0, 2.0, 4.0] {
            assert_eq!(Curve::new(bend).at(0.0), 0.0);
            assert_eq!(Curve::new(bend).at(1.0), 1.0);
        }
    }

    #[test]
    fn the_handle_dragged_to_a_height_gives_the_curve_through_it() {
        assert!(near(Curve::through_half(0.25).bend(), 2.0));
        assert!(near(Curve::through_half(0.5).bend(), 1.0));
        assert!(near(Curve::through_half(0.707_106_77).bend(), 0.5));
        for out in [0.1, 0.3, 0.5, 0.8] {
            assert!(near(Curve::through_half(out).at_half(), out), "{out}");
        }
    }

    #[test]
    fn junk_is_brought_into_what_there_is() {
        assert_eq!(Curve::new(f32::NAN), Curve::LINEAR);
        assert_eq!(Curve::new(100.0).bend(), Curve::FIRMEST);
        assert_eq!(Curve::new(-3.0).bend(), Curve::SOFTEST);
        assert_eq!(Curve::through_half(0.0).bend(), Curve::FIRMEST);
        assert_eq!(Curve::through_half(-1.0).bend(), Curve::FIRMEST);
        assert_eq!(Curve::through_half(1.0).bend(), Curve::SOFTEST);
        assert_eq!(Curve::through_half(f32::NAN).bend(), Curve::FIRMEST);
        assert_eq!(Curve::through_half(0.999).bend(), Curve::SOFTEST);
        assert_eq!(Curve::LINEAR.at(f32::NAN), 0.0);
        assert_eq!(Curve::LINEAR.at(7.0), 1.0);
        assert_eq!(Curve::LINEAR.at(-7.0), 0.0);
    }
}

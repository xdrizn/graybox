//! Graybox (G22): the Paper effect's settings. A layer effect: parts of the layer come out
//! lighter and darker, more and less opaque, in soft organic patches, like old paper or a painted
//! surface. Works on anything a layer draws (fills, strokes, lines, text) and combines with the
//! other effects in list order.

use serde::{Deserialize, Serialize};

/// A Paper effect. Shares are 0–1; `scale` is in document units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paper {
    /// How large the patches are (document units across a patch).
    pub scale: f64,
    /// How much lighter and darker the patches get (0: not at all, 1: to white and black).
    pub contrast: f64,
    /// The opacity of the thinnest patches.
    #[serde(alias = "opacityMin")]
    pub opacity_min: f64,
    /// The opacity of the fullest patches.
    #[serde(alias = "opacityMax")]
    pub opacity_max: f64,
    /// How far the patches' colour wanders from the layer's own.
    #[serde(alias = "colorVariation")]
    pub color_variation: f64,
    /// Another seed draws other patches.
    pub seed: u32,
}

impl Default for Paper {
    fn default() -> Self {
        Self { scale: 48.0, contrast: 0.3, opacity_min: 0.55, opacity_max: 1.0, color_variation: 0.0, seed: 0 }
    }
}

impl Paper {
    pub const MIN_SCALE: f64 = 1.0;
    pub const MAX_SCALE: f64 = 4000.0;

    /// The values made safe to draw: finite (non-finite ones at their defaults) and in range, the
    /// opacity range in order.
    pub fn sanitized(&self) -> Paper {
        let d = Paper::default();
        let ok = |v: f64, dv: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { dv };
        let share = |v: f64, dv: f64| ok(v, dv, 0.0, 1.0);
        let (lo, hi) = (share(self.opacity_min, d.opacity_min), share(self.opacity_max, d.opacity_max));
        Paper {
            scale: ok(self.scale, d.scale, Self::MIN_SCALE, Self::MAX_SCALE),
            contrast: share(self.contrast, d.contrast),
            opacity_min: lo.min(hi),
            opacity_max: lo.max(hi),
            color_variation: share(self.color_variation, d.color_variation),
            seed: self.seed,
        }
    }
}

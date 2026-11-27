//! What the open layer's own picture is given before it is drawn in its place (G18.6): its own
//! blend mode, and the layers clipped to it.
//!
//! The pictures of the page around the open layer ([`super::inplace`]) put it where it belongs
//! with plain quads, which is all a layer blending as Normal needs. A blend mode is not that
//! plain: what a pixel shows depends on what is behind it. And the layers clipped to the open one
//! show only where it is painted, which changes with every stroke. Both are worked out here, a
//! pixel at a time, on the part of the layer's picture that changed, before it goes to the
//! screen: each pixel takes the colour its blend mode makes of it and of what is behind it, and
//! then the clipped layers' colour over that, as far as the pixel is painted. The quads still
//! put it on the page as before.
//!
//! The clipped layers are drawn over the page through the open layer's alpha and opacity, so
//! over a pixel half painted (or a layer half opaque) they also cover half of what is behind
//! it: such a pixel is made that much more covering. For that the layer's own opacity is worked
//! in here too, and the pictures around a layer that is given something show it at full opacity.

use figcraft_color::BlendMode;
use figcraft_geom::{Affine, Point};
use figcraft_paint::Rect;
use figcraft_render::View;

/// What the open layer's picture is given: the pictures it is worked out from, of the part
/// `view` of the page.
pub(crate) struct Dress {
    pub(crate) view: View,
    /// The layer's own blend mode, when it has one (not Normal) and blends with the page.
    pub(crate) blend: Option<BlendMode>,
    /// What is behind the layer: opaque RGBA rows.
    pub(crate) behind: Vec<u8>,
    /// The layers clipped to it, alone and unclipped: premultiplied RGBA rows.
    pub(crate) riders: Option<Vec<u8>>,
    /// The layer's own opacity, 0 to 1: each pixel is made that much less covering first.
    pub(crate) opacity: f32,
}

impl Dress {
    /// Gives the layer's pixels `bytes` (premultiplied RGBA rows of its box `at`) what the page
    /// gives them; `to_page` takes the layer's pixels to the page. Pixels the pictures don't
    /// reach (off screen) stay as they are.
    pub(crate) fn apply(&self, at: Rect, bytes: &mut [u8], to_page: Affine) {
        let (w, h) = (self.view.width as usize, self.view.height as usize);
        let fits = |picture: &[u8]| picture.len() == w * h * 4;
        let riders = self.riders.as_deref().filter(|r| fits(r));
        let blend = self.blend.filter(|_| fits(&self.behind));
        let faint = (self.opacity.is_finite() && self.opacity < 1.0).then(|| (self.opacity.max(0.0) * 256.0).round() as u32);
        if (riders.is_none() && blend.is_none() && faint.is_none()) || at.width == 0 || bytes.len() != at.width as usize * at.height as usize * 4 {
            return;
        }
        // Where a point of the layer (in its pixels) is in the pictures, and a step of one pixel
        // across and down.
        let place = |x: f64, y: f64| {
            let p = to_page * Point::new(x, y);
            ((p.x - self.view.origin.0) * self.view.scale, (p.y - self.view.origin.1) * self.view.scale)
        };
        let (corner, right, below) = (place(0.0, 0.0), place(1.0, 0.0), place(0.0, 1.0));
        let (across, down) = ((right.0 - corner.0, right.1 - corner.1), (below.0 - corner.0, below.1 - corner.1));
        for (row, line) in bytes.chunks_exact_mut(at.width as usize * 4).enumerate() {
            // (each pixel's middle)
            let (ly, lx) = (f64::from(at.y) + row as f64 + 0.5, f64::from(at.x) + 0.5);
            let (mut vx, mut vy) = (corner.0 + across.0 * lx + down.0 * ly, corner.1 + across.1 * lx + down.1 * ly);
            for px in line.chunks_exact_mut(4) {
                let here = (vx, vy);
                vx += across.0;
                vy += across.1;
                if px[3] == 0 || !(here.0 >= 0.0 && here.1 >= 0.0 && here.0 < w as f64 && here.1 < h as f64) {
                    continue;
                }
                // (at its own opacity)
                let [r, g, b, a] = [px[0], px[1], px[2], px[3]].map(|c| faint.map_or(u32::from(c), |f| (u32::from(c) * f + 128) >> 8));
                if a == 0 {
                    px.fill(0);
                    continue;
                }
                let i = (here.1 as usize * w + here.0 as usize) * 4;
                let (mut own, mut cover) = ([r, g, b], a);
                // Its blend mode, with what is behind it.
                if let (Some(mode), Some(back)) = (blend, self.behind.get(i..i + 3)) {
                    let straight = own.map(|c| c as f32 / a as f32);
                    let mixed = mix(mode, [back[0], back[1], back[2]].map(|c| f32::from(c) / 255.0), straight);
                    own = mixed.map(|c| ((c.clamp(0.0, 1.0) * a as f32).round() as u32).min(a));
                }
                // The clipped layers over that, as far as it is painted: they hide that much of it
                // and of what is behind it.
                if let Some(over) = riders.and_then(|r| r.get(i..i + 4)) {
                    let hidden = (u32::from(over[3]) * a + 127) / 255;
                    for (c, o) in own.iter_mut().zip(over) {
                        *c = (*c * (255 - hidden) + u32::from(*o) * a + 127) / 255;
                    }
                    cover = a + ((255 - a) * hidden + 127) / 255;
                }
                px[0] = own[0].min(cover) as u8;
                px[1] = own[1].min(cover) as u8;
                px[2] = own[2].min(cover) as u8;
                px[3] = cover.min(255) as u8;
            }
        }
    }
}

/// The layers clipped to the open one, alone (premultiplied RGBA), from the page drawn with the
/// open layer all black and all white, without them (`black`, `white`) and with them
/// (`black_with`, `white_with`): opaque RGBA pictures of one size. Over black they add their
/// colour, and between black and white they hide what they cover. None when the sizes differ.
pub(crate) fn riders_alone(black: &[u8], white: &[u8], black_with: &[u8], white_with: &[u8]) -> Option<Vec<u8>> {
    let n = black.len();
    if [white.len(), black_with.len(), white_with.len()] != [n; 3] || !n.is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    let pixels =
        black.as_chunks::<4>().0.iter().zip(white.as_chunks::<4>().0).zip(black_with.as_chunks::<4>().0.iter().zip(white_with.as_chunks::<4>().0));
    for ((b, w), (bw, ww)) in pixels {
        let sum = |f: &dyn Fn(usize) -> u32| (0..3).map(f).sum::<u32>();
        // How much of the open layer reaches the screen here, and how much still does under them.
        let through = sum(&|c| u32::from(w[c].saturating_sub(b[c])));
        let left = sum(&|c| u32::from(ww[c].saturating_sub(bw[c]))).min(through);
        if through == 0 {
            out.extend_from_slice(&[0; 4]);
            continue;
        }
        let cover = 255 - (left * 255 + through / 2) / through;
        for c in 0..3 {
            let added = u32::from(bw[c].saturating_sub(b[c]));
            out.push(((added * 255 * 3 + through / 2) / through).min(cover) as u8);
        }
        out.push(cover as u8);
    }
    Some(out)
}

/// The colour blend mode `mode` makes of `back` (what is behind) and `own` (the layer's), both
/// opaque, each channel from 0 to 1: the compositing formulas the document's renderer uses.
pub(crate) fn mix(mode: BlendMode, back: [f32; 3], own: [f32; 3]) -> [f32; 3] {
    let each = |f: &dyn Fn(f32, f32) -> f32| [f(back[0], own[0]), f(back[1], own[1]), f(back[2], own[2])];
    let screen = |b: f32, s: f32| b + s - b * s;
    let hard = |b: f32, s: f32| if s <= 0.5 { b * 2.0 * s } else { screen(b, 2.0 * s - 1.0) };
    match mode {
        BlendMode::Normal | BlendMode::PassThrough => own,
        BlendMode::Multiply => each(&|b, s| b * s),
        BlendMode::Screen => each(&screen),
        BlendMode::Overlay => each(&|b, s| hard(s, b)),
        BlendMode::Darken => each(&f32::min),
        BlendMode::Lighten => each(&f32::max),
        BlendMode::ColorDodge => each(&|b, s| {
            if b <= 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (b / (1.0 - s)).min(1.0)
            }
        }),
        BlendMode::ColorBurn => each(&|b, s| {
            if b >= 1.0 {
                1.0
            } else if s <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / s).min(1.0)
            }
        }),
        BlendMode::HardLight => each(&hard),
        BlendMode::SoftLight => each(&|b, s| {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }),
        BlendMode::Difference => each(&|b, s| (b - s).abs()),
        BlendMode::Exclusion => each(&|b, s| b + s - 2.0 * b * s),
        BlendMode::PlusDarker => each(&|b, s| (b + s - 1.0).max(0.0)),
        BlendMode::PlusLighter => each(&|b, s| (b + s).min(1.0)),
        BlendMode::Hue => with_light(with_colourfulness(own, colourfulness(back)), light(back)),
        BlendMode::Saturation => with_light(with_colourfulness(back, colourfulness(own)), light(back)),
        BlendMode::Color => with_light(own, light(back)),
        BlendMode::Luminosity => with_light(back, light(own)),
    }
}

/// How light a colour is.
fn light(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// `c` as light as `l`, kept within 0 to 1 without changing its lightness.
fn with_light(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - light(c);
    let c = c.map(|v| v + d);
    let (l, least, most) = (light(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let mut c = c;
    if least < 0.0 && l - least > 0.0 {
        c = c.map(|v| l + (v - l) * l / (l - least));
    }
    if most > 1.0 && most - l > 0.0 {
        c = c.map(|v| l + (v - l) * (1.0 - l) / (most - l));
    }
    c
}

/// How far a colour's channels are apart.
fn colourfulness(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

/// `c` with its channels `s` apart (a grey stays grey).
fn with_colourfulness(c: [f32; 3], s: f32) -> [f32; 3] {
    let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    c.map(|v| if most > least { (v - least) * s / (most - least) } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.005)
    }

    #[test]
    fn blend_modes_make_the_colours_their_formulas_give() {
        let (back, own) = ([0.8, 0.4, 0.2], [0.5, 0.5, 1.0]);
        // (worked by hand from the compositing formulas)
        let cases = [
            (BlendMode::Normal, [0.5, 0.5, 1.0]),
            (BlendMode::Multiply, [0.4, 0.2, 0.2]),
            (BlendMode::Screen, [0.9, 0.7, 1.0]),
            (BlendMode::Darken, [0.5, 0.4, 0.2]),
            (BlendMode::Lighten, [0.8, 0.5, 1.0]),
            (BlendMode::Difference, [0.3, 0.1, 0.8]),
            (BlendMode::Exclusion, [0.5, 0.5, 0.8]),
            (BlendMode::PlusLighter, [1.0, 0.9, 1.0]),
            (BlendMode::PlusDarker, [0.3, 0.0, 0.2]),
            // overlay: hard light with the two swapped (0.8 > 0.5: screen; 0.4, 0.2: multiply)
            (BlendMode::Overlay, [0.8, 0.4, 0.4]),
            (BlendMode::HardLight, [0.8, 0.4, 1.0]),
            (BlendMode::ColorDodge, [1.0, 0.8, 1.0]),
            (BlendMode::ColorBurn, [0.6, 0.0, 0.2]),
        ];
        for (mode, want) in cases {
            let got = mix(mode, back, own);
            assert!(near(got, want), "{mode:?}: {got:?}, not {want:?}");
        }
        // Luminosity takes the layer's lightness (0.555) and what is behind's colour (0.498 light).
        let lit = mix(BlendMode::Luminosity, back, own);
        assert!((light(lit) - light(own)).abs() < 0.005 && lit[0] > lit[1] && lit[1] > lit[2], "{lit:?}");
        // Colour takes the lightness of what is behind.
        assert!((light(mix(BlendMode::Color, back, own)) - light(back)).abs() < 0.005);
    }

    fn view(width: u32, height: u32) -> View {
        View { origin: (0.0, 0.0), scale: 1.0, width, height }
    }

    fn dress_like(d: &Dress) -> Dress {
        Dress { view: d.view.clone(), blend: d.blend, behind: d.behind.clone(), riders: d.riders.clone(), opacity: d.opacity }
    }

    #[test]
    fn a_layer_that_multiplies_shows_its_colour_times_what_is_behind_it() {
        // Two pixels behind: a mid grey and white. The layer: red on both, the second half clear.
        let dress = Dress {
            view: view(2, 1),
            blend: Some(BlendMode::Multiply),
            behind: vec![128, 128, 128, 255, 255, 255, 255, 255],
            riders: None,
            opacity: 1.0,
        };
        let mut own = vec![255, 0, 0, 255, 128, 0, 0, 128];
        dress.apply(Rect::new(0, 0, 2, 1), &mut own, Affine::IDENTITY);
        assert_eq!(own, vec![128, 0, 0, 255, 128, 0, 0, 128], "red times grey, and red times white, each as covering as it was");
        // At half opacity: half as covering, the same colour.
        let faint = Dress { opacity: 0.5, behind: vec![128, 128, 128, 255], view: view(1, 1), ..dress_like(&dress) };
        let mut own = vec![255, 0, 0, 255];
        faint.apply(Rect::new(0, 0, 1, 1), &mut own, Affine::IDENTITY);
        assert!(own[0].abs_diff(64) <= 1 && own[3].abs_diff(128) <= 1 && own[1] == 0, "{own:?}");
        // A clear pixel stays clear, and one the pictures don't reach stays as it is.
        let mut own = vec![0, 0, 0, 0, 9, 9, 9, 255];
        dress.apply(Rect::new(1, 0, 2, 1), &mut own, Affine::IDENTITY);
        assert_eq!(own, vec![0, 0, 0, 0, 9, 9, 9, 255]);
    }

    #[test]
    fn the_layers_clipped_to_the_open_one_show_where_it_is_painted_and_only_there() {
        // Over the open layer all black the clipped layer adds its green, half covering; between
        // black and white it lets half of the open layer through.
        let (black, white) = ([0, 0, 0, 255], [255, 255, 255, 255]);
        let (black_with, white_with) = ([0, 100, 0, 255], [128, 228, 128, 255]);
        let riders = riders_alone(&black, &white, &black_with, &white_with).unwrap();
        assert!(riders[1].abs_diff(100) <= 1 && riders[3].abs_diff(127) <= 1 && riders[0] == 0, "{riders:?}");
        assert!(riders_alone(&black, &white, &black_with, &[0; 8]).is_none());
        // Where the open layer hides (nothing of it reaches the screen), so do they.
        assert_eq!(riders_alone(&[9, 9, 9, 255], &[9, 9, 9, 255], &[9, 9, 9, 255], &[9, 9, 9, 255]).unwrap(), vec![0; 4]);
        // On a red pixel of the open layer: half red, and the green. On a clear one: nothing.
        let dress = Dress { view: view(1, 1), blend: None, behind: Vec::new(), riders: Some(riders), opacity: 1.0 };
        let mut own = vec![200, 0, 0, 255];
        dress.apply(Rect::new(0, 0, 1, 1), &mut own, Affine::IDENTITY);
        assert!(own[0].abs_diff(100) <= 2 && own[1].abs_diff(100) <= 2 && own[3] == 255, "{own:?}");
        let mut clear = vec![0, 0, 0, 0];
        dress.apply(Rect::new(0, 0, 1, 1), &mut clear, Affine::IDENTITY);
        assert_eq!(clear, vec![0; 4]);
        // Half painted: half of the clipped layer's colour, which hides a quarter of the red and
        // of what is behind (it covers half, of a pixel half painted).
        let mut half = vec![100, 0, 0, 128];
        dress.apply(Rect::new(0, 0, 1, 1), &mut half, Affine::IDENTITY);
        assert!(half[1].abs_diff(50) <= 2 && half[0].abs_diff(75) <= 2 && half[3].abs_diff(160) <= 2, "{half:?}");
    }

    #[test]
    fn a_layer_drawn_larger_is_given_the_page_at_each_of_its_pixels() {
        // The layer's pixels are two page units a side: its second pixel's middle is in the page's
        // fourth column, second row.
        let (w, k) = ([255u8, 255, 255, 255], [0u8, 0, 0, 255]);
        let behind = [[90, 90, 90, 255], [90, 90, 90, 255], [90, 90, 90, 255], [90, 90, 90, 255], w, w, k, k].concat();
        let dress = Dress { view: view(4, 2), blend: Some(BlendMode::Multiply), behind, riders: None, opacity: 1.0 };
        let mut own = vec![200, 200, 200, 255, 200, 200, 200, 255];
        dress.apply(Rect::new(0, 0, 2, 1), &mut own, Affine::scale(2.0));
        assert_eq!(own, vec![200, 200, 200, 255, 0, 0, 0, 255]);
    }
}

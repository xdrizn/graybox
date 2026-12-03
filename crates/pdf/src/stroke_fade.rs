//! Graybox (G23.4): a brush stroke whose ends fade, in the PDF as on the canvas: its bands of
//! opacity ([`figcraft_render::stroke_fade`]) filled under its outline as a clip.

use figcraft_doc::Node;
use figcraft_geom::BezPath;
use krilla::surface::Surface;

use crate::draw::{Exporter, PaintFrame, stroke_rule, to_path};

impl Exporter<'_> {
    /// `n`'s stroke paints along its geometry `(path, closed)`, in `frame`.
    pub(crate) fn stroke_paints(&mut self, s: &mut Surface, n: &Node, (path, closed): (&BezPath, bool), frame: PaintFrame) {
        let area = figcraft_render::draw::stroke_area(n, path, closed);
        let rule = stroke_rule(n, closed);
        let clip = figcraft_render::stroke_fade::bands(n, path, closed).and_then(|bands| {
            let mut cp = (*area).clone();
            cp.apply_affine(frame.transform);
            Some((to_path(&cp)?, bands))
        });
        let Some((clip, bands)) = clip else {
            for p in &n.strokes {
                self.fill(s, &area, rule, p, frame);
            }
            return;
        };
        s.push_clip_path(&clip, &rule);
        for (band, o) in bands.iter() {
            for p in &figcraft_render::stroke_fade::paints(&n.strokes, *o) {
                self.fill(s, band, krilla::paint::FillRule::NonZero, p, frame);
            }
        }
        s.pop();
    }
}

#[cfg(test)]
mod tests {
    use figcraft_color::{Color, Paint};
    use figcraft_doc::{Brush, Document, NodeKind, VectorNetwork};
    use figcraft_geom::kurbo::BezPath;

    use crate::tests::inflated;

    fn pdf(brush: Brush) -> String {
        let mut d = Document::new("fade");
        let page = d.first_page().unwrap();
        let mut line = BezPath::new();
        line.move_to((0.0, 10.0));
        line.line_to((200.0, 10.0));
        let id = d.create(page, NodeKind::Vector { network: VectorNetwork::from_path(&line) }, "S", 0.0, 0.0, 200.0, 20.0).unwrap();
        let n = d.get_mut(id).unwrap();
        n.fills.clear();
        n.strokes = vec![Paint::solid(Color::from_hex("336699").unwrap())];
        n.stroke.weight = 10.0;
        n.stroke.brush = Some(brush);
        let bytes = crate::export_nodes_pdf(&d, &[id]).unwrap();
        // The opacities live in the graphics states, outside the content stream.
        format!("{}{}", String::from_utf8_lossy(&bytes), inflated(&bytes))
    }

    fn fills(s: &str) -> usize {
        s.split_whitespace().filter(|t| *t == "f").count()
    }

    #[test]
    fn a_faded_stroke_is_bands_of_opacity_under_its_outline_as_a_clip() {
        let faded = pdf(Brush { fade_end: Some(0.5), ..Brush::new("ink") });
        let ops: Vec<&str> = faded.split_whitespace().collect();
        assert!(ops.windows(2).any(|w| w[0] == "W" && w[1] == "n"), "a clip");
        assert!(faded.contains("/ca 0."), "partial opacities");
        let plain = pdf(Brush::new("ink"));
        assert!(fills(&faded) > fills(&plain) + 10, "bands: {} {}", fills(&faded), fills(&plain));
        assert!(!plain.contains("/ca 0."));
    }
}

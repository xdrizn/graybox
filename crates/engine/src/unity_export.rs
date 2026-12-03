//! Graybox: export screens for Unity. Each frame sent there gets a folder (named after it) in the
//! chosen Unity export folder with `layout.json` and `sprites/*.png`:
//!
//! - a layer that paints (a fill, a stroke, an image, a shape, a painting) becomes a sprite of its own look,
//!   without the layers inside it, which follow as its children;
//! - a 9-sliced layer becomes one sprite at its base size, its layers included, with its cuts as the
//!   sprite's border (left, bottom, right, top, as Unity takes it);
//! - a text stays text (characters, font, size, colour, alignment);
//! - each layer keeps its box (relative to its parent, top-left origin) and its constraints, which
//!   become RectTransform anchors.
//!
//! The Graybox Live Link package for Unity (`integrations/unity/`) watches the folder and rebuilds the
//! screen when `layout.json` changes.

use figcraft_doc::{Document, HConstraint, Node, NodeId, NodeKind, VConstraint};
use figcraft_geom::Rect;
use serde_json::{Value, json};

use crate::automation::file_access;
use crate::{EngineError, Result};

/// How many layers one screen exports at most.
const MAX_LAYERS: usize = 4096;

/// Export screen (frame) `frame` of `doc` into `dir/<name>/`. Returns the folder written and how
/// many sprites it holds.
pub(crate) fn export(doc: &Document, frame: NodeId, dir: &str, scale: f64) -> Result<(String, usize)> {
    let root = doc.node(frame).ok_or_else(|| EngineError::Other("no such frame".into()))?;
    let name = folder_name(&root.name, frame);
    let out = std::path::Path::new(dir).join(&name);
    let sprites = out.join("sprites");
    file_access::create_dir_all(&sprites)?;
    let mut count = 0usize;
    let mut written = 0usize;
    let base = doc.world_bounds(frame).unwrap_or_default();
    let tree = node_json(doc, root, base, &sprites, scale, &mut count, &mut written, true)?;
    // The same layers in a flat list, each naming its parent (Unity's JsonUtility reads no deeper
    // than ten levels of nesting).
    let mut nodes = Vec::new();
    flatten(&tree, 0, &mut nodes);
    let layout = json!({
        "graybox": 1,
        "name": root.name,
        "id": frame.0,
        "width": root.width,
        "height": root.height,
        "scale": scale,
        "root": tree,
        "nodes": nodes,
    });
    let text = serde_json::to_string_pretty(&layout).map_err(|e| EngineError::Other(e.to_string()))?;
    file_access::write(out.join("layout.json"), text.as_bytes())?;
    Ok((out.to_string_lossy().to_string(), written))
}

/// A folder name from a frame's name: letters, digits, spaces, `-` and `_` kept; the id when
/// nothing is left.
fn folder_name(name: &str, id: NodeId) -> String {
    let clean: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '_' }).collect();
    let clean = clean.trim().trim_matches('_').to_string();
    if clean.is_empty() { format!("Screen {}", id.0) } else { clean }
}

fn h_anchor(c: HConstraint) -> &'static str {
    match c {
        HConstraint::Left => "left",
        HConstraint::Right => "right",
        HConstraint::LeftRight => "stretch",
        HConstraint::Center => "center",
        HConstraint::Scale => "scale",
    }
}

fn v_anchor(c: VConstraint) -> &'static str {
    match c {
        VConstraint::Top => "top",
        VConstraint::Bottom => "bottom",
        VConstraint::TopBottom => "stretch",
        VConstraint::Center => "center",
        VConstraint::Scale => "scale",
    }
}

/// Whether `n` paints something of its own (not counting its layers). A painting (G18) has no fill:
/// its pixels are its look.
fn paints(doc: &Document, n: &Node) -> bool {
    n.fills.iter().any(|p| p.visible)
        || n.has_visible_stroke()
        || n.effects.iter().any(|e| e.visible)
        || figcraft_render::paint_layer::source(doc, n).is_some()
}

/// How many pixels a page unit the sprite of `n` gets, over page box `b`: the export's, or for a
/// painting finer than that its own resolution, so it reaches Unity with every pixel it has (G18.11).
/// Never more than a painting may have a side. The layout stays in page units: Unity stretches the
/// sprite over the layer's rect.
fn sprite_scale(doc: &Document, n: &Node, b: Rect, scale: f64) -> f64 {
    let Some(layer) = figcraft_render::paint_layer::source(doc, n).and_then(|src| figcraft_paint::PaintLayer::load(&src.plugin_data)) else {
        return scale;
    };
    let own = 1.0 / layer.scale();
    let side = b.width().max(b.height());
    if !own.is_finite() || !side.is_finite() || side <= 0.0 || own <= scale {
        return scale;
    }
    own.min(f64::from(figcraft_paint::raster::MAX_SIDE) / side).max(scale)
}

/// Which page area a sprite covers.
#[derive(Clone, Copy, PartialEq)]
enum Reach {
    /// The layer's box (a 9-slice's base, the screen, a pixel layer).
    Box,
    /// Everything the layer's own look paints, past its box (strokes, texture, shadows, blur).
    Own,
    /// Everything a whole vector or boolean group paints.
    Whole,
}

/// The area a sprite covers: `b` grown to take in `painted`, with each side moved out by whole
/// pixels at `scale`, so the PNG (`render_area` makes `ceil(w * scale)` pixels from the top-left)
/// is exactly the rect's size. `None` when nothing grows or the result is not usable.
fn grown_area(b: Rect, painted: Rect, scale: f64) -> Option<Rect> {
    const EPS: f64 = 1e-6;
    if !(painted.is_finite() && b.is_finite() && scale.is_finite() && scale > 0.0) {
        return None;
    }
    let px = |v: f64| (v * scale - EPS).ceil().max(0.0);
    let (left, top) = (px(b.x0 - painted.x0), px(b.y0 - painted.y0));
    let (right, bottom) = (px(painted.x1 - b.x1), px(painted.y1 - b.y1));
    if left + top + right + bottom == 0.0 {
        return None;
    }
    let w = left + (b.width() * scale - EPS).ceil().max(1.0) + right;
    let h = top + (b.height() * scale - EPS).ceil().max(1.0) + bottom;
    if !(w <= 16_384.0 && h <= 16_384.0) {
        return None;
    }
    let (x0, y0) = (b.x0 - left / scale, b.y0 - top / scale);
    Some(Rect::new(x0, y0, x0 + w / scale, y0 + h / scale))
}

/// A sprite of `id` (only its own look unless `with_layers`), written as `sprites/<id>.png`. It
/// covers page box `b`, or more when `reach` says the layer paints past it. Returns its file name
/// and the page area it covers.
fn sprite(
    doc: &Document,
    id: NodeId,
    b: Rect,
    reach: Reach,
    with_layers: bool,
    sprites: &std::path::Path,
    scale: f64,
) -> Result<Option<(String, Rect)>> {
    let mut d = doc.clone();
    if let Some(n) = d.node_mut(id) {
        if !with_layers {
            n.children.clear();
        }
        // The layer's opacity goes to the layout (Unity applies it with a CanvasGroup, which its
        // layers inherit), not into the picture too.
        n.opacity = 1.0;
        // Its 3D rotation too: Unity turns the RectTransform (G17).
        n.plugin_data.remove(figcraft_doc::tilt::KEY);
    }
    // What it paints past its box, measured on the copy (drawn flat, children dropped).
    let painted = match reach {
        Reach::Box => None,
        Reach::Own => d.node(id).map(|n| n.own_paint_bounds(d.world_transform(id))),
        Reach::Whole => figcraft_render::paint_bounds(&d, id),
    };
    let area = painted.and_then(|p| grown_area(b, p, scale)).unwrap_or(b);
    let Some(pix) = figcraft_render::render_area(&d, &[id], area, scale) else {
        // Too big to draw past its box: keep the sprite over the box.
        if area != b
            && let Some(pix) = figcraft_render::render_area(&d, &[id], b, scale)
        {
            let png = figcraft_render::encode_png(&pix).map_err(EngineError::Other)?;
            let file = format!("{}.png", id.0);
            file_access::write(sprites.join(&file), &png)?;
            return Ok(Some((format!("sprites/{file}"), b)));
        }
        return Ok(None);
    };
    let png = figcraft_render::encode_png(&pix).map_err(EngineError::Other)?;
    let file = format!("{}.png", id.0);
    file_access::write(sprites.join(&file), &png)?;
    Ok(Some((format!("sprites/{file}"), area)))
}

/// `v` and the layers inside it, top first, each without its children and with `parent` (0 for
/// the screen).
fn flatten(v: &Value, parent: u64, out: &mut Vec<Value>) {
    let mut one = v.clone();
    if let Some(o) = one.as_object_mut() {
        o.remove("children");
        o.insert("parent".into(), json!(parent));
    }
    out.push(one);
    let id = v["id"].as_u64().unwrap_or(0);
    for c in v["children"].as_array().into_iter().flatten() {
        flatten(c, id, out);
    }
}

#[allow(clippy::too_many_arguments)]
fn node_json(
    doc: &Document,
    n: &Node,
    parent_box: Rect,
    sprites: &std::path::Path,
    scale: f64,
    count: &mut usize,
    written: &mut usize,
    is_root: bool,
) -> Result<Value> {
    *count += 1;
    if *count > MAX_LAYERS {
        return Err(EngineError::Other(format!("a screen exports at most {MAX_LAYERS} layers")));
    }
    let b = doc.world_bounds(n.id).unwrap_or(parent_box);
    let mut v = json!({
        "id": n.id.0,
        "name": n.name,
        "type": n.kind.type_name().to_lowercase(),
        "x": b.x0 - parent_box.x0,
        "y": b.y0 - parent_box.y0,
        "width": b.width(),
        "height": b.height(),
        "opacity": n.opacity,
        "anchors": {"h": h_anchor(n.constraints.horizontal), "v": v_anchor(n.constraints.vertical)},
    });
    if is_root {
        v["anchors"] = json!({"h": "stretch", "v": "stretch"});
    }
    // A tilted layer (G17): Unity's own Euler X and Y (the same numbers), about the rect's centre.
    // Perspective shows with a Screen Space - Camera or World Space canvas.
    if let Some(t) = figcraft_doc::tilt::of(n) {
        v["rotation3d"] = json!({"x": t.x, "y": t.y, "perspective": t.perspective});
    }
    let mut children = Vec::new();
    match &n.kind {
        NodeKind::Text(t) => {
            let style = &t.style;
            let color = n.fills.iter().find_map(|p| p.solid_color()).map(|c| c.to_hex());
            v["text"] = json!({
                "characters": t.characters,
                "fontFamily": style.font_family,
                "fontStyle": style.font_style,
                "fontSize": style.font_size,
                "autoResize": json!(t.auto_resize),
                "color": color,
                "align": format!("{:?}", t.align_h).to_lowercase(),
                "alignVertical": match t.align_v {
                    figcraft_doc::TextAlignV::Top => "top",
                    figcraft_doc::TextAlignV::Middle => "center",
                    figcraft_doc::TextAlignV::Bottom => "bottom",
                },
            });
        }
        _ => {
            if let Some((slice, _)) = figcraft_doc::nine_slice::effective(doc, n.id) {
                // One sprite at the base size, layers included, its cuts as the border. Pixel art
                // is the layer's own look (its base is the sprite's size): its layers, like a
                // button's label, follow as children (G16).
                let pixel = figcraft_render::pixel::source(doc, n).is_some();
                let (bw, bh) = slice.base;
                let mut base_doc = doc.clone();
                if let Some(m) = base_doc.node_mut(n.id) {
                    m.width = bw;
                    m.height = bh;
                    m.plugin_data.remove(figcraft_doc::nine_slice::KEY);
                }
                let base_box = Rect::new(b.x0, b.y0, b.x0 + bw, b.y0 + bh);
                if let Some((file, _)) = sprite(&base_doc, n.id, base_box, Reach::Box, !pixel, sprites, scale)? {
                    *written += 1;
                    let [t, r, btm, l] = slice.insets;
                    v["sprite"] = json!(file);
                    v["border"] = json!([l * scale, btm * scale, r * scale, t * scale]);
                }
                if pixel {
                    for c in n.children.iter().filter_map(|c| doc.node(*c)).filter(|c| c.visible && !c.is_mask) {
                        children.push(node_json(doc, c, b, sprites, scale, count, written, false)?);
                    }
                }
            } else {
                let whole = matches!(n.kind, NodeKind::BooleanOp { .. } | NodeKind::Vector { .. }) || n.children.is_empty();
                // Its own look (or a whole vector or boolean group, drawn as one).
                let wants = paints(doc, n) || (whole && !n.children.is_empty() && !is_root);
                // Past its box too, so a torn edge, an outside stroke or a shadow is not cut. Not the
                // screen (its box is the canvas) and not pixel art (sharp, on its own grid).
                let reach = if is_root || figcraft_render::pixel::source(doc, n).is_some() {
                    Reach::Box
                } else if whole {
                    Reach::Whole
                } else {
                    Reach::Own
                };
                if wants && let Some((file, area)) = sprite(doc, n.id, b, reach, whole, sprites, sprite_scale(doc, n, b, scale))? {
                    *written += 1;
                    v["sprite"] = json!(file);
                    if area != b {
                        // Relative to the layer's own rect, top-left origin, y down.
                        v["spriteRect"] = json!({
                            "x": area.x0 - b.x0,
                            "y": area.y0 - b.y0,
                            "width": area.width(),
                            "height": area.height(),
                        });
                    }
                }
                if !whole {
                    for c in n.children.iter().filter_map(|c| doc.node(*c)).filter(|c| c.visible && !c.is_mask) {
                        children.push(node_json(doc, c, b, sprites, scale, count, written, false)?);
                    }
                }
            }
        }
    }
    // A pixel layer imports sharp, and an animated one brings its sheet (G16.5).
    crate::cmd::pixel::io::unity_layer(doc, n, sprites, scale, &mut v)?;
    if !children.is_empty() {
        v["children"] = Value::Array(children);
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use serde_json::json;

    /// A screen with a 9-sliced panel, an image-like shape and a label exports its layout and
    /// sprites: the panel one sprite with a border, the label as text, anchors from constraints.
    #[test]
    fn a_screen_exports_its_layout_and_sprites() {
        let dir = std::env::temp_dir().join(format!("graybox-unity-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Session::new();
        let screen =
            s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 400, "height": 300, "name": "Main Menu"})).unwrap()["id"].as_u64().unwrap();
        let panel = s
            .execute("frame.create", &json!({"parent": screen, "x": 250, "y": 200, "width": 120, "height": 60, "props": {"fill": "#e0503a"}}))
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        s.execute("game.nineSlice.set", &json!({"ids": [panel], "insets": [10, 10, 10, 10]})).unwrap();
        s.execute("text.create", &json!({"text": "Play", "parent": screen, "x": 20, "y": 20})).unwrap();
        let out = s.execute("game.unity.export", &json!({"frame": screen, "dir": dir.to_string_lossy()})).unwrap();
        let folder = std::path::PathBuf::from(out["screens"][0]["folder"].as_str().unwrap());
        assert!(folder.ends_with("Main Menu"));
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("layout.json")).unwrap()).unwrap();
        let kids = layout["root"]["children"].as_array().unwrap();
        let p = kids.iter().find(|k| k["id"] == json!(panel)).unwrap();
        assert_eq!(p["border"], json!([10.0, 10.0, 10.0, 10.0]));
        assert_eq!(p["anchors"], json!({"h": "right", "v": "bottom"}), "anchored by where it sits");
        assert!(folder.join(p["sprite"].as_str().unwrap()).exists());
        let t = kids.iter().find(|k| k["text"].is_object()).unwrap();
        assert_eq!(t["text"]["characters"], json!("Play"));
        let flat = layout["nodes"].as_array().unwrap();
        assert_eq!(flat.len(), 3, "the screen, the panel and the label");
        assert!(flat.iter().filter(|n| n["id"] != json!(screen)).all(|n| n["parent"] == json!(screen)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A translucent layer exports its opacity in the layout only (Unity applies it with a
    /// CanvasGroup), so its sprite is opaque; a text says how its box resizes.
    #[test]
    fn opacity_stays_out_of_the_sprite_and_text_keeps_its_resize_mode() {
        let dir = std::env::temp_dir().join(format!("graybox-unity-opacity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Session::new();
        let screen =
            s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 200, "height": 100, "name": "Fade"})).unwrap()["id"].as_u64().unwrap();
        let glass = s
            .execute(
                "frame.create",
                &json!({"parent": screen, "x": 10, "y": 10, "width": 50, "height": 50, "props": {"fill": "#ff0000", "opacity": 0.5}}),
            )
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        let label = s.execute("text.create", &json!({"text": "Hi", "parent": screen, "x": 80, "y": 10})).unwrap()["id"].as_u64().unwrap();
        let wrapped = s
            .execute("text.create", &json!({"text": "Wraps", "parent": screen, "x": 80, "y": 50, "width": 60, "props": {"textAutoResize": "height"}}))
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        let out = s.execute("game.unity.export", &json!({"frame": screen, "dir": dir.to_string_lossy()})).unwrap();
        let folder = std::path::PathBuf::from(out["screens"][0]["folder"].as_str().unwrap());
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("layout.json")).unwrap()).unwrap();
        let flat = layout["nodes"].as_array().unwrap();
        let node = |id: u64| flat.iter().find(|n| n["id"] == json!(id)).unwrap();
        assert_eq!(node(glass)["opacity"], json!(0.5));
        let png = std::fs::read(folder.join(node(glass)["sprite"].as_str().unwrap())).unwrap();
        let pix = figcraft_render::images::decode(&png).unwrap();
        let alpha = pix.data().get(3 + 4 * (pix.width() as usize * (pix.height() as usize / 2) + pix.width() as usize / 2)).copied().unwrap();
        assert_eq!(alpha, 255, "the sprite is drawn at full opacity");
        assert_eq!(node(label)["text"]["autoResize"], json!("widthAndHeight"));
        assert_eq!(node(wrapped)["text"]["autoResize"], json!("height"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Export a one-layer screen made by `make` (given the session and the screen id, it returns the
    /// layer) at `scale`; returns that layer's node and the sprite's pixel size.
    fn export_one(tag: &str, scale: f64, make: impl FnOnce(&mut Session, u64) -> u64) -> (serde_json::Value, (u32, u32)) {
        let dir = std::env::temp_dir().join(format!("graybox-unity-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Session::new();
        let screen =
            s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 400, "height": 300, "name": "Reach"})).unwrap()["id"].as_u64().unwrap();
        let layer = make(&mut s, screen);
        let out = s.execute("game.unity.export", &json!({"frame": screen, "dir": dir.to_string_lossy(), "scale": scale})).unwrap();
        let folder = std::path::PathBuf::from(out["screens"][0]["folder"].as_str().unwrap());
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("layout.json")).unwrap()).unwrap();
        let node = layout["nodes"].as_array().unwrap().iter().find(|n| n["id"] == json!(layer)).unwrap().clone();
        let png = std::fs::read(folder.join(node["sprite"].as_str().unwrap())).unwrap();
        let pix = figcraft_render::images::decode(&png).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        (node, (pix.width(), pix.height()))
    }

    fn rect(s: &mut Session, screen: u64) -> u64 {
        s.execute("shape.rectangle", &json!({"parent": screen, "x": 100, "y": 100, "width": 80, "height": 40})).unwrap()["id"].as_u64().unwrap()
    }

    fn assert_sprite_matches_rect(node: &serde_json::Value, px: (u32, u32), scale: f64) {
        let r = &node["spriteRect"];
        let f = |k: &str| r[k].as_f64().unwrap();
        assert_eq!(f64::from(px.0), f("width") * scale, "PNG width is spriteRect width x scale");
        assert_eq!(f64::from(px.1), f("height") * scale, "PNG height is spriteRect height x scale");
        let whole = |v: f64| (v * scale - (v * scale).round()).abs() < 1e-9;
        assert!(whole(f("x")) && whole(f("y")), "offsets are whole pixels");
    }

    /// A Texture effect tears the edge past the layer's box: the sprite is bigger and says where.
    #[test]
    fn a_textured_layer_exports_room_for_its_torn_edge() {
        let (node, px) = export_one("tex", 2.0, |s, screen| {
            let r = rect(s, screen);
            s.execute("effect.add", &json!({"ids": [r], "effect": {"type": "texture", "size": 4, "radius": 6}})).unwrap();
            r
        });
        assert_eq!((node["x"].as_f64(), node["width"].as_f64()), (Some(100.0), Some(80.0)), "the layer's own rect stays");
        assert!(node["spriteRect"]["x"].as_f64().unwrap() < 0.0 && node["spriteRect"]["y"].as_f64().unwrap() < 0.0);
        assert!(node["spriteRect"]["width"].as_f64().unwrap() > 80.0);
        assert_sprite_matches_rect(&node, px, 2.0);
    }

    /// A line has no height of its own; its stroke gives its sprite one.
    #[test]
    fn a_line_exports_a_sprite_as_thick_as_its_stroke() {
        let (node, px) = export_one("line", 1.0, |s, screen| {
            let l = s.execute("shape.line", &json!({"parent": screen, "x": 20, "y": 50, "width": 100})).unwrap()["id"].as_u64().unwrap();
            s.execute("node.set", &json!({"ids": [l], "props": {"stroke": "#ff0000", "strokeWeight": 8}})).unwrap();
            l
        });
        assert_eq!(node["height"].as_f64(), Some(0.0));
        assert!(px.1 >= 8, "sprite is {} px tall", px.1);
        assert!(node["spriteRect"]["y"].as_f64().unwrap() < 0.0);
        assert_sprite_matches_rect(&node, px, 1.0);
    }

    /// A shadow falling down adds room below the layer.
    #[test]
    fn a_shadow_adds_room_on_its_side() {
        let (node, px) = export_one("shadow", 1.0, |s, screen| {
            let r = rect(s, screen);
            s.execute("effect.add", &json!({"ids": [r], "effect": {"type": "dropShadow", "offset": [0, 12], "radius": 4}})).unwrap();
            r
        });
        let sr = &node["spriteRect"];
        assert!(sr["y"].as_f64().unwrap() <= 0.0);
        assert!(sr["y"].as_f64().unwrap() + sr["height"].as_f64().unwrap() >= 40.0 + 12.0, "room below: {sr}");
        assert_sprite_matches_rect(&node, px, 1.0);
    }

    /// A plain rectangle paints inside its box: no spriteRect, the sprite is its box.
    #[test]
    fn a_plain_layer_has_no_sprite_rect() {
        let (node, px) = export_one("plain", 1.0, rect);
        assert!(node.get("spriteRect").is_none());
        assert_eq!(px, (80, 40));
    }

    /// A tilted health bar (G17) exports Unity's X and Y rotation, and its sprite is drawn flat
    /// (Unity turns it): opaque at all four corners of its box.
    #[test]
    fn a_tilted_bar_exports_its_rotation_and_a_flat_sprite() {
        let dir = std::env::temp_dir().join(format!("graybox-unity-tilt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Session::new();
        let screen = s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 400, "height": 200, "name": "Hud"})).unwrap()["id"].as_u64().unwrap();
        let bar = s
            .execute("frame.create", &json!({"parent": screen, "x": 20, "y": 20, "width": 200, "height": 40, "props": {"fill": "#30c050"}}))
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        s.execute("node.rotation3d.set", &json!({"ids": [bar], "y": -30, "x": 5, "perspective": 800})).unwrap();
        let out = s.execute("game.unity.export", &json!({"frame": screen, "dir": dir.to_string_lossy()})).unwrap();
        let folder = std::path::PathBuf::from(out["screens"][0]["folder"].as_str().unwrap());
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("layout.json")).unwrap()).unwrap();
        let node = layout["nodes"].as_array().unwrap().iter().find(|n| n["id"] == json!(bar)).unwrap().clone();
        assert_eq!(node["rotation3d"], json!({"x": 5.0, "y": -30.0, "perspective": 800.0}));
        assert_eq!((node["width"].as_f64(), node["height"].as_f64()), (Some(200.0), Some(40.0)), "its flat box");
        let png = std::fs::read(folder.join(node["sprite"].as_str().unwrap())).unwrap();
        let pix = figcraft_render::images::decode(&png).unwrap();
        let (w, h) = (pix.width() as usize, pix.height() as usize);
        for (x, y) in [(1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2)] {
            assert_eq!(pix.data()[(y * w + x) * 4 + 3], 255, "corner ({x}, {y}) painted: drawn flat");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

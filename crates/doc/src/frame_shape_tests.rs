//! Graybox: a frame with an outline of its own (G19).

use figcraft_geom::{Point, Shape};

use crate::frame_shape::{self, FrameShape, KEY};
use crate::geometry::{hit_leaf, shape_path};
use crate::{Document, NodeId, NodeKind, VectorNetwork};

/// A triangle over a 200 × 100 box: the top left corner, the top right corner, the middle of the
/// bottom side.
fn triangle() -> FrameShape {
    let points = [Point::new(0.0, 0.0), Point::new(200.0, 0.0), Point::new(100.0, 100.0)];
    FrameShape { width: 200.0, height: 100.0, network: VectorNetwork::from_points(&points, true), unclosed: false }
}

/// A page with a 200 × 100 frame at (100, 100), clipping, holding a 200 × 100 rectangle that
/// fills it; the frame with the triangle for outline when `shaped`.
fn framed(shaped: bool) -> (Document, NodeId, NodeId, NodeId) {
    let mut d = Document::new("t");
    let p = d.first_page().unwrap();
    let f = d.create(p, NodeKind::Frame, "Frame", 100.0, 100.0, 200.0, 100.0).unwrap();
    let r = d.create(f, NodeKind::Rectangle, "Inside", 0.0, 0.0, 200.0, 100.0).unwrap();
    d.get_mut(f).unwrap().clip = true;
    if shaped {
        assert!(frame_shape::set(d.get_mut(f).unwrap(), &triangle()));
    }
    (d, p, f, r)
}

#[test]
fn a_frame_without_an_outline_is_the_frame_it_was() {
    let (d, p, f, r) = framed(false);
    let n = d.node(f).unwrap();
    assert!(!frame_shape::has(n) && frame_shape::of(n).is_none());
    assert_eq!(shape_path(n).unwrap().bounding_box(), figcraft_geom::Rect::new(0.0, 0.0, 200.0, 100.0));
    assert!(n.plugin_data.is_empty(), "nothing is written to a frame that was never given an outline");
    // its box is the click target, corners and all
    assert_eq!(hit_leaf(&d, p, Point::new(105.0, 195.0), 0.0, None), Some(r));
}

#[test]
fn the_outline_is_what_the_frame_is_asked_for() {
    let (d, _, f, _) = framed(true);
    let n = d.node(f).unwrap();
    assert!(frame_shape::has(n));
    let path = shape_path(n).unwrap();
    assert_eq!(path.bounding_box(), figcraft_geom::Rect::new(0.0, 0.0, 200.0, 100.0));
    assert!(path.winding(Point::new(100.0, 50.0)) != 0, "inside the triangle");
    assert!(path.winding(Point::new(10.0, 90.0)) == 0, "in the box, outside the triangle");
    assert!((path.area().abs() - 10_000.0).abs() < 1e-6, "half the box");
}

#[test]
fn a_resized_frame_stretches_its_outline_with_it() {
    let (mut d, _, f, _) = framed(true);
    let n = d.get_mut(f).unwrap();
    n.width = 400.0;
    n.height = 50.0;
    let path = shape_path(n).unwrap();
    assert_eq!(path.bounding_box(), figcraft_geom::Rect::new(0.0, 0.0, 400.0, 50.0));
    assert!(path.winding(Point::new(200.0, 45.0)) != 0, "the bottom point is still in the middle");
    assert!(path.winding(Point::new(20.0, 45.0)) == 0);
}

#[test]
fn a_click_outside_the_outline_is_not_on_the_frame_nor_on_what_it_clips() {
    let (d, p, f, r) = framed(true);
    // inside the triangle: the rectangle the frame holds
    assert_eq!(hit_leaf(&d, p, Point::new(200.0, 150.0), 0.0, None), Some(r));
    // inside the box, outside the triangle: nothing, though the rectangle is drawn there unclipped
    assert_eq!(hit_leaf(&d, p, Point::new(110.0, 190.0), 0.0, None), None);
    assert_eq!(hit_leaf(&d, p, Point::new(290.0, 190.0), 0.0, None), None);
    // an empty frame is hit by its outline too
    let (mut d, p, f2, r) = (d, p, f, r);
    d.remove(r).unwrap();
    assert_eq!(hit_leaf(&d, p, Point::new(200.0, 150.0), 0.0, None), Some(f2));
    assert_eq!(hit_leaf(&d, p, Point::new(110.0, 190.0), 0.0, None), None);
    // (within the click's tolerance of the edge still counts, for a frame that does not clip: one
    // that clips takes no click outside itself, as a plain frame does)
    assert_eq!(hit_leaf(&d, p, Point::new(98.5, 100.0), 2.0, None), None);
    d.get_mut(f2).unwrap().clip = false;
    assert_eq!(hit_leaf(&d, p, Point::new(98.5, 100.0), 2.0, None), Some(f2));
    assert_eq!(hit_leaf(&d, p, Point::new(110.0, 190.0), 2.0, None), None);
}

#[test]
fn only_frames_components_and_instances_take_an_outline() {
    let (mut d, _, _, r) = framed(false);
    assert!(!frame_shape::set(d.get_mut(r).unwrap(), &triangle()), "a rectangle has its own way to be a vector");
    assert!(d.node(r).unwrap().plugin_data.is_empty());
    // (a key written on one by hand is not read)
    d.get_mut(r).unwrap().plugin_data.insert(KEY.into(), triangle().encode().unwrap());
    assert!(!frame_shape::has(d.node(r).unwrap()));
}

#[test]
fn an_outline_that_cannot_be_drawn_is_refused_and_junk_reads_as_the_plain_frame() {
    let mut open = triangle();
    open.network = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(200.0, 0.0), Point::new(100.0, 100.0)], false);
    assert!(open.encode().is_none(), "an open line fills nothing");
    for bad in [
        FrameShape { width: 0.0, ..triangle() },
        FrameShape { height: f64::NAN, ..triangle() },
        FrameShape { width: f64::INFINITY, ..triangle() },
        FrameShape { network: VectorNetwork::default(), ..triangle() },
    ] {
        assert!(bad.encode().is_none());
    }
    let mut nan = triangle();
    nan.network.vertices[1].x = f64::NAN;
    assert!(nan.encode().is_none());
    let (mut d, p, f, r) = framed(false);
    for junk in ["", "{", "null", "[1,2]", r#"{"width":200,"height":100}"#, r#"{"width":1e999,"height":1,"network":{"vertices":[],"segments":[]}}"#] {
        d.get_mut(f).unwrap().plugin_data.insert(KEY.into(), junk.into());
        let n = d.node(f).unwrap();
        assert!(frame_shape::of(n).is_none(), "{junk}");
        assert_eq!(shape_path(n).unwrap().bounding_box(), figcraft_geom::Rect::new(0.0, 0.0, 200.0, 100.0), "{junk}");
        assert_eq!(hit_leaf(&d, p, Point::new(105.0, 195.0), 0.0, None), Some(r), "{junk}");
    }
    // segments that point at no vertex are dropped as the file is read; what is left must still close
    let mut holed = triangle();
    holed.network.segments[0].a = 99;
    d.get_mut(f).unwrap().plugin_data.insert(KEY.into(), serde_json::to_string(&holed).unwrap());
    assert!(shape_path(d.node(f).unwrap()).is_some(), "never a panic: the plain frame or what is left of the outline");
}

#[test]
fn clearing_the_outline_gives_the_box_back() {
    let (mut d, p, f, r) = framed(true);
    assert!(frame_shape::clear(d.get_mut(f).unwrap()));
    assert!(!frame_shape::clear(d.get_mut(f).unwrap()));
    assert!(d.node(f).unwrap().plugin_data.is_empty());
    assert_eq!(hit_leaf(&d, p, Point::new(110.0, 190.0), 0.0, None), Some(r));
}

#[test]
fn rounded_points_are_drawn_rounded() {
    let mut shape = triangle();
    for v in &mut shape.network.vertices {
        v.radius = 10.0;
    }
    let (mut d, _, f, _) = framed(false);
    assert!(frame_shape::set(d.get_mut(f).unwrap(), &shape));
    let path = shape_path(d.node(f).unwrap()).unwrap();
    assert!(path.winding(Point::new(0.5, 0.5)) == 0, "the sharp corner is gone");
    assert!(path.winding(Point::new(100.0, 50.0)) != 0);
}

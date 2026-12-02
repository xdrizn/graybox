//! The Paper effect's values: defaults, names in files, sanitising, its type name and reach.

use crate::*;
use serde_json::json;

#[test]
fn round_trips_and_reads_camel_case() {
    let e: Effect = serde_json::from_value(json!({"type": "paper", "scale": 20, "opacityMin": 0.2, "colorVariation": 0.5, "seed": 7})).unwrap();
    let EffectKind::Paper(p) = &e.kind else { panic!("{e:?}") };
    assert_eq!((p.scale, p.opacity_min, p.color_variation, p.seed), (20.0, 0.2, 0.5, 7));
    assert_eq!(p.contrast, Paper::default().contrast);
    let back: Effect = serde_json::from_value(serde_json::to_value(&e).unwrap()).unwrap();
    assert_eq!(back, e);
}

#[test]
fn sanitized_clamps_junk_and_orders_the_range() {
    let p = Paper { scale: f64::NAN, contrast: 9.0, opacity_min: 0.9, opacity_max: 0.1, color_variation: -1.0, seed: 3 }.sanitized();
    assert_eq!((p.scale, p.contrast, p.opacity_min, p.opacity_max, p.color_variation), (48.0, 1.0, 0.1, 0.9, 0.0));
    let p = Paper { scale: -5.0, opacity_min: f64::INFINITY, ..Paper::default() }.sanitized();
    assert_eq!((p.scale, p.opacity_min), (1.0, Paper::default().opacity_min));
}

#[test]
fn listed_named_and_drawn_inside_the_layer() {
    assert!(Effect::TYPES.contains(&("Paper", "paper")));
    let e = Effect::of_type("paper").unwrap();
    assert_eq!(e.label(), "Paper");
    assert_eq!(e.kind, EffectKind::Paper(Paper::default()));
    // Paints only where the layer does.
    assert_eq!(e.reach(), 0.0);
}

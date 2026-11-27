//! Graybox painting (G18): what a paint layer is and how its pixels are kept.
//!
//! A paint layer is a document layer whose plugin data holds a [`PaintLayer`]: its size in pixels
//! and, for every tile of [`layer::TILE`] pixels that has something on it, the key of that tile's
//! picture among the document's images. A brush stroke rewrites only the tiles it touches, so one
//! stroke is a small change to the file, to undo and to a live session.
//!
//! The pixels themselves ([`Raster`]) are straight (not premultiplied) RGBA8. Painting them is not
//! done here: a [`Rasterizer`] (the brush renderer, on the GPU) turns a [`Stroke`] into the
//! [`Patch`] of pixels it changed. Everything in this crate is pure and builds for the browser.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod fit;
pub mod layer;
pub mod pen;
pub mod place;
pub mod raster;
pub mod resample;
pub mod select;
pub mod steady;
pub mod stroke;

pub use layer::{PaintLayer, TileChange};
pub use place::Matrix;
pub use raster::{Raster, Rect};
pub use select::Mask;
pub use stroke::{Patch, Rasterizer, Sample, Stroke, Tool};

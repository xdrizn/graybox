//! Graybox painting (G18): the app's side of paint layers.
//!
//! So far this hands the engine the brush renderer (`figcraft-paint-gpu`: ProCraft's engine on a GPU
//! device of its own), so `paint.stroke` paints real brush strokes in the desktop app. In the
//! browser build there is none: paint layers show there, read-only.

/// Run every frame: the first time, gives the engine what paints strokes. Nothing is made on the
/// GPU until the first stroke.
pub(crate) fn tick() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| figcraft_engine::cmd::paint_layer::set_rasterizer(Some(Box::new(figcraft_paint_gpu::Painter::new()))));
    }
}

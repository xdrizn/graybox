//! Painting stays light (G20.9): a stroke as it ends reads back and stores only the tiles it
//! changed, not the whole box it spans, and the document gets exactly what the board holds.

use figcraft_paint::Rect;

use super::{at, open, painting, stroke, undo_steps};

#[test]
fn a_long_diagonal_is_stored_as_the_tiles_it_crossed_and_nothing_is_lost() {
    let (mut u, fake, id) = painting(1024, 1024);
    open(&mut u, id);
    let before = undo_steps(&u);
    fake.0.borrow_mut().reads.clear();
    let (a, b) = (at(&u, 20.0, 20.0), at(&u, 1000.0, 1000.0));
    stroke(&mut u, a, b);
    assert_eq!(undo_steps(&u), before + 1, "one undo step");
    let reads = fake.0.borrow().reads.clone();
    let area: u64 = reads.iter().map(|r| u64::from(r.width) * u64::from(r.height)).sum();
    assert!(reads.len() > 1 && area < 1024 * 1024 / 2, "the tiles along it, not the whole layer: {reads:?}");
    // what the document keeps is what the board holds, everywhere
    let board = u.app.paint.open.as_ref().unwrap().board.read(Rect::new(0, 0, 1024, 1024)).unwrap();
    let doc = u.app.session.doc().unwrap();
    let kept = figcraft_paint::PaintLayer::load(&doc.node(id).unwrap().plugin_data)
        .unwrap()
        .pixels(|k| doc.images.get(k).map(|i| i.bytes.as_slice()))
        .unwrap();
    assert!(board.rgba() == kept.rgba(), "the stored layer is the board's");
    assert!(kept.pixel(20, 20)[3] > 0 && kept.pixel(1000, 1000)[3] > 0 && kept.pixel(900, 100)[3] == 0, "the stroke, and nothing off it");
}

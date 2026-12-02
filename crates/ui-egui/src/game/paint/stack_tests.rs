//! Layers while painting (G20.3), driven as a person would: the Layers section at the top of the
//! Design panel in Paint mode, its +, a click on a row, its eye, merge down and delete.

use figcraft_doc::NodeId;
use serde_json::json;

use super::super::Mode;
use super::{button, click, frames, open, painting, red_block, toggle, undo_steps};

fn stack(u: &mut super::Ui, id: NodeId) -> Vec<u64> {
    let r = u.app.session.execute("paint.stack", &json!({"id": id.0})).unwrap();
    r["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect()
}

fn name(u: &super::Ui, id: NodeId) -> String {
    u.app.session.doc().unwrap().node(id).unwrap().name.clone()
}

#[test]
fn the_layers_section_makes_a_new_layer_above_and_opens_it() {
    let (mut u, _fake, p) = painting(200, 100);
    open(&mut u, p);
    let undo = undo_steps(&u);
    let plus = button(&mut u, "New layer above (a painting here, over this one)");
    click(&mut u, plus);
    frames(&mut u, 2);
    let Mode::Edit(q) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    assert_ne!(q, p, "the new one is open");
    assert_eq!(stack(&mut u, p), vec![q.0, p.0]);
    assert_eq!(undo_steps(&u), undo + 1, "one undo step");
    // a click on the first one's row opens it again
    let first = name(&u, p);
    let row = toggle(&mut u, &first);
    click(&mut u, row);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Edit(p));
}

#[test]
fn the_eye_hides_a_layer_and_merge_down_and_delete_act_on_the_open_one() {
    let (mut u, _fake, p) = painting(200, 100);
    red_block(&mut u, p);
    open(&mut u, p);
    let q = NodeId(u.app.run("paint.above", json!({"id": p.0})).unwrap()["id"].as_u64().unwrap());
    super::super::enter(&mut u.app, q);
    frames(&mut u, 2);
    let hide = format!("Hide {}", name(&u, p));
    let eye = button(&mut u, &hide);
    click(&mut u, eye);
    frames(&mut u, 1);
    assert!(!u.app.session.doc().unwrap().node(p).unwrap().visible, "the eye hides it");
    let show = format!("Show {}", name(&u, p));
    let eye = button(&mut u, &show);
    click(&mut u, eye);
    frames(&mut u, 1);
    // merge down: the open one goes into the one below, which is then open
    let merge = button(&mut u, "Merge down");
    click(&mut u, merge);
    frames(&mut u, 2);
    assert!(u.app.session.doc().unwrap().node(q).is_none());
    assert_eq!(u.app.paint.mode, Mode::Edit(p));
    // a second layer, deleted: the one below is open again
    let r = NodeId(u.app.run("paint.above", json!({"id": p.0})).unwrap()["id"].as_u64().unwrap());
    super::super::enter(&mut u.app, r);
    frames(&mut u, 2);
    let delete = button(&mut u, "Delete");
    click(&mut u, delete);
    frames(&mut u, 2);
    assert!(u.app.session.doc().unwrap().node(r).is_none());
    assert_eq!(u.app.paint.mode, Mode::Edit(p));
}

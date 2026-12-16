#![cfg(feature = "handles")]

use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session::KernelSession;
use tomo_nurbs::brep::body::BrepBody;

fn seed() -> Value {
    let frame = Plane::xy().try_into().unwrap();
    let a = BrepBody::create_box("a", [2., 3., 4.], frame).unwrap();
    let b = BrepBody::create_box("b", [1.; 3], frame).unwrap();
    json!([a, b])
}

fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn preview(session: &mut KernelSession, handle: &str) -> String {
    let candidate = session.preview(handle, "a/face/z+", 1.).unwrap();
    parse(&candidate.metadata())["lease"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_rejected_preview_with_an_old_revision_retires_the_previous_lease() {
    let mut session = KernelSession::open(&seed().to_string()).unwrap();
    let handles = parse(&session.handles());
    let old = handles[0]["handle"].as_str().unwrap();
    let first = preview(&mut session, old);
    let receipt = parse(&session.commit(&first).unwrap());
    let current = receipt[0].as_str().unwrap();
    assert_ne!(old, current);
    let committed = session.snapshot().unwrap();
    let revisions = session.handles();

    let pending = preview(&mut session, current);
    assert_eq!(
        session.preview(old, "a/face/z+", 2.).err().as_deref(),
        Some("staleHandle")
    );
    assert_eq!(
        session.commit(&pending).err().as_deref(),
        Some("staleLease")
    );
    assert_eq!(session.snapshot().unwrap(), committed);
    assert_eq!(session.handles(), revisions);

    let retry = preview(&mut session, current);
    // A delayed cancel or confirm must not consume a fresh lease.
    assert_eq!(
        session.cancel(&pending).err().as_deref(),
        Some("staleLease")
    );
    assert_eq!(
        session.commit(&pending).err().as_deref(),
        Some("staleLease")
    );
    let saved = parse(&session.commit(&retry).unwrap());
    assert_eq!(session.commit(&retry).err().as_deref(), Some("staleLease"));
    let reopened = parse(&session.snapshot().unwrap());
    let body: BrepBody = serde_json::from_value(reopened[0].clone()).unwrap();
    assert_eq!(body.volume().unwrap(), 36.);
    assert_eq!(reopened[0], saved[1]);
    assert_eq!(reopened[1], seed()[1]);
    assert_eq!(parse(&session.handles())[1], handles[1]);
}

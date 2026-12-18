use super::*;
use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    validate::validate,
};
const TOL: f64 = 1e-9;

fn rectangle([[x0, y0], [x1, y1]]: [Uv; 2]) -> Vec<ProfileSegment> {
    let q = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: q[i],
            end: q[(i + 1) % 4],
        })
        .collect()
}
fn profile() -> PlanarProfile {
    PlanarProfile {
        frame: Plane::xy(),
        outer: rectangle([[0., 0.], [12., 8.]]),
        holes: vec![
            rectangle([[1., 1.], [2.5, 3.]]),
            rectangle([[9.5, 5.], [10.5, 6.5]]),
        ],
    }
}
fn build_witness() -> BrepBodyV2 {
    create_stepped_prism(
        BodyId("two-height podium".into()),
        &profile(),
        [[4., 2.], [8., 6.]],
        0.5,
        1.25,
        TOL,
    )
    .unwrap()
}
fn hits(b: &BrepBodyV2, p: Uv) -> Vec<f64> {
    fn contains(b: &BrepBodyV2, id: &LoopId, p: Uv) -> bool {
        let loop_ = b.loops.iter().find(|l| &l.id == id).unwrap();
        let points = loop_
            .coedges
            .iter()
            .map(|id| b.coedges.iter().find(|c| &c.id == id).unwrap())
            .map(|c| {
                let PCurve2D::Line { start, .. } = c.pcurve else {
                    panic!("expected planar chart");
                };
                start
            });
        let (lo, hi) = points.fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(lo, hi), q| {
                (
                    [lo[0].min(q[0]), lo[1].min(q[1])],
                    [hi[0].max(q[0]), hi[1].max(q[1])],
                )
            },
        );
        (0..2).all(|j| lo[j] < p[j] && p[j] < hi[j])
    }
    let mut z = b
        .faces
        .iter()
        .filter_map(|f| {
            let Surface3D::Plane { frame } = f.surface else {
                return None;
            };
            if frame.normal.z.abs() != 1.
                || !contains(b, f.outer_loop.as_ref()?, p)
                || f.inner_loops.iter().any(|l| contains(b, l, p))
            {
                None
            } else {
                Some(frame.origin.z)
            }
        })
        .collect::<Vec<_>>();
    z.sort_by(f64::total_cmp);
    z
}

#[test]
fn stepped_prism_builds_one_real_podium_with_two_through_holes() {
    let b = build_witness();
    assert_eq!(b.shells.len(), 1);
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (32, 48, 19, 24, 96)
    );
    assert!(b.coedges.iter().all(|c| c.twin.is_some()));
    let floor = b.faces.iter().find(|f| f.id.0 == "floor").unwrap();
    let ledge = b.faces.iter().find(|f| f.id.0 == "ledge").unwrap();
    let top = b.faces.iter().find(|f| f.id.0 == "top").unwrap();
    assert_eq!(
        (
            floor.inner_loops.len(),
            ledge.inner_loops.len(),
            top.inner_loops.len()
        ),
        (2, 3, 0)
    );
    assert_eq!(hits(&b, [6., 4.]), vec![0., 1.75]); // The upper interface is not a face.
    assert_eq!(hits(&b, [3., 4.]), vec![0., 0.5]);
    assert!(hits(&b, [1.75, 2.]).is_empty() && hits(&b, [10., 5.75]).is_empty());
    let m = measure(&b).unwrap();
    assert!((m.volume - 263. / 4.).abs() < 1e-10 && (m.area - 229.).abs() < 1e-10);
    assert!(
        m.centroid
            .distance(Vec3::new(3183. / 526., 4235. / 1052., 543. / 1052.))
            < 1e-10
    );
    assert_eq!(
        (m.bounds.min, m.bounds.max),
        (Vec3::zero(), Vec3::new(12., 8., 1.75))
    );
}

#[test]
fn stepped_prism_native_and_step_preserve_terrace_hole_ownership() {
    let b = build_witness();
    let a = serde_json::to_string(&b).unwrap();
    assert_eq!(decode_v2_json(&a).unwrap(), b);
    for s in [StepSchema::Ap214, StepSchema::Ap242] {
        let bytes = write_step(&b, s).unwrap();
        assert_eq!(bytes.matches("CLOSED_SHELL(").count(), 1);
        assert_eq!(bytes.matches("FACE_BOUND(").count(), 5);
        assert_eq!(read_step(&bytes).unwrap(), b);
    }
    let mut displaced = b.clone();
    let seat = displaced
        .faces
        .iter()
        .find(|f| f.id.0 == "ledge")
        .unwrap()
        .inner_loops
        .last()
        .unwrap();
    let ids = displaced
        .loops
        .iter()
        .find(|l| &l.id == seat)
        .unwrap()
        .coedges
        .clone();
    for c in &mut displaced.coedges {
        if ids.contains(&c.id) {
            let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                panic!("expected natural aperture chart");
            };
            start[1] += 0.01;
            end[1] += 0.01;
        }
    }
    let displaced = decode_v2_json(&serde_json::to_string(&displaced).unwrap()).unwrap();
    assert!(
        matches!(validate(&displaced,TOL),Err(BrepV2Error::InvalidGeometry{reason,..}) if reason.contains("lifted UV trim disagree"))
    );
    let mut wrong = b;
    let ledge = wrong.faces.iter().position(|f| f.id.0 == "ledge").unwrap();
    let top = wrong.faces.iter().position(|f| f.id.0 == "top").unwrap();
    let seat = wrong.faces[ledge].inner_loops.pop().unwrap();
    wrong.faces[top].inner_loops.push(seat);
    let wrong = decode_v2_json(&serde_json::to_string(&wrong).unwrap()).unwrap();
    let wrong_error = validate(&wrong, TOL).unwrap_err();
    assert!(
        matches!(
            wrong_error,
            BrepV2Error::InvalidGeometry { .. } | BrepV2Error::InvalidTopology { .. }
        ),
        "{wrong_error:?}"
    );
}

#[test]
fn stepped_prism_rejects_notches_touch_overlap_and_nonrepresentable_heights() {
    let id = || BodyId("podium test".into());
    let p = profile();
    let product = |r| create_stepped_prism(id(), &p, r, 0.5, 1.25, TOL);
    let e = 2_f64.powi(-26);
    assert!(product([[2.5 + e, 1.25], [6., 2.75]]).is_ok());
    for r in [
        [[2.5, 1.25], [6., 2.75]],
        [[2.5 - e, 1.25], [6., 2.75]],
        [[0., 3.5], [6., 6.]],
        [[-e, 3.5], [6., 6.]],
    ] {
        assert!(matches!(
            product(r),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
    let good = [[4., 2.], [8., 6.]];
    assert!(matches!(
        create_stepped_prism(id(), &p, good, 1., 1_f64.next_up(), TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
}

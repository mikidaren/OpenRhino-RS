use super::*;
use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    validate::validate,
};
const TOL: f64 = 1e-9;
fn base() -> PlanarProfile {
    let q = [[0., 0.], [10., 0.], [10., 8.], [0., 8.]];
    PlanarProfile {
        frame: Plane::xy(),
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: q[i],
                end: q[(i + 1) % 4],
            })
            .collect(),
        holes: vec![],
    }
}
fn well(floor: f64, dims: [[f64; 2]; 2]) -> R<BrepBodyV2> {
    create_stepped_prism_with_blind_well(
        BodyId("native blind roof well".into()),
        &base(),
        [[3., 2.], [8., 6.]],
        0.5,
        1.25,
        BlindWell {
            bounds: dims,
            bottom_height: floor,
        },
        TOL,
    )
}
fn hits(b: &BrepBodyV2, p: [f64; 2]) -> Vec<f64> {
    let inside = |id: &LoopId| {
        let ring = b.loops.iter().find(|l| &l.id == id).unwrap();
        let points = ring
            .coedges
            .iter()
            .map(|id| b.coedges.iter().find(|c| &c.id == id).unwrap())
            .map(|c| {
                let PCurve2D::Line { start, .. } = c.pcurve else {
                    panic!("expected line");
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
        (0..2).all(|i| lo[i] < p[i] && p[i] < hi[i])
    };
    let mut levels = b
        .faces
        .iter()
        .filter_map(|f| {
            let Surface3D::Plane { frame } = f.surface else {
                return None;
            };
            (frame.normal.z.abs() == 1.
                && inside(f.outer_loop.as_ref()?)
                && f.inner_loops.iter().all(|l| !inside(l)))
            .then_some(frame.origin.z)
        })
        .collect::<Vec<_>>();
    levels.sort_by(f64::total_cmp);
    levels
}
#[test]
fn stepped_blind_well_native_analytic_properties_and_dual_step() {
    let b = well(0.25, [[4., 3.], [6., 4.]]).unwrap();
    validate(&b, TOL).unwrap();
    assert_eq!(
        (
            b.shells.len(),
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (1, 24, 36, 16, 18, 72)
    );
    assert_eq!(hits(&b, [5., 3.5]), [0., 0.25]);
    assert_eq!(hits(&b, [7., 5.]), [0., 1.75]);
    assert_eq!(hits(&b, [2., 7.]), [0., 0.5]);
    let floor = b.faces.iter().find(|f| f.id.0 == "well-floor").unwrap();
    assert_eq!(floor.orientation, Orientation::Forward);
    let sides = b
        .faces
        .iter()
        .filter(|f| f.id.0.starts_with("well:wall:"))
        .collect::<Vec<_>>();
    assert_eq!(sides.len(), 4);
    assert!(sides.iter().all(|f| f.domain.v.max == 1.5));
    let m = measure(&b).unwrap();
    assert!((m.area - 419. / 2.).abs() < 1e-10 && (m.volume - 62.).abs() < 1e-10);
    assert!(
        m.centroid
            .distance(Vec3::new(645. / 124., 499. / 124., 281. / 496.))
            < 1e-10
    );
    let archive = serde_json::to_string(&b).unwrap();
    assert_eq!(decode_v2_json(&archive).unwrap(), b);
    for s in [StepSchema::Ap214, StepSchema::Ap242] {
        let raw = write_step(&b, s).unwrap();
        assert_eq!(raw.matches("CLOSED_SHELL(").count(), 1);
        assert_eq!(raw.matches("FACE_BOUND(").count(), 2);
        assert_eq!(read_step(&raw).unwrap(), b);
    }
}

#[test]
fn stepped_blind_well_refuses_open_bottom_touching_and_wrong_floor_orientation() {
    let q = [[4., 3.], [6., 4.]];
    for z in [0., -0.25, 0.5, 0.7] {
        assert!(
            matches!(well(z,q),Err(BrepV2Error::UnsupportedGeometry{operation:WELL_OP,reason}) if reason.contains("between underside and ledge"))
        );
    }
    for r in [
        [[3., 3.], [6., 4.]],
        [[2.5, 3.], [6., 4.]],
        [[4., 3.], [8., 4.]],
    ] {
        assert!(matches!(
            well(0.25, r),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
    let mut b = well(0.25, q).unwrap();
    b.faces
        .iter_mut()
        .find(|f| f.id.0 == "well-floor")
        .unwrap()
        .orientation = Orientation::Reversed;
    let b = decode_v2_json(&serde_json::to_string(&b).unwrap()).unwrap();
    assert!(matches!(
        validate(&b, TOL),
        Err(BrepV2Error::InvalidGeometry { .. })
    ));
}

#[test]
fn stepped_blind_well_independent_raw_keeps_the_bottom_support_and_hole_ownership() {
    for raw in [
        include_str!("fixtures/blind-well-214-mm.stp"),
        include_str!("fixtures/blind-well-242-mm.stp"),
    ] {
        let b = read_step(raw).unwrap();
        assert_eq!(
            (b.faces.len(), b.edges.len(), b.vertices.len()),
            (16, 36, 24)
        );
        assert_eq!(hits(&b, [5., 3.5]), [0., 0.25]);
        let m = measure(&b).unwrap();
        assert!((m.volume - 62.).abs() < 1e-10 && (m.area - 209.5).abs() < 1e-10);
        for s in [StepSchema::Ap214, StepSchema::Ap242] {
            let written = write_step(&b, s).unwrap();
            assert_eq!(read_step(&written).unwrap(), b);
        }
        let anchor = "CARTESIAN_POINT('',(0.,0.,250.))";
        assert_eq!(raw.matches(anchor).count(), 1);
        let off = raw.replace(anchor, "CARTESIAN_POINT('',(0.,0.,251.))");
        assert!(
            matches!(read_step(&off),Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("trim endpoint off supporting plane"))
        );
        let in_plane = raw.replace(anchor, "CARTESIAN_POINT('',(1.,0.,250.))");
        let m2 = measure(&read_step(&in_plane).unwrap()).unwrap();
        assert!((m2.volume - m.volume).abs() < 1e-10 && m2.centroid.distance(m.centroid) < 1e-10);
    }
}

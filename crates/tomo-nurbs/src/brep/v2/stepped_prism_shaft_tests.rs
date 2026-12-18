use super::*;
use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    validate::validate,
};
const TOL: f64 = 1e-9;
const UPPER: [Uv; 2] = [[3., 2.], [8., 6.]];
fn rectangle([[x0, y0], [x1, y1]]: [Uv; 2]) -> Vec<ProfileSegment> {
    let v = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: v[i],
            end: v[(i + 1) % 4],
        })
        .collect()
}
fn p(holes: Vec<Vec<ProfileSegment>>) -> PlanarProfile {
    PlanarProfile {
        frame: Plane::xy(),
        outer: rectangle([[0., 0.], [10., 8.]]),
        holes,
    }
}
fn sample() -> PlanarProfile {
    p(vec![
        rectangle([[1., 1.], [2., 3.]]),
        rectangle([[4., 3.], [6., 4.]]),
    ])
}
fn both(p: &PlanarProfile) -> R<BrepBodyV2> {
    create_stepped_prism_with_shafts(
        BodyId("stepped podium with shafts".into()),
        p,
        UPPER,
        0.5,
        1.25,
        TOL,
    )
}
fn hits(b: &BrepBodyV2, p: Uv) -> Vec<f64> {
    fn contains(b: &BrepBodyV2, id: &LoopId, p: Uv) -> bool {
        let ring = b.loops.iter().find(|l| &l.id == id).unwrap();
        let uv = ring
            .coedges
            .iter()
            .map(|id| b.coedges.iter().find(|c| &c.id == id).unwrap())
            .map(|c| {
                let PCurve2D::Line { start, .. } = c.pcurve else {
                    panic!("expected straight chart");
                };
                start
            });
        let (lo, hi) = uv.fold(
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
            (frame.normal.z.abs() == 1.
                && contains(b, f.outer_loop.as_ref()?, p)
                && f.inner_loops.iter().all(|l| !contains(b, l, p)))
            .then_some(frame.origin.z)
        })
        .collect::<Vec<_>>();
    z.sort_by(f64::total_cmp);
    z
}

#[test]
fn stepped_shaft_preserves_continuous_high_walls_and_exact_step_archive() {
    let b = both(&sample()).unwrap();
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
        (1, 32, 48, 19, 24, 96)
    );
    for (name, holes) in [("floor", 2), ("ledge", 2), ("top", 1)] {
        assert_eq!(
            b.faces
                .iter()
                .find(|f| f.id.0 == name)
                .unwrap()
                .inner_loops
                .len(),
            holes
        );
    }
    let walls = b
        .faces
        .iter()
        .filter(|f| f.id.0.starts_with("lower:wall:2:"))
        .collect::<Vec<_>>();
    assert_eq!(walls.len(), 4);
    assert!(walls
        .iter()
        .all(|f| f.domain.v.min == 0. && f.domain.v.max == 1.75));
    let shaft_vertices = b
        .vertices
        .iter()
        .filter(|v| v.id.0.starts_with("lower:2:"))
        .collect::<Vec<_>>();
    assert_eq!(shaft_vertices.len(), 8);
    assert!(shaft_vertices
        .iter()
        .all(|v| v.position.z == 0. || v.position.z == 1.75));
    assert!(hits(&b, [1.5, 2.]).is_empty());
    assert!(hits(&b, [5., 3.5]).is_empty());
    assert_eq!(hits(&b, [7., 5.]), vec![0., 1.75]);
    assert_eq!(hits(&b, [2.5, 7.]), vec![0., 0.5]);
    let m = measure(&b).unwrap();
    assert!((m.volume - 60.5).abs() < 1e-10 && (m.area - 206.).abs() < 1e-10);
    assert!(
        m.centroid
            .distance(Vec3::new(637. / 121., 983. / 242., 557. / 968.))
            < 1e-10
    );
    let archive = serde_json::to_string(&b).unwrap();
    assert_eq!(decode_v2_json(&archive).unwrap(), b);
    for opt in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, opt).unwrap();
        assert_eq!(s.matches("CLOSED_SHELL(").count(), 1);
        assert_eq!(s.matches("FACE_BOUND(").count(), 5);
        assert_eq!(read_step(&s).unwrap(), b);
    }
}

#[test]
fn stepped_shaft_distinguishes_short_tall_touching_and_crossing() {
    let e = 2_f64.powi(-26);
    assert!(both(&p(vec![rectangle([[2., 3.], [3. - e, 4.]])])).is_ok());
    assert!(both(&p(vec![rectangle([[3. + e, 3.], [4., 4.]])])).is_ok());
    for bad in [
        [[2., 3.], [3., 4.]],
        [[3., 3.], [4., 4.]],
        [[3. - e, 3.], [3. + e, 4.]],
    ] {
        assert!(matches!(
            both(&p(vec![rectangle(bad)])),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
    let only_short = p(vec![rectangle([[1., 1.], [2., 3.]])]);
    for source in [only_short, p(vec![])] {
        let legacy = create_stepped_prism(
            BodyId("stepped podium with shafts".into()),
            &source,
            UPPER,
            0.5,
            1.25,
            TOL,
        )
        .unwrap();
        let current = both(&source).unwrap();
        assert_eq!(current, legacy);
        for opt in [StepSchema::Ap214, StepSchema::Ap242] {
            assert_eq!(
                write_step(&legacy, opt).unwrap(),
                write_step(&current, opt).unwrap()
            );
        }
    }
    assert!(create_stepped_prism(
        BodyId("legacy short only".into()),
        &sample(),
        UPPER,
        0.5,
        1.25,
        TOL
    )
    .is_err());
}

#[test]
fn stepped_shaft_reads_independent_metric_ap214_and_ap242_metric_geometry() {
    for source in [
        include_str!("fixtures/stepped-shafts-214-mm.stp"),
        include_str!("fixtures/stepped-shafts-242-mm.stp"),
    ] {
        let b = read_step(source).unwrap();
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
            (1, 32, 48, 19, 24, 96)
        );
        let m = measure(&b).unwrap();
        assert!((m.volume - 60.5).abs() < 1e-10 && (m.area - 206.).abs() < 1e-10);
        assert!(
            m.centroid
                .distance(Vec3::new(637. / 121., 983. / 242., 557. / 968.))
                < 1e-10
        );
        let high = b
            .faces
            .iter()
            .filter(|f| f.id.0.starts_with("tall-wall"))
            .collect::<Vec<_>>();
        assert_eq!(high.len(), 4);
        assert!(high
            .iter()
            .all(|f| f.domain.v.min == 0. && f.domain.v.max == 1.75));
        assert!(hits(&b, [5., 3.5]).is_empty() && hits(&b, [1.5, 2.]).is_empty());
        assert_eq!(hits(&b, [7., 5.]), vec![0., 1.75]);
        let mutant = source
            .replace(
                "ADVANCED_FACE('ledge',(#471,#477,#483),#465,.T.)",
                "ADVANCED_FACE('ledge',(#471,#477),#465,.T.)",
            )
            .replace(
                "ADVANCED_FACE('roof',(#493,#499),#487,.T.)",
                "ADVANCED_FACE('roof',(#493,#499,#483),#487,.T.)",
            );
        assert_ne!(mutant, source);
        assert!(
            matches!(read_step(&mutant),Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("trim endpoint off supporting plane"))
        );
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let written = write_step(&b, schema).unwrap();
            assert_eq!(read_step(&written).unwrap(), b);
        }
    }
}

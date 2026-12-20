use super::*;
use crate::brep::v2::{
    boolean::ops::{boolean_op, BooleanOpV2},
    measure::{measure, uv_rings},
    primitives::{create_box, create_cylinder},
    projection::{project_body_edges_exact, ProjectionView},
    sweep_extrude::{create_extrude_profile, create_planar_srf, PlanarProfile, ProfileSegment},
    RigidPlacement, ShellKind,
};

const TOL: f64 = 1e-9;
const VIS: Visibility = Visibility::Visible;
const HID: Visibility = Visibility::Hidden;

fn top() -> ProjectionFrame {
    ProjectionFrame::new(ProjectionView::Top).unwrap()
}
fn chart(origin: Vec3) -> Plane {
    Plane {
        origin,
        ..Plane::xy()
    }
}
fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    (0..points.len())
        .map(|i| ProfileSegment::Line {
            start: points[i],
            end: points[(i + 1) % points.len()],
        })
        .collect()
}
fn rectangle(x0: f64, x1: f64, y0: f64, y1: f64) -> [[f64; 2]; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
fn sheet(id: &str, frame: Plane, outer: &[[f64; 2]]) -> BrepBodyV2 {
    create_planar_srf(
        BodyId(id.into()),
        &PlanarProfile {
            frame,
            outer: ring(outer),
            holes: vec![],
        },
        TOL,
    )
    .unwrap()
}
fn intervals(result: &[VisibilitySpan]) -> Vec<(f64, f64, Visibility)> {
    result
        .iter()
        .map(|s| (s.interval.min, s.interval.max, s.visibility))
        .collect()
}
// Geometry coverage is independent of which coplanar patch owns each
// visible/hidden piece. Prove contiguous source coverage before merging
// adjacent roles; the tests below separately check real face provenance.
fn merged_visibility(result: &[VisibilitySpan]) -> Vec<(f64, f64, Visibility)> {
    assert!(!result.is_empty());
    assert_eq!(result[0].interval.min, 0.);
    assert_eq!(result.last().unwrap().interval.max, 1.);
    let mut out: Vec<(f64, f64, Visibility)> = Vec::new();
    for s in result {
        assert!(s.interval.min < s.interval.max);
        if let Some(last) = out.last_mut() {
            assert_eq!(
                last.1, s.interval.min,
                "master intervals must cover continuously"
            );
            if last.2 == s.visibility {
                last.1 = s.interval.max;
                continue;
            }
        }
        out.push((s.interval.min, s.interval.max, s.visibility));
    }
    out
}

// Independent cardinal fixture oracle. The tunnel was made with a
// rectangular cutter, so each horizontal boundary side is an exact
// horizontal/vertical segment. A +X ray's crossing test needs neither
// interpolation nor a point borrowed from the HLR event partition.
fn horizontal_sections(body: &BrepBodyV2, point: [f64; 2]) -> Vec<f64> {
    assert_eq!(
        body.placement,
        RigidPlacement::try_from(Plane::xy()).unwrap()
    );
    let mut zs = Vec::new();
    for f in &body.faces {
        let Surface3D::Plane { frame } = f.surface else {
            panic!("expected fixture plane")
        };
        if frame.normal.z.abs() != 1. {
            continue;
        }
        assert_eq!(frame.x_axis.z, 0.);
        assert_eq!(frame.y_axis.z, 0.);
        let vector = Vec3::new(point[0], point[1], frame.origin.z) - frame.origin;
        let [x, y] = [vector.dot(frame.x_axis), vector.dot(frame.y_axis)];
        let rings = uv_rings(body, f).unwrap();
        let covered = |ring: &Vec<[f64; 2]>| {
            let mut odd = false;
            for i in 0..ring.len() {
                let [u, v] = ring[i];
                let [a, b] = ring[(i + 1) % ring.len()];
                assert!(u == a || v == b, "the fixture must be rectilinear");
                if u == a && x < u && ((v > y) != (b > y)) {
                    odd = !odd;
                }
            }
            odd
        };
        if covered(&rings[0]) && !rings[1..].iter().any(covered) {
            zs.push(frame.origin.z);
        }
    }
    zs.sort_by(f64::total_cmp);
    zs
}

fn edge_of_line(view: &ProjectionFrame, id: &str, ends: [[f64; 3]; 2]) -> ProjectedEdge {
    let [a, b] = ends;
    assert_eq!((a[1], a[2]), (b[1], b[2]));
    let body = sheet(
        id,
        chart(Vec3::new(0., 0., a[2])),
        &rectangle(a[0], b[0], a[1], a[1] + 1.),
    );
    let qa = view.project_point(Vec3::new(a[0], a[1], a[2])).unwrap();
    let qb = view.project_point(Vec3::new(b[0], b[1], b[2])).unwrap();
    project_body_edges_exact(&body, view, TOL)
        .unwrap()
        .into_iter()
        .find(|e| e.curve == ProjectedCurve::Line { start: qa, end: qb })
        .expect("existing analytic source B-Rep must own the authored edge")
}
fn circle(view: &ProjectionFrame) -> ProjectedEdge {
    let body = create_cylinder(
        BodyId("true analytic outline".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1.,
        1.,
    )
    .unwrap();
    project_body_edges_exact(&body, view, TOL)
        .unwrap()
        .into_iter()
        .find(|e| matches!(e.curve, ProjectedCurve::Conic { center, .. } if center[2]==0.))
        .expect("source cylinder must keep its true analytic lower rim master")
}

#[test]
fn projection_hlr_real_boolean_through_hole_preserves_exact_reveal_spans() {
    let a = create_box(
        BodyId("stock".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        8.,
        8.,
    )
    .unwrap();
    let cutter = create_extrude_profile(
        BodyId("through aperture".into()),
        &PlanarProfile {
            frame: chart(Vec3::new(0., 0., -16.)),
            outer: ring(&rectangle(2., 4., 2., 5.)),
            holes: vec![],
        },
        Vec3::new(0., 0., 32.),
        TOL,
    )
    .unwrap();
    let mut body = boolean_op(&a, &cutter, BooleanOpV2::Difference, TOL)
        .unwrap()
        .bodies;
    assert_eq!(body.len(), 1);
    let hole = body.pop().unwrap();
    validate(&hole, TOL).unwrap();
    assert!(matches!(hole.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer));
    let euler = hole.vertices.len() as isize - hole.edges.len() as isize
        + hole
            .faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as isize)
            .sum::<isize>();
    assert_eq!(
        euler, 0,
        "the solid has one actual handle through its full thickness"
    );
    let mass = measure(&hole).unwrap();
    assert!((mass.volume - 464.).abs() <= TOL, "{mass:?}");
    assert!((mass.area - 452.).abs() <= TOL, "{mass:?}");
    assert_eq!(mass.bounds.min, Vec3::new(0., 0., 0.));
    assert_eq!(mass.bounds.max, Vec3::new(8., 8., 8.));
    assert!(horizontal_sections(&hole, [3., 3.]).is_empty());
    for point in [[1., 3.], [5., 3.], [3., 1.], [3., 6.]] {
        assert_eq!(horizontal_sections(&hole, point), [0., 8.]);
    }
    let view = top();
    let edge = edge_of_line(&view, "rear line", [[-4., 3., -2.], [12., 3., -2.]]);
    let result = classify_projected_edges(
        std::slice::from_ref(&edge),
        std::slice::from_ref(&hole),
        &view,
        TOL,
    )
    .unwrap();
    assert_eq!(
        merged_visibility(&result),
        [
            (0., 0.25, VIS),
            (0.25, 0.375, HID),
            (0.375, 0.5, VIS),
            (0.5, 0.75, HID),
            (0.75, 1., VIS)
        ]
    );
    assert!(result
        .iter()
        .all(|s| s.body == edge.body && s.edge == edge.edge));
    for span in &result {
        if span.visibility == VIS {
            assert!(span.occluders.is_empty());
            continue;
        }
        let mut depths = vec![];
        for owner in &span.occluders {
            assert_eq!(owner.body, hole.id);
            let f = hole.faces.iter().find(|f| f.id == owner.face).unwrap();
            let Surface3D::Plane { frame } = f.surface else {
                panic!("bad owner")
            };
            assert_eq!(frame.normal.z.abs(), 1.);
            depths.push(frame.origin.z);
        }
        depths.sort_by(f64::total_cmp);
        assert_eq!(
            depths,
            [0., 8.],
            "both cap patches cover material along the ray"
        );
    }
    let compare = edge_of_line(&view, "line off opening", [[-4., 6., -2.], [12., 6., -2.]]);
    let other = classify_projected_edges(&[compare], &[hole], &view, TOL).unwrap();
    assert_eq!(
        merged_visibility(&other),
        [(0., 0.25, VIS), (0.25, 0.75, HID), (0.75, 1., VIS)]
    );
}

#[test]
fn projection_hlr_native_planar_inner_loop_carves_mask_but_keeps_its_rim() {
    let mask = create_planar_srf(
        BodyId("authored ring face".into()),
        &PlanarProfile {
            frame: chart(Vec3::new(0., 0., 2.)),
            outer: ring(&rectangle(0., 8., 0., 8.)),
            holes: vec![ring(&rectangle(2., 4., 2., 5.))],
        },
        TOL,
    )
    .unwrap();
    assert!(matches!(mask.faces.as_slice(), [f] if f.inner_loops.len() == 1));
    assert!(horizontal_sections(&mask, [3., 3.]).is_empty());
    assert_eq!(horizontal_sections(&mask, [1., 3.]), [2.]);
    let view = top();
    let line = edge_of_line(&view, "behind true ring", [[-4., 3., 0.], [12., 3., 0.]]);
    let r = classify_projected_edges(&[line], std::slice::from_ref(&mask), &view, TOL).unwrap();
    assert_eq!(
        intervals(&r),
        [
            (0., 0.25, VIS),
            (0.25, 0.375, HID),
            (0.375, 0.5, VIS),
            (0.5, 0.75, HID),
            (0.75, 1., VIS)
        ]
    );
    let face = FaceOccluder {
        body: mask.id.clone(),
        face: mask.faces[0].id.clone(),
    };
    assert_eq!(r[1].occluders, vec![face.clone()]);
    assert_eq!(r[3].occluders, vec![face]);
    // A projected trace passing along an aperture rim is on the
    // occluding closed boundary, not in the open material hole.
    let line = edge_of_line(
        &view,
        "behind exact aperture rim",
        [[-4., 2., 0.], [12., 2., 0.]],
    );
    let rim = classify_projected_edges(&[line], &[mask], &view, TOL).unwrap();
    assert_eq!(
        intervals(&rim),
        [(0., 0.25, VIS), (0.25, 0.75, HID), (0.75, 1., VIS)]
    );
}

#[test]
fn projection_hlr_slanted_face_splits_at_interior_depth_event_not_only_footprint() {
    let view = top();
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let f = Plane {
        origin: Vec3::new(0., -1., -2. * q),
        x_axis: Vec3::new(q, 0., q),
        y_axis: Vec3::new(0., 1., 0.),
        normal: Vec3::new(-q, 0., q),
    };
    let mask = sheet("slanted sheet", f, &rectangle(0., 4., 0., 2.));
    let edge = edge_of_line(&view, "zero height edge", [[0., 0., 0.], [8. * q, 0., 0.]]);
    let out = classify_projected_edges(&[edge], &[mask], &view, TOL).unwrap();
    assert_eq!(
        intervals(&out),
        [(0., 0.25, VIS), (0.25, 0.5, HID), (0.5, 1., VIS)]
    );
    assert_eq!(out[1].occluders.len(), 1);
}

#[test]
fn projection_hlr_true_circle_keeps_master_and_cardinal_cut_intervals() {
    let view = top();
    let f = chart(Vec3::new(0., 0., 2.));
    let positive_x = sheet("right half cover", f, &rectangle(0., 2., -2., 2.));
    let edge = circle(&view);
    let result =
        classify_projected_edges(std::slice::from_ref(&edge), &[positive_x], &view, TOL).unwrap();
    assert_eq!(
        intervals(&result),
        [(0., Q, HID), (Q, 3. * Q, VIS), (3. * Q, TAU, HID)]
    );
    assert!(result
        .iter()
        .all(|s| s.body == edge.body && s.edge == edge.edge));
    let arbitrary = sheet(
        "nonrepresentable curved root",
        f,
        &rectangle(0.5, 2., -2., 2.),
    );
    assert!(matches!(
        classify_projected_edges(&[edge], &[arbitrary], &view, TOL),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
}

#[test]
fn projection_hlr_no_rounding_of_retained_one_third_boundary() {
    let view = top();
    let edge = edge_of_line(&view, "three", [[0., 0., 0.], [3., 0., 0.]]);
    let f = chart(Vec3::new(0., 0., 1.));
    let mask = sheet("one third", f, &rectangle(1., 4., -1., 1.));
    assert!(matches!(
        classify_projected_edges(std::slice::from_ref(&edge), &[mask], &view, TOL),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    // The very same infinite-depth/edge event need not be representable if
    // it does not survive as a visibility/provenance boundary.
    let behind = sheet(
        "irrelevant one third",
        chart(Vec3::new(0., 0., -1.)),
        &rectangle(1., 4., -1., 1.),
    );
    let result = classify_projected_edges(&[edge], &[behind], &view, TOL).unwrap();
    assert_eq!(intervals(&result), [(0., 1., VIS)]);
}

#[test]
fn projection_hlr_exact_boundary_and_equal_depth_have_explicit_strata() {
    let view = top();
    let edge = edge_of_line(
        &view,
        "along projected boundary",
        [[-1., 0., 0.], [3., 0., 0.]],
    );
    let plate = sheet(
        "near closed side",
        chart(Vec3::new(0., 0., 1.)),
        &rectangle(0., 2., 0., 2.),
    );
    let copied = sheet("same depth", Plane::xy(), &rectangle(0., 2., 0., 2.));
    let out = classify_projected_edges(
        std::slice::from_ref(&edge),
        &[plate.clone(), copied.clone()],
        &view,
        TOL,
    )
    .unwrap();
    assert_eq!(
        intervals(&out),
        [(0., 0.25, VIS), (0.25, 0.75, HID), (0.75, 1., VIS)]
    );
    assert_eq!(out[1].occluders[0].body, plate.id);
    let reverse = classify_projected_edges(&[edge], &[copied, plate], &view, TOL).unwrap();
    assert_eq!(
        out, reverse,
        "face source iteration order must not change visibility"
    );
}

/// The authored B-Rep keeps vertices, coedges and planar pcurves; only its
/// exact line master and finite restriction differ. Neither [0,1] endpoints
/// need be a material vertex.
fn restricted_brep_line(
    view: &ProjectionFrame,
    master: [f64; 2],
    domain: ParameterRange,
) -> (BrepBodyV2, ProjectedEdge) {
    let mut body = sheet("restricted source", Plane::xy(), &rectangle(0., 4., 0., 1.));
    let edge = body
        .edges
        .iter_mut()
        .find(|e| {
            e.curve
                == (Curve3D::Line {
                    start: Vec3::new(0., 0., 0.),
                    end: Vec3::new(4., 0., 0.),
                })
        })
        .expect("the source sheet must own the directed edge from x=0 to x=4");
    edge.curve = Curve3D::Line {
        start: Vec3::new(master[0], 0., 0.),
        end: Vec3::new(master[1], 0., 0.),
    };
    edge.domain = domain;
    let eid = edge.id.clone();
    validate(&body, TOL).unwrap();
    let e = project_body_edges_exact(&body, view, TOL)
        .unwrap()
        .into_iter()
        .find(|e| e.edge == eid)
        .expect("Card 1 must keep the actual authored linear restriction");
    assert_eq!(e.domain, domain);
    assert_eq!(
        e.curve,
        ProjectedCurve::Line {
            start: [master[0], 0., 0.],
            end: [master[1], 0., 0.]
        }
    );
    (body, e)
}

#[test]
fn projection_hlr_real_brep_uses_extrapolated_and_trimmed_line_domains_for_broadphase() {
    let view = top();
    let front = sheet(
        "front mask sitting outside the first unit master",
        chart(Vec3::new(0., 0., 2.)),
        &rectangle(1., 3., -1., 1.),
    );
    let eid_face = front.faces[0].id.clone();
    for (master, min, max, first, last) in [
        ([-8., -4.], 2., 3., 2.25, 2.75),
        ([12., 16.], -3., -2., -2.75, -2.25),
        ([-2., 6.], 0.25, 0.75, 0.375, 0.625),
    ] {
        let (source_body, source) =
            restricted_brep_line(&view, master, ParameterRange { min, max });
        let result = classify_projected_edges(
            std::slice::from_ref(&source),
            &[front.clone(), source_body],
            &view,
            TOL,
        )
        .unwrap();
        assert_eq!(
            intervals(&result),
            [(min, first, VIS), (first, last, HID), (last, max, VIS)]
        );
        assert_eq!(
            result[1].occluders,
            vec![FaceOccluder {
                body: front.id.clone(),
                face: eid_face.clone()
            }]
        );
    }
}

//! Native Wave 1 fixture: cap-to-cap service holes in a two-semicircle capsule.
use crate::brep::v2::{
    measure::{measure, volume_centroid},
    migrate::decode_v2_json,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    tessellate::{tessellate, BodyDisplay},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, FaceId, Orientation, ShellKind, Surface3D,
};
use std::{collections::BTreeSet, f64::consts::PI};
use tomo_geom::{Plane, Vec3};

const TOL: f64 = 1e-9;
const H: f64 = 0.5;

fn line(start: [f64; 2], end: [f64; 2]) -> ProfileSegment {
    ProfileSegment::Line { start, end }
}

fn arc(center: [f64; 2], radius: f64, start_angle: f64) -> ProfileSegment {
    ProfileSegment::Arc {
        center,
        radius,
        start_angle,
        sweep_angle: PI,
    }
}

fn profile(circle_center: [f64; 2]) -> PlanarProfile {
    let box_corners = [[-1., 6.], [0., 6.], [0., 8.], [-1., 8.]];
    PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            line([2., 0.], [2., 10.]),
            arc([0., 10.], 2., 0.),
            line([-2., 10.], [-2., 0.]),
            arc([0., 0.], 2., PI),
        ],
        holes: vec![
            vec![arc(circle_center, 0.5, 0.), arc(circle_center, 0.5, PI)],
            (0..4)
                .map(|i| line(box_corners[i], box_corners[(i + 1) % 4]))
                .collect(),
        ],
    }
}

fn native(circle_center: [f64; 2]) -> Result<BrepBodyV2, BrepV2Error> {
    create_extrude_profile(
        BodyId("native capsule with independent round and rectangular holes".into()),
        &profile(circle_center),
        Vec3::new(0., 0., H),
        TOL,
    )
}

fn cap_ids(body: &BrepBodyV2) -> [(f64, &FaceId); 2] {
    [0., H].map(|z| {
        let cap = body
            .faces
            .iter()
            .find(|f| {
                matches!(f.surface, Surface3D::Plane { frame }
                    if frame.normal == Vec3::unit_z() && frame.origin.z == z)
            })
            .expect("each height has one trimmed XY cap");
        (z, &cap.id)
    })
}

#[test]
fn capsule_mixed_holes_native_exact_mass_topology_and_archive() {
    let body = native([0.5, 3.]).unwrap();
    validate(&body, TOL).unwrap();
    assert_eq!(
        (
            body.shells.len(),
            body.vertices.len(),
            body.edges.len(),
            body.faces.len(),
            body.loops.len(),
            body.coedges.len(),
        ),
        (1, 20, 30, 12, 16, 60),
    );
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        body.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
            .count(),
        4,
    );
    assert_eq!(
        body.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
            .count(),
        8,
    );
    let cap_ids = cap_ids(&body);
    for (z, id) in cap_ids {
        let face = body.faces.iter().find(|f| &f.id == id).unwrap();
        assert_eq!(
            face.orientation,
            if z == 0. {
                Orientation::Reversed
            } else {
                Orientation::Forward
            }
        );
        assert_eq!(face.inner_loops.len(), 2);
        let mut apertures = Vec::new();
        for lid in &face.inner_loops {
            let rim = body.loops.iter().find(|l| &l.id == lid).unwrap();
            let mut arcs = 0;
            for cid in &rim.coedges {
                let c = body.coedges.iter().find(|c| &c.id == cid).unwrap();
                let other_id = c.twin.as_ref().unwrap();
                let other = body.coedges.iter().find(|c| &c.id == other_id).unwrap();
                let owner = body
                    .loops
                    .iter()
                    .find(|l| l.coedges.contains(other_id))
                    .unwrap();
                let wall = body
                    .faces
                    .iter()
                    .find(|f| f.outer_loop.as_ref() == Some(&owner.id))
                    .unwrap();
                let edge = body.edges.iter().find(|e| e.id == c.edge).unwrap();
                assert_eq!(other.edge, c.edge);
                assert_eq!(other.twin.as_ref(), Some(cid));
                assert_ne!(other.orientation, c.orientation);
                match edge.curve {
                    Curve3D::Arc { frame, radius, .. } => {
                        arcs += 1;
                        assert_eq!(radius, 0.5);
                        assert_eq!(frame.origin, Vec3::new(0.5, 3., z));
                        assert!(matches!(wall.surface, Surface3D::ExtrudedSurface { .. }));
                    }
                    Curve3D::Line { .. } => {
                        assert!(
                            matches!(wall.surface, Surface3D::Plane { frame } if frame.normal.z == 0.)
                        );
                    }
                    _ => panic!("neither service rim is a spline approximation"),
                }
            }
            apertures.push((rim.coedges.len(), arcs));
        }
        apertures.sort_unstable();
        assert_eq!(apertures, [(2, 2), (4, 0)]);
    }

    // Independent signed areas and first moments, not integrated mesh properties:
    // outer capsule = 4*10 + pi*2^2, centered at (0,5);
    // remove the disk (pi/4) centered at (1/2,3), and rectangle (2) centered at (-1/2,7).
    let section = 38. + 15. * PI / 4.;
    let centroid = Vec3::new(
        (1. - PI / 8.) / section,
        (186. + 77. * PI / 4.) / section,
        0.25,
    );
    let mass = measure(&body).unwrap();
    let moments = volume_centroid(&body, TOL).unwrap();
    // S = 2A + H*((20+4pi) + pi + 6); all three perimeters contribute walls.
    assert!((mass.area - (89. + 10. * PI)).abs() < 1e-10);
    assert!((mass.volume - (19. + 15. * PI / 8.)).abs() < 1e-10);
    assert!((moments.volume - mass.volume).abs() < 1e-10);
    assert!(mass.centroid.distance(centroid) < 1e-10);
    assert!(moments.centroid.distance(centroid) < 1e-10);
    assert!(mass.bounds.min.distance(Vec3::new(-2., -2., 0.)) < 1e-12);
    assert!(mass.bounds.max.distance(Vec3::new(2., 12., H)) < 1e-12);

    let archive = serde_json::to_string(&body).unwrap();
    let read = decode_v2_json(&archive).unwrap();
    validate(&read, TOL).unwrap();
    assert_eq!(read, body);
    assert_eq!(
        serde_json::to_string(&read).unwrap().as_bytes(),
        archive.as_bytes()
    );
}

fn display_bytes(display: &BodyDisplay) -> Vec<u8> {
    serde_json::to_vec(&(
        &display.placement,
        &display.mesh.positions,
        &display.mesh.normals,
        &display.mesh.indices,
        &display.mesh.edges,
        &display.triangle_face_ids,
        &display.edge_segment_ids,
    ))
    .unwrap()
}

fn screen_cap(display: &BodyDisplay, z: f64, id: &FaceId) {
    let triangles = display
        .mesh
        .indices
        .chunks_exact(3)
        .zip(&display.triangle_face_ids)
        .filter(|(_, face)| *face == id)
        .map(|(indices, _)| {
            [indices[0], indices[1], indices[2]]
                .map(|i| Vec3::from_f32(display.mesh.positions[i as usize]))
        })
        .collect::<Vec<_>>();
    assert!(!triangles.is_empty());
    assert!(triangles.iter().all(|p| {
        p.iter().all(|q| q.z == z) && ((p[1] - p[0]).cross(p[2] - p[0]).z > 0.) == (z > 0.)
    }));
    let hit = |p: Vec3| {
        triangles.iter().any(|t| {
            let signs = [(0, 1), (1, 2), (2, 0)].map(|(a, b)| (t[b] - t[a]).cross(p - t[a]).z);
            signs.iter().all(|&v| v >= 0.) || signs.iter().all(|&v| v <= 0.)
        })
    };
    for [x, y] in [[0.5, 3.], [0.38, 3.0], [-0.5, 7.], [-0.7, 7.3], [1.9, 11.9]] {
        assert!(!hit(Vec3::new(x, y, z)), "filled void at {x},{y},{z}");
    }
    for [x, y] in [[1., 5.], [0., 11.], [0., -1.]] {
        assert!(
            hit(Vec3::new(x, y, z)),
            "missing cap material at {x},{y},{z}"
        );
    }
}

#[test]
fn capsule_mixed_holes_native_finer_display_keeps_both_cap_voids_and_stable_picks() {
    let body = native([0.5, 3.]).unwrap();
    let reopened = decode_v2_json(&serde_json::to_string(&body).unwrap()).unwrap();
    let mut previous = None;
    for chord_tol in [0.04, 0.01] {
        let display = tessellate(&body, chord_tol).unwrap();
        assert_eq!(display.placement, body.placement);
        assert_eq!(
            display.mesh.indices.len(),
            3 * display.triangle_face_ids.len()
        );
        assert_eq!(display.mesh.edges.len(), 2 * display.edge_segment_ids.len());
        assert_eq!(
            display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
            body.faces.iter().map(|f| &f.id).collect()
        );
        assert_eq!(
            display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
            body.edges.iter().map(|e| &e.id).collect()
        );
        if let Some((tris, segments)) = previous {
            assert!(display.triangle_face_ids.len() > tris);
            assert!(display.edge_segment_ids.len() > segments);
        }
        previous = Some((
            display.triangle_face_ids.len(),
            display.edge_segment_ids.len(),
        ));
        for (z, cap) in cap_ids(&body) {
            screen_cap(&display, z, cap);
        }
        for (segment, id) in display
            .mesh
            .edges
            .chunks_exact(2)
            .zip(&display.edge_segment_ids)
        {
            let e = body.edges.iter().find(|e| &e.id == id).unwrap();
            let Curve3D::Arc { frame, radius, .. } = e.curve else {
                continue;
            };
            let [a, b] = [segment[0], segment[1]].map(Vec3::from_f32);
            assert!((a.distance(frame.origin) - radius).abs() < 2e-6);
            assert!((b.distance(frame.origin) - radius).abs() < 2e-6);
            let inward_sag = radius - ((a + b) * 0.5).distance(frame.origin);
            assert!(
                inward_sag <= chord_tol,
                "segment on {:?} exceeds chord budget: {inward_sag}",
                id
            );
        }
        assert_eq!(
            display_bytes(&display),
            display_bytes(&tessellate(&reopened, chord_tol).unwrap())
        );
    }
}

#[test]
fn capsule_mixed_holes_native_refuses_tangency_and_intersection() {
    for center in [[1.5, 3.], [-0.25, 7.]] {
        assert!(matches!(
            native(center),
            Err(BrepV2Error::InvalidParameter {
                field: "profile",
                ..
            })
        ));
    }
}
// Append to step_capsule_mixed_holes_tests.rs; uses its imports and fixture helpers.
#[test]
fn capsule_mixed_holes_native_rejects_equal_radius_wrong_circle_owner() {
    const R: f64 = 0.5;
    let a = Vec3::new(0.5, 3., 0.);
    let b = Vec3::new(0.5, 5., 0.);
    let mut p = profile([a.x, a.y]);
    p.holes
        .push(vec![arc([b.x, b.y], R, 0.), arc([b.x, b.y], R, PI)]);
    let original = create_extrude_profile(
        BodyId("capsule with two same-radius bore owners".into()),
        &p,
        Vec3::new(0., 0., H),
        TOL,
    )
    .unwrap();
    validate(&original, TOL).unwrap();
    assert_eq!(
        decode_v2_json(&serde_json::to_string(&original).unwrap()).unwrap(),
        original
    );

    let generator_frame = |f: &crate::brep::v2::Face| match &f.surface {
        Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, radius, .. },
            displacement,
        } if *radius == R && *displacement == Vec3::new(0., 0., H) => Some(*frame),
        _ => None,
    };
    let (target_index, target_frame) = original
        .faces
        .iter()
        .enumerate()
        .find_map(|(i, f)| {
            let fr = generator_frame(f)?;
            (fr.origin == a).then_some((i, fr))
        })
        .expect("first bore has an analytic half-wall");
    let donor_frame = original
        .faces
        .iter()
        .find_map(|f| {
            let fr = generator_frame(f)?;
            (fr.origin == b
                && fr.x_axis == target_frame.x_axis
                && fr.y_axis == target_frame.y_axis
                && fr.normal == target_frame.normal
                && f.domain == original.faces[target_index].domain)
                .then_some(fr)
        })
        .expect("equal-radius donor has a matching half-wall chart");
    assert_eq!(
        donor_frame.origin - target_frame.origin,
        Vec3::new(0., 2., 0.)
    );

    let mut altered = original.clone();
    let target_id = altered.faces[target_index].id.clone();
    let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { frame, .. },
        ..
    } = &mut altered.faces[target_index].surface
    else {
        panic!("target wall must have an arc generator");
    };
    *frame = donor_frame;
    let altered = decode_v2_json(&serde_json::to_string(&altered).unwrap()).unwrap();
    let mut restored = altered.clone();
    restored.faces[target_index] = original.faces[target_index].clone();
    assert_eq!(restored, original, "only the receiving wall was changed");

    assert!(matches!(
        validate(&altered, TOL),
        Err(BrepV2Error::InvalidGeometry {
            entity: crate::brep::v2::TopologyId::Face(id),
            reason,
        }) if id == target_id && reason == "swept boundary and 3D trim disagree"
    ));
}

#[test]
fn capsule_mixed_writes_native_analytic_model_in_both_schemas() {
    use super::step_io::{read_step, write_step, StepSchema};
    let b = native([0.5, 3.]).unwrap();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let raw = write_step(&b, schema).unwrap();
        assert_eq!(raw.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 4);
        assert_eq!(read_step(&raw).unwrap(), b);
    }
}

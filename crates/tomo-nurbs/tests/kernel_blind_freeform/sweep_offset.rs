use serde_json::Value;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, FaceTargetV2, KernelCommandV2 as Cmd, KernelOutputV2},
    measure::{measure, spline_area_bounds, volume_centroid},
    session::KernelSessionV2,
    tessellate::tessellate,
    validate::validate,
    BodyId, BrepBodyV2, Curve3D, FaceId, ParameterRange, RigidPlacement, ShellKind, Surface3D,
};
use tomo_nurbs::{ControlPoint, NurbsCurve};

const T: f64 = 1e-9;
const SWEEP: &str = include_str!("../../../../corpus/failures/kernel/sweep2-quarter-annulus.json");
const COMMON_BASIS: &str =
    include_str!("../../../../corpus/failures/kernel/sweep2-exact-common-rail-basis.json");
const WEIGHTED_CUBIC: &str =
    include_str!("../../../../corpus/failures/kernel/sweep2-exact-cubic-elevation.json");
const IRREDUCIBLE_CUBIC: &str =
    include_str!("../../../../corpus/failures/kernel/sweep2-weighted-irreducible-cubic.json");
const OFFSET: &str = include_str!("../../../../corpus/failures/kernel/offset-srf-sphere.json");
const LATTICE_HEIGHT: &str =
    include_str!("../../../../corpus/failures/kernel/section-sweep-exact-noninteger-height.json");
const LARGE_ANGLE: &str = include_str!(
    "../../../../corpus/failures/kernel/section-sweep-exact-beyond-quarter-angle.json"
);

fn witness(source: &str) -> (Vec<Cmd>, Value) {
    let raw: Value = serde_json::from_str(source).unwrap();
    (
        serde_json::from_value(raw["commands"].clone()).unwrap(),
        raw.get("expected_open_sheet")
            .or_else(|| raw.get("expected_section_sweep"))
            .unwrap_or(&raw["expected"])
            .clone(),
    )
}

fn preview_commit_reopen(s: &mut KernelSessionV2, id: &EntityIdV2, edit: Cmd) -> BrepBodyV2 {
    let original = s.body(id).ok().cloned();
    let before = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    let KernelOutputV2::Preview { lease, .. } = s
        .execute(Cmd::Preview {
            owner: "sweep-offset-oracle".into(),
            base_revision: revision,
            edit: Box::new(edit),
        })
        .unwrap()
        .output
    else {
        panic!("expected native preview");
    };
    let out = s
        .preview_entity(&lease, id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    validate(&out, T).unwrap();
    let display = tessellate(&out, 0.004).unwrap();
    assert!(out
        .faces
        .iter()
        .all(|f| display.triangle_face_ids.contains(&f.id)));
    assert!(out
        .edges
        .iter()
        .all(|e| display.edge_segment_ids.contains(&e.id)));
    s.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), revision + 1);
    assert_eq!(s.body(id).unwrap(), &out);
    let archived = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("sweep-offset-cold", &archived).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), archived);
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.body(id).ok(), original.as_ref());
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(id).unwrap(), &out);
    out
}

#[test]
fn sweep2_real_quarter_rails_keep_the_exact_embedded_annulus() {
    let (mut cmds, expected) = witness(SWEEP);
    let cmd = cmds.pop().unwrap();
    let Cmd::Sweep2 {
        id,
        placement,
        rail1,
        rail2,
        ..
    } = cmd.clone()
    else {
        panic!("Sweep2 witness");
    };
    let mut session = KernelSessionV2::new("quarter-annulus").unwrap();
    let body = preview_commit_reopen(&mut session, &EntityIdV2::from(&id), cmd);
    assert_eq!(body.placement, placement);
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Open);
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (4, 4, 1)
    );
    assert!(body.coedges.iter().all(|c| c.twin.is_none()));
    for rail in [&rail1, &rail2] {
        assert!(
            body.edges.iter().any(|e| &e.curve == rail),
            "lost actual authored rail"
        );
    }
    let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
        panic!("not an exact ruled NURBS carrier");
    };
    assert_eq!((surface.degree_u, surface.degree_v), (1, 2));
    let r = expected["aperture_radius"].as_f64().unwrap();
    let outer = expected["outer_radius"].as_f64().unwrap();
    for u in [0., 0.17, 0.6, 1.] {
        for v in [0., 0.29, 0.78, 1.] {
            let rho = r + u * (outer - r);
            let scale = rho / (1. + v * v);
            assert!(
                surface.evaluate(u, v).distance(Vec3::new(
                    scale * (1. - v * v),
                    scale * 2. * v,
                    0.
                )) < 2e-13
            );
        }
    }
    let area = expected["area"].as_f64().unwrap();
    let bounded = spline_area_bounds(&body, T, 0.02).unwrap();
    assert!(bounded.lower <= area && area <= bounded.upper);
    assert!(bounded.upper - bounded.lower <= 0.02);
}

#[test]
fn sweep2_translated_quarter_in_another_plane_keeps_reversed_radial_order() {
    let center = Vec3::new(0.125, -0.375, 0.15625);
    let (inner, outer) = (0.1875, 4.6875);
    let rail = |r: f64| {
        let start = center - Vec3::unit_z() * r;
        let end = center + Vec3::unit_x() * r;
        NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                ControlPoint::new(start, 1.),
                ControlPoint::new(start + Vec3::unit_x() * r, 1.),
                ControlPoint::new(end, 2.),
            ],
            false,
        )
        .unwrap()
    };
    let (first, second) = (rail(outer), rail(inner));
    let section = Curve3D::Line {
        start: first.start_point(),
        end: second.start_point(),
    };
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(-6.73, 0.49, 11.7),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let id = BodyId("shifted-xz-quarter-rails".into());
    let body = preview_commit_reopen(
        &mut KernelSessionV2::new("shifted-xz-quarter-rails").unwrap(),
        &EntityIdV2::from(&id),
        Cmd::Sweep2 {
            id,
            placement,
            rail1: Curve3D::NurbsCurve {
                curve: first.clone(),
            },
            rail2: Curve3D::NurbsCurve {
                curve: second.clone(),
            },
            section,
        },
    );
    assert_eq!(body.placement, placement);
    for curve in [first, second] {
        let master = Curve3D::NurbsCurve { curve };
        assert!(body.edges.iter().any(|e| e.curve == master));
    }
    let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
        panic!("not an exact quarter annulus");
    };
    let (u, v) = (0.35, 0.47);
    let scale = (outer + (inner - outer) * u) / (1. + v * v);
    let want = center + Vec3::new(scale * 2. * v, 0., -scale * (1. - v * v));
    assert!(surface.evaluate(u, v).distance(want) < 2e-13);
    let want_area = std::f64::consts::FRAC_PI_4 * (outer * outer - inner * inner);
    let area = spline_area_bounds(&body, T, 0.02).unwrap();
    assert!(area.lower <= want_area && want_area <= area.upper);
}

#[test]
fn sweep2_elevates_and_inserts_the_exact_common_rail_basis_without_a_fit() {
    let (mut cmds, expected) = witness(COMMON_BASIS);
    let cmd = cmds.pop().unwrap();
    let Cmd::Sweep2 {
        id,
        placement,
        rail1,
        rail2,
        ..
    } = cmd.clone()
    else {
        panic!("Sweep2 common basis witness");
    };
    let mut session = KernelSessionV2::new("sweep2-exact-rail-refinement").unwrap();
    let body = preview_commit_reopen(&mut session, &EntityIdV2::from(&id), cmd);
    assert_eq!(body.placement, placement);
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (4, 4, 1)
    );
    let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
        panic!("not a native exact ruling");
    };
    assert_eq!((surface.degree_u, surface.degree_v), (1, 3));
    assert_eq!(surface.knots_v, [0., 0., 0., 0., 0.5, 1., 1., 1., 1.]);
    let masters: Vec<Curve3D> = serde_json::from_value(expected["master_curves"].clone()).unwrap();
    for master in masters {
        assert_eq!(body.edges.iter().filter(|e| e.curve == master).count(), 1);
    }
    let (Curve3D::NurbsCurve { curve: a }, Curve3D::NurbsCurve { curve: b }) = (rail1, rail2)
    else {
        panic!("two authored spline rails required");
    };
    assert_eq!((a.degree, b.degree), (2, 3));
    for v in [0., 0.125, 0.34375, 0.5, 0.6875, 0.9375, 1.] {
        let p = Vec3::new(3. * v, 1.5 * v * (1. - v), 0.);
        assert!(a.evaluate(v).distance(p) < 2e-13);
        assert!(b.evaluate(v).distance(p + Vec3::new(0., 0., 2.)) < 2e-13);
        for u in [0., 0.37, 1.] {
            let q = p + Vec3::new(0., 0., 2. * u);
            assert!(surface.evaluate(u, v).distance(q) < 2e-13);
        }
    }
    let area = expected["area"].as_f64().unwrap();
    let enclosed = spline_area_bounds(&body, T, 0.02).unwrap();
    assert!(enclosed.lower <= area && area <= enclosed.upper);
}

#[test]
fn sweep2_weighted_cubic_keeps_original_masters_with_quadratic_equivalence_proof() {
    check_weighted_cubic_rails(WEIGHTED_CUBIC, |v| 1.5 * v * (1. - v));
}

#[test]
fn sweep2_weighted_irreducible_cubic_preserves_the_native_chart_and_certifies_area() {
    // Exact homogeneous coefficients from the authored rational cubic.
    // Its X derivative numerator has degree-four Bernstein controls
    // [3, 7.5, 10.5, 12, 12], so X strictly increases with V globally.
    check_weighted_cubic_rails(IRREDUCIBLE_CUBIC, |v| {
        v * (1.5 - v * (1.125 + 0.375 * v))
    });
}

fn check_weighted_cubic_rails(source: &str, y_numerator: impl Fn(f64) -> f64) {
    let (mut cmds, expected) = witness(source);
    let command = cmds.pop().unwrap();
    let Cmd::Sweep2 {
        id,
        placement,
        rail1,
        rail2,
        ..
    } = command.clone()
    else {
        panic!("Sweep2 weighted cubic witness");
    };
    let body = preview_commit_reopen(
        &mut KernelSessionV2::new("sweep2-weighted-cubic").unwrap(),
        &EntityIdV2::from(&id),
        command,
    );
    assert_eq!(body.id, id);
    assert_eq!(body.placement, placement);
    assert!(matches!(body.shells.as_slice(), [shell] if shell.kind == ShellKind::Open));
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (4, 4, 1)
    );
    assert!(body.coedges.iter().all(|c| c.twin.is_none()));
    for source in [&rail1, &rail2] {
        assert_eq!(
            body.edges
                .iter()
                .filter(|edge| &edge.curve == source)
                .count(),
            1
        );
    }
    let (Curve3D::NurbsCurve { curve: a }, Curve3D::NurbsCurve { curve: b }) = (rail1, rail2)
    else {
        panic!("expected two actual cubic rails");
    };
    let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
        panic!("exact cubic tensor chart was lost");
    };
    assert_eq!((surface.degree_u, surface.degree_v), (1, 3));
    assert_eq!(surface.knots_v, a.knots);
    assert_eq!(surface.knots_v, b.knots);
    assert_eq!(surface.control_points[..4], a.control_points);
    assert_eq!(surface.control_points[4..], b.control_points);
    for u in [0., 0.137, 0.65, 1.] {
        for v in [0., 0.29, 0.601, 0.81, 1.] {
            let w = 1. + 3. * v * v;
            let expected = Vec3::new((3. * v + 9. * v * v) / w, y_numerator(v) / w, 2. * u);
            assert!(surface.evaluate(u, v).distance(expected) < 2e-13);
        }
    }
    let area = expected["area"].as_f64().unwrap();
    let bounds = spline_area_bounds(&body, T, 0.02).unwrap();
    assert!(bounds.lower <= area && area <= bounds.upper);
    assert!(bounds.upper - bounds.lower <= 0.02);

    // The equivalent lower-degree *support* never proves a changed master.
    // Keep the actual cubic chart and vertices, but alter an interior
    // control of one edge; endpoints still look right.
    let mut bad = body.clone();
    let e = bad
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
        .unwrap();
    let Curve3D::NurbsCurve { curve } = &mut e.curve else {
        unreachable!()
    };
    curve.control_points[2].pos.y += 0.1;
    assert!(validate(&bad, T).is_err());
}

#[test]
fn sweep2_weighted_cubic_actually_folding_in_x_never_publishes() {
    let (mut cmds, _) = witness(IRREDUCIBLE_CUBIC);
    let mut edit = cmds.pop().unwrap();
    let Cmd::Sweep2 { rail1, rail2, .. } = &mut edit else {
        panic!("Sweep2 weighted cubic witness");
    };
    // Keep the original endpoints, weights, and Z ruling. With Y
    // identically zero and X'(0)>0>X'(1), the same planar ruled sheet
    // folds back onto itself and has a rank-deficient interior point.
    for rail in [rail1, rail2] {
        let Curve3D::NurbsCurve { curve } = rail else {
            panic!("cubic rail");
        };
        for cp in &mut curve.control_points {
            cp.pos.y = 0.;
        }
        curve.control_points[2].pos.x = 4.;
    }
    let mut session = KernelSessionV2::new("folded-weighted-cubic").unwrap();
    let before = session.export_checkpoint_json().unwrap();
    assert!(session.execute(edit).is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
}

#[test]
fn sweep2_coincident_crossing_quarter_rails_cannot_publish() {
    let (mut cmds, _) = witness(SWEEP);
    let Cmd::Sweep2 {
        id,
        placement,
        rail1,
        ..
    } = cmds.pop().unwrap()
    else {
        panic!("Sweep2 witness");
    };
    let Curve3D::NurbsCurve { mut curve } = rail1.clone() else {
        panic!("rational rail");
    };
    let start = curve.start_point();
    // Reflect the first rail within the same circle while retaining the
    // same weights. They meet at 45 degrees at the SAME parameter, so the
    // ruling would collapse to a point there, not bound a material sheet.
    for p in &mut curve.control_points {
        std::mem::swap(&mut p.pos.x, &mut p.pos.y);
    }
    let section = Curve3D::Line {
        start,
        end: curve.start_point(),
    };
    let mut s = KernelSessionV2::new("crossing-quarter-rails").unwrap();
    let empty = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(Cmd::Sweep2 {
            id,
            placement,
            rail1,
            rail2: Curve3D::NurbsCurve { curve },
            section
        })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), empty);
}

#[test]
fn offset_srf_native_sphere_keeps_both_actual_hemispheres_and_the_equator() {
    let (mut cmds, expected) = witness(OFFSET);
    let edit = cmds.pop().unwrap();
    let id = EntityIdV2(expected["body_id"].as_str().unwrap().into());
    let mut session = KernelSessionV2::new("offset-sphere").unwrap();
    for command in cmds {
        session.execute(command).unwrap();
    }
    let source = session.body(&id).unwrap().clone();
    let sphere = preview_commit_reopen(&mut session, &id, edit);
    assert_eq!(sphere.id, source.id);
    assert_eq!(sphere.placement, source.placement);
    assert_eq!(sphere.shells, source.shells);
    assert_eq!(sphere.loops, source.loops);
    assert_eq!(sphere.coedges, source.coedges);
    assert_eq!(
        (
            sphere.vertices.len(),
            sphere.edges.len(),
            sphere.faces.len()
        ),
        (1, 1, 2)
    );
    let wanted_r = expected["radius"].as_f64().unwrap();
    for (original, result) in source.faces.iter().zip(&sphere.faces) {
        let Surface3D::Sphere { frame, .. } = original.surface else {
            panic!("source hemisphere");
        };
        let mut expected_face = original.clone();
        expected_face.surface = Surface3D::Sphere {
            frame,
            radius: wanted_r,
        };
        assert_eq!(result, &expected_face);
    }
    let Curve3D::Circle { frame, .. } = source.edges[0].curve else {
        panic!("actual shared equatorial master");
    };
    let mut expected_edge = source.edges[0].clone();
    expected_edge.curve = Curve3D::Circle {
        frame,
        radius: wanted_r,
    };
    assert_eq!(sphere.edges[0], expected_edge);
    assert_eq!(sphere.vertices[0].id, source.vertices[0].id);
    assert_eq!(sphere.vertices[0].position, frame.point_at(wanted_r, 0.));
    let m = measure(&sphere).unwrap();
    let center: Vec3 = serde_json::from_value(expected["centroid"].clone()).unwrap();
    assert!(m.centroid.distance(center) < 1e-12);
    assert!((m.volume - expected["volume"].as_f64().unwrap()).abs() < 1e-12);
    assert!((m.area - expected["area"].as_f64().unwrap()).abs() < 1e-12);

    let smaller = preview_commit_reopen(
        &mut session,
        &id,
        Cmd::OffsetSolid {
            body: source.id.clone(),
            signed_distance: -0.125,
        },
    );
    assert!(smaller
        .faces
        .iter()
        .all(|face| matches!(face.surface, Surface3D::Sphere { radius, .. } if radius == 0.125)));
    assert!(
        (measure(&smaller).unwrap().volume - 4. * std::f64::consts::PI * 0.125_f64.powi(3) / 3.)
            .abs()
            < 1e-12
    );

    let checkpoint = session.export_checkpoint_json().unwrap();
    assert!(session
        .execute(Cmd::OffsetFace {
            target: FaceTargetV2 {
                body: source.id.clone(),
                face: FaceId("not-the-sphere-face".into()),
            },
            signed_distance: 0.125,
        })
        .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    assert!(session
        .execute(Cmd::OffsetSolid {
            body: source.id,
            signed_distance: -0.125
        })
        .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
}

#[test]
fn offset_srf_picked_face_of_imported_boundaryless_sphere_remains_a_true_local_scope() {
    let (mut commands, _) = witness(OFFSET);
    commands.pop();
    let mut session = KernelSessionV2::new("offset-natural-sphere-face").unwrap();
    let Cmd::Sphere { id: source_id, .. } = &commands[0] else {
        panic!("native sphere");
    };
    session.execute(commands[0].clone()).unwrap();
    let source = session.body(&EntityIdV2::from(source_id)).unwrap();
    let mut natural = source.clone();
    natural.id = BodyId("imported-natural-sphere".into());
    natural.faces.truncate(1);
    natural.faces[0].outer_loop = None;
    natural.faces[0].domain.v = ParameterRange {
        min: -std::f64::consts::FRAC_PI_2,
        max: std::f64::consts::FRAC_PI_2,
    };
    natural.shells[0].faces.truncate(1);
    natural.loops.clear();
    natural.coedges.clear();
    natural.edges.clear();
    natural.vertices.clear();
    session
        .execute(Cmd::ImportBrep {
            archive: serde_json::to_string(&natural).unwrap(),
        })
        .unwrap();
    let out = preview_commit_reopen(
        &mut session,
        &EntityIdV2::from(&natural.id),
        Cmd::OffsetFace {
            target: FaceTargetV2 {
                body: natural.id.clone(),
                face: natural.faces[0].id.clone(),
            },
            signed_distance: 0.0625,
        },
    );
    let Surface3D::Sphere { radius, .. } = out.faces[0].surface else {
        panic!("natural sphere");
    };
    assert_eq!(radius, 0.25);
    assert_eq!(out.faces[0].id, natural.faces[0].id);
    assert!(out.edges.is_empty());
    assert!((measure(&out).unwrap().area - std::f64::consts::PI / 4.).abs() < 1e-12);
}

#[test]
fn section_sweep_preserves_the_exact_gauge_at_two_noninteger_heights() {
    let (mut commands, expected) = witness(LATTICE_HEIGHT);
    let Cmd::SectionSweep {
        placement: pose,
        profile,
        height,
        tan_half_angle,
        ..
    } = commands.pop().unwrap()
    else {
        panic!("exact lattice-height witness");
    };
    let mut session = KernelSessionV2::new("exact-section-gauge").unwrap();
    for (i, (height, volume, area)) in [
        (
            height,
            expected["volume"].as_f64().unwrap(),
            expected["area"].as_f64().unwrap(),
        ),
        (2.375, 11.5966796875, 33.87230974598697),
    ]
    .into_iter()
    .enumerate()
    {
        let id = tomo_nurbs::brep::v2::BodyId(format!("section-gauge-{i}"));
        let body = preview_commit_reopen(
            &mut session,
            &EntityIdV2::from(&id),
            Cmd::SectionSweep {
                id,
                placement: pose,
                profile: profile.clone(),
                height,
                tan_half_angle,
            },
        );
        assert_eq!(body.placement, pose);
        assert_eq!(
            (body.vertices.len(), body.edges.len(), body.faces.len()),
            (8, 12, 6)
        );
        assert!(matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
        assert!(body.coedges.iter().all(|c| c.twin.is_some()));
        let surface = body
            .faces
            .iter()
            .find_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface }
                    if surface.control_points[0].pos == profile[0] =>
                {
                    Some(surface)
                }
                _ => None,
            })
            .unwrap();
        let row = &surface.control_points[..3];
        assert_eq!(row[0].pos, profile[0]);
        assert_eq!(
            row[1].pos,
            Vec3::new(-125. / 128., -125. / 64., height / 2.)
        );
        assert_eq!(row[2].pos, Vec3::new(5. / 16., -55. / 32., height));
        assert_eq!(
            [row[0].weight, row[1].weight, row[2].weight],
            [1., 1., 25. / 16.]
        );
        // At t=.5, Cayley rotation has cos=55/73 and sin=48/73,
        // and height is 41H/73 (not a linear-height or helical substitute).
        let true_middle = Vec3::new(-775. / 1168., -3775. / 2336., height * (41. / 73.));
        assert!(surface.evaluate(0., 0.5).distance(true_middle) < 1e-13);
        let m = volume_centroid(&body, T).unwrap();
        assert!((m.volume - volume).abs() < 1e-12);
        let center = pose.world_point(Vec3::new(0., 0., height / 2.)).unwrap();
        assert!(m.centroid.distance(center) < 1e-12);
        let bounds = spline_area_bounds(&body, T, 0.05).unwrap();
        assert!(bounds.lower <= area && area <= bounds.upper);
        assert!(bounds.upper - bounds.lower <= 0.05);
    }
}

#[test]
fn section_sweep_preserves_a_representable_turn_beyond_ninety_degrees() {
    let (mut commands, expected) = witness(LARGE_ANGLE);
    let command = commands.pop().unwrap();
    let Cmd::SectionSweep {
        id,
        placement,
        profile,
        height,
        tan_half_angle,
    } = command.clone()
    else {
        panic!("exact larger-angle witness");
    };
    assert_eq!(tan_half_angle, 2.);
    let mut session = KernelSessionV2::new("section-turn-beyond-quarter").unwrap();
    let body = preview_commit_reopen(&mut session, &EntityIdV2::from(&id), command);
    assert_eq!(body.placement, placement);
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (8, 12, 6)
    );
    assert!(matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
    assert!(body.coedges.iter().all(|c| c.twin.is_some()));
    let s = body
        .faces
        .iter()
        .find_map(|f| match &f.surface {
            Surface3D::NurbsSurface { surface } if surface.control_points[0].pos == profile[0] => {
                Some(surface)
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(s.control_points[2].weight, 5.);
    assert_eq!(s.control_points[2].pos, Vec3::new(1.25, -0.625, height));
    // At t=.5 the turn is exactly 90°; the endpoint is beyond it.
    assert!(
        s.evaluate(0., 0.5)
            .distance(Vec3::new(0.625, -1.25, 0.65625))
            < 1e-13
    );
    let mass = volume_centroid(&body, T).unwrap();
    let center: Vec3 = serde_json::from_value(expected["centroid"].clone()).unwrap();
    assert!((mass.volume - expected["volume"].as_f64().unwrap()).abs() < 1e-12);
    assert!(mass.centroid.distance(center) < 1e-12);
    let area = expected["area"].as_f64().unwrap();
    let bound = spline_area_bounds(&body, T, 0.05).unwrap();
    assert!(bound.lower <= area && area <= bound.upper);

    // Compare real display triangles to the independent rational section
    // law, not another tessellation or sampled NURBS control polygon.
    // z(t) is strictly increasing, so invert stations from the packed
    // vertex and recover each original edge's affine section parameter.
    const CHORD: f64 = 0.004;
    let draw = tessellate(&body, CHORD).unwrap();
    let law = |t: f64| {
        let y = tan_half_angle * t;
        let d = 1. + y * y;
        ((1. - y * y) / d, 2. * y / d, height * (t + y * y) / d)
    };
    for f in &body.faces {
        let Surface3D::NurbsSurface { surface } = &f.surface else {
            continue;
        };
        let p = surface.control_points[0].pos;
        let d = surface.control_points[3].pos - p;
        let uv = |q: Vec3| {
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..54 {
                let t = (lo + hi) * 0.5;
                if law(t).2 < q.z {
                    lo = t;
                } else {
                    hi = t;
                }
            }
            let t = (lo + hi) * 0.5;
            let (c, s, _) = law(t);
            let q = Vec3::new(c * q.x + s * q.y, -s * q.x + c * q.y, 0.);
            (((q - p).dot(d) / d.dot(d)).clamp(0., 1.), t)
        };
        let mut count = 0;
        for (tri, _) in draw
            .mesh
            .indices
            .chunks_exact(3)
            .zip(&draw.triangle_face_ids)
            .filter(|(_, id)| *id == &f.id)
            .step_by(89)
        {
            let q =
                [tri[0], tri[1], tri[2]].map(|i| Vec3::from_f32(draw.mesh.positions[i as usize]));
            let [(u0, t0), (u1, t1), (u2, t2)] = q.map(uv);
            let p = p + d * ((u0 + u1 + u2) / 3.);
            let (c, s, z) = law((t0 + t1 + t2) / 3.);
            let exact = Vec3::new(c * p.x - s * p.y, s * p.x + c * p.y, z);
            let chord = (q[0] + q[1] + q[2]) * (1. / 3.);
            assert!(chord.distance(exact) < CHORD, "display chord at {:?}", f.id);
            count += 1;
        }
        assert!(count > 0);
    }
}

#[path = "cylinder_offset.rs"]
mod cylinder_offset;

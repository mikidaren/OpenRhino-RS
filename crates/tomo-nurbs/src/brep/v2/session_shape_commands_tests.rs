use super::*;
use crate::brep::v2::{
    command::{EdgeTargetV2, FaceTargetV2, KernelStepSchemaV2, KernelTransformAxisV2 as Axis},
    measure::measure,
    EdgeId, FaceId, ParameterRange, ShellKind, Surface3D,
};
use crate::{ControlPoint, NurbsCurve};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::Plane;

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn key(name: &str) -> BodyId {
    BodyId(name.into())
}
fn eid(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}
fn frame() -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: p(10., 20., 30.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap()
}
fn line(start: Vec3, end: Vec3) -> Curve3D {
    Curve3D::Line { start, end }
}
fn dir_point(frame: RigidPlacement, local: Vec3) -> Vec3 {
    let f = frame.frame();
    f.origin + f.x_axis * local.x + f.y_axis * local.y + f.normal * local.z
}
fn near(v: Vec3, w: Vec3) {
    assert!(v.distance(w) < 1e-10, "{v:?} != {w:?}");
}
fn execute_wire(s: &mut KernelSessionV2, cmd: KernelCommandV2) -> KernelReplyV2 {
    let parsed: KernelCommandV2 =
        serde_json::from_slice(&serde_json::to_vec(&cmd).unwrap()).unwrap();
    assert_eq!(parsed, cmd);
    assert!(parsed.is_mutating());
    s.execute(parsed).unwrap()
}
fn changed(v: KernelReplyV2) -> KernelChangeV2 {
    let KernelOutputV2::Edited { change } = v.output else {
        panic!("expected committed edit")
    };
    change
}
fn check_created(s: &KernelSessionV2, name: &str, r: KernelReplyV2) -> BrepBodyV2 {
    let b = s.body(&eid(name)).unwrap();
    let e = changed(r);
    assert_eq!(e.upserted, [eid(name)]);
    assert!(e.removed.is_empty());
    assert_eq!(b.placement, frame());
    assert_eq!(b.shells.len(), 1);
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    validate::validate(b, GEOMETRY_TOLERANCE).unwrap();
    let actual: BTreeSet<_> = e
        .topology
        .created
        .iter()
        .map(|r| (r.body.clone(), r.entity.clone()))
        .collect();
    assert_eq!(actual.len(), e.topology.created.len());
    assert_eq!(actual, topology_refs(b));
    assert!(
        e.topology.deleted.is_empty()
            && e.topology.preserved.is_empty()
            && e.topology.merged.is_empty()
            && e.topology.split.is_empty()
    );
    b.clone()
}
fn step_exchange(s: &mut KernelSessionV2, b: &BrepBodyV2) {
    let before = s.export_checkpoint_json().unwrap();
    for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
        let cmd = KernelCommandV2::ExportStep {
            entity: EntityIdV2::from(&b.id),
            schema,
        };
        let KernelOutputV2::Step { text } = s.execute(cmd).unwrap().output else {
            panic!("no STEP output")
        };
        assert_eq!(step_io::read_step(&text).unwrap(), *b);
        assert!(!text.contains("TRIANGULATED_FACE_SET"));
    }
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
fn expect_step_refusal(s: &mut KernelSessionV2, b: &BrepBodyV2) {
    let before = s.export_checkpoint_json().unwrap();
    for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
        let e = s.execute(KernelCommandV2::ExportStep {
            entity: EntityIdV2::from(&b.id),
            schema,
        });
        assert!(matches!(
            e,
            Err(KernelSessionErrorV2::Geometry(
                BrepV2Error::UnsupportedInterchange(_)
            ))
        ));
    }
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

fn revolve(id: &str) -> KernelCommandV2 {
    KernelCommandV2::Revolve {
        id: key(id),
        placement: frame(),
        profile: line(p(1., 0., 0.), p(2., 0., 2.)),
        local_axis_origin: Vec3::zero(),
        local_axis_direction: Vec3::unit_z(),
        radians: -FRAC_PI_2,
    }
}

#[test]
fn wavea_shape_revolve_signed_radians_local_axis_and_open_step() {
    let mut s = KernelSessionV2::new("revolve-wire").unwrap();
    let r = execute_wire(&mut s, revolve("skin"));
    let b = check_created(&s, "skin", r);
    let Surface3D::RevolvedSurface {
        axis_origin,
        axis_direction,
        ..
    } = &b.faces[0].surface
    else {
        panic!("not analytic revolution");
    };
    assert_eq!(*axis_origin, Vec3::zero());
    assert_eq!(*axis_direction, -Vec3::unit_z());
    assert_eq!(b.faces[0].domain.v.max, FRAC_PI_2);
    for x in [p(1., 0., 0.), p(2., 0., 2.), p(0., -1., 0.), p(0., -2., 2.)] {
        assert!(b.vertices.iter().any(|v| v.position.distance(x) < 1e-12));
    }
    assert_eq!(dir_point(b.placement, p(0., -2., 2.)), p(12., 20., 28.));
    // This signed linear-meridian shape is exact in the session, but the
    // current STEP carrier certifies rising quadratic +Z meridians only.
    expect_step_refusal(&mut s, &b);
}

#[test]
fn wavea_shape_revolve_rising_quadratic_has_exact_dual_step_and_bounded_area() {
    use crate::brep::v2::measure::spline_area_bounds;
    let mut s = KernelSessionV2::new("revolve-certified-step").unwrap();
    let c = NurbsCurve::new(
        2,
        vec![2., 2., 2., 6., 6., 6.],
        vec![
            ControlPoint::new(p(2.25, 0., 0.), 1.),
            ControlPoint::new(p(3.125, 0., 1.25), 0.75),
            ControlPoint::new(p(2.625, 0., 3.5), 1.),
        ],
        false,
    )
    .unwrap();
    let r = execute_wire(
        &mut s,
        KernelCommandV2::Revolve {
            id: key("precise-quarter"),
            placement: frame(),
            profile: Curve3D::NurbsCurve { curve: c.clone() },
            local_axis_origin: Vec3::zero(),
            local_axis_direction: Vec3::unit_z(),
            radians: FRAC_PI_2,
        },
    );
    let body = check_created(&s, "precise-quarter", r);
    let Surface3D::RevolvedSurface {
        profile,
        axis_direction,
        ..
    } = &body.faces[0].surface
    else {
        panic!("missing analytic revolution");
    };
    assert_eq!(profile, &Curve3D::NurbsCurve { curve: c });
    assert_eq!(*axis_direction, Vec3::unit_z());
    let mut local = body.clone();
    local.placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let bounds = spline_area_bounds(&local, GEOMETRY_TOLERANCE, 0.02).unwrap();
    // Reference interval for the same authored off-axis rational meridian.
    assert!(bounds.lower <= 14.987631203260922 && bounds.upper >= 14.987631217033678);
    assert_eq!(
        spline_area_bounds(&body, GEOMETRY_TOLERANCE, 0.02).unwrap(),
        bounds
    );
    step_exchange(&mut s, &body);
}

#[test]
fn wavea_shape_sweep1_arc_circle_and_line_have_actual_analytic_boundaries() {
    let mut s = KernelSessionV2::new("sweep1-wire").unwrap();
    let cross = line(p(0., 2., 0.), p(0., 4., 0.));
    for (name, rail, area) in [
        (
            "arc",
            Curve3D::Arc {
                frame: Plane::xy(),
                radius: 2.,
                angles: ParameterRange {
                    min: FRAC_PI_2,
                    max: PI,
                },
            },
            3. * PI,
        ),
        (
            "circle",
            Curve3D::Circle {
                frame: Plane::xy(),
                radius: 2.,
            },
            12. * PI,
        ),
    ] {
        let r = execute_wire(
            &mut s,
            KernelCommandV2::Sweep1 {
                id: key(name),
                placement: frame(),
                rail,
                profile: cross.clone(),
            },
        );
        let b = check_created(&s, name, r);
        assert!(matches!(
            b.faces[0].surface,
            Surface3D::RevolvedSurface { .. }
        ));
        // For a flat radial section, the two emitted concentric circles/
        // arcs and native angular interval independently determine its area.
        // The solid mass and bounded quadratic area APIs intentionally do
        // not treat this open line-meridian result as a solid.
        let mut radii = b
            .edges
            .iter()
            .filter_map(|e| match &e.curve {
                Curve3D::Arc { radius, .. } | Curve3D::Circle { radius, .. } => Some(*radius),
                _ => None,
            })
            .collect::<Vec<_>>();
        radii.sort_by(f64::total_cmp);
        assert_eq!(radii, [2., 4.]);
        let span = b.faces[0].domain.v.max - b.faces[0].domain.v.min;
        assert!((0.5 * span * (radii[1] * radii[1] - radii[0] * radii[0]) - area).abs() < 1e-12);
        assert!(matches!(
            measure(&b),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "measure",
                ..
            })
        ));
        if name == "arc" {
            assert!(b
                .edges
                .iter()
                .any(|e| matches!(e.curve, Curve3D::Arc { radius: 2., .. })));
            assert!(b
                .vertices
                .iter()
                .any(|v| v.position.distance(p(-2., 0., 0.)) < 1e-12));
        } else {
            assert!(b
                .edges
                .iter()
                .any(|e| matches!(e.curve, Curve3D::Circle { radius: 2., .. })));
            assert_eq!(b.faces[0].domain.v.max, TAU);
            assert_eq!(b.coedges.iter().filter(|c| c.twin.is_some()).count(), 2);
        }
        expect_step_refusal(&mut s, &b);
    }
    let sep = Vec3::unit_y() * 3.;
    let section = NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::new(p(0., 0., 0.), 1.),
            ControlPoint::new(p(1., 0., 1.), 0.5),
            ControlPoint::new(p(2., 0., 0.), 1.),
        ],
        false,
    )
    .unwrap();
    let r = execute_wire(
        &mut s,
        KernelCommandV2::Sweep1 {
            id: key("straight"),
            placement: frame(),
            rail: line(Vec3::zero(), sep),
            profile: Curve3D::NurbsCurve {
                curve: section.clone(),
            },
        },
    );
    let b = check_created(&s, "straight", r);
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("lost true NURBS patch");
    };
    near(
        surface.evaluate(0.25, 0.75),
        section.evaluate(0.25) + sep * 0.75,
    );
    assert!(b
        .edges
        .iter()
        .any(|e| matches!(&e.curve,Curve3D::NurbsCurve{curve} if curve==&section)));
    step_exchange(&mut s, &b);
}

#[test]
fn wavea_shape_circular_rail_requires_owned_endpoint_and_preserves_noncardinal_full_seam() {
    let mut s = KernelSessionV2::new("sweep1-real-anchor").unwrap();
    let card = line(p(0., 2., 0.), p(0., 4., 0.));
    let arc = |radius, min, max| Curve3D::Arc {
        frame: Plane::xy(),
        radius,
        angles: ParameterRange { min, max },
    };
    let circle = |radius| Curve3D::Circle {
        frame: Plane::xy(),
        radius,
    };
    let cmd = |id, rail, profile| KernelCommandV2::Sweep1 {
        id: key(id),
        placement: frame(),
        rail,
        profile,
    };
    let before = s.export_checkpoint_json().unwrap();
    for (rail, profile) in [
        (arc(2., 0., FRAC_PI_2), card.clone()), // equal span; different authored start
        (arc(2.125, FRAC_PI_2, PI), card.clone()), // correct phase; wrong radius
        (arc(2., 0.25, 0.25 + FRAC_PI_2), card.clone()), // noncardinal start is outside proven subset
        (circle(2.), line(p(0., 2., 0.25), p(0., 4., 0.25))), // same projected radius, displaced support plane
    ] {
        assert!(matches!(
            s.execute(cmd("bad-anchor", rail, profile)),
            Err(KernelSessionErrorV2::Geometry(
                BrepV2Error::UnsupportedGeometry {
                    operation: "sweep1",
                    ..
                }
            ))
        ));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    let r = execute_wire(
        &mut s,
        cmd("ring", circle(5.), line(p(3., 4., 0.), p(6., 8., 0.))),
    );
    let b = check_created(&s, "ring", r);
    let rail_edge = b
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Circle { radius: 5., .. }))
        .unwrap();
    assert!(b
        .vertices
        .iter()
        .any(|v| v.id == rail_edge.start && v.position == p(3., 4., 0.)));
    assert_eq!(b.faces[0].domain.v.max, TAU);
}

#[test]
fn wavea_shape_sweep2_transaction_and_checkpoint_preserve_exact_patch_and_ids() {
    let mut s = KernelSessionV2::new("sweep2-wire").unwrap();
    let (a, b, c, d) = (Vec3::zero(), p(2., 0., 0.), p(0., 2., 1.), p(4., 3., 2.));
    let cmd = KernelCommandV2::Sweep2 {
        id: key("canopy"),
        placement: frame(),
        rail1: line(a, c),
        rail2: line(b, d),
        section: line(a, b),
    };
    let staged = KernelCommandV2::Preview {
        owner: "user".into(),
        base_revision: 0,
        edit: Box::new(cmd.clone()),
    };
    let r = s.execute(staged).unwrap();
    let KernelOutputV2::Preview { lease, .. } = r.output else {
        panic!("expected an exact preview");
    };
    assert!(s.body(&eid("canopy")).is_err());
    let r = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    let body = check_created(&s, "canopy", r);
    let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
        panic!("lost exact carrier")
    };
    for u in [0., 0.25, 0.75, 1.] {
        for v in [0., 0.375, 1.] {
            near(surface.evaluate(u, v), a.lerp(b, u).lerp(c.lerp(d, u), v));
        }
    }
    step_exchange(&mut s, &body);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let text = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-shape", &text).unwrap();
    assert_eq!(cold.history_depths(), (0, 1));
    assert_eq!(cold.export_checkpoint_json().unwrap(), text);
    assert!(matches!(
        cold.execute(cmd),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&eid("canopy")).unwrap(), &body);
    step_exchange(&mut cold, &body);
}

#[test]
fn wavea_shape_wire_refuses_nested_arrays_unknown_keys_and_bad_geometry_without_mutation() {
    let mut s = KernelSessionV2::new("shape-negatives").unwrap();
    s.execute(KernelCommandV2::Preview {
        owner: "preflight".into(),
        base_revision: 0,
        edit: Box::new(revolve("pending")),
    })
    .unwrap();
    let preview = s.active_preview().cloned();
    let archive = s.export_checkpoint_json().unwrap();
    let raw = serde_json::to_value(revolve("cold")).unwrap();
    for path in ["placement", "local_axis_origin", "local_axis_direction"] {
        let mut v = raw.clone();
        v[path] = serde_json::json!([0., 0., 0.]);
        assert!(serde_json::from_value::<KernelCommandV2>(v).is_err());
    }
    let mut cmd = raw;
    cmd["profile"]["start"]["typo"] = true.into();
    assert!(serde_json::from_value::<KernelCommandV2>(cmd).is_err());
    let mut cmd = serde_json::to_value(revolve("strict")).unwrap();
    cmd["profile"] = serde_json::json!({"kind":"nurbs_curve","curve":{"degree":1,"knots":[0.,0.,1.,1.],"closed":false,"extra":true,
        "control_points":[{"pos":{"x":1.,"y":0.,"z":0.},"weight":1.},{"pos":{"x":2.,"y":0.,"z":2.},"weight":1.}]}});
    assert!(serde_json::from_value::<KernelCommandV2>(cmd).is_err());
    let mut zero = revolve("flat");
    if let KernelCommandV2::Revolve { radians, .. } = &mut zero {
        *radians = 0.;
    }
    assert!(matches!(
        s.execute(zero),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedDegeneracy { .. }
        ))
    ));
    let unsupported = KernelCommandV2::Sweep1 {
        id: key("ellipse"),
        placement: frame(),
        rail: Curve3D::Ellipse {
            frame: Plane::xy(),
            radius_x: 2.,
            radius_y: 3.,
        },
        profile: line(p(2., 0., 0.), p(4., 0., 0.)),
    };
    assert!(matches!(
        s.execute(unsupported),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry {
                operation: "sweep1",
                ..
            }
        ))
    ));
    let bad = KernelCommandV2::Sweep2 {
        id: key("unattached"),
        placement: frame(),
        rail1: line(p(0., 0., 0.), p(0., 2., 0.)),
        rail2: line(p(2., 0.125, 0.), p(2., 2., 0.)),
        section: line(p(0., 0., 0.), p(2., 0., 0.)),
    };
    assert!(matches!(
        s.execute(bad),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::InvalidParameter { .. }
        ))
    ));
    assert_eq!(s.active_preview(), preview.as_ref());
    assert_eq!(s.revision(), 0);
    assert_eq!(s.history_depths(), (0, 0));
    assert_eq!(s.export_checkpoint_json().unwrap(), archive);
}

#[test]
fn wavea_shape_existing_world_and_local_edit_routes_remain_exact_when_cold_replayed() {
    let mut s = KernelSessionV2::new("coordinate-proof").unwrap();
    let host = || key("host");
    let id = eid("host");
    s.execute(KernelCommandV2::Box {
        id: host(),
        placement: frame(),
        width: 2.,
        depth: 3.,
        height: 4.,
    })
    .unwrap();
    let seed = s.body(&id).unwrap().clone();
    let refs = topology_refs(&seed);
    let mut seen = vec![seed.clone()];
    for cmd in [
        KernelCommandV2::Rotate {
            body: host(),
            world_pivot: p(11., 20., 30.),
            world_axis: Vec3::unit_z(),
            radians: FRAC_PI_2,
        },
        KernelCommandV2::Scale1d {
            body: host(),
            local_pivot: p(1., 0., 0.),
            axis: Axis::X,
            factor: 2.,
        },
        KernelCommandV2::Scale2d {
            body: host(),
            local_pivot: p(0., 1., 1.),
            axes: [Axis::Y, Axis::Z],
            factors: [2., 0.5],
        },
        KernelCommandV2::Scale3d {
            body: host(),
            local_pivot: Vec3::zero(),
            factors: p(0.5, 1., 2.),
        },
        KernelCommandV2::Mirror {
            body: host(),
            local_axis: Axis::X,
            local_plane_coordinate: 1.,
        },
    ] {
        let x = changed(execute_wire(&mut s, cmd));
        assert_eq!(x.topology.preserved.len(), refs.len());
        assert!(x.topology.preserved.iter().all(|r| r.from == r.to));
        let b = s.body(&id).unwrap().clone();
        assert_eq!(topology_refs(&b), refs);
        seen.push(b);
    }
    let spun = seen[1].clone();
    assert_eq!(spun.vertices, seed.vertices);
    assert_eq!(spun.placement.frame().origin, p(11., 19., 30.));
    assert_eq!(dir_point(spun.placement, p(2., 3., 4.)), p(9., 23., 33.));
    let b = s.body(&id).unwrap();
    assert_eq!(b.placement, spun.placement);
    assert_eq!(measure(b).unwrap().volume, 48.);
    let top = || -> FaceId {
        b.faces
            .iter()
            .find_map(|f| {
                matches!(f.surface,Surface3D::Plane{frame} if frame.normal==Vec3::unit_z())
                    .then(|| f.id.clone())
            })
            .unwrap()
    };
    let offset = KernelCommandV2::OffsetFace {
        target: FaceTargetV2 {
            body: host(),
            face: top(),
        },
        signed_distance: 1.,
    };
    let r = changed(execute_wire(&mut s, offset));
    assert_eq!(r.topology.preserved.len(), refs.len());
    let b = s.body(&id).unwrap();
    assert_eq!(measure(b).unwrap().volume, 60.);
    seen.push(b.clone());
    let edge = || -> EdgeId {
        b.edges.iter().find_map(|e|
        matches!(e.curve,Curve3D::Line{start,end} if start.x==2.5 && end.x==2.5 && start.z==6. && end.z==6. && start.y!=end.y).then(||e.id.clone())).unwrap()
    };
    let shift = KernelCommandV2::MoveEdge {
        target: EdgeTargetV2 {
            body: host(),
            edge: edge(),
        },
        local_displacement: p(0.5, 0., 1.),
    };
    let r = changed(execute_wire(&mut s, shift));
    assert_eq!(r.topology.preserved.len(), refs.len());
    let b = s.body(&id).unwrap().clone();
    assert_eq!(measure(&b).unwrap().volume, 90.);
    assert_eq!(b.placement, spun.placement);
    assert_eq!(topology_refs(&b), refs);
    seen.push(b.clone());
    for i in (4..7).rev() {
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&id).unwrap(), &seen[i]);
    }
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-edits", &checkpoint).unwrap();
    assert_eq!(s.history_depths(), cold.history_depths());
    for b in &seen[5..] {
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), b);
    }
    step_exchange(&mut cold, &b);
}

#[test]
fn straight_sweep_of_closed_profile_keeps_exact_open_rims_and_history() {
    let origin = p(2., 3., 5.);
    let delta = p(0., 0., -2.);
    let basis = Plane { origin, ..Plane::xy() };
    let rectangle = NurbsCurve::new(
        1,
        vec![0., 0., 1., 2., 3., 4., 4.],
        [p(0., 0., 0.), p(2., 0., 0.), p(2., 3., 0.), p(0., 3., 0.), p(0., 0., 0.)]
            .into_iter().map(|point| ControlPoint::new(origin + point, 1.)).collect(),
        true,
    ).unwrap();
    let circle = NurbsCurve::circle_on_plane(basis, 2.).unwrap();
    let ellipse = crate::nurbs_ellipse(basis, 2., 1.).unwrap();
    let mut s = KernelSessionV2::new("closed-section-sweep").unwrap();
    for (name, profile) in [("rectangle", rectangle), ("circle", circle), ("ellipse", ellipse)] {
        let r = execute_wire(&mut s, KernelCommandV2::Sweep1 {
            id: key(name),
            placement: frame(),
            rail: line(p(2., 4., 8.), p(2., 4., 8.) + delta),
            profile: Curve3D::NurbsCurve { curve: profile.clone() },
        });
        let b = check_created(&s, name, r);
        assert_eq!(b.faces.len(), 4);
        assert_eq!(b.edges.len(), 12);
        assert_eq!(b.coedges.iter().filter(|c| c.twin.is_none()).count(), 8);
        assert_eq!(b.coedges.iter().filter(|c| c.twin.is_some()).count(), 8);
        for face in &b.faces {
            let Surface3D::NurbsSurface { surface } = &face.surface else {
                panic!("side is not an exact NURBS surface");
            };
            let u = 0.37 * face.domain.u.min + 0.63 * face.domain.u.max;
            near(surface.evaluate(u, 0.), profile.evaluate(u));
            near(surface.evaluate(u, 0.4), profile.evaluate(u) + delta * 0.4);
            near(surface.evaluate(u, 1.), profile.evaluate(u) + delta);
        }
        assert!(measure(&b).is_err());
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(s.body(&eid(name)).is_err());
        let checkpoint = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-closed-section", &checkpoint).unwrap();
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&eid(name)).unwrap(), &b);
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(s.body(&eid(name)).unwrap(), &b);
    }
}

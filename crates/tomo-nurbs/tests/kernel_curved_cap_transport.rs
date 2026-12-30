//! Public native interactions on obliquely swept, editable circular solids.
//! The geometry oracle integrates the source quarter disk and swept tangent,
//! independently of the validator, B-Rep measure, and display tessellation.
use std::f64::consts::{FRAC_PI_2, PI};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{
        EntityIdV2, FaceTargetV2, KernelChangeV2, KernelCommandV2 as C, KernelEntityV2,
        KernelOutputV2, KernelPushPullModeV2, KernelTransformAxisV2, PreviewLeaseV2,
    },
    measure,
    session::{
        session_batch_types::{BatchTargetV2, BatchTransformV2},
        KernelSessionV2,
    },
    session_document::{
        AuthoredProfileV2, DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2,
        DocumentIdV2, DocumentLayerV2, DocumentMaterialSourceV2, DocumentMaterialV2,
        DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
    },
    sweep_extrude::ProfileSegment,
    tessellate, validate, BodyId, BrepBodyV2, Curve3D, FaceId, Orientation, RigidPlacement,
    ShellKind, Surface3D,
};

const TOL: f64 = 1e-9;

fn body_id() -> BodyId {
    BodyId("stock".into())
}
fn id() -> EntityIdV2 {
    EntityIdV2::from(&body_id())
}
fn target(cap: &str) -> FaceTargetV2 {
    FaceTargetV2 {
        body: body_id(),
        face: FaceId(cap.into()),
    }
}
fn extend(cap: &str, signed_distance: f64) -> C {
    C::PushPullWithMode {
        target: target(cap),
        signed_distance,
        mode: KernelPushPullModeV2::Extend,
    }
}
fn stock(session: &mut KernelSessionV2, radius: f64, d: Vec3) -> BrepBodyV2 {
    session
        .execute(C::ExtrudeProfile {
            id: body_id(),
            profile: AuthoredProfileV2 {
                frame: RigidPlacement::try_from(Plane::xy()).unwrap(),
                outer: vec![
                    ProfileSegment::Arc {
                        center: [0., 0.],
                        radius,
                        start_angle: 0.,
                        sweep_angle: FRAC_PI_2,
                    },
                    ProfileSegment::Line {
                        start: [0., radius],
                        end: [0., 0.],
                    },
                    ProfileSegment::Line {
                        start: [0., 0.],
                        end: [radius, 0.],
                    },
                ],
                holes: vec![],
            },
            displacement: d,
        })
        .expect("legal source solid");
    session.body(&id()).unwrap().clone()
}

fn preview(session: &mut KernelSessionV2, edit: C) -> (PreviewLeaseV2, KernelChangeV2) {
    let rev = session.revision();
    let answer = session
        .execute(C::Preview {
            owner: "native-curved-cap".into(),
            base_revision: rev,
            edit: Box::new(edit),
        })
        .unwrap();
    assert_eq!(answer.revision, rev);
    let KernelOutputV2::Preview { lease, change } = answer.output else {
        panic!("expected a native preview");
    };
    (lease, change)
}

fn near(got: f64, expected: f64) {
    assert!((got - expected).abs() <= 2e-9, "{got} != {expected}");
}

fn independent_mass(body: &BrepBodyV2, r: f64, base: Vec3, d: Vec3) {
    let slice_area = PI * r * r / 4.;
    let center = 4. * r / (3. * PI);
    let mass = measure::measure(body).unwrap();
    near(mass.volume, slice_area * d.z.abs());
    assert!(
        mass.centroid
            .distance(base + Vec3::new(center, center, 0.) + d * 0.5)
            <= 2e-9
    );
    // Sweep area is the integral of |curve_tangent x actual_generator|.
    // Composite Simpson converges on this positive, smooth independent
    // integrand; exact analytic slices give the volume and centroid above.
    let intervals = 2048;
    let h = FRAC_PI_2 / intervals as f64;
    let round = (0..=intervals)
        .map(|i| {
            let theta = h * i as f64;
            let weight = if i == 0 || i == intervals {
                1.
            } else if i % 2 == 1 {
                4.
            } else {
                2.
            };
            weight * r * d.z.hypot(d.x * theta.cos() + d.y * theta.sin())
        })
        .sum::<f64>()
        * h
        / 3.;
    near(
        mass.area,
        2. * slice_area + r * (d.z.hypot(d.x) + d.z.hypot(d.y)) + round,
    );
}

fn exact_records(original: &BrepBodyV2, after: &BrepBodyV2, shifts: [Vec3; 2], extending: bool) {
    validate::validate(after, TOL).unwrap();
    assert!(matches!(after.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
    assert_eq!(after.schema, original.schema);
    assert_eq!(after.placement, original.placement);
    assert_eq!(after.shells, original.shells);
    assert_eq!(after.loops, original.loops);
    assert_eq!(
        after.vertices.len() + after.faces.len() - after.edges.len(),
        2
    );
    assert_eq!(
        (after.vertices.len(), after.edges.len(), after.faces.len()),
        (6, 9, 5)
    );
    let cap = |s: &str| usize::from(s == "top");
    let level = |s: &str| usize::from(s.ends_with(":1"));
    for (a, z) in original.vertices.iter().zip(&after.vertices) {
        assert_eq!(a.id, z.id);
        assert!(z.position.distance(a.position + shifts[level(&a.id.0)]) <= TOL);
    }
    for (a, z) in original.edges.iter().zip(&after.edges) {
        assert_eq!(
            (&a.id, &a.start, &a.end, a.domain),
            (&z.id, &z.start, &z.end, z.domain)
        );
        match (&a.curve, &z.curve) {
            (
                Curve3D::Arc {
                    frame,
                    radius,
                    angles,
                },
                Curve3D::Arc {
                    frame: f,
                    radius: r,
                    angles: t,
                },
            ) => {
                assert_eq!(
                    (frame.x_axis, frame.y_axis, frame.normal, radius, angles),
                    (f.x_axis, f.y_axis, f.normal, r, t)
                );
                assert!(f.origin.distance(frame.origin + shifts[level(&a.start.0)]) <= TOL);
            }
            (Curve3D::Line { start, end }, Curve3D::Line { start: s, end: e }) => {
                assert!(s.distance(*start + shifts[level(&a.start.0)]) <= TOL);
                assert!(e.distance(*end + shifts[level(&a.end.0)]) <= TOL);
            }
            _ => panic!("changed the authoritative master carrier"),
        }
    }
    for (a, z) in original.faces.iter().zip(&after.faces) {
        assert_eq!(
            (&a.id, a.orientation, &a.outer_loop, &a.inner_loops),
            (&z.id, z.orientation, &z.outer_loop, &z.inner_loops)
        );
        if matches!(a.id.0.as_str(), "base" | "top") {
            let Surface3D::Plane { frame } = a.surface else {
                panic!("cap")
            };
            let Surface3D::Plane { frame: moved } = z.surface else {
                panic!("edited cap lost its plane")
            };
            let shift = shifts[cap(&a.id.0)];
            assert_eq!(
                (moved.x_axis, moved.y_axis, moved.normal),
                (frame.x_axis, frame.y_axis, frame.normal)
            );
            assert!(moved.origin.distance(frame.origin + shift) <= TOL);
            if shift == Vec3::zero() {
                assert_eq!(z, a, "stationary cap should keep the original exact record");
            }
            assert_eq!(z.domain, a.domain);
            let ring = original
                .loops
                .iter()
                .find(|l| Some(&l.id) == a.outer_loop.as_ref())
                .unwrap();
            for cid in &ring.coedges {
                let p = original.coedges.iter().find(|c| &c.id == cid).unwrap();
                let q = after.coedges.iter().find(|c| &c.id == cid).unwrap();
                assert_eq!(p, q, "native cap UV record must remain exact");
            }
        } else if extending {
            assert_eq!(z.surface, a.surface, "Extend keeps the actual side support");
        } else if matches!(a.surface, Surface3D::ExtrudedSurface { .. }) {
            assert_eq!(
                z.domain, a.domain,
                "rigid pull and axial scale retain UV chart"
            );
        }
    }
    for (a, z) in original.coedges.iter().zip(&after.coedges) {
        assert_eq!(
            (&a.id, &a.edge, &a.twin, a.orientation),
            (&z.id, &z.edge, &z.twin, z.orientation)
        );
        let twin = after
            .coedges
            .iter()
            .find(|c| Some(&c.id) == z.twin.as_ref())
            .unwrap();
        assert_eq!(twin.twin.as_ref(), Some(&z.id));
        assert_eq!(twin.edge, z.edge);
        assert_ne!(twin.orientation, z.orientation);
    }
    let display = tessellate::tessellate(after, 0.001).unwrap();
    assert!(after
        .faces
        .iter()
        .all(|f| display.triangle_face_ids.contains(&f.id)));
    assert!(after
        .edges
        .iter()
        .all(|e| display.edge_segment_ids.contains(&e.id)));
}

fn audited_edit(session: &mut KernelSessionV2, cmd: C, original: &BrepBodyV2) -> BrepBodyV2 {
    let before = session.export_checkpoint_json().unwrap();
    let rev = session.revision();
    let (cancel, _) = preview(session, cmd.clone());
    session.execute(C::CancelPreview { lease: cancel }).unwrap();
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    let (lease, change) = preview(session, cmd);
    let after = session
        .preview_entity(&lease, &id())
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(session.body(&id()).unwrap(), original);
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    assert_eq!(change.upserted, [id()]);
    assert!(change.removed.is_empty());
    assert!(
        change.topology.split.is_empty()
            && change.topology.created.is_empty()
            && change.topology.deleted.is_empty()
            && change.topology.merged.is_empty()
    );
    let n = 1
        + original.shells.len()
        + original.faces.len()
        + original.loops.len()
        + original.coedges.len()
        + original.edges.len()
        + original.vertices.len();
    assert_eq!(change.topology.preserved.len(), n);
    assert!(change.topology.preserved.iter().all(|p| p.from == p.to));
    let commit = session.execute(C::CommitPreview { lease }).unwrap();
    assert_eq!(commit.revision, rev + 1);
    assert_eq!(commit.output, KernelOutputV2::Edited { change });
    assert_eq!(session.body(&id()).unwrap(), &after);
    let checkpoint = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("curved-cap-cold", &checkpoint).unwrap();
    cold.execute(C::Undo {}).unwrap();
    assert_eq!(cold.body(&id()).unwrap(), original);
    cold.execute(C::Redo {}).unwrap();
    assert_eq!(cold.body(&id()).unwrap(), &after);
    after
}

#[test]
fn nine_native_extend_cases_keep_the_authored_supports_and_opposite_cap() {
    let mut count = 0;
    for (r, d) in [
        (2., Vec3::new(1., 0.5, 2.)),
        (1.75, Vec3::new(0.375, -0.625, 2.5)),
        (2., Vec3::new(0., 0., 2.)),
    ] {
        for (cap, distance) in [("top", 0.75), ("top", -0.5), ("base", 0.375)] {
            let mut session = KernelSessionV2::new("quarter-cap-extend").unwrap();
            let original = stock(&mut session, r, d);
            let after = audited_edit(&mut session, extend(cap, distance), &original);
            let shifts = if cap == "top" {
                [Vec3::zero(), d * (distance / d.z)]
            } else {
                [d * (-distance / d.z), Vec3::zero()]
            };
            exact_records(&original, &after, shifts, true);
            independent_mass(&after, r, shifts[0], d + shifts[1] - shifts[0]);
            count += 1;
        }
    }
    println!("kernel_blind_curved_cap category=extend valid={count} accepted={count} refusal=0 panic=0 wrong=0");
    assert_eq!(count, 9);
}

#[test]
fn ordinary_push_pull_and_three_axial_scale_routes_move_only_in_normal_direction() {
    let d = Vec3::new(1., 0.5, 2.);
    let zero = Vec3::zero();
    let actions = [
        (
            C::PushPull {
                target: target("top"),
                signed_distance: 0.75,
            },
            0.75,
        ),
        (
            C::Scale1dReference {
                body: body_id(),
                local_pivot: zero,
                axis: KernelTransformAxisV2::Z,
                reference_length: 2.,
                target_length: 3.,
            },
            1.,
        ),
        (
            C::Scale1d {
                body: body_id(),
                local_pivot: zero,
                axis: KernelTransformAxisV2::Z,
                factor: 1.5,
            },
            1.,
        ),
        (
            C::TransformBatch {
                targets: vec![BatchTargetV2::Entity { id: id() }],
                transform: BatchTransformV2::ScaleAxis {
                    world_pivot: zero,
                    world_axis: Vec3::unit_z(),
                    factor: 1.5,
                },
            },
            1.,
        ),
    ];
    for (cmd, distance) in actions {
        let mut session = KernelSessionV2::new("quarter-cap-normal").unwrap();
        let original = stock(&mut session, 2., d);
        let z = Vec3::new(0., 0., distance);
        let after = audited_edit(&mut session, cmd, &original);
        exact_records(&original, &after, [zero, z], false);
        independent_mass(&after, 2., zero, d + z);
    }
    println!("kernel_blind_curved_cap category=rigid_and_axial_scale valid=4 accepted=4 refusal=0 panic=0 wrong=0");
}

#[test]
fn retimed_source_remains_exact_through_later_scale_boolean_and_atomic_collapse() {
    let mut session = KernelSessionV2::new("quarter-cap-chain").unwrap();
    let d = Vec3::new(0.37, -0.61, 2.47);
    let r = 1.87;
    let before = stock(&mut session, r, d);
    let lower = d * (-0.273 / d.z);
    let first = audited_edit(&mut session, extend("base", 0.273), &before);
    exact_records(&before, &first, [lower, Vec3::zero()], true);
    independent_mass(&first, r, lower, d - lower);

    let further = (d - lower) * (0.319 / (d.z - lower.z));
    let second = audited_edit(&mut session, extend("top", 0.319), &first);
    exact_records(&first, &second, [Vec3::zero(), further], true);
    let pre_scale_d = d + further - lower;
    independent_mass(&second, r, lower, pre_scale_d);
    let pivot = Vec3::new(0.7, 0.2, 0.31);
    let factor = 0.73;
    let scale_z = |g: f64| Vec3::new(0., 0., (g - pivot.z) * (factor - 1.));
    let shifts = [scale_z(lower.z), scale_z(d.z + further.z)];
    let scaled = audited_edit(
        &mut session,
        C::Scale1d {
            body: body_id(),
            local_pivot: pivot,
            axis: KernelTransformAxisV2::Z,
            factor,
        },
        &second,
    );
    exact_records(&second, &scaled, shifts, false);
    let final_d = pre_scale_d + shifts[1] - shifts[0];
    independent_mass(&scaled, r, lower + shifts[0], final_d);

    let checkpoint = session.export_checkpoint_json().unwrap();
    let rev = session.revision();
    assert!(session
        .execute(C::Preview {
            owner: "reject-collapsed-stock".into(),
            base_revision: rev,
            edit: Box::new(extend("top", -final_d.z)),
        })
        .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);

    // A downstream exact Boolean with a genuinely disjoint cylinder may
    // not discard or re-approximate the continued source (no overlap claim).
    let other = BodyId("far-cutter".into());
    session
        .execute(C::Cylinder {
            id: other.clone(),
            radius: 0.8,
            height: 1.1,
            placement: RigidPlacement::try_from(Plane {
                origin: Vec3::new(30., 0., 0.),
                ..Plane::xy()
            })
            .unwrap(),
        })
        .unwrap();
    let far_entity = EntityIdV2::from(&other);
    let far = session.body(&far_entity).unwrap().clone();
    let disjoint = session.export_checkpoint_json().unwrap();
    let revision = session.revision();
    session
        .execute(C::Boolean {
            operation: BooleanOpV2::Difference,
            left: body_id(),
            right: other,
        })
        .unwrap();
    assert_eq!(session.revision(), revision);
    assert_eq!(session.export_checkpoint_json().unwrap(), disjoint);
    assert_eq!(session.body(&far_entity).unwrap(), &far);
    assert_eq!(session.body(&id()).unwrap(), &scaled);
    independent_mass(session.body(&id()).unwrap(), r, lower + shifts[0], final_d);

    // At z=1 the cap stock contains an open neighborhood of the shifted
    // quarter disk's diagonal interior; this cylinder overlaps it in volume.
    let overlap = BodyId("overlapping-cutter".into());
    session.execute(C::Cylinder {
        id: overlap.clone(),
        radius: 0.31,
        height: 1.,
        placement: RigidPlacement::try_from(Plane {
            origin: Vec3::new(0.71, 0.42, 0.5),
            ..Plane::xy()
        }).unwrap(),
    }).unwrap();
    let before_overlap = session.export_checkpoint_json().unwrap();
    match session.execute(C::Boolean {
        operation: BooleanOpV2::Difference,
        left: body_id(),
        right: overlap,
    }) {
        Err(_) => assert_eq!(session.export_checkpoint_json().unwrap(), before_overlap),
        Ok(_) => assert_ne!(session.body(&id()).unwrap(), &scaled),
    }
}

fn uuid(n: u64) -> DocumentIdV2 {
    DocumentIdV2(format!("a129503a-44af-4f59-a724-{n:012x}"))
}

#[test]
fn named_layer_explicit_face_paint_survives_native_extend_and_cold_replay() {
    let mut source = KernelSessionV2::new("source-profile").unwrap();
    let direction = Vec3::new(1., 0.5, 2.);
    let body = stock(&mut source, 2., direction);
    assert_eq!(body.faces[0].orientation, Orientation::Reversed);
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: uuid(1),
            name: "Exterior envelope".into(),
            parent: None,
            material: None,
            color: [30, 110, 140, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![DocumentMaterialV2 {
            id: uuid(3),
            name: "Face finish".into(),
            ambient: [0; 4],
            diffuse: [149, 73, 41, 0],
            emission: [0; 4],
            specular: [0; 4],
            reflection: [0; 4],
            transparent: [0; 4],
            ior: 1.5,
            reflectivity: 0.,
            shine: 0.,
            transparency: 0.,
            shareable: true,
            disable_lighting: false,
            fresnel: false,
            reflection_glossiness: 0.,
            refraction_glossiness: 0.,
            fresnel_ior: 1.5,
            plugin_id: None,
            render_material_id: None,
            use_texture_alpha: false,
            face_bindings: vec![(uuid(10), "top".into()), (uuid(10), "side:0:0".into())],
        }],
        groups: vec![],
        definitions: vec![],
        instances: vec![],
        objects: vec![DocumentObjectV2 {
            id: uuid(10),
            name: "Swept envelope".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uuid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id() },
        }],
    };
    let mut session = KernelSessionV2::new("painted-curved-cap").unwrap();
    session
        .import_document_atomic_at(0, graph, vec![KernelEntityV2::Body { body: body.clone() }])
        .unwrap();
    let initial_graph = session.document_graph().unwrap().clone();
    let (lease, _) = preview(&mut session, extend("top", 0.75));
    assert_eq!(
        session.preview_document_graph(&lease).unwrap(),
        Some(&initial_graph)
    );
    session.execute(C::CancelPreview { lease }).unwrap();
    let after = audited_edit(&mut session, extend("top", 0.75), &body);
    assert_eq!(session.document_graph(), Some(&initial_graph));
    independent_mass(&after, 2., Vec3::zero(), direction * 1.375);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "painted-curved-cold",
        &session.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    for command in [C::Undo {}, C::Redo {}] {
        cold.execute(command).unwrap();
        assert_eq!(cold.document_graph(), Some(&initial_graph));
    }
}

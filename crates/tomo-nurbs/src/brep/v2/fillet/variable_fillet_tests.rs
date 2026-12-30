use super::*;
use crate::brep::v2::{
    primitives::create_box,
    step_io::{read_step, write_step, StepSchema},
};
use tomo_geom::Plane;
const T: f64 = 1e-9;
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn fixture() -> (BrepBodyV2, EdgeId) {
    let b = create_box(
        BodyId("host".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap();
    let id=b.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if (start.x,start.y,end.x,end.y)==(0.,0.,0.,0.))).unwrap().id.clone();
    (b, id)
}
fn law(a: f64, b: f64) -> SectionRadiusLawV2 {
    SectionRadiusLawV2 {
        start_radius: a,
        end_radius: b,
    }
}
#[test]
fn wave_b_variable_fillet_open_skin_has_three_real_varying_normal_sections_and_exact_step() {
    let (b, e) = fixture();
    let old = b.clone();
    let out = variable_section_fillet_skin(&b, &e, law(0.5, 1.), BodyId("skin".into()), T).unwrap();
    assert_eq!(b, old);
    assert_eq!(
        out.source_edge,
        TopologyRef {
            body: b.id.clone(),
            entity: TopologyId::Edge(e.clone())
        }
    );
    assert_eq!(out.skin.shells[0].kind, ShellKind::Open);
    assert_eq!(
        (
            out.skin.faces.len(),
            out.skin.edges.len(),
            out.skin.coedges.len()
        ),
        (1, 4, 4)
    );
    assert!(out.skin.coedges.iter().all(|c| c.twin.is_none()));
    let Surface3D::NurbsSurface { surface } = &out.skin.faces[0].surface else {
        panic!("not an exact rational skin")
    };
    assert_eq!((surface.degree_u, surface.degree_v), (2, 1));
    assert_eq!(
        surface
            .control_points
            .iter()
            .map(|c| c.weight)
            .collect::<Vec<_>>(),
        [1., 1., 1., 1., 2., 2.]
    );
    let Curve3D::Line { start, end } = b.edges.iter().find(|ed| ed.id == e).unwrap().curve else {
        panic!("fixture")
    };
    let x = normal(b.faces.iter().find(|f| f.id == out.supports[0].0).unwrap()).unwrap();
    let y = normal(b.faces.iter().find(|f| f.id == out.supports[1].0).unwrap()).unwrap();
    for (v, r) in [(0., 0.5), (0.5, 0.75), (1., 1.)] {
        let station = start + (end - start) * v;
        let expected_center = station - (x + y) * r;
        let q = surface.evaluate(0.5, v);
        let oracle = expected_center + x * (r * 0.6) + y * (r * 0.8);
        assert!(q.distance(oracle) < 1e-14, "unexpected section point {q:?}");
        assert!((q.distance(expected_center) - r).abs() < 1e-14);
        for (u, n, (fid, eid)) in [(0., x, &out.supports[0]), (1., y, &out.supports[1])] {
            let loc = surface.evaluate(u, v);
            let face = b.faces.iter().find(|f| f.id == *fid).unwrap();
            assert_eq!(support_cmp(face, loc, 1e-14).unwrap(), Ordering::Less);
            assert_eq!(support_cmp(face, loc, -1e-14).unwrap(), Ordering::Greater);
            let (_, du, dv) = surface.derivatives(u, v);
            assert!(du.dot(n).abs() < 1e-14 && dv.dot(n).abs() < 1e-14);
            assert!(out
                .skin
                .edges
                .iter()
                .any(|e| e.id == *eid && matches!(e.curve, Curve3D::Line { .. })));
        }
    }
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&out.skin, schema).unwrap();
        assert!(
            s.contains("B_SPLINE_SURFACE_WITH_KNOTS") && s.contains("RATIONAL_B_SPLINE_SURFACE")
        );
        assert!(!s.contains("MANIFOLD_SOLID_BREP") && !s.contains("TRIANGULATED_FACE_SET"));
        assert_eq!(read_step(&s).unwrap(), out.skin);
    }
}
#[test]
fn wave_b_variable_fillet_refuses_inadequate_or_colliding_radii_without_edit() {
    let (b, e) = fixture();
    let old = b.clone();
    for radii in [
        law(0., 0.5),
        law(0.5, 0.5),
        law(0.5, 4.),
        law(0.5, f64::INFINITY),
    ] {
        assert!(variable_section_fillet_skin(&b, &e, radii, BodyId("skin".into()), T).is_err());
        assert_eq!(b, old);
    }
    assert!(variable_section_fillet_skin(&b, &e, law(0.5, 0.75), b.id.clone(), T).is_err());
}
fn support(id: &str, n: Vec3) -> SphericalSupportV2 {
    SphericalSupportV2 {
        face: FaceId(id.into()),
        point: Vec3::zero(),
        outward: n,
    }
}
#[test]
fn wave_b_variable_fillet_spherical_certifies_real_trihedral_and_four_plane_contacts() {
    let tri = [
        support("x", Vec3::unit_x()),
        support("y", Vec3::unit_y()),
        support("z", Vec3::unit_z()),
    ];
    let c = certify_spherical_corner(Vec3::zero(), &tri, p(-2., -2., -2.), 2., T).unwrap();
    assert_eq!(
        c.contacts,
        vec![
            (FaceId("x".into()), p(0., -2., -2.)),
            (FaceId("y".into()), p(-2., 0., -2.)),
            (FaceId("z".into()), p(-2., -2., 0.))
        ]
    );
    let square = [
        support("right", p(3., 0., 4.)),
        support("left", p(-3., 0., 4.)),
        support("back", p(0., 3., 4.)),
        support("front", p(0., -3., 4.)),
    ];
    let c = certify_spherical_corner(Vec3::zero(), &square, p(0., 0., -6.25), 5., T).unwrap();
    assert_eq!(
        c.contacts.iter().map(|(_, q)| *q).collect::<Vec<_>>(),
        [
            p(3., 0., -2.25),
            p(-3., 0., -2.25),
            p(0., 3., -2.25),
            p(0., -3., -2.25)
        ]
    );
    for (row, s) in c.contacts.iter().zip(&square) {
        assert_eq!(row.0, s.face);
        assert_eq!(row.1.distance(c.center), c.radius);
        assert_eq!(row.1.dot(s.outward), 0.);
        assert!(square
            .iter()
            .filter(|peer| peer.face != s.face)
            .all(|peer| row.1.dot(peer.outward) < 0.));
    }
}
#[test]
fn wave_b_variable_fillet_spherical_refuses_false_angles_shared_vertices_and_inadequate_radii() {
    let mut tri = [
        support("x", Vec3::unit_x()),
        support("y", Vec3::unit_y()),
        support("z", Vec3::unit_z()),
    ];
    assert!(certify_spherical_corner(Vec3::zero(), &tri, p(-2., -2., -2.), 1.75, T).is_err());
    assert!(certify_spherical_corner(Vec3::zero(), &tri, p(-T, -T, -T), T, T).is_err());
    tri[2].outward = p(1., 1., 0.);
    assert!(certify_spherical_corner(Vec3::zero(), &tri, p(-2., -2., -2.), 2., T).is_err());
    tri[2].outward = Vec3::unit_z();
    tri[2].point = p(0., 0., 0.125);
    assert!(certify_spherical_corner(Vec3::zero(), &tri, p(-2., -2., -2.), 2., T).is_err());
}

#[test]
fn wave_b_variable_fillet_closed_real_skin_twin_cap_and_persistent_ancestry() {
    let (host, e) = fixture();
    let edited =
        variable_section_fillet_edge(&host, &e, law(0.5, 1.), FaceId("variable".into()), T)
            .unwrap();
    let b = &edited.body;
    validate::validate(b, T).unwrap();
    assert_eq!(b.id, host.id);
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        (b.faces.len(), b.edges.len(), b.vertices.len()),
        (7, 15, 10)
    );
    let f = b.faces.iter().find(|f| f.id.0 == "variable").unwrap();
    let net = section_net(f).unwrap();
    let ids = face_ids(b, f).unwrap();
    let owners = incidence(b, f, &ids, &net).unwrap();
    assert_eq!(owners.len(), 4);
    assert_eq!(
        b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
            .count(),
        2
    );
    let qualified = |entity| TopologyRef {
        body: b.id.clone(),
        entity,
    };
    assert!(edited
        .evolution
        .deleted
        .contains(&qualified(TopologyId::Edge(e))));
    assert!(edited
        .evolution
        .created
        .contains(&qualified(TopologyId::Face(FaceId("variable".into())))));
    assert!(host.faces.iter().all(|f| edited
        .evolution
        .preserved
        .iter()
        .any(|p| p.from == qualified(TopologyId::Face(f.id.clone())) && p.to == p.from)));
    let proxy = surrogate(b, f, &ids, &net, T).unwrap();
    let proxy_volume = crate::brep::v2::measure::measure(&proxy).unwrap().volume;
    let integral = 2. * (0.5 * 0.5 + 0.5 * 1. + 1. * 1.) / 3.;
    assert!((proxy_volume - (24. - integral * 0.5)).abs() < T);
    for (role, _, cid) in &owners {
        if *role != 0 && *role != 2 {
            continue;
        }
        let mut corrupt = b.clone();
        let c = corrupt.coedges.iter_mut().find(|c| c.id == *cid).unwrap();
        let PCurve2D::NurbsCurve { control_points, .. } = &mut c.pcurve else {
            panic!("expected exact circle trim on cap");
        };
        control_points[1].weight += 0.25;
        assert!(validate::validate(&corrupt, T).is_err());
    }
    let mut s = crate::brep::v2::session::KernelSessionV2::new("variable-cold").unwrap();
    s.import_bodies_atomic_at(0, vec![b.clone()]).unwrap();
    let save = s.export_checkpoint_json().unwrap();
    let cold =
        crate::brep::v2::session::KernelSessionV2::import_checkpoint_json("reopen", &save).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), save);
}

#[test]
fn wave_b_variable_fillet_closed_step_exchange_analytic_surface() {
    let (host, e) = fixture();
    let edited =
        variable_section_fillet_edge(&host, &e, law(0.5, 1.), FaceId("variable".into()), T)
            .unwrap();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&edited.body, schema).unwrap();
        assert!(s.contains("MANIFOLD_SOLID_BREP") && s.contains("RATIONAL_B_SPLINE_SURFACE"));
        assert!(!s.contains("TRIANGULATED_FACE_SET"));
        assert_eq!(read_step(&s).unwrap(), edited.body);
    }
}

#[test]
fn wave_b_variable_fillet_closed_display_is_seam_watertight_with_true_face_ids() {
    let (host, e) = fixture();
    let edited =
        variable_section_fillet_edge(&host, &e, law(0.5, 1.), FaceId("variable".into()), T)
            .unwrap();
    let b = &edited.body;
    let view = crate::brep::v2::tessellate::tessellate(b, 0.002).unwrap();
    assert_eq!(view.placement, b.placement);
    assert_eq!(view.triangle_face_ids.len(), view.mesh.indices.len() / 3);
    assert!(b
        .faces
        .iter()
        .all(|f| view.triangle_face_ids.contains(&f.id)));
    assert_eq!(view.edge_segment_ids.len() * 2, view.mesh.edges.len());
    assert!(b
        .edges
        .iter()
        .all(|e| view.edge_segment_ids.contains(&e.id)));
    assert!(view.mesh.indices.len() / 3 > 64);
    let packed =
        |i: u32| view.mesh.positions[i as usize].map(|f| if f == 0. { 0 } else { f.to_bits() });
    let mut uses = std::collections::BTreeMap::new();
    for q in view.mesh.indices.chunks_exact(3) {
        for (i, j) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
            let (a, z) = (packed(i), packed(j));
            assert_ne!(a, z);
            let key = (a.min(z), a.max(z));
            uses.entry(key).or_insert_with(Vec::new).push(a < z);
        }
    }
    assert!(uses.values().all(|p| p.len() == 2 && p[0] != p[1]));
    assert!(crate::brep::v2::tessellate::tessellate(b, 1e-14).is_err());
}

#[test]
fn wave_b_variable_fillet_closed_volume_centroid_matches_independent_removed_slice_integral() {
    let (host, e) = fixture();
    assert!(certified_section_moments(&host, T).is_none());
    for (a, b) in [(0.5, 1.), (1., 0.5)] {
        let solid =
            variable_section_fillet_edge(&host, &e, law(a, b), FaceId("variable".into()), T)
                .unwrap()
                .body;
        let mass = crate::brep::v2::measure::volume_centroid(&solid, T).unwrap();
        // Independent computation starts from the *uncut* box and subtracts
        // square minus quarter disk, rather than restoring the chord lens.
        let d = b - a;
        let remove = 2. * (1. - std::f64::consts::FRAC_PI_4) * (a * a + a * d + d * d / 3.);
        let moment_xy = 2.
            * (5. / 6. - std::f64::consts::FRAC_PI_4)
            * (a * a * a + 1.5 * a * a * d + a * d * d + d * d * d / 4.);
        let moment_z =
            4. * (1. - std::f64::consts::FRAC_PI_4) * (a * a / 2. + 2. * a * d / 3. + d * d / 4.);
        let volume = 24. - remove;
        let expected = p(
            (48. - moment_xy) / volume,
            (36. - moment_xy) / volume,
            (24. - moment_z) / volume,
        );
        assert!((mass.volume - volume).abs() < 1e-12);
        assert!(
            mass.centroid.distance(expected) < 1e-12,
            "expected {expected:?}, got {:?}",
            mass.centroid
        );
        if a < b {
            let mut world = solid.clone();
            world.placement = RigidPlacement::try_from(Plane {
                origin: p(10., -3., 4.),
                x_axis: Vec3::unit_y(),
                y_axis: -Vec3::unit_x(),
                normal: Vec3::unit_z(),
            })
            .unwrap();
            let m = crate::brep::v2::measure::volume_centroid(&world, T).unwrap();
            assert_eq!(m.volume, mass.volume);
            assert!(
                m.centroid
                    .distance(p(10. - expected.y, -3. + expected.x, 4. + expected.z))
                    < 1e-12
            );
        }
    }
}

#[test]
fn wave_b_variable_fillet_descending_step_preserves_world_placement_and_drawn_seams() {
    use crate::brep::v2::tessellate::tessellate;
    use std::collections::{BTreeMap, BTreeSet};

    let (mut stock, edge) = fixture();
    let world = RigidPlacement::try_from(Plane {
        origin: p(10., -3., 4.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    stock.placement = world;
    let body =
        variable_section_fillet_edge(&stock, &edge, law(1., 0.5), FaceId("descending".into()), T)
            .unwrap()
            .body;
    assert_eq!(body.placement, world);
    let mut local = body.clone();
    local.placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let view = tessellate(&body, 0.002).unwrap();
    let local_view = tessellate(&local, 0.002).unwrap();
    assert_eq!(view.placement, world);
    assert_eq!(view.mesh.positions, local_view.mesh.positions);
    assert_eq!(view.mesh.edges, local_view.mesh.edges);
    assert_eq!(view.triangle_face_ids, local_view.triangle_face_ids);
    assert_eq!(view.edge_segment_ids, local_view.edge_segment_ids);

    let pack = |point: [f32; 3]| point.map(|x| if x == 0. { 0 } else { x.to_bits() });
    let segment = |p: [f32; 3], q: [f32; 3]| {
        let (p, q) = (pack(p), pack(q));
        assert_ne!(p, q);
        (p.min(q), p.max(q))
    };
    let mut two_owners = BTreeMap::new();
    for (tri, face) in view
        .mesh
        .indices
        .chunks_exact(3)
        .zip(&view.triangle_face_ids)
    {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            two_owners
                .entry(segment(
                    view.mesh.positions[a as usize],
                    view.mesh.positions[b as usize],
                ))
                .or_insert_with(Vec::new)
                .push(face);
        }
    }
    two_owners.retain(|_, owners| {
        assert_eq!(owners.len(), 2);
        owners[0] != owners[1]
    });

    let mut curved_segments = BTreeMap::new();
    for (ends, edge_id) in view.mesh.edges.chunks_exact(2).zip(&view.edge_segment_ids) {
        let drawn_pair = segment(ends[0], ends[1]);
        let owners = two_owners
            .remove(&drawn_pair)
            .expect("stroke equals a drawn face seam");
        let expected = body
            .faces
            .iter()
            .filter(|f| owns(&body, f, edge_id))
            .map(|f| &f.id)
            .collect::<BTreeSet<_>>();
        assert_eq!(owners.into_iter().collect::<BTreeSet<_>>(), expected);
        if body
            .edges
            .iter()
            .any(|e| &e.id == edge_id && matches!(e.curve, Curve3D::NurbsCurve { .. }))
        {
            *curved_segments.entry(edge_id).or_insert(0) += 1;
        }
    }
    assert!(two_owners.is_empty(), "undrawn or synthetic face seam");
    assert_eq!(curved_segments.len(), 2);
    assert!(curved_segments.values().all(|count| *count > 1));

    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&body, schema).unwrap();
        assert_eq!(step.matches("MANIFOLD_SOLID_BREP").count(), 1);
        assert_eq!(step.matches("RATIONAL_B_SPLINE_SURFACE").count(), 1);
        assert!(!step.contains("FACETED_BREP"));
        assert!(!step.contains("TRIANGULATED_FACE_SET"));
        let reopened = read_step(&step).unwrap();
        assert_eq!(reopened, body);
        let moments = crate::brep::v2::measure::volume_centroid(&reopened, T).unwrap();
        let expected_world = p(
            10. + 1.0022590017807016,
            -3. + 2.019191809475518,
            4. + 1.5139208053205477,
        );
        assert!((moments.volume - 23.749631190630357).abs() < 1e-12);
        assert!(moments.centroid.distance(expected_world) < 1e-12);
    }
}

#[test]
fn wave_b_variable_fillet_one_ulp_ramp_refuses_without_changing_stock() {
    let (stock, edge) = fixture();
    let before = stock.clone();
    let near = f64::from_bits(1.0f64.to_bits() + 1);
    assert_eq!(near - 1., f64::EPSILON);
    for (a, b) in [(1., near), (near, 1.)] {
        let wanted = "endpoint radii do not define a distinguishable variable law";
        let open = variable_section_fillet_skin(&stock, &edge, law(a, b), BodyId("open".into()), T);
        assert!(
            matches!(open, Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason == wanted)
        );
        let closed =
            variable_section_fillet_edge(&stock, &edge, law(a, b), FaceId("rounded".into()), T);
        assert!(
            matches!(closed, Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason == wanted)
        );
    }
    assert_eq!(stock, before);
}

#[test]
fn variable_fillet_clearance_predicate_keeps_the_sign_of_the_rounded_tie() {
    // An exact sum on either side of a threshold can round to the same
    // coefficient; comparison must neither move nor erase the threshold.
    let quarter_ulp = f64::EPSILON / 4.;
    assert_eq!(1. + quarter_ulp, 1.);
    assert_eq!(1. - quarter_ulp, 1.);
    assert_eq!(sum_cmp(1., quarter_ulp, 1.), Ordering::Greater);
    assert_eq!(sum_cmp(1., -quarter_ulp, 1.), Ordering::Less);
    assert_eq!(sum_cmp(1., 0., 1.), Ordering::Equal);
}

#[test]
fn variable_fillet_actual_decimal_contacts_preview_exact_and_cold_redo() {
    use crate::brep::v2::{
        command::{EdgeTargetV2, EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        measure,
        session::KernelSessionV2,
        tessellate::tessellate,
    };
    for ([w, d, h], [r0, r1]) in [
        (
            [3.4255234980562337, 2.353540017330624, 4.879609802699156],
            [2.35223237862075, 0.37],
        ),
        (
            [2.293753673307942, 1.805647122034617, 3.049347405858399],
            [0.25, 1.8053736693111904],
        ),
    ] {
        let mut session = KernelSessionV2::new("variable-decimal-preview").unwrap();
        let posed = RigidPlacement::try_from(Plane {
            origin: p(0.44116375345707226, -0.6266809307893482, 1.4085546842631276),
            x_axis: p(0.6207196309103092, 0.7525711005129955, -0.21987241408423291),
            y_axis: p(-0.7714495218304283, 0.6362905274067843, 0.),
            normal: p(0.13990273431985942, 0.1696204687089834, 0.9755286369578147),
        })
        .unwrap();
        let stock = create_box(BodyId("member".into()), posed, w, d, h).unwrap();
        let id = EntityIdV2::from(&stock.id);
        let edge = stock
            .edges
            .iter()
            .find(|e| {
                matches!(e.curve, Curve3D::Line { start, end }
                    if (start.x, start.y, end.x, end.y) == (0., 0., 0., 0.))
            })
            .unwrap();
        session
            .import_bodies_atomic_at(0, vec![stock.clone()])
            .unwrap();
        let revision = session.revision();
        let before = session.export_checkpoint_json().unwrap();
        let preview = |r1| Cmd::Preview {
            owner: "variable-radius".into(),
            base_revision: revision,
            edit: Box::new(Cmd::VariableFilletEdge {
                target: EdgeTargetV2 {
                    body: stock.id.clone(),
                    edge: edge.id.clone(),
                },
                start_radius: r0,
                end_radius: r1,
                new_face: FaceId("variable".into()),
            }),
        };
        for collision in [w.min(d), w.min(d) + 1e-5] {
            assert!(session.execute(preview(collision)).is_err());
            assert_eq!(session.export_checkpoint_json().unwrap(), before);
        }
        let KernelOutputV2::Preview { lease, .. } = session.execute(preview(r1)).unwrap().output
        else {
            panic!("expected exact variable-radius preview");
        };
        let edited = session
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        let face = edited
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .unwrap();
        let net = section_net(face).unwrap();
        assert_eq!(net.sharp[0] - net.y * r0, net.corners[0]);
        assert_eq!(net.sharp[0] - net.x * r0, net.corners[1]);
        assert_eq!(net.sharp[1] - net.x * r1, net.corners[2]);
        assert_eq!(net.sharp[1] - net.y * r1, net.corners[3]);
        let area_removed = (1. - std::f64::consts::FRAC_PI_4) * (r0 * r0 + r0 * r1 + r1 * r1) / 3.;
        let mass = measure::volume_centroid(&edited, T).unwrap();
        assert!((mass.volume - h * (w * d - area_removed)).abs() < 1e-10);
        let view = tessellate(&edited, 0.001).unwrap();
        assert!(view.triangle_face_ids.contains(&face.id));
        assert!(edited
            .edges
            .iter()
            .all(|e| view.edge_segment_ids.contains(&e.id)));
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        session.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(session.revision(), revision + 1);
        assert_eq!(session.body(&id).unwrap(), &edited);
        let checkpoint = session.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("variable-decimal-cold", &checkpoint).unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &stock);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &edited);
    }
}

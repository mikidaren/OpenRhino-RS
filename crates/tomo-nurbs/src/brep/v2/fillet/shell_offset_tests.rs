use super::*;
use crate::brep::v2::{
    measure::measure,
    primitives::{create_box, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
use tomo_geom::Plane;
const T: f64 = 1e-9;
fn p() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn rect() -> BrepBodyV2 {
    create_box(BodyId("host".into()), p(), 6., 4., 2.).unwrap()
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} vs {b}")
}
fn prism(xy: &[[f64; 2]]) -> BrepBodyV2 {
    let outer = xy
        .iter()
        .zip(xy.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    create_extrude_profile(
        BodyId("oblique".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        T,
    )
    .unwrap()
}
#[test]
fn miter_is_normal_distance_not_scaling() {
    let a = rect();
    let d = 0.25;
    for h in [d, -d] {
        let r = offset_solid(&a, h, T).unwrap();
        let m = measure(&r.body).unwrap();
        close(m.volume, (6. + 2. * h) * (4. + 2. * h) * (2. + 2. * h));
        close(m.centroid.x, 3.);
        close(m.centroid.y, 2.);
        close(m.centroid.z, 1.);
        assert_eq!(r.evolution, same_ids(&a));
        assert_eq!(r.body.placement, a.placement);
    }
    let a = prism(&[[0., 0.], [3., 0.], [0., 4.]]);
    // Right triangle with inradius one: reducing every support by a quarter
    // scales the two-dimensional section by 3/4; extrusion depth loses 1/2.
    let q = offset_solid(&a, -d, T).unwrap();
    close(measure(&q.body).unwrap().volume, 6. * 0.75 * 0.75 * 3.5);
}
#[test]
fn void_owns_new_ids_and_roundtrips_real_step() {
    let a = rect();
    let id = ShellId("wall-cavity-1".into());
    let old = serde_json::to_vec(&a).unwrap();
    let s = shell_solid(&a, id.clone(), 0.25, T).unwrap();
    assert_eq!(s.body.shells[0], a.shells[0]);
    assert_eq!(s.body.shells[1].id, id);
    assert_eq!(s.body.shells[1].kind, ShellKind::Void);
    assert_eq!(s.evolution.preserved, same_ids(&a).preserved);
    assert_eq!(s.evolution.created.len() + 1, s.evolution.preserved.len());
    assert_eq!(old, serde_json::to_vec(&a).unwrap());
    close(measure(&s.body).unwrap().volume, 48. - 5.5 * 3.5 * 1.5);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&s.body, schema).unwrap();
        assert!(step.contains("BREP_WITH_VOIDS"));
        assert_eq!(s.body, read_step(&step).unwrap());
    }
    let s2 = shell_solid(&a, ShellId("wall-cavity-2".into()), 0.125, T).unwrap();
    let ids: BTreeSet<_> = s
        .evolution
        .created
        .iter()
        .map(|r| r.entity.clone())
        .collect();
    assert!(s2
        .evolution
        .created
        .iter()
        .all(|r| !ids.contains(&r.entity)));
}
#[test]
fn collapse_and_invalid_requests_do_not_return_an_edit() {
    let a = rect();
    for h in [-1., -1.5, -3., 0., f64::NAN] {
        assert!(offset_solid(&a, h, T).is_err(), "{h}");
    }
    for id in [
        a.shells[0].id.clone(),
        ShellId(a.id.0.clone()),
        ShellId(" ".into()),
    ] {
        assert!(shell_solid(&a, id, 0.2, T).is_err())
    }
    let x = prism(&[[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 3.], [0., 3.]]);
    assert!(offset_solid(&x, -0.5, T).is_err());
}

#[test]
fn cylinder_offset_moves_the_analytic_wall_and_both_caps_without_retiring_ids() {
    let c = create_cylinder(BodyId("round".into()), p(), 2., 3.).unwrap();
    let before = c.clone();
    let edit = offset_solid(&c, 0.1, T).unwrap();
    let b = &edit.body;
    crate::brep::v2::validate::validate(b, T).unwrap();
    assert_eq!(edit.evolution, same_ids(&c));
    assert_eq!(b.id, c.id);
    assert_eq!(b.placement, c.placement);
    assert_eq!(b.shells, c.shells);
    assert_eq!(b.loops, c.loops);
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (2, 3, 3));
    let (radius, bottom, top) = (2.1, -0.1, 3.1);
    assert_eq!(b.faces[0].id, c.faces[0].id);
    assert_eq!(b.faces[0].surface, Surface3D::Cylinder { frame: Plane::xy(), radius });
    assert_eq!(b.faces[0].domain.u, c.faces[0].domain.u);
    assert_eq!(b.faces[0].domain.v, ParameterRange { min: bottom, max: top });
    for (i, z) in [bottom, top].into_iter().enumerate() {
        let frame = Plane { origin: Vec3::new(0., 0., z), ..Plane::xy() };
        assert_eq!(b.faces[i + 1].id, c.faces[i + 1].id);
        assert_eq!(b.faces[i + 1].surface, Surface3D::Plane { frame });
        assert_eq!(b.edges[i].id, c.edges[i].id);
        assert_eq!(b.edges[i].curve, Curve3D::Circle { frame, radius });
        assert_eq!(b.vertices[i].id, c.vertices[i].id);
        assert_eq!(b.vertices[i].position, Vec3::new(radius, 0., z));
    }
    assert_eq!(b.edges[2].id, c.edges[2].id);
    assert_eq!(b.edges[2].domain, c.edges[2].domain);
    assert_eq!(b.edges[2].curve, Curve3D::Line {
        start: Vec3::new(radius, 0., bottom),
        end: Vec3::new(radius, 0., top),
    });
    let m = measure(b).unwrap();
    let h = top - bottom;
    let pi = std::f64::consts::PI;
    close(m.volume, pi * radius * radius * h);
    close(m.area, 2. * pi * radius * (radius + h));
    close(m.centroid.x, 0.);
    close(m.centroid.y, 0.);
    close(m.centroid.z, 1.5);
    assert!(offset_solid(&c, -1.5, T).is_err());
    assert_eq!(c, before);
}

#[test]
fn placed_shell_retains_placement_boundary_and_local_mass() {
    let mut a = rect();
    let fr = Plane {
        origin: Vec3::new(100_000_000., -8192., 625.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    a.placement = RigidPlacement::try_from(fr).unwrap();
    let outer = a.clone();
    let h = shell_solid(&a, ShellId("reserve".into()), 0.125, T).unwrap();
    assert_eq!(a, outer);
    assert_eq!(h.body.placement, a.placement);
    assert_eq!(h.body.shells[0], a.shells[0]);
    for f in &a.faces {
        assert!(h.body.faces.contains(f));
    }
    let m = measure(&h.body).unwrap();
    close(m.volume, 48. - 5.75 * 3.75 * 1.75);
    assert!((m.centroid - Vec3::new(100_000_001., -8189., 627.)).length() < 1e-7);
}

#[test]
fn insufficient_clearance_and_collapsed_void_leave_source_unchanged() {
    let a = rect();
    let snapshot = serde_json::to_vec(&a).unwrap();
    for thickness in [T, T.next_down(), 1. - T * 0.125, 1., 2., f64::INFINITY] {
        assert!(
            shell_solid(&a, ShellId("refused".into()), thickness, T).is_err(),
            "{thickness}"
        );
    }
    assert_eq!(serde_json::to_vec(&a).unwrap(), snapshot);
}

#[test]
fn sloping_shell_mass_refuses_one_ulp_of_chart_slack() {
    let a = prism(&[[0., 0.], [3., 0.], [0., 4.]]);
    let b = shell_solid(&a, ShellId("oblique-inner".into()), 0.25, T)
        .unwrap()
        .body;
    close(measure(&b).unwrap().volume, 24. - 11.8125);
    for i in 0..b.faces.len() {
        let mut loose = b.clone();
        loose.faces[i].domain.u.max = loose.faces[i].domain.u.max.next_up();
        crate::brep::v2::validate::validate(&loose, T).unwrap();
        assert!(
            matches!(
                measure(&loose),
                Err(BrepV2Error::UnsupportedGeometry {
                    operation: "measure",
                    ..
                })
            ),
            "face {i}"
        );
    }
}

#[test]
fn signed_miter_offsets_l_plan_and_retains_original_topology() {
    let body = prism(&[[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 3.], [0., 3.]]);
    for d in [-0.15, 0.23] {
        let result = offset_solid(&body, d, T).unwrap();
        let expected = (5. + 12. * d + 4. * d * d) * (4. + 2. * d);
        close(measure(&result.body).unwrap().volume, expected);
        assert_eq!(result.evolution, same_ids(&body));
        assert_eq!(result.body.placement, body.placement);
        crate::brep::v2::validate::validate(&result.body, T).unwrap();
    }
}

#[test]
fn positive_and_negative_offset_follow_material_normals_around_a_sealed_void() {
    let body = shell_solid(&rect(), ShellId("inner-offset".into()), 0.25, T)
        .unwrap()
        .body;
    for d in [-0.1, 0.15] {
        let result = offset_solid(&body, d, T).unwrap();
        close(
            measure(&result.body).unwrap().volume,
            (6. + 2. * d) * (4. + 2. * d) * (2. + 2. * d)
                - (5.5 - 2. * d) * (3.5 - 2. * d) * (1.5 - 2. * d),
        );
        assert_eq!(result.evolution, same_ids(&body));
        assert_eq!(result.body.shells, body.shells);
        crate::brep::v2::validate::validate(&result.body, T).unwrap();
    }
}

#[test]
fn offsets_opening_rim_material_normals_without_filling_the_aperture() {
    let stock = rect();
    let top = stock
        .faces
        .iter()
        .find(|f| normal(f, OFFSET).unwrap().z > 0.9)
        .unwrap()
        .id
        .clone();
    let body = super::super::shell_open_faces::shell_open_faces(&stock, &[top], 0.25, T)
        .unwrap()
        .body;
    for d in [-0.1, 0.15] {
        let result = offset_solid(&body, d, T).unwrap();
        // The top moves out d, cavity floor moves in d; the cavity height is
        // also adjusted accordingly. Cavity side supports face the material void.
        close(
            measure(&result.body).unwrap().volume,
            (6. + 2. * d) * (4. + 2. * d) * (2. + 2. * d)
                - (5.5 - 2. * d) * (3.5 - 2. * d) * (1.75),
        );
        assert_eq!(result.evolution, same_ids(&body));
        assert_eq!(
            result
                .body
                .faces
                .iter()
                .filter(|f| !f.inner_loops.is_empty())
                .count(),
            1
        );
    }
}

#[test]
fn decimal_rotated_and_scale1d_skew_offsets_are_true_support_distances() {
    let mut body = rect();
    let theta = std::f64::consts::PI / 6.;
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0.15, 0.23, 0.),
        x_axis: Vec3::new(theta.cos(), theta.sin(), 0.),
        y_axis: Vec3::new(-theta.sin(), theta.cos(), 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    for d in [0.15, -0.1] {
        let result = offset_solid(&body, d, T).unwrap();
        close(
            measure(&result.body).unwrap().volume,
            (6. + 2. * d) * (4. + 2. * d) * (2. + 2. * d),
        );
    }
    // Actual local support geometry after native non-uniform transform.
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd},
        session::KernelSessionV2,
    };
    let mut session = KernelSessionV2::new("offset-skew").unwrap();
    session
        .execute(Cmd::ImportBrep {
            archive: serde_json::to_string(&body).unwrap(),
        })
        .unwrap();
    let cmd:Cmd = serde_json::from_value(serde_json::json!({"type":"transform_batch",
        "targets":[{"kind":"entity","id":"host"}],"transform":{"kind":"scale_axis",
        "world_pivot":{"x":0.15,"y":0.23,"z":0.},"world_axis":{"x":1.,"y":0.,"z":0.},"factor":1.25}})).unwrap();
    session.execute(cmd).unwrap();
    let skew = session.body(&EntityIdV2("host".into())).unwrap();
    let u = Vec3::new(1.25 * theta.cos(), theta.sin(), 0.);
    let v = Vec3::new(-1.25 * theta.sin(), theta.cos(), 0.);
    let perimeter = 2. * (6. * u.length() + 4. * v.length());
    let sin = u.cross(v).length() / (u.length() * v.length());
    for d in [0.15, -0.1] {
        let result = offset_solid(skew, d, T).unwrap();
        let expected = (30. + perimeter * d + 4. * d * d / sin) * (2. + 2. * d);
        close(measure(&result.body).unwrap().volume, expected);
        for (before, after) in skew.faces.iter().zip(&result.body.faces) {
            let old = frame(before, OFFSET).unwrap();
            let new = frame(after, OFFSET).unwrap();
            close(
                (new.origin - old.origin).dot(normal(before, OFFSET).unwrap()),
                d,
            );
            assert_eq!(old.normal, new.normal);
        }
        assert_eq!(result.evolution, same_ids(skew));
    }
}

#[test]
fn inward_offset_can_erase_a_bevel_without_collapsing_the_solid() {
    let source = rect();
    let rail = source.edges.iter().find(|e| matches!(e.curve, Curve3D::Line{start,end} if (end-start).normalize().z.abs() > 0.9)).unwrap();
    let face = FaceId("short-lived-bevel".into());
    let beveled = super::super::edge_chamfer::chamfer_edge(&source, &rail.id, 0.2, face.clone(), T)
        .unwrap()
        .body;
    assert!(beveled.faces.iter().any(|f| f.id == face));
    let result = offset_solid(&beveled, -0.5, T).unwrap();
    close(measure(&result.body).unwrap().volume, 5. * 3. * 1.);
    assert_eq!(result.body.faces.len(), 6);
    assert!(!result.body.faces.iter().any(|f| f.id == face));
    assert!(result
        .evolution
        .deleted
        .iter()
        .any(|r| r.entity == TopologyId::Face(face.clone())));
    assert!(source
        .faces
        .iter()
        .all(|f| result.body.faces.iter().any(|q| q.id == f.id)));
    crate::brep::v2::validate::validate(&result.body, T).unwrap();
}

#[test]
fn native_offset_changed_incidence_preview_confirm_undo_and_cold_redo() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        session::KernelSessionV2,
    };
    let stock = rect();
    let rail = stock
        .edges
        .iter()
        .find(|e| matches!(e.curve,Curve3D::Line{start,end} if (end-start).normalize().z.abs()>0.9))
        .unwrap();
    let input = super::super::edge_chamfer::chamfer_edge(
        &stock,
        &rail.id,
        0.2,
        FaceId("bevel-to-retire".into()),
        T,
    )
    .unwrap()
    .body;
    let mut s = KernelSessionV2::new("offset-incidence-history").unwrap();
    s.execute(Cmd::ImportBrep {
        archive: serde_json::to_string(&input).unwrap(),
    })
    .unwrap();
    let id = EntityIdV2::from(&input.id);
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let reply = s
        .execute(Cmd::Preview {
            owner: "offset-distance".into(),
            base_revision: rev,
            edit: Box::new(Cmd::OffsetSolid {
                body: input.id.clone(),
                signed_distance: -0.5,
            }),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = reply.output else {
        panic!("expected native offset preview")
    };
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert_eq!(s.body(&id).unwrap(), &input);
    assert!(!change.topology.created.is_empty());
    assert!(!change.topology.deleted.is_empty());
    let reply = s.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(reply.output, KernelOutputV2::Edited { change });
    let edited = s.body(&id).unwrap().clone();
    close(measure(&edited).unwrap().volume, 15.);
    let depth = s.history_depths();
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.body(&id).unwrap(), &input);
    assert_eq!(s.history_depths(), (depth.0 - 1, depth.1 + 1));
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("offset-cold", &checkpoint).unwrap();
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &edited);
    // Another valid direct edit proves the rebuild didn't strand references.
    cold.execute(Cmd::OffsetSolid {
        body: edited.id.clone(),
        signed_distance: 0.1,
    })
    .unwrap();
    close(
        measure(cold.body(&id).unwrap()).unwrap().volume,
        5.2 * 3.2 * 1.2,
    );
}

#[test]
fn expansion_consumes_a_provably_collapsed_cavity_without_losing_stock() {
    let stock = rect();
    let cavity = ShellId("void-to-disappear".into());
    let body = shell_solid(&stock, cavity.clone(), 0.25, T).unwrap().body;
    let out = offset_solid(&body, 0.8, T).unwrap();
    assert_eq!(out.body.shells, stock.shells);
    assert!(out
        .evolution
        .deleted
        .iter()
        .any(|r| r.entity == TopologyId::Shell(cavity.clone())));
    close(measure(&out.body).unwrap().volume, 7.6 * 5.6 * 3.6);
    assert!(stock
        .faces
        .iter()
        .all(|f| out.body.faces.iter().any(|q| q.id == f.id)));
}

#[test]
fn coplanar_owned_face_partition_offsets_with_its_host_without_retiring_ids() {
    let stock = rect();
    let top = stock
        .faces
        .iter()
        .find(|f| normal(f, OFFSET).unwrap().z > 0.9)
        .unwrap();
    let min = [top.domain.u.min + 0.8, top.domain.v.min + 0.7];
    let max = [top.domain.u.max - 0.8, top.domain.v.max - 0.7];
    let region = FaceId("coplanar-authored-patch".into());
    let input = super::super::planar_wall_opening::partition_rectangle(
        &stock,
        &top.id,
        min,
        max,
        region.clone(),
        T,
    )
    .unwrap()
    .body;
    for d in [-0.15, 0.23] {
        let result = offset_solid(&input, d, T).unwrap();
        close(
            measure(&result.body).unwrap().volume,
            (6. + 2. * d) * (4. + 2. * d) * (2. + 2. * d),
        );
        assert_eq!(result.evolution, same_ids(&input));
        let before = input.faces.iter().find(|f| f.id == region).unwrap();
        let after = result.body.faces.iter().find(|f| f.id == region).unwrap();
        assert_eq!(after.domain, before.domain);
        assert_eq!(after.outer_loop, before.outer_loop);
        assert_eq!(
            after.surface,
            Surface3D::Plane {
                frame: Plane {
                    origin: frame(before, OFFSET).unwrap().origin
                        + normal(before, OFFSET).unwrap() * d,
                    ..frame(before, OFFSET).unwrap()
                }
            }
        );
        crate::brep::v2::validate::validate(&result.body, T).unwrap();
    }
}

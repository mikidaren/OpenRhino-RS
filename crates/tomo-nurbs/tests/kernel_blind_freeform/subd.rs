//! Independent affine geometry oracles for native SubD → NURBS → solid.
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{
        CapSolidMemberV2, EntityIdV2, KernelChangeV2, KernelCommandV2 as Cmd, KernelEntityV2,
        KernelLocalPlaneV2, KernelOutputV2, PreviewLeaseV2,
    },
    extra_subd_ops::{conversion_quality, ExtraSubdOpV2},
    extra_surface_ops::ExtraSurfaceOpV2,
    measure, native_subd,
    session::{ExactReplacementV2, KernelSessionV2},
    tessellate, validate, BodyId, BrepBodyV2, Curve3D, Orientation, PCurve2D, RigidPlacement,
    ShellKind, SubdDisplayModeV2, Surface3D,
};
use tomo_subd::{edge_key, SubDMesh};

const TOL: f64 = 1e-9;
const RINGS: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
const CUBE: [[f64; 3]; 8] = [
    [0., 0., 0.],
    [1., 0., 0.],
    [1., 1., 0.],
    [0., 1., 0.],
    [0., 0., 1.],
    [1., 0., 1.],
    [1., 1., 1.],
    [0., 1., 1.],
];

fn id(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}
fn body_id(name: &str) -> BodyId {
    BodyId(name.into())
}

struct Sample {
    axes: [Vec3; 3],
    placement: RigidPlacement,
}
impl Sample {
    fn new(seed: u32) -> Self {
        let f = f64::from(seed);
        let shear = if seed % 2 == 0 { 0. } else { 1. };
        Self {
            axes: [
                Vec3::new((187. + 13. * f) / 64., 0., 0.),
                Vec3::new(0., (97. + 17. * f) / 64., 0.),
                Vec3::new(
                    shear * (5. + f) / 32.,
                    shear * (3. - f) / 32.,
                    (269. + 11. * f) / 64.,
                ),
            ],
            placement: RigidPlacement::try_from(Plane::from_origin_normal(
                Vec3::new(
                    2717.173 + 3.219 * f,
                    -4251.619 + 9.151 * f,
                    217.187 - 0.318 * f,
                ),
                Vec3::new(0.317 + 0.027 * f, -0.419 + 0.02 * f, 1.),
            ))
            .unwrap(),
        }
    }
    fn local(&self, [u, v, w]: [f64; 3]) -> Vec3 {
        let [a, b, c] = self.axes;
        a * u + b * v + c * w
    }
    fn cage(&self, name: &str, lo: [f64; 3], hi: [f64; 3], sharp: bool) -> BrepBodyV2 {
        let mut mesh = SubDMesh::new(name);
        mesh.vertices = CUBE
            .map(|xyz| {
                self.local(std::array::from_fn(|i| {
                    if xyz[i] == 0. {
                        lo[i]
                    } else {
                        hi[i]
                    }
                }))
            })
            .to_vec();
        mesh.faces = RINGS.map(|ring| ring.to_vec()).to_vec();
        if sharp {
            for q in RINGS {
                for k in 0..4 {
                    mesh.creases.insert(edge_key(q[k], q[(k + 1) % 4]), 1.);
                }
            }
        }
        native_subd::from_cage(
            body_id(name),
            self.placement,
            &mesh,
            SubdDisplayModeV2::Smooth,
        )
        .expect("authored manifold control cage")
    }
    fn assert_measure(&self, body: &BrepBodyV2, lo: [f64; 3], hi: [f64; 3]) {
        let [a, b, c] = self.axes;
        let [u, v, w] = std::array::from_fn(|i| hi[i] - lo[i]);
        let volume = a.dot(b.cross(c)).abs() * u * v * w;
        let area = 2.
            * (a.cross(b).length() * u * v
                + a.cross(c).length() * u * w
                + b.cross(c).length() * v * w);
        // Independent world placement of the parallelepiped centroid.
        let center = self.local(std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5));
        let f = self.placement.frame();
        let centroid = f.origin + f.x_axis * center.x + f.y_axis * center.y + f.normal * center.z;
        let m = measure::measure(body).expect("measurable closed native solid");
        assert!(
            (m.volume - volume).abs() <= 2e-10 * volume,
            "V {m:?} != {volume}"
        );
        assert!((m.area - area).abs() <= 2e-10 * area, "A {m:?} != {area}");
        assert!(
            m.centroid.distance(centroid) <= TOL,
            "C {m:?} != {centroid:?}"
        );
    }
}

fn preview(session: &mut KernelSessionV2, edit: Cmd) -> (PreviewLeaseV2, KernelChangeV2) {
    let n = session.revision();
    let reply = session
        .execute(Cmd::Preview {
            owner: "subd-solid-workflow".into(),
            base_revision: n,
            edit: Box::new(edit),
        })
        .expect("exact native preview");
    assert_eq!(reply.revision, n, "preview cannot publish");
    let KernelOutputV2::Preview { lease, change } = reply.output else {
        panic!("preview receipt")
    };
    (lease, change)
}

fn commit(session: &mut KernelSessionV2, lease: PreviewLeaseV2) {
    let n = session.revision();
    assert_eq!(
        session
            .execute(Cmd::CommitPreview { lease })
            .unwrap()
            .revision,
        n + 1
    );
}

fn draft_body<'a>(
    session: &'a KernelSessionV2,
    lease: &PreviewLeaseV2,
    name: &str,
) -> &'a BrepBodyV2 {
    let KernelEntityV2::Body { body } = session.preview_entity(lease, &id(name)).unwrap().unwrap()
    else {
        panic!("body draft")
    };
    body
}

fn convert(session: &mut KernelSessionV2, source: &BrepBodyV2, prefix: &str) -> Vec<EntityIdV2> {
    let op = ExtraSubdOpV2::ToNurbs {
        sources: vec![source.id.clone()],
        delete_input: false,
        tolerance: TOL,
    };
    let q = conversion_quality(&op, prefix, |_| Ok(source.clone())).unwrap();
    assert_eq!(q[0]["quality"]["exact_sharp_planar_faces"], 6);
    assert_eq!(q[0]["quality"]["approximated_source_faces"], 0);
    assert_eq!(q[0]["quality"]["roundoff_upper_m"], 0.);
    let (lease, change) = preview(
        session,
        Cmd::ExtraSubdOp {
            op,
            output_prefix: prefix.into(),
            layer: None,
            object_ids: None,
        },
    );
    assert_eq!(change.upserted.len(), 6);
    for (i, q) in RINGS.iter().enumerate() {
        let name = format!("{prefix}_{}", i + 1);
        assert!(session.entity(&id(&name)).is_none());
        let face = draft_body(session, &lease, &name);
        assert_eq!(face.shells[0].kind, ShellKind::Open);
        let Surface3D::NurbsSurface { surface: s } = &face.faces[0].surface else {
            panic!()
        };
        assert_eq!((s.degree_u, s.degree_v, s.num_u, s.num_v), (1, 1, 2, 2));
        for (pole, j) in s.control_points.iter().zip([q[0], q[3], q[1], q[2]]) {
            assert_eq!(pole.pos, source.vertices[j].position);
            assert_eq!(pole.weight, 1.);
        }
        assert!(face
            .edges
            .iter()
            .all(|e| matches!(&e.curve, Curve3D::NurbsCurve { curve } if curve.degree == 1)));
    }
    commit(session, lease);
    (1..=6).map(|i| id(&format!("{prefix}_{i}"))).collect()
}

fn join(sources: Vec<EntityIdV2>, name: &str) -> Cmd {
    let p = Plane::xy();
    Cmd::ReplaceExact {
        edit: ExactReplacementV2::Join {
            sources,
            result: id(name),
            chart: KernelLocalPlaneV2 {
                origin: p.origin,
                x_axis: p.x_axis,
                y_axis: p.y_axis,
                normal: p.normal,
            },
            closed: false,
            object_ids: vec![],
        },
    }
}

fn create(sources: &[EntityIdV2], name: &str) -> Cmd {
    Cmd::ExtraSurfaceOp {
        op: ExtraSurfaceOpV2::CreateSolid {
            sources: sources.iter().map(|id| body_id(&id.0)).collect(),
        },
        output_prefix: name.into(),
        layer: None,
        object_ids: None,
    }
}

fn closed_box(body: &BrepBodyV2) {
    closed_panels(body, 8, 12, 6);
}

fn closed_panels(body: &BrepBodyV2, vertices: usize, edges: usize, faces: usize) {
    validate::validate(body, TOL).unwrap();
    assert!(matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (vertices, edges, faces)
    );
    assert_eq!(vertices + faces, edges + 2); // χ=2
    assert_eq!(body.coedges.len(), edges * 2);
    let display = tessellate::tessellate(body, 1e-4).unwrap();
    assert_eq!(
        display
            .triangle_face_ids
            .iter()
            .collect::<BTreeSet<_>>()
            .len(),
        faces
    );
    assert_eq!(
        display
            .edge_segment_ids
            .iter()
            .collect::<BTreeSet<_>>()
            .len(),
        edges
    );
    for e in &body.edges {
        let uses = body
            .coedges
            .iter()
            .filter(|u| u.edge == e.id)
            .collect::<Vec<_>>();
        let [a, b] = uses.as_slice() else {
            panic!("one unique master with two uses")
        };
        assert_eq!(a.twin.as_ref(), Some(&b.id));
        assert_eq!(b.twin.as_ref(), Some(&a.id));
        assert_ne!(a.orientation, b.orientation);
        let Curve3D::Line { start, end } = e.curve else {
            panic!("straight master")
        };
        assert_eq!(
            start,
            body.vertices
                .iter()
                .find(|v| v.id == e.start)
                .unwrap()
                .position
        );
        assert_eq!(
            end,
            body.vertices
                .iter()
                .find(|v| v.id == e.end)
                .unwrap()
                .position
        );
        for u in uses {
            let ring = body
                .loops
                .iter()
                .find(|ring| ring.coedges.contains(&u.id))
                .unwrap();
            let f = body
                .faces
                .iter()
                .find(|f| f.outer_loop.as_ref() == Some(&ring.id))
                .unwrap();
            let Surface3D::Plane { frame } = f.surface else {
                panic!("owned planar chart")
            };
            let PCurve2D::Line {
                start: s, end: t, ..
            } = u.pcurve
            else {
                panic!()
            };
            let (p, q) = if u.orientation == Orientation::Forward {
                (start, end)
            } else {
                (end, start)
            };
            // Affine chart lift: endpoint equivalence proves the complete
            // parameter interval. The master endpoints themselves are exact.
            assert!(frame.point_at(s[0], s[1]).distance(p) <= 1e-12);
            assert!(frame.point_at(t[0], t[1]).distance(q) <= 1e-12);
        }
    }
}

#[test]
fn hard_subd_native_join_and_boolean_match_independent_affine_oracle() {
    for seed in 0..8 {
        let x = Sample::new(seed);
        let (min, max) = ([0.; 3], [1.; 3]);
        let a = x.cage("stock-subd", min, max, true);
        let b = x.cage("tool-subd", [-0.25; 3], [0.5, 1.25, 1.25], true);
        let mut s = KernelSessionV2::new("hard-subd").unwrap();
        s.import_bodies_atomic_at(0, vec![a.clone(), b.clone()])
            .unwrap();
        for (src, prefix, name) in [(&a, "p", "stock"), (&b, "q", "tool")] {
            let p = convert(&mut s, src, prefix);
            let shuffled = [4, 0, 3, 1, 5, 2].map(|i| p[i].clone()).to_vec();
            let before = s.export_checkpoint_json().unwrap();
            let edit = join(shuffled, name);
            let (lease, change) = preview(&mut s, edit.clone());
            assert_eq!(change.removed.len(), 6);
            closed_box(draft_body(&s, &lease, name));
            s.execute(Cmd::CancelPreview { lease }).unwrap();
            assert_eq!(s.export_checkpoint_json().unwrap(), before);
            let (lease, _) = preview(&mut s, edit);
            let draft = draft_body(&s, &lease, name).clone();
            commit(&mut s, lease);
            assert_eq!(s.body(&id(name)).unwrap(), &draft);
        }
        let stock = s.body(&id("stock")).unwrap().clone();
        let tool = s.body(&id("tool")).unwrap().clone();
        x.assert_measure(&stock, min, max);
        x.assert_measure(&tool, [-0.25; 3], [0.5, 1.25, 1.25]);
        let before_cut = s.export_checkpoint_json().unwrap();
        for (operation, lo, hi) in [
            (BooleanOpV2::Intersection, min, [0.5, 1., 1.]),
            (BooleanOpV2::Difference, [0.5, 0., 0.], max),
        ] {
            let mut run = KernelSessionV2::import_checkpoint_json("cut", &before_cut).unwrap();
            let (lease, change) = preview(
                &mut run,
                Cmd::Boolean {
                    left: stock.id.clone(),
                    right: tool.id.clone(),
                    operation,
                },
            );
            assert_eq!(change.upserted, vec![id("stock")]);
            assert!(!change.topology.created.is_empty());
            let cut = draft_body(&run, &lease, "stock").clone();
            closed_box(&cut);
            x.assert_measure(&cut, lo, hi);
            commit(&mut run, lease);
            let mut cold = KernelSessionV2::import_checkpoint_json(
                "cold",
                &run.export_checkpoint_json().unwrap(),
            )
            .unwrap();
            cold.execute(Cmd::Undo {}).unwrap();
            assert_eq!(cold.body(&id("stock")).unwrap(), &stock);
            assert_eq!(cold.body(&id("tool")).unwrap(), &tool);
            cold.execute(Cmd::Redo {}).unwrap();
            assert_eq!(cold.body(&id("stock")).unwrap(), &cut);
        }
    }
}

#[test]
fn hard_subd_open_sides_cap_real_boundaries_and_create_solid_never_uses_bounds() {
    for seed in [0, 1, 3, 7] {
        let x = Sample::new(seed);
        let src = x.cage("stock-subd", [0.; 3], [1.; 3], true);
        let mut s = KernelSessionV2::new("hard-subd-cap").unwrap();
        s.import_bodies_atomic_at(0, vec![src.clone()]).unwrap();
        let patches = convert(&mut s, &src, "patch");
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(create(&patches[..2], "disconnected")).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let (lease, change) = preview(&mut s, create(&patches, "created"));
        assert!(change.removed.is_empty());
        let created = draft_body(&s, &lease, "created_1").clone();
        assert_eq!(created.placement, x.placement);
        closed_box(&created);
        x.assert_measure(&created, [0.; 3], [1.; 3]);
        commit(&mut s, lease);
        assert!(patches.iter().all(|id| s.entity(id).is_some()));

        s.execute(join(patches[2..].to_vec(), "open")).unwrap();
        let open = s.body(&id("open")).unwrap();
        assert_eq!(open.shells[0].kind, ShellKind::Open);
        assert_eq!(open.coedges.iter().filter(|u| u.twin.is_none()).count(), 8);
        let (lease, _) = preview(
            &mut s,
            Cmd::CapSolids {
                members: vec![CapSolidMemberV2 {
                    body: body_id("open"),
                    face_prefix: "actual-rim".into(),
                }],
            },
        );
        let capped = draft_body(&s, &lease, "open").clone();
        closed_box(&capped);
        x.assert_measure(&capped, [0.; 3], [1.; 3]);
        commit(&mut s, lease);
        assert_eq!(s.body(&id("open")).unwrap(), &capped);
    }
}

#[test]
fn smooth_extraordinary_cube_is_a_bounded_approximation_not_an_exact_closed_shell() {
    let cage = Sample::new(0).cage("actual-extraordinary", [0.; 3], [1.; 3], false);
    let op = ExtraSubdOpV2::ToNurbs {
        sources: vec![cage.id.clone()],
        delete_input: false,
        tolerance: 1e-4,
    };
    let q = conversion_quality(&op, "approx", |_| Ok(cage.clone())).unwrap();
    assert_eq!(q[0]["quality"]["approximated_source_faces"], 6);
    assert!(!q[0]["quality"]["tolerance_reached"].as_bool().unwrap());
    assert!(q[0]["quality"]["approximation_upper_m"].as_f64().unwrap() > 1e-4);
}

#[test]
fn hard_subd_non_affine_planar_trapezoid_charts_sew_without_changing_the_shape() {
    let (w, roof, d, h, shift) = (4_f64, 2_f64, 3_f64, 5_f64, 0.75_f64);
    let pose = Sample::new(3).placement;
    let mut mesh = SubDMesh::new("tapered");
    mesh.faces = RINGS.map(|q| q.to_vec()).to_vec();
    mesh.vertices = CUBE
        .map(|[u, v, z]| Vec3::new(if z == 0. { w * u } else { shift + roof * u }, d * v, h * z))
        .to_vec();
    for q in RINGS {
        for k in 0..4 {
            mesh.creases.insert(edge_key(q[k], q[(k + 1) % 4]), 1.);
        }
    }
    let src =
        native_subd::from_cage(body_id("tapered"), pose, &mesh, SubdDisplayModeV2::Smooth).unwrap();
    let mut s = KernelSessionV2::new("tapered-subd").unwrap();
    s.import_bodies_atomic_at(0, vec![src.clone()]).unwrap();
    let panels = convert(&mut s, &src, "p");
    s.execute(join(panels, "solid")).unwrap();
    let out = s.body(&id("solid")).unwrap();
    closed_box(out);
    // Integrate the affine-width horizontal sections, not the produced B-Rep.
    let average_width = (w + roof) * 0.5;
    let right_slope = shift + roof - w;
    let x_moment =
        0.5 * (w * w + w * right_slope + (right_slope * right_slope - shift * shift) / 3.);
    let z_moment = h * (w / 2. + (roof - w) / 3.);
    let c = pose
        .world_point(Vec3::new(
            x_moment / average_width,
            d / 2.,
            z_moment / average_width,
        ))
        .unwrap();
    let area = d * (w + roof + h.hypot(shift) + h.hypot(right_slope)) + 2. * h * average_width;
    let mass = measure::measure(out).unwrap();
    assert!((mass.volume - d * h * average_width).abs() < TOL);
    assert!((mass.area - area).abs() < TOL);
    assert!(mass.centroid.distance(c) < TOL);
}

#[test]
fn native_divided_stationary_subd_box_sews_all_24_authored_faces() {
    let x = Sample::new(2);
    let [a, b, c] = x.axes;
    let mut s = KernelSessionV2::new("native-stationary-grid").unwrap();
    s.execute(Cmd::ExtraSubdOp {
        op: ExtraSubdOpV2::Box {
            placement: x.placement,
            width: a.x,
            depth: b.y,
            height: c.z,
            x_count: 2,
            y_count: 2,
            z_count: 2,
            flat: false,
        },
        output_prefix: "grid".into(),
        layer: None,
        object_ids: None,
    })
    .unwrap();
    let source = s.body(&id("grid_1")).unwrap().clone();
    let op = ExtraSubdOpV2::ToNurbs {
        sources: vec![source.id.clone()],
        delete_input: false,
        tolerance: TOL,
    };
    let q = conversion_quality(&op, "station", |_| Ok(source.clone())).unwrap();
    assert_eq!(q[0]["quality"]["source_faces"], 24);
    assert_eq!(q[0]["quality"]["exact_affine_grid_faces"], 24);
    assert_eq!(q[0]["quality"]["approximated_source_faces"], 0);
    s.execute(Cmd::ExtraSubdOp {
        op,
        output_prefix: "station".into(),
        layer: None,
        object_ids: None,
    })
    .unwrap();
    let (lease, _) = preview(
        &mut s,
        join(
            (0..24)
                .map(|i| id(&format!("station_{}", i * 7 % 24 + 1)))
                .collect(),
            "divided",
        ),
    );
    let body = draft_body(&s, &lease, "divided");
    closed_panels(body, 26, 48, 24);
    x.assert_measure(body, [0.; 3], [1.; 3]);
    commit(&mut s, lease);
}

#[test]
fn hard_subd_subtolerance_warp_remains_an_exact_bilinear_sheet_not_a_plane() {
    let warp = 2_f64.powi(-33);
    let pose = Sample::new(5).placement;
    let mut mesh = SubDMesh::new("warped");
    mesh.faces = RINGS.map(|q| q.to_vec()).to_vec();
    mesh.vertices = CUBE
        .map(|[u, v, w]| Vec3::new(4. * u, 3. * v, (2. + warp * u * v) * w))
        .to_vec();
    for q in RINGS {
        for k in 0..4 {
            mesh.creases.insert(edge_key(q[k], q[(k + 1) % 4]), 1.);
        }
    }
    let src =
        native_subd::from_cage(body_id("warped"), pose, &mesh, SubdDisplayModeV2::Smooth).unwrap();
    let mut s = KernelSessionV2::new("warped-subd").unwrap();
    s.import_bodies_atomic_at(0, vec![src.clone()]).unwrap();
    let op = ExtraSubdOpV2::ToNurbs {
        sources: vec![src.id.clone()],
        delete_input: false,
        tolerance: TOL,
    };
    let q = conversion_quality(&op, "warp", |_| Ok(src.clone())).unwrap();
    assert_eq!(q[0]["quality"]["exact_sharp_bilinear_faces"], 1);
    assert_eq!(q[0]["quality"]["exact_sharp_planar_faces"], 5);
    s.execute(Cmd::ExtraSubdOp {
        op,
        output_prefix: "warp".into(),
        layer: None,
        object_ids: None,
    })
    .unwrap();
    let roof = s.body(&id("warp_2")).unwrap();
    let Surface3D::NurbsSurface { surface } = &roof.faces[0].surface else {
        panic!()
    };
    assert_eq!(surface.evaluate(0.5, 0.5).z, 2. + warp / 4.);
    assert_eq!(surface.evaluate(1., 1.).z, 2. + warp);

    let before = s.export_checkpoint_json().unwrap();
    let parts = (1..=6)
        .map(|i| id(&format!("warp_{i}")))
        .collect::<Vec<_>>();
    // A future curved sewing path may succeed, but not by erasing the
    // nonzero bilinear term just because it is below the chart tolerance.
    if s.execute(create(&parts, "warped-solid")).is_ok() {
        let b = s.body(&id("warped-solid_1")).unwrap();
        assert!(b
            .faces
            .iter()
            .any(|f| matches!(&f.surface, Surface3D::NurbsSurface { surface }
            if surface.evaluate(0.5, 0.5).z == 2. + warp / 4.)));
    } else {
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

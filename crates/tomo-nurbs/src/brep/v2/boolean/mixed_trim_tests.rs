use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_loft, create_planar_srf, PlanarProfile, ProfileSegment},
    validate::validate,
};
use crate::{ControlPoint, NurbsCurve};
const TOL: f64 = 1e-9;
fn id(s: &str) -> BodyId {
    BodyId(s.into())
}
fn roof(base: [f64; 3]) -> BrepBodyV2 {
    let pos = |i: usize, j: usize| {
        Vec3::new(
            4. * i as f64,
            4. * j as f64,
            base[i] + (1. + i as f64) * [0., 3., 1.][j],
        )
    };
    let stations = [0, 1, 2].map(|j| {
        let controls = (0..3)
            .map(|i| {
                let p = if j != 1 {
                    pos(i, j)
                } else {
                    (pos(i, 0) + pos(i, 1) * 2. + pos(i, 2)) * 0.25
                };
                ControlPoint::new(p, [1., 0.5, 1.][i])
            })
            .collect();
        NurbsCurve::new(2, vec![0., 0., 0., 1., 1., 1.], controls, false).unwrap()
    });
    create_loft(id("loft"), &stations, TOL).unwrap()
}
fn plane(y: f64) -> BrepBodyV2 {
    let frame = Plane {
        origin: Vec3::new(0., y, 0.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    let ring = [[0., 0.], [8., 0.], [8., 16.], [0., 16.]];
    let p = PlanarProfile {
        frame,
        outer: (0..4)
            .map(|k| ProfileSegment::Line {
                start: ring[k],
                end: ring[(k + 1) % 4],
            })
            .collect(),
        holes: vec![],
    };
    create_planar_srf(id("plane"), &p, TOL).unwrap()
}
fn ids() -> [[BodyId; 2]; 2] {
    [["roof.lower", "roof.upper"], ["plane.below", "plane.above"]].map(|r| r.map(id))
}
fn split(a: &BrepBodyV2, b: &BrepBodyV2) -> R<Option<MixedTrimBodies>> {
    split_nurbs_plane_bodies(a, &a.faces[0].id, b, &b.faces[0].id, ids(), TOL)
}
fn all_ids(b: &BrepBodyV2) -> BTreeSet<(BodyId, TopologyId)> {
    use TopologyId as T;
    [T::Body(b.id.clone())]
        .into_iter()
        .chain(b.shells.iter().map(|x| T::Shell(x.id.clone())))
        .chain(b.faces.iter().map(|x| T::Face(x.id.clone())))
        .chain(b.loops.iter().map(|x| T::Loop(x.id.clone())))
        .chain(b.edges.iter().map(|x| T::Edge(x.id.clone())))
        .chain(b.coedges.iter().map(|x| T::Coedge(x.id.clone())))
        .chain(b.vertices.iter().map(|x| T::Vertex(x.id.clone())))
        .map(|t| (b.id.clone(), t))
        .collect()
}

#[test]
fn waveb_mixed_trim_weighted_roof_finite_plane_uses_four_true_faces_and_dual_step() {
    let mut a = roof([2., 7., 10.]);
    let mut b = plane(2.);
    let placed = RigidPlacement::try_from(Plane {
        origin: Vec3::new(12., -4., 7.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    a.placement = placed;
    b.placement = placed;
    let result = split(&a, &b).unwrap().unwrap();
    assert_eq!(result.section.axis, IsoAxis::V);
    assert_eq!(result.section.cut_parameter, 0.25);
    assert_eq!(result.section.plane_side, PlaneSeamDirection::UMinToUMax);
    let Curve3D::NurbsCurve { curve } = &result.section.master else {
        panic!("missing rational 3D section");
    };
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|p| p.pos)
            .collect::<Vec<_>>(),
        [
            Vec3::new(0., 2., 3.1875),
            Vec3::new(4., 2., 9.375),
            Vec3::new(8., 2., 13.5625)
        ]
    );
    // Mid pole is off the chord: this is a true curved seam.
    assert_ne!(curve.control_points[1].pos.z, 0.5 * (13.5625 + 3.1875));
    let mut senses = [[Orientation::Forward; 2]; 2];
    for (op, pair) in result.sheets.iter().enumerate() {
        for (side, body) in pair.iter().enumerate() {
            validate(body, TOL).unwrap();
            assert_eq!(body.shells[0].kind, ShellKind::Open);
            assert_eq!(body.placement, placed);
            let e = body
                .edges
                .iter()
                .find(|e| e.id == result.seam_edges[op][side])
                .unwrap();
            assert_eq!(e.curve, result.section.master);
            let c = body.coedges.iter().find(|c| c.edge == e.id).unwrap();
            assert!(c.twin.is_none());
            senses[op][side] = c.orientation;
            if op == 0 {
                let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
                    panic!("lost roof spline");
                };
                let Surface3D::NurbsSurface { surface: source } = &a.faces[0].surface else {
                    panic!("lost source roof");
                };
                assert_eq!((surface.degree_u, surface.degree_v), (2, 2));
                for u in [0., 0.25, 0.5, 0.75, 1.] {
                    for v in [0., 0.25, 0.75, 1.] {
                        let authored = if side == 0 { 0.25 * v } else { 0.25 + 0.75 * v };
                        assert!(
                            surface
                                .evaluate(u, v)
                                .distance(source.evaluate(u, authored))
                                < 2e-13
                        );
                    }
                }
            } else {
                assert_eq!(body.faces[0].surface, b.faces[0].surface);
                assert!(
                    matches!(&c.pcurve,PCurve2D::NurbsCurve{control_points,..} if control_points.len()==3)
                );
            }
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let step = write_step(body, schema).unwrap();
                assert!(step.contains("OPEN_SHELL(") && !step.contains("TRIANGULATED"));
                if op == 1 {
                    assert!(
                        step.contains("PLANE(")
                            && step.contains("PCURVE(")
                            && step.contains("RATIONAL_B_SPLINE_CURVE(")
                    );
                }
                assert_eq!(read_step(&step).unwrap(), *body);
            }
        }
        assert_ne!(senses[op][0], senses[op][1]);
    }
    let before: BTreeSet<_> = all_ids(&a).into_iter().chain(all_ids(&b)).collect();
    let after: BTreeSet<_> = result.sheets.iter().flatten().flat_map(all_ids).collect();
    let owned = |r: &TopologyRef| (r.body.clone(), r.entity.clone());
    let evo = result.evolution;
    let from: Vec<_> = evo
        .preserved
        .iter()
        .map(|x| owned(&x.from))
        .chain(evo.split.iter().map(|x| owned(&x.from)))
        .collect();
    let to: Vec<_> = evo
        .preserved
        .iter()
        .map(|x| owned(&x.to))
        .chain(evo.split.iter().flat_map(|x| x.into.iter().map(&owned)))
        .chain(evo.created.iter().map(&owned))
        .collect();
    assert_eq!((before.len(), after.len()), (32, 64));
    assert_eq!(from.len(), before.len());
    assert_eq!(to.len(), after.len());
    assert_eq!(from.into_iter().collect::<BTreeSet<_>>(), before);
    assert_eq!(to.into_iter().collect::<BTreeSet<_>>(), after);
    assert_eq!(
        (evo.preserved.len(), evo.split.len(), evo.created.len()),
        (16, 16, 16)
    );
}

#[test]
fn waveb_mixed_trim_accepts_a_bow_but_refuses_modified_control_or_out_of_window() {
    let a = roof([2., 7., 10.]);
    let b = plane(2.);
    let a_snapshot = a.clone();
    let b_snapshot = b.clone();
    let mut split_result = split(&a, &b).unwrap().unwrap();
    let plane_piece = &mut split_result.sheets[1][0];
    let c = plane_piece
        .coedges
        .iter_mut()
        .find(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
        .unwrap();
    if let PCurve2D::NurbsCurve { control_points, .. } = &mut c.pcurve {
        control_points[1].position[1] += 0.125;
    }
    assert!(matches!(
        validate(plane_piece, TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
    let bowed = split(&roof([3., 8., 4.]), &b).unwrap().unwrap();
    let Curve3D::NurbsCurve { curve } = &bowed.section.master else {
        panic!("missing exact bowed section");
    };
    assert_eq!(
        curve.control_points,
        vec![
            ControlPoint::new(Vec3::new(0., 2., 67. / 16.), 1.),
            ControlPoint::new(Vec3::new(4., 2., 166. / 16.), 0.5),
            ControlPoint::new(Vec3::new(8., 2., 121. / 16.), 1.),
        ]
    );
    assert!((curve.evaluate(0.75).z - 827. / 104.).abs() < 2e-13);
    assert!(curve.evaluate(0.75).z > curve.evaluate(1.).z);

    // Analytic integral of z(t) x'(t) from the three rational poles.
    let below = 41. + 8. * 3_f64.sqrt() * std::f64::consts::PI / 3.;
    let mut sum = 0.;
    for i in 0..=1024 {
        let t = f64::from(i) / 1024.;
        let w = if i == 0 || i == 1024 { 1. } else if i % 2 == 0 { 2. } else { 4. };
        sum += w * curve.evaluate(t).z * curve.derivative(t).x;
    }
    assert!((sum / (3. * 1024.) - below).abs() < 2e-8);

    for (op, pair) in bowed.sheets.iter().enumerate() {
        for (side, piece) in pair.iter().enumerate() {
            validate(piece, TOL).unwrap();
            assert_eq!((piece.faces.len(), piece.edges.len(), piece.vertices.len()), (1, 4, 4));
            assert_eq!(piece.shells[0].kind, ShellKind::Open);
            let master = piece.edges.iter().find(|e| e.id == bowed.seam_edges[op][side]).unwrap();
            assert_eq!(master.curve, bowed.section.master);
            let coedge = piece.coedges.iter().find(|c| c.edge == master.id).unwrap();
            assert!(coedge.twin.is_none());
            if op == 1 {
                assert_eq!(piece.faces[0].surface, b.faces[0].surface);
                let display = crate::brep::v2::tessellate::tessellate(piece, 0.0001).unwrap();
                let area = display.mesh.indices.chunks_exact(3).map(|tri| {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i|
                        Vec3::from_f32(display.mesh.positions[i as usize]));
                    (b-a).cross(c-a).length() / 2.
                }).sum::<f64>();
                let expected = if side == 0 { below } else { 128. - below };
                // Display triangles must cover the curved region, not its support rectangle.
                assert!((area - expected).abs() < 0.005, "{area} vs {expected}");
            }
        }
    }

    let outside = roof([3., 50., 4.]);
    let Surface3D::NurbsSurface { surface } = &outside.faces[0].surface else {
        panic!("missing source");
    };
    // Real seam midpoint is outside the finite cutter, not just a remote pole.
    let mid = surface.evaluate(0.5, 0.25);
    assert_eq!(mid.y, 2.);
    assert!(mid.z > b.faces[0].domain.v.max);
    assert!(matches!(
        split(&outside, &b),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    assert!(split(&a, &plane(12.)).unwrap().is_none());
    assert_eq!(a, a_snapshot);
    assert_eq!(b, b_snapshot);
}

#[test]
fn waveb_mixed_trim_four_faces_checkpoint_and_refusal_are_atomic() {
    let a = roof([2., 7., 10.]);
    let b = plane(2.);
    let result = split(&a, &b).unwrap().unwrap();
    let batch: Vec<_> = result.sheets.into_iter().flatten().collect();
    let mut s = KernelSessionV2::new("mixed-cut").unwrap();
    let mut corrupt = batch.clone();
    corrupt[3].vertices[0].position.z += 1.;
    let empty = s.export_checkpoint_json().unwrap();
    assert!(s.import_bodies_atomic_at(0, corrupt).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), empty);
    s.import_bodies_atomic_at(0, batch.clone()).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 0);
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("mixed-cold", &archive).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    for b in batch {
        assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(), &b);
    }
}

#[test]
fn waveb_mixed_trim_display_preserves_face_picks_and_exact_master_wire_samples() {
    let a = roof([2., 7., 10.]);
    let b = plane(2.);
    let cut = split(&a, &b).unwrap().unwrap();
    for (op, pair) in cut.sheets.into_iter().enumerate() {
        for (side, body) in pair.into_iter().enumerate() {
            let d = crate::brep::v2::tessellate::tessellate(&body, 0.01).unwrap();
            assert!(!d.mesh.indices.is_empty());
            assert_eq!(d.triangle_face_ids.len(), d.mesh.triangle_count());
            assert!(d.triangle_face_ids.iter().all(|f| f == &body.faces[0].id));
            assert_eq!(d.edge_segment_ids.len() * 2, d.mesh.edges.len());
            let seam = &cut.seam_edges[op][side];
            let displayed: Vec<_> = d
                .edge_segment_ids
                .iter()
                .zip(d.mesh.edges.chunks_exact(2))
                .filter(|(id, _)| *id == seam)
                .flat_map(|(_, pair)| pair.iter().copied())
                .collect();
            assert!(displayed.len() > 2);
            if op == 1 {
                assert!(displayed.iter().all(|p| d.mesh.positions.contains(p)));
            }
            let edge = body.edges.iter().find(|e| &e.id == seam).unwrap();
            assert_eq!(edge.curve, cut.section.master);
        }
    }
}

#[path = "mixed_curved_adversarial_tests.rs"]
mod curved_adversarial_tests;
#[path = "mixed_curved_dispatch_tests.rs"]
mod curved_dispatch_tests;
#[path = "mixed_curved_cutter_checkpoint_tests.rs"]
mod curved_cutter_checkpoint_tests;

fn closed_polynomial(perturb: f64) -> BrepBodyV2 {
    use crate::brep::v2::sweep_extrude::create_heightfield_solid;
    // Analytic oracle: z=4+12u(1-u)v(1-v)(v-1/2).
    // Its interior is curved on both halves. All four outer eaves and
    // the y=6 cut eave are straight, without approximating the roof.
    let cp = (0..3)
        .flat_map(|i| {
            (0..4).map(move |j| {
                let h = 4.
                    + if i == 1 {
                        [0., -1. + perturb, 1., 0.][j]
                    } else {
                        0.
                    };
                ControlPoint::new(Vec3::new(4. * i as f64, 4. * j as f64, h), 1.)
            })
        })
        .collect();
    let s = NurbsSurface::new(
        2,
        3,
        vec![0., 0., 0., 1., 1., 1.],
        vec![0., 0., 0., 0., 1., 1., 1., 1.],
        3,
        4,
        cp,
    )
    .unwrap();
    create_heightfield_solid(id("polynomial"), Plane::xy(), 8., 12., &s, TOL).unwrap()
}
fn vertical_cutter(zmin: f64) -> BrepBodyV2 {
    let frame = Plane {
        origin: Vec3::new(0., 6., 0.),
        ..Plane::xz()
    };
    let uv = [[0., zmin], [8., zmin], [8., 8.], [0., 8.]];
    let profile = PlanarProfile {
        frame,
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: uv[i],
                end: uv[(i + 1) % 4],
            })
            .collect(),
        holes: vec![],
    };
    create_planar_srf(id("vertical"), &profile, TOL).unwrap()
}
fn cut_closed(a: &BrepBodyV2, b: &BrepBodyV2) -> R<Option<ClosedHeightfieldSplit>> {
    let roof = &a
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .unwrap()
        .id;
    split_heightfield_by_plane(
        a,
        roof,
        b,
        &b.faces[0].id,
        [id("closed.low"), id("closed.high")],
        TOL,
    )
}

#[test]
fn waveb_closed_heightfield_exact_partition_positive_caps_dual_step_and_replay() {
    use crate::brep::v2::measure::volume_centroid;
    let mut a = closed_polynomial(0.);
    let mut b = vertical_cutter(0.);
    let placed = RigidPlacement::try_from(Plane {
        origin: Vec3::new(12., -4., 7.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    a.placement = placed;
    b.placement = placed;
    let result = cut_closed(&a, &b).unwrap().unwrap();
    assert_eq!(result.section.cut_parameter, 0.5);
    assert_eq!(result.section.axis, IsoAxis::V);
    assert!((volume_centroid(&a, TOL).unwrap().volume - 384.).abs() < 1e-10);
    // ∫0^.5 v(1-v)(v-.5) dv = -1/64; ∫0^1 u(1-u)du=1/6.
    // W D H /2 =192, and ±(W D *12)/(64*6) = ±3.
    for (i, b) in result.bodies.iter().enumerate() {
        validate(b, TOL).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        assert_eq!(b.faces.len(), 6);
        assert_eq!(
            b.vertices.len() as isize - b.edges.len() as isize + b.faces.len() as isize,
            2
        );
        assert!(b.coedges.iter().all(|c| c.twin.is_some()));
        assert!((volume_centroid(b, TOL).unwrap().volume - [189., 195.][i]).abs() < 1e-10);
        let cap = one(&b.faces, |f| f.id == result.cut_faces[i]).unwrap();
        assert_eq!(
            plane_normal(cap),
            Some(if i == 0 {
                Vec3::unit_y()
            } else {
                -Vec3::unit_y()
            })
        );
        let r = one(&b.loops, |l| Some(&l.id) == cap.outer_loop.as_ref()).unwrap();
        let mut xz = vec![];
        for slot in &r.coedges {
            let c = one(&b.coedges, |c| &c.id == slot).unwrap();
            let e = edge(b, c).unwrap();
            let [a, z] = vertices(b, e).unwrap();
            let p = if c.orientation == Orientation::Forward {
                a.position
            } else {
                z.position
            };
            let w = b.placement.world_point(p).unwrap();
            assert_eq!(w.z, 13.);
            xz.push([w.x, w.y]);
        }
        let enclosed = xz
            .iter()
            .zip(xz.iter().cycle().skip(1))
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum::<f64>()
            .abs()
            * 0.5;
        assert_eq!(enclosed, 32.);
        for ap in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(b, ap).unwrap();
            assert!(
                text.contains("MANIFOLD_SOLID_BREP(")
                    && text.contains("CLOSED_SHELL(")
                    && !text.contains("FACETED_BREP")
            );
            assert_eq!(read_step(&text).unwrap(), *b);
        }
    }
    let e = &result.evolution;
    assert!(e.merged.is_empty() && e.deleted.is_empty());
    assert_eq!(
        (e.preserved.len(), e.split.len(), e.created.len()),
        (36, 22, 36)
    );
    let reference = |r: &TopologyRef| (r.body.clone(), r.entity.clone());
    let old: Vec<_> = e
        .preserved
        .iter()
        .map(|r| reference(&r.from))
        .chain(e.split.iter().map(|r| reference(&r.from)))
        .collect();
    let new: Vec<_> = e
        .preserved
        .iter()
        .map(|r| reference(&r.to))
        .chain(e.split.iter().flat_map(|r| r.into.iter().map(&reference)))
        .chain(e.created.iter().map(&reference))
        .collect();
    let all_out: BTreeSet<_> = result.bodies.iter().flat_map(all_ids).collect();
    assert_eq!((old.len(), new.len()), (58, 116));
    assert_eq!(old.into_iter().collect::<BTreeSet<_>>(), all_ids(&a));
    assert_eq!(new.into_iter().collect::<BTreeSet<_>>(), all_out);
    assert!(e.split.iter().any(|r| matches!(&r.from.entity,TopologyId::Face(id) if a.faces.iter().any(|f|&f.id==id &&matches!(f.surface,Surface3D::NurbsSurface{..}))) && r.into.len()==2));
    for (i, body) in result.bodies.iter().enumerate() {
        assert!(e.created.iter().any(
            |r| r.body == body.id && r.entity == TopologyId::Face(result.cut_faces[i].clone())
        ));
    }
    use crate::brep::v2::command::{FaceTargetV2, KernelOutputV2};
    let mut s = KernelSessionV2::new("closed-heightfield-split").unwrap();
    s.import_bodies_atomic_at(0, vec![a.clone(), b.clone()])
        .unwrap();
    let cmd = KernelCommandV2::SplitHeightfieldByPlane {
        roof: FaceTargetV2 {
            body: a.id.clone(),
            face: a
                .faces
                .iter()
                .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
                .unwrap()
                .id
                .clone(),
        },
        cutter: FaceTargetV2 {
            body: b.id.clone(),
            face: b.faces[0].id.clone(),
        },
        outputs: result.bodies.each_ref().map(|p| p.id.clone()),
    };
    assert!(cmd.is_mutating());
    let wire = serde_json::to_string(&cmd).unwrap();
    let encoded = serde_json::from_str(&wire).unwrap();
    let receipt = s.execute_at(1, encoded).unwrap();
    let KernelOutputV2::Edited { change } = receipt.output else {
        panic!("closed exact cut returned no edit")
    };
    assert_eq!(change.topology, result.evolution);
    let source = EntityIdV2::from(&a.id);
    let retained = EntityIdV2::from(&b.id);
    assert!(s.entity(&source).is_none());
    assert_eq!(s.body(&retained).unwrap(), &b);
    for body in &result.bodies {
        assert_eq!(s.body(&EntityIdV2::from(&body.id)).unwrap(), body);
    }
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&source).unwrap(), &a);
    assert_eq!(s.body(&retained).unwrap(), &b);
    let text = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("closed-cold", &text).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(cold.entity(&source).is_none());
    assert_eq!(cold.body(&retained).unwrap(), &b);
    for body in &result.bodies {
        assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
    }
}

#[test]
fn waveb_closed_heightfield_refuses_curved_cap_and_cutter_missing_floor() {
    let curved = closed_polynomial(1.);
    let r = cut_closed(&curved, &vertical_cutter(0.));
    assert!(
        matches!(r,Err(BrepV2Error::UnsupportedGeometry{operation:OP,reason}) if reason.contains("curved heightfield cap"))
    );
    let flat_at_cut = closed_polynomial(0.);
    let r = cut_closed(&flat_at_cut, &vertical_cutter(1.));
    assert!(
        matches!(r,Err(BrepV2Error::UnsupportedGeometry{operation:OP,reason}) if reason.contains("does not cover the complete material cap"))
    );
}

#[test]
fn waveb_closed_heightfield_refuses_a_master_line_displaced_within_tolerance() {
    let stock = closed_polynomial(0.);
    let mut authored = stock.clone();
    let e = &mut authored.edges[0];
    let Curve3D::Line { start, end } = &mut e.curve else {
        panic!("heightfield stock rail was not a line");
    };
    let dz = 2_f64.powi(-41);
    start.z += dz;
    end.z += dz;
    assert_ne!(authored.edges[0].curve, stock.edges[0].curve);
    assert!(matches!(
        same_heightfield_parent(&authored, &stock),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason })
            if reason.contains("not the exact canonical rail")
    ));
    assert!(cut_closed(&authored, &vertical_cutter(0.)).is_err());
}

#[test]
fn waveb_curved_closed_cap_exact_ownership_step_and_moments() {
    use crate::brep::v2::{measure::volume_centroid, sweep_extrude::create_heightfield_solid};
    let points = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        4. * i as f64,
                        6. * j as f64,
                        3. + i as f64 + (i == 1 && j == 1) as u8 as f64,
                    ),
                    1.,
                )
            })
        })
        .collect();
    let k = vec![0., 0., 0., 1., 1., 1.];
    let roof = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, points).unwrap();
    let source =
        create_heightfield_solid(id("curved-stock"), Plane::xy(), 8., 12., &roof, TOL).unwrap();
    let cutter = vertical_cutter(0.);
    let r = cut_closed(&source, &cutter).unwrap().unwrap();
    let mut world = vec![];
    for (i, b) in r.bodies.iter().enumerate() {
        validate(b, TOL).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        let m = volume_centroid(b, TOL).unwrap();
        assert!((m.volume - 592. / 3.).abs() < 1e-10);
        let expected = Vec3::new(
            160. / 37.,
            if i == 0 { 447. / 148. } else { 1329. / 148. },
            3879. / 1850.,
        );
        assert!(m.centroid.distance(expected) < 1e-10);
        let co = b
            .coedges
            .iter()
            .find(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .unwrap();
        let twin = b
            .coedges
            .iter()
            .find(|t| Some(&t.id) == co.twin.as_ref())
            .unwrap();
        assert_eq!((&twin.edge, twin.twin.as_ref()), (&co.edge, Some(&co.id)));
        let e = edge(b, co).unwrap();
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            panic!("cut used a chord")
        };
        let mut cp = curve
            .control_points
            .iter()
            .map(|c| b.placement.world_point(c.pos).unwrap())
            .collect::<Vec<_>>();
        if cp[0].x > cp[2].x {
            cp.reverse();
        }
        assert_eq!(
            cp,
            vec![
                Vec3::new(0., 6., 3.),
                Vec3::new(4., 6., 4.5),
                Vec3::new(8., 6., 5.)
            ]
        );
        world.push(cp);
        for ap in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(b, ap).unwrap();
            assert!(text.contains("MANIFOLD_SOLID_BREP(") && !text.contains("FACETED_BREP("));
            assert_eq!(read_step(&text).unwrap(), *b);
        }
        let display=crate::brep::v2::tessellate::tessellate(b,0.02).unwrap();
        assert_eq!(display.triangle_face_ids.len(),display.mesh.triangle_count());
        assert_eq!(display.edge_segment_ids.len()*2,display.mesh.edges.len());
        let owns=|id:&FaceId,p:[f32;3]| display.mesh.indices.chunks_exact(3).zip(&display.triangle_face_ids).any(|(t,f)|f==id && t.iter().any(|&idx|display.mesh.positions[idx as usize]==p));
        let roof=b.faces.iter().find(|f|matches!(f.surface,Surface3D::NurbsSurface{..})).unwrap();
        let seam:Vec<_>=display.edge_segment_ids.iter().zip(display.mesh.edges.chunks_exact(2)).filter(|(id,_)|**id==e.id).collect();
        assert!(seam.len()>2);
        assert!(seam.iter().all(|(_,x)| x.iter().all(|&p|owns(&r.cut_faces[i],p) && owns(&roof.id,p))));
        let mut broken = b.clone();
        for c in &mut broken.coedges {
            if let PCurve2D::NurbsCurve {
                control_points: p, ..
            } = &mut c.pcurve
            {
                p[1].position[1] = p[1].position[1].next_up();
            }
        }
        assert!(validate(&broken, TOL).is_err());
        let mut broken = b.clone();
        for e in &mut broken.edges {
            if let Curve3D::NurbsCurve { curve } = &mut e.curve {
                curve.control_points[1].pos.z = 4.;
            }
        }
        assert!(validate(&broken, TOL).is_err());
    }
    assert_eq!(world[0], world[1]);
}

#[path = "mixed_curved_window_tests.rs"]
mod curved_window_tests;

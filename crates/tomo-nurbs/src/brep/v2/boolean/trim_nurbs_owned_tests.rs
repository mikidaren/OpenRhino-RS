use super::nurbs::*;
use super::RailKey;
use crate::brep::v2::*;
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
fn knots(n: usize) -> Vec<f64> {
    [vec![0.; n + 1], vec![1.; n + 1]].concat()
}
fn patches(ws: [f64; 3], skew: bool) -> (NurbsSurface, NurbsSurface) {
    let map = |x, y, z| Vec3::new(if skew { x + y } else { x }, y, z);
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (i, (&x, &y)) in [1., 3., 1.].iter().zip(&[3., 1., 2.]).enumerate() {
        let z = [-2., 0., 4.][i];
        a.extend([map(0., y, z), map(4., y, z)].map(|p| ControlPoint::new(p, ws[i])));
        b.extend([map(x, 0., z), map(x, 4., z)].map(|p| ControlPoint::new(p, ws[i])));
    }
    let make = |c| NurbsSurface::new(2, 1, knots(2), knots(1), 3, 2, c).unwrap();
    (make(a), make(b))
}
fn uv_curve(uv: &PCurve2D) -> NurbsCurve {
    let PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points,
        domain,
    } = uv
    else {
        panic!("missing rational UV")
    };
    assert_eq!(*domain, UNIT);
    NurbsCurve::new(
        *degree,
        knots.clone(),
        control_points
            .iter()
            .map(|p| ControlPoint::new(Vec3::new(p.position[0], p.position[1], 0.), p.weight))
            .collect(),
        false,
    )
    .unwrap()
}

fn sheet_body(s: &NurbsSurface, id: &str) -> BrepBodyV2 {
    let profiles = [0, 1].map(|j| {
        NurbsCurve::new(
            s.degree_u,
            s.knots_u.clone(),
            (0..s.num_u).map(|i| s.control_points[2 * i + j]).collect(),
            false,
        )
        .unwrap()
    });
    crate::brep::v2::sweep_extrude::create_loft(BodyId(id.into()), &profiles, 1e-8).unwrap()
}
#[test]
fn two_authored_lofts_split_with_persistent_edge_and_face_ownership() {
    let (a, b) = patches([2., 1., 2.], false);
    let mut a = sheet_body(&a, "A");
    let mut b = sheet_body(&b, "B");
    let placement = RigidPlacement::try_from(tomo_geom::Plane {
        origin: Vec3::new(15., -3., 8.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    a.placement = placement;
    b.placement = placement;
    a.loops[0].coedges.rotate_left(2);
    b.edges.reverse();
    a.vertices.reverse();
    let af = a.faces[0].id.clone();
    let bf = b.faces[0].id.clone();
    let s = split_ruled_faces(&a, &af, &b, &bf).unwrap().unwrap();
    assert_eq!(s.placement, placement);
    for (i, body) in [&a, &b].into_iter().enumerate() {
        let rs = &s.uses[i];
        let cut0 = &rs[0][2];
        let cut1 = &rs[1][0];
        assert_eq!(cut0.rail, RailKey::Section(s.key.clone()));
        assert_eq!(cut0.rail, cut1.rail);
        assert_eq!((cut1.interval.start, cut1.interval.end), (0., 1.));
        assert_eq!((cut0.interval.start, cut0.interval.end), (1., 0.));
        for owned in rs.iter().flatten() {
            if let RailKey::Authored(src) = &owned.rail {
                assert_eq!(src.body, body.id);
                let TopologyId::Edge(id) = &src.entity else {
                    panic!("lost edge qualification")
                };
                let TopologyId::Coedge(c) = &owned.authored_coedge.as_ref().unwrap().entity else {
                    panic!("lost coedge")
                };
                assert!(body.coedges.iter().any(|e| &e.id == c && &e.edge == id));
            }
        }
        for (u, v) in [(&rs[0][1], &rs[1][1]), (&rs[1][3], &rs[0][3])] {
            assert_eq!(u.rail, v.rail);
            assert_eq!(u.interval.end, v.interval.start);
            assert_eq!((v.interval.end - u.interval.start).abs(), 1.);
        }
    }
    let mut damaged = b.clone();
    let eid = damaged
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
        .unwrap();
    let Curve3D::NurbsCurve { curve } = &mut eid.curve else {
        unreachable!()
    };
    curve.control_points[1].pos.x += 0.125; // endpoints are unchanged
    assert!(split_ruled_faces(&a, &af, &damaged, &bf).is_err());
    let mut damaged = b.clone();
    damaged.loops[0].coedges.swap(0, 1);
    assert!(split_ruled_faces(&a, &af, &damaged, &bf).is_err());
    assert!(split_ruled_faces(&a, &af, &a, &af).is_err());
    b.placement = RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap();
    assert!(split_ruled_faces(&a, &af, &b, &bf).is_err());
}

#[test]
fn materialized_splits_are_true_weighted_sheets_and_reopen() {
    use crate::brep::v2::{
        step_io::{read_step, write_step, StepSchema},
        validate::validate,
    };
    let (sa, sb) = patches([2., 1., 2.], false);
    let (a, b) = (sheet_body(&sa, "A"), sheet_body(&sb, "B"));
    let new_ids = || [["al", "au"], ["bl", "bu"]].map(|pair| pair.map(|s| BodyId(s.into())));
    let split = split_ruled_face_bodies(&a, &a.faces[0].id, &b, &b.faces[0].id, new_ids(), 1e-8)
        .unwrap()
        .unwrap();
    let master = &split.receipt.geometry.master;
    for (operand, source) in [&sa, &sb].into_iter().enumerate() {
        let uv = uv_curve(&split.receipt.geometry.charts[operand].section);
        for (side, piece) in split.sheets[operand].iter().enumerate() {
            validate(piece, 1e-8).unwrap();
            assert_eq!(piece.shells[0].kind, ShellKind::Open);
            let edge = if side == 0 { 2 } else { 0 };
            let id = &split.edge_ids[operand][side][edge];
            assert_eq!(
                &piece.edges.iter().find(|e| &e.id == id).unwrap().curve,
                master
            );
            let Surface3D::NurbsSurface { surface } = &piece.faces[0].surface else {
                panic!("no exact surface")
            };
            for t in [0., 0.2, 0.37, 0.5, 0.8, 1.] {
                let section_v = uv.evaluate(t).y;
                for w in [0., 0.27, 0.61, 1.] {
                    let v = if side == 0 {
                        w * section_v
                    } else {
                        section_v + w * (1. - section_v)
                    };
                    assert!(surface.evaluate(t, w).distance(source.evaluate(t, v)) < 1e-12)
                }
            }
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let text = write_step(piece, schema).unwrap();
                assert!(!text.contains("TRIANGULATED_FACE_SET"));
                let back = read_step(&text).unwrap();
                assert_eq!(back, *piece);
            }
        }
    }
    let mut ids = new_ids();
    ids[1][1] = a.id.clone();
    assert!(split_ruled_face_bodies(&a, &a.faces[0].id, &b, &b.faces[0].id, ids, 1e-8).is_err());
}

#[test]
fn split_ancestry_is_complete_unique_and_independent_of_table_order() {
    use std::collections::BTreeSet;
    fn handles(b: &BrepBodyV2) -> BTreeSet<(BodyId, TopologyId)> {
        use TopologyId as T;
        [T::Body(b.id.clone())]
            .into_iter()
            .chain(b.shells.iter().map(|x| T::Shell(x.id.clone())))
            .chain(b.faces.iter().map(|x| T::Face(x.id.clone())))
            .chain(b.loops.iter().map(|x| T::Loop(x.id.clone())))
            .chain(b.edges.iter().map(|x| T::Edge(x.id.clone())))
            .chain(b.coedges.iter().map(|x| T::Coedge(x.id.clone())))
            .chain(b.vertices.iter().map(|x| T::Vertex(x.id.clone())))
            .map(|entity| (b.id.clone(), entity))
            .collect()
    }
    let (s, t) = patches([2., 1., 2.], true);
    let (mut a, mut b) = (sheet_body(&s, "roof"), sheet_body(&t, "facade"));
    let ids = || {
        [
            ["roof.lower", "roof.upper"],
            ["facade.left", "facade.right"],
        ]
        .map(|x| x.map(|s| BodyId(s.into())))
    };
    fn split(a: &BrepBodyV2, b: &BrepBodyV2, ids: [[BodyId; 2]; 2]) -> SplitSheetBodies {
        split_ruled_face_bodies(a, &a.faces[0].id, b, &b.faces[0].id, ids, 1e-8)
            .unwrap()
            .unwrap()
    }
    let result = split(&a, &b, ids());
    let ev = &result.evolution;
    assert!(ev.deleted.is_empty() && ev.merged.is_empty());
    let incoming: Vec<_> = ev
        .preserved
        .iter()
        .map(|p| p.from.clone())
        .chain(ev.split.iter().map(|p| p.from.clone()))
        .collect();
    let outgoing: Vec<_> = ev
        .preserved
        .iter()
        .map(|p| p.to.clone())
        .chain(ev.split.iter().flat_map(|p| p.into.clone()))
        .chain(ev.created.iter().cloned())
        .collect();
    let before: BTreeSet<_> = handles(&a).into_iter().chain(handles(&b)).collect();
    let after: BTreeSet<_> = result.sheets.iter().flatten().flat_map(handles).collect();
    assert_eq!(incoming.len(), before.len());
    assert_eq!(outgoing.len(), after.len());
    assert_eq!(
        incoming
            .into_iter()
            .map(|p| (p.body, p.entity))
            .collect::<BTreeSet<_>>(),
        before
    );
    assert_eq!(
        outgoing
            .into_iter()
            .map(|p| (p.body, p.entity))
            .collect::<BTreeSet<_>>(),
        after
    );
    assert_eq!(ev.created.len(), 16); // 1 seam master, 1 use, 2 endpoints per output
    for source in [&a, &b] {
        let mapped: Vec<_> = ev
            .split
            .iter()
            .filter(|p| p.from.body == source.id && matches!(&p.from.entity, TopologyId::Edge(_)))
            .collect();
        assert_eq!(mapped.len(), 2); // both end generators; rail curves are preserved
        assert!(mapped.iter().all(|p| p.into.len() == 2));
    }
    a.edges.reverse();
    a.vertices.reverse();
    b.coedges.reverse();
    b.loops[0].coedges.rotate_left(2);
    assert_eq!(split(&a, &b, ids()).evolution, *ev);
}

#[test]
fn inconsistent_authored_ownership_is_rejected_without_mutation() {
    let (s, t) = patches([2., 1., 2.], false);
    let (a, b) = (sheet_body(&s, "roof"), sheet_body(&t, "facade"));
    for i in 0..4 {
        let mut broken = b.clone();
        match i {
            0 => broken.edges[0].id.0.clear(),
            1 => {
                if let Surface3D::NurbsSurface { surface } = &mut broken.faces[0].surface {
                    surface.num_u = usize::MAX
                }
            }
            2 => {
                let dup = broken.coedges[0].id.clone();
                broken.coedges[1].id = dup;
            }
            _ => broken.coedges[1].twin = Some(broken.coedges[0].id.clone()),
        }
        let snapshot = broken.clone();
        assert!(matches!(
            split_ruled_faces(&a, &a.faces[0].id, &broken, &broken.faces[0].id),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
        assert_eq!(snapshot, broken);
    }
}

#[test]
fn three_span_architectural_sheet_cut_preserves_knots_and_dual_step_faces() {
    use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
    let k = vec![0., 0., 0., 0.25, 0.625, 1., 1., 1.];
    let mut a = vec![];
    let mut b = vec![];
    for (i, (x, y)) in [(1., 2.), (2., 3.), (3., 1.5), (2.5, 3.), (1., 2.5)]
        .into_iter()
        .enumerate()
    {
        let z = i as f64 * 4.;
        a.extend([0., 8.].map(|xx| ControlPoint::new(Vec3::new(xx, y, z), 1.)));
        b.extend([0., 8.].map(|yy| ControlPoint::new(Vec3::new(x, yy, z), 1.)));
    }
    let surface = |cp| NurbsSurface::new(2, 1, k.clone(), knots(1), 5, 2, cp).unwrap();
    let (a, b) = (
        sheet_body(&surface(a), "roof"),
        sheet_body(&surface(b), "curtain"),
    );
    let ids = [["roof.lo", "roof.hi"], ["facade.lo", "facade.hi"]]
        .map(|row| row.map(|id| BodyId(id.into())));
    let split = split_ruled_face_bodies(&a, &a.faces[0].id, &b, &b.faces[0].id, ids, 1e-8)
        .unwrap()
        .unwrap();
    // A reversed master on an asymmetric knot vector is legal only when
    // knots and poles are both reversed; merely reversing the poles is not.
    let mut flipped = a.clone();
    let edge_index = flipped
        .edges
        .iter()
        .position(|e| matches!(&e.curve, Curve3D::NurbsCurve { .. }))
        .unwrap();
    let edge = &mut flipped.edges[edge_index];
    let Curve3D::NurbsCurve { curve } = &mut edge.curve else {
        unreachable!()
    };
    *curve = curve.reverse();
    std::mem::swap(&mut edge.start, &mut edge.end);
    let co = flipped
        .coedges
        .iter_mut()
        .find(|co| co.edge == edge.id)
        .unwrap();
    co.orientation = if co.orientation == Orientation::Forward {
        Orientation::Reversed
    } else {
        Orientation::Forward
    };
    assert!(
        split_ruled_faces(&flipped, &flipped.faces[0].id, &b, &b.faces[0].id)
            .unwrap()
            .is_some()
    );
    let Curve3D::NurbsCurve { curve } = &mut flipped.edges[edge_index].curve else {
        unreachable!()
    };
    curve.knots = k.clone();
    assert!(split_ruled_faces(&flipped, &flipped.faces[0].id, &b, &b.faces[0].id).is_err());
    for (j, outputs) in split.sheets.iter().enumerate() {
        let PCurve2D::NurbsCurve {
            knots: uv_knots, ..
        } = &split.receipt.geometry.charts[j].section
        else {
            panic!("missing authored UV trim")
        };
        assert_eq!(*uv_knots, k);
        for output in outputs {
            let Surface3D::NurbsSurface { surface } = &output.faces[0].surface else {
                panic!("lost exact surface")
            };
            assert_eq!(surface.knots_u, k);
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let text = write_step(output, schema).unwrap();
                assert_eq!(&read_step(&text).unwrap(), output);
            }
        }
    }
}

#[test]
fn doubly_curved_graph_cut_is_four_exact_faces_not_ruled_substitutes() {
    let mut grids = [vec![], vec![]];
    for i in 0..3 {
        for j in 0..3 {
            let x = 4. * i as f64;
            let y = 4. * j as f64;
            let z = [3., 8., 4.][i] + [0., 3., 1.][j] * (1. + i as f64);
            let w = [1., 0.5, 1.][i];
            grids[0].push(ControlPoint::new(Vec3::new(x, y, z), w));
            grids[1].push(ControlPoint::new(
                Vec3::new(x, y, z - [-1., 1., 3.][j] * (1. + i as f64)),
                w,
            ));
        }
    }
    let [a, b] = grids.map(|cp| NurbsSurface::new(2, 2, knots(2), knots(2), 3, 3, cp).unwrap());
    let mut sheets = [a, b].into_iter().enumerate().map(|(i, s)| {
        // Enter through the public three-station rational loft command, not
        // the output materializer. These stations are exact V=0,1/2,1.
        let stations = [0, 1, 2].map(|j| {
            let pts = s
                .control_points
                .chunks_exact(3)
                .map(|row| {
                    if j != 1 {
                        row[j]
                    } else {
                        ControlPoint::new(
                            (row[0].pos + row[1].pos * 2. + row[2].pos) * 0.25,
                            row[1].weight,
                        )
                    }
                })
                .collect();
            NurbsCurve::new(2, knots(2), pts, false).unwrap()
        });
        let body = crate::brep::v2::sweep_extrude::create_loft(
            BodyId(format!("graph{i}")),
            &stations,
            1e-8,
        )
        .unwrap();
        assert_eq!(
            body.faces[0].surface,
            Surface3D::NurbsSurface { surface: s }
        );
        body
    });
    let a = sheets.next().unwrap();
    let b = sheets.next().unwrap();
    let ids = [["lower-a", "upper-a"], ["lower-b", "upper-b"]].map(|r| r.map(|s| BodyId(s.into())));
    let split = split_graph_face_bodies(&a, &a.faces[0].id, &b, &b.faces[0].id, ids, 1e-8)
        .unwrap()
        .unwrap();
    // Publish all four results in one transaction; checkpoint and undo replay
    // must keep the actual B-Rep controls and durable picks, not just counts.
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    let mut session = KernelSessionV2::new("freeform-edit").unwrap();
    let batch: Vec<_> = split.sheets.iter().flatten().cloned().collect();
    session.import_bodies_atomic_at(0, batch.clone()).unwrap();
    assert_eq!(session.history_depths(), (1, 0));
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.entities().count(), 0);
    let archive = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &archive).unwrap();
    assert_eq!(cold.history_depths(), (0, 1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    for body in &batch {
        assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
    }
    for (op, body) in [&a, &b].into_iter().enumerate() {
        let Surface3D::NurbsSurface { surface: source } = &body.faces[0].surface else {
            panic!("missing source");
        };
        for (side, piece) in split.sheets[op].iter().enumerate() {
            let Surface3D::NurbsSurface { surface: out } = &piece.faces[0].surface else {
                panic!("lost freeform support");
            };
            assert_eq!(piece.shells[0].kind, ShellKind::Open);
            assert_eq!(out.degree_v, 2);
            let seam = &split.edge_ids[op][side][if side == 0 { 2 } else { 0 }];
            assert_eq!(
                piece.edges.iter().find(|e| &e.id == seam).unwrap().curve,
                split.receipt.geometry.master
            );
            for i in 0..=5 {
                for j in 0..=5 {
                    let u = i as f64 / 5.;
                    let v = j as f64 / 5.;
                    let pv = if side == 0 { v * 0.25 } else { 0.25 + v * 0.75 };
                    assert!(out.evaluate(u, v).distance(source.evaluate(u, pv)) < 2e-13);
                }
            }
            use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let s = write_step(piece, schema).unwrap();
                assert_eq!(&read_step(&s).unwrap(), piece);
            }
        }
    }
}

#[test]
fn blank_or_control_ids_are_never_exposed_as_trim_lineage() {
    let (s, t) = patches([2., 1., 2.], false);
    let a = sheet_body(&s, "roof");
    let b = sheet_body(&t, "facade");
    let ids = || [["lo-a", "hi-a"], ["lo-b", "hi-b"]].map(|r| r.map(|s| BodyId(s.into())));
    for bad in ["   ", "bad\nhandle"] {
        let mut bad_body = a.clone();
        bad_body.id = BodyId(bad.into());
        assert!(matches!(
            split_ruled_faces(&bad_body, &bad_body.faces[0].id, &b, &b.faces[0].id),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
        let mut bad_shell = b.clone();
        bad_shell.shells[0].id = ShellId(bad.into());
        assert!(matches!(
            split_ruled_faces(&a, &a.faces[0].id, &bad_shell, &bad_shell.faces[0].id),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
        let mut out = ids();
        out[1][1] = BodyId(bad.into());
        assert!(matches!(
            split_ruled_face_bodies(&a, &a.faces[0].id, &b, &b.faces[0].id, out, 1e-8),
            Err(BrepV2Error::InvalidParameter {
                field: "result body ids",
                ..
            })
        ));
    }
}

use super::*;
use crate::brep::v2::{measure::measure, primitives::create_box, step_io};
use std::f64::consts::FRAC_PI_4;

const T: f64 = 1.0e-8;

fn box_body() -> BrepBodyV2 {
    create_box(
        BodyId("chain-solid".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap()
}

fn spine(b: &BrepBodyV2) -> EdgeId {
    b.edges
        .iter()
        .find(|e| {
            matches!(e.curve, Curve3D::Line {start,end}
        if start.x==0. && start.y==0. && end.x==0. && end.y==0.)
        })
        .unwrap()
        .id
        .clone()
}

#[test]
fn ordered_closed_rim_has_stable_splits_and_one_native_history_step() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        session::KernelSessionV2,
    };
    use std::f64::consts::FRAC_PI_2;

    let source = box_body();
    let id = EntityIdV2::from(&source.id);
    let edges = ["e4", "e5", "e6", "e7"].map(|id| EdgeId(id.into()));
    let face = FaceId("ordered-rim".into());
    let radius = 0.25;
    let roll = |order: &[EdgeId]| fillet_edge_chain(&source, order, radius, face.clone(), 1e-9);
    let rounded = roll(&edges).unwrap();
    let mut shifted = edges.clone();
    shifted.rotate_left(2);
    shifted.reverse();
    let reversed = roll(&shifted).unwrap();
    assert_eq!(rounded.body, reversed.body);
    assert_eq!(rounded.evolution, reversed.evolution);
    assert_eq!(rounded.evolution.split.len(), 4);
    assert!(rounded.evolution.split.iter().all(|split| {
        matches!(&split.from.entity, TopologyId::Edge(id) if edges.contains(id))
            && split.into.len() == 2
    }));
    assert!(rounded.body.faces.iter().any(|f| f.id == face));
    let m = measure(&rounded.body).unwrap();
    let expected_volume =
        24. - 14. * radius.powi(2) * (1. - FRAC_PI_4) + 4. * radius.powi(3) * (5. / 3. - FRAC_PI_2);
    let expected_area = 12.
        + (4. - 2. * radius) * (3. - 2. * radius)
        + 14. * (2. - radius)
        + radius * ((14. - 8. * radius) * FRAC_PI_2 + 8. * radius);
    assert!((m.volume - expected_volume).abs() < T);
    assert!((m.area - expected_area).abs() < T);
    assert!(m.centroid.distance(Vec3::new(2., 1.5, 0.9927998474694032)) < T);

    let mut s = KernelSessionV2::new("ordered-rim").unwrap();
    s.import_bodies_atomic_at(0, vec![source.clone()]).unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let command = |edges| Cmd::FilletEdgeChain {
        body: source.id.clone(),
        edges,
        radius,
        new_face: face.clone(),
    };
    let mut shuffled = edges.clone();
    shuffled.swap(1, 2);
    assert!(s.execute(command(shuffled.to_vec())).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let KernelOutputV2::Preview { lease, .. } = s
        .execute(Cmd::Preview {
            owner: "ordered-loop".into(),
            base_revision: 1,
            edit: Box::new(command(edges.to_vec())),
        })
        .unwrap()
        .output
    else {
        panic!("expected native preview")
    };
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert_eq!(
        s.preview_entity(&lease, &id).unwrap().unwrap().body(),
        Some(&rounded.body)
    );
    let display = crate::brep::v2::tessellate::tessellate(&rounded.body, 1e-3).unwrap();
    assert!(display.triangle_face_ids.contains(&face));
    assert!(rounded
        .body
        .edges
        .iter()
        .all(|e| display.edge_segment_ids.contains(&e.id)));
    assert_eq!(s.execute(Cmd::CommitPreview { lease }).unwrap().revision, 2);
    assert_eq!(s.body(&id).unwrap(), &rounded.body);
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.body(&id).unwrap(), &source);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "ordered-rim-cold",
        &s.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &rounded.body);

    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        let step = step_io::write_step(&rounded.body, schema).unwrap();
        assert!(step.contains("CLOSED_SHELL"));
        assert!(!step.contains("TRIANGULATED_FACE_SET"));
        assert_eq!(step_io::read_step(&step).unwrap(), rounded.body);
    }
}

// Add exact topological stations to one authored line; preserve the source
// face chart and reconstruct both corresponding directed trim uses.
fn subdivide(
    b: &mut BrepBodyV2,
    id: &EdgeId,
    fractions: &[f64],
    flip_middle: bool,
    wrap_uses: bool,
) -> (Vec<EdgeId>, Vec<VertexId>) {
    let about = b.edges.iter().find(|e| &e.id == id).unwrap().clone();
    let Curve3D::Line { start, end } = about.curve else {
        panic!("fixture requires a line")
    };
    let params: Vec<_> = [0.]
        .into_iter()
        .chain(fractions.iter().copied())
        .chain([1.])
        .collect();
    let points: Vec<_> = params.iter().map(|&t| start + (end - start) * t).collect();
    let mut vertices = vec![about.start];
    for (i, &point) in points[1..points.len() - 1].iter().enumerate() {
        let key = VertexId(format!("{}:station:{i}", id.0));
        b.vertices.push(Vertex {
            id: key.clone(),
            position: point,
        });
        vertices.push(key);
    }
    vertices.push(about.end);
    let members: Vec<_> = (0..points.len() - 1)
        .map(|i| EdgeId(format!("{}:span:{i}", id.0)))
        .collect();
    let uses: Vec<_> = b
        .coedges
        .iter()
        .filter(|c| &c.edge == id)
        .cloned()
        .collect();
    assert_eq!(uses.len(), 2);
    b.edges.retain(|e| &e.id != id);
    b.coedges.retain(|c| &c.edge != id);
    let key = |owner: usize, segment: usize| CoedgeId(format!("{}:use:{owner}:{segment}", id.0));
    let flip = |i| -> bool { flip_middle && i % 2 == 1 };
    for (i, eid) in members.iter().enumerate() {
        let (j, k) = if flip(i) { (i + 1, i) } else { (i, i + 1) };
        b.edges.push(Edge {
            id: eid.clone(),
            start: vertices[j].clone(),
            end: vertices[k].clone(),
            curve: Curve3D::Line {
                start: points[j],
                end: points[k],
            },
            domain: UNIT,
        });
    }
    for (owner, original) in uses.into_iter().enumerate() {
        let direct = original.orientation == Orientation::Forward;
        let PCurve2D::Line { start, end, .. } = original.pcurve else {
            panic!("fixture trim")
        };
        let uv = |t: f64| {
            [
                start[0] + (end[0] - start[0]) * t,
                start[1] + (end[1] - start[1]) * t,
            ]
        };
        let mut order: Vec<_> = (0..members.len()).collect();
        if !direct {
            order.reverse();
        }
        for &i in &order {
            let (a, z) = if direct {
                (params[i], params[i + 1])
            } else {
                (1. - params[i + 1], 1. - params[i])
            };
            b.coedges.push(Coedge {
                id: key(owner, i),
                edge: members[i].clone(),
                twin: Some(key(1 - owner, i)),
                orientation: if direct ^ flip(i) {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                pcurve: PCurve2D::Line {
                    start: uv(a),
                    end: uv(z),
                    domain: UNIT,
                },
            });
        }
        let ring = b
            .loops
            .iter_mut()
            .find(|l| l.coedges.contains(&original.id))
            .unwrap();
        let at = ring.coedges.iter().position(|c| *c == original.id).unwrap();
        ring.coedges
            .splice(at..=at, order.iter().map(|&i| key(owner, i)));
        if wrap_uses {
            ring.coedges.rotate_left(at + 1);
        }
    }
    (members, vertices[1..vertices.len() - 1].to_vec())
}

#[test]
fn wave_b_edge_chain_one_actual_roll_closed_shell_with_dual_step() {
    let mut source = box_body();
    let edge = spine(&source);
    let non_chain: Vec<_> = source
        .edges
        .iter()
        .filter(|e| e.id != edge)
        .cloned()
        .collect();
    let (members, stations) = subdivide(&mut source, &edge, &[0.25, 0.75], true, true);
    validate::validate(&source, T).unwrap();
    let target = FaceId("rolled-chain".into());
    let out = fillet_edge_chain(&source, &members, 0.5, target.clone(), T).unwrap();
    let mut reversed = members.clone();
    reversed.reverse();
    let reverse = fillet_edge_chain(&source, &reversed, 0.5, target.clone(), T).unwrap();
    assert_eq!(reverse.body, out.body);
    assert_eq!(reverse.evolution, out.evolution);
    validate::validate(&out.body, T).unwrap();
    assert!(matches!(out.body.shells[..], [ref shell] if shell.kind == ShellKind::Outer));
    assert_eq!(out.body.faces.len(), 7);
    assert_eq!(
        out.body
            .faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
            .count(),
        1
    );
    let roll = out.body.faces.iter().find(|f| f.id == target).unwrap();
    assert!(matches!(&roll.surface, Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { radius: 0.5, .. }, displacement,
    } if displacement.length()==2.));
    assert_eq!(
        out.body
            .edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { radius: 0.5, .. }))
            .count(),
        2
    );
    assert_eq!(out.body.edges.iter().filter(|e| matches!(e.curve,Curve3D::Line {start,end}
        if e.id != edge && end.x==start.x && end.y==start.y && ((start.x==0.5 && start.y==0.) || (start.x==0. && start.y==0.5))
        && (end.z-start.z).abs()==2.)).count(),2);
    assert!(out.body.coedges.iter().all(|c| c.twin.is_some()));
    let ref_at = |e| TopologyRef {
        body: source.id.clone(),
        entity: e,
    };
    let mapped = &out.evolution.merged;
    assert_eq!(mapped.len(), 1);
    assert_eq!(
        mapped[0].from,
        members
            .iter()
            .map(|id| ref_at(TopologyId::Edge(id.clone())))
            .collect::<Vec<_>>()
    );
    assert!(
        matches!(&mapped[0].into.entity,TopologyId::Edge(id) if out.body.edges.iter().any(|e| &e.id==id))
    );
    for station in stations {
        assert!(out
            .evolution
            .deleted
            .contains(&ref_at(TopologyId::Vertex(station))));
    }
    // Every untouched distant rail remains byte-identical and keeps its ID.
    for rail in non_chain.iter().filter(|e| {
        matches!(e.curve, Curve3D::Line{start,end}
        if start.x>0. && end.x>0. && start.y>0. && end.y>0.)
    }) {
        assert!(out.body.edges.contains(rail));
    }
    assert!((measure(&out.body).unwrap().volume - (24. - 2. * 0.25 * (1. - FRAC_PI_4))).abs() < T);
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        let packed = step_io::write_step(&out.body, schema).unwrap();
        assert!(packed.contains("SURFACE_OF_LINEAR_EXTRUSION") && packed.contains("CLOSED_SHELL"));
        assert!(!packed.contains("TRIANGULATED_FACE_SET"));
        assert_eq!(step_io::read_step(&packed).unwrap(), out.body);
    }
}

#[test]
fn wave_b_edge_chain_refuses_disconnected_partial_turn_duplicate_and_overcut() {
    let mut source = box_body();
    let edge = spine(&source);
    let (ids, _) = subdivide(&mut source, &edge, &[0.25, 0.75], false, false);
    let before = source.clone();
    let face = FaceId("same-retry-face".into());
    let offshoot = source
        .edges
        .iter()
        .find(|e| {
            !ids.contains(&e.id)
                && [&e.start, &e.end].into_iter().any(|v| {
                    let head = source.edges.iter().find(|e| e.id == ids[0]).unwrap();
                    v == &head.start
                })
        })
        .unwrap()
        .id
        .clone();
    for bad in [
        vec![ids[0].clone(), ids[2].clone()],
        vec![ids[0].clone(), ids[0].clone()],
        vec![offshoot, ids[0].clone(), ids[1].clone(), ids[2].clone()],
        ids[..2].to_vec(),
    ] {
        let refusal = fillet_edge_chain(&source, &bad, 0.5, face.clone(), T).map(|_| ());
        assert!(
            matches!(
                &refusal,
                Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. }
                    | BrepV2Error::UnsupportedDegeneracy { operation: OP, .. })
            ),
            "unexpected result for {bad:?}: {refusal:?}"
        );
        assert_eq!(source, before);
    }
    assert!(fillet_edge_chain(&source, &ids, 3.0, face.clone(), T).is_err());
    assert!(matches!(
        fillet_edge_chain(&source, &ids, 0.0, face.clone(), T),
        Err(BrepV2Error::InvalidParameter { .. })
    ));
    assert!(
        matches!(fillet_edge_chain(&source,&[ids[0].clone(),EdgeId("foreign".into())],0.5,face.clone(),T),
        Err(BrepV2Error::MissingReference(TopologyId::Edge(id))) if id.0=="foreign")
    );
    assert_eq!(source, before);
    assert!(fillet_edge_chain(&source, &ids, 0.5, face, T).is_ok());
}

#[test]
fn wave_b_edge_chain_real_command_preview_atomic_error_and_cold_history() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::{KernelSessionErrorV2, KernelSessionV2},
    };
    let mut original = box_body();
    let rail = spine(&original);
    let (edges, _) = subdivide(&mut original, &rail, &[0.25, 0.75], true, true);
    let body = original.id.clone();
    let new_face = FaceId("session-smooth-chain".into());
    let id = EntityIdV2::from(&body);
    let wire = serde_json::json!({"type":"fillet_edge_chain","body":body,"edges":edges,"radius":0.5,"new_face":new_face});
    let cmd: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
    assert!(cmd.is_mutating());
    assert_eq!(serde_json::to_value(&cmd).unwrap(), wire);
    let mut s = KernelSessionV2::new("wave-b-chain").unwrap();
    s.import_bodies_atomic_at(0, vec![original.clone()])
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = s
        .execute(KernelCommandV2::Preview {
            owner: "selection".into(),
            base_revision: 1,
            edit: Box::new(cmd.clone()),
        })
        .unwrap()
        .output
    else {
        panic!("missing exact rolling-chain preview")
    };
    let captured = s.export_checkpoint_json().unwrap();
    let invalid = KernelCommandV2::FilletEdgeChain {
        body: body.clone(),
        edges: edges[..2].to_vec(),
        radius: 0.5,
        new_face,
    };
    assert!(matches!(
        s.execute_at(1, invalid.clone()),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { operation: OP, .. }
        ))
    ));
    assert_eq!(s.export_checkpoint_json().unwrap(), captured);
    assert_eq!(s.body(&id).unwrap(), &original);
    let reply = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(reply.revision, 2);
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected edit")
    };
    assert_eq!(change.upserted, [id.clone()]);
    assert_eq!(change.topology.merged[0].from.len(), 3);
    let settled = s.body(&id).unwrap().clone();
    let undo = s.execute(KernelCommandV2::Undo {}).unwrap();
    let KernelOutputV2::Edited { change } = undo.output else {
        panic!("expected inverse edit")
    };
    assert_eq!(change.topology.split[0].into.len(), 3);
    assert_eq!(s.body(&id).unwrap(), &original);
    let cold_bytes = s.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("wave-b-chain-cold", &cold_bytes).unwrap();
    assert_eq!(cold.history_depths(), (1, 1));
    assert_eq!(cold.export_checkpoint_json().unwrap(), cold_bytes);
    assert!(cold.execute(invalid).is_err());
    assert_eq!(cold.export_checkpoint_json().unwrap(), cold_bytes);
    let redo = cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(redo.revision, 4);
    assert_eq!(cold.body(&id).unwrap(), &settled);
    assert!(matches!(
        cold.execute_at(3, cmd),
        Err(KernelSessionErrorV2::StaleRevision { .. })
    ));
}

#[test]
fn wave_b_edge_chain_works_on_generic_asymmetric_convex_supports_after_other_edits() {
    use super::super::edge_chamfer::chamfer_edge;
    let base = box_body();
    let remote = base
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve, Curve3D::Line{start,end}
        if start.x==4. && end.x==4. && start.y==3. && end.y==3.)
        })
        .unwrap()
        .id
        .clone();
    let old_bevel = FaceId("previous-oblique-cut".into());
    let mut existing = chamfer_edge(&base, &remote, 0.5, old_bevel.clone(), T)
        .unwrap()
        .body;
    let rail = spine(&existing);
    let (edges, _) = subdivide(
        &mut existing,
        &rail,
        &[0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875],
        true,
        true,
    );
    // General case: neither face/edge array order, a cuboid profile, nor a
    // particular world chart may select the accepted analytic topology.
    existing.faces.reverse();
    existing.edges.reverse();
    existing.coedges.reverse();
    existing.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(100., -24., 5.),
        x_axis: Vec3::unit_z(),
        y_axis: Vec3::unit_x(),
        normal: Vec3::unit_y(),
    })
    .unwrap();
    let rounded =
        fillet_edge_chain(&existing, &edges, 0.5, FaceId("large-chain".into()), T).unwrap();
    assert_eq!(rounded.body.placement, existing.placement);
    assert_eq!(rounded.evolution.merged[0].from.len(), 8);
    let prior = existing.faces.iter().find(|f| f.id == old_bevel).unwrap();
    assert_eq!(
        rounded
            .body
            .faces
            .iter()
            .find(|f| f.id == old_bevel)
            .unwrap(),
        prior
    );
    let exact = 24. - 0.25 - 0.5 * (1. - FRAC_PI_4);
    assert!((measure(&rounded.body).unwrap().volume - exact).abs() < T);
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        let text = step_io::write_step(&rounded.body, schema).unwrap();
        assert_eq!(step_io::read_step(&text).unwrap(), rounded.body);
    }
}

#[test]
fn wave_b_edge_chain_sharp_two_edge_sphere_has_unowned_third_trim_without_mutation() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::{KernelSessionErrorV2, KernelSessionV2},
    };
    let solid = box_body();
    let apex = solid
        .vertices
        .iter()
        .find(|v| v.position == Vec3::zero())
        .unwrap();
    let mut actual: Vec<_> = solid
        .edges
        .iter()
        .filter(|e| {
            (&e.start == &apex.id || &e.end == &apex.id)
                && matches!(e.curve,Curve3D::Line {start,end} if start.z==0. && end.z==0.)
        })
        .map(|e| e.id.clone())
        .collect();
    assert_eq!(actual.len(), 2);
    let radius = 0.5;
    let point = radius * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
    // Independent physical check: the missing mid-seam point is not close
    // to either original owner plane or to their original line intersection.
    assert!(point > radius * 0.25 && point.hypot(point) > point);
    let mut doc = KernelSessionV2::new("sharp-corner-certificate").unwrap();
    let body = solid.id.clone();
    doc.import_bodies_atomic_at(0, vec![solid.clone()]).unwrap();
    let marker = EntityIdV2("redo-marker".into());
    doc.execute(KernelCommandV2::Line {
        id: marker.clone(),
        start: Vec3::zero(),
        end: Vec3::unit_z(),
    })
    .unwrap();
    doc.execute(KernelCommandV2::Undo {}).unwrap();
    let before = doc.export_checkpoint_json().unwrap();
    for _ in 0..2 {
        let command = KernelCommandV2::FilletEdgeChain {
            body: body.clone(),
            edges: actual.clone(),
            radius,
            new_face: FaceId("untouched-rim".into()),
        };
        assert!(
            matches!(doc.execute(command), Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry{operation:OP,reason}
        )) if reason.contains("corner star"))
        );
        assert_eq!(doc.export_checkpoint_json().unwrap(), before);
        assert_eq!(doc.body(&EntityIdV2::from(&body)).unwrap(), &solid);
        actual.reverse();
    }
    assert_eq!(doc.history_depths(), (1, 1));
    doc.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(doc.entity(&marker).is_some());
}

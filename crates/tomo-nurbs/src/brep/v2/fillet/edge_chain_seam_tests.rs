use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    session::KernelSessionV2,
    step_io,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
const T: f64 = 1e-8;

fn stock(l: f64, r: f64, h: f64, placement: bool) -> (BrepBodyV2, Vec<EdgeId>) {
    let line = |start, end| ProfileSegment::Line { start, end };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            line([0., 0.], [l, 0.]),
            ProfileSegment::Arc {
                center: [l, r],
                radius: r,
                start_angle: -Q,
                sweep_angle: Q,
            },
            line([l + r, r], [0., r]),
            line([0., r], [0., 0.]),
        ],
        holes: vec![],
    };
    let mut body = create_extrude_profile(
        BodyId("edited-stock".into()),
        &profile,
        Vec3::new(0., 0., h),
        T,
    )
    .unwrap();
    if placement {
        body.placement = RigidPlacement::try_from(chart(
            Vec3::new(40., -17., 8.),
            Vec3::unit_y(),
            Vec3::unit_z(),
        ))
        .unwrap();
    }
    let a = body
        .edges
        .iter()
        .find(|e| trace(e) == Some(Trace::Line(Vec3::new(0., 0., h), Vec3::new(l, 0., h))))
        .unwrap()
        .id
        .clone();
    let b = body
        .edges
        .iter()
        .find(|e| {
            trace(e)
                == Some(Trace::Arc {
                    center: Vec3::new(l, r, h),
                    from: -Vec3::unit_y(),
                    to: Vec3::unit_x(),
                    radius: r,
                })
        })
        .unwrap()
        .id
        .clone();
    (body, vec![a, b])
}

#[test]
fn wave_b_edge_chain_mixed_native_exact_preview_same_kind_lineage_and_cold_step() {
    for (l, r, h, placed) in [(4., 1., 3., false), (2.5, 0.5, 1.75, true)] {
        let (source, ids) = stock(l, r, h, placed);
        let entity = EntityIdV2::from(&source.id);
        let mut s = KernelSessionV2::new("mixed-roll").unwrap();
        s.import_bodies_atomic_at(0, vec![source.clone()]).unwrap();
        let face = FaceId("actual-user-round".into());
        let cmd = KernelCommandV2::FilletEdgeChain {
            body: source.id.clone(),
            edges: ids.clone(),
            radius: r,
            new_face: face.clone(),
        };
        let KernelOutputV2::Preview { lease, .. } = s
            .execute(KernelCommandV2::Preview {
                owner: "test".into(),
                base_revision: 1,
                edit: Box::new(cmd),
            })
            .unwrap()
            .output
        else {
            panic!("missing preview");
        };
        let stored = s.export_checkpoint_json().unwrap();
        let unsupported = KernelCommandV2::FilletEdgeChain {
            body: source.id.clone(),
            edges: ids.clone(),
            radius: f64::from_bits(r.to_bits() + 1),
            new_face: face.clone(),
        };
        assert!(s.execute_at(1, unsupported).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), stored);
        assert_eq!(s.body(&entity).unwrap(), &source);
        let reply = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        assert_eq!(reply.revision, 2);
        let KernelOutputV2::Edited { change } = reply.output else {
            panic!("missing edit");
        };
        let out = s.body(&entity).unwrap().clone();
        assert_eq!(out.placement, source.placement);
        assert_eq!(out.shells[0].id, source.shells[0].id);
        assert_eq!(
            (out.faces.len(), out.edges.len(), out.vertices.len()),
            (7, 14, 9)
        );
        for (i, id) in ids.iter().enumerate() {
            let map = change
                .topology
                .preserved
                .iter()
                .find(|p| p.from.entity == TopologyId::Edge(id.clone()))
                .unwrap();
            assert_eq!(map.to.body, source.id);
            assert!(matches!(&map.to.entity,TopologyId::Edge(target)
                if target!=id && out.edges.iter().any(|e|e.id==*target &&
                    if i==0{matches!(e.curve,Curve3D::Line{..})}else{matches!(e.curve,Curve3D::Arc{..})})));
            assert!(out.edges.iter().all(|e| e.id != *id));
        }
        for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
            let packed = step_io::write_step(&out, schema).unwrap();
            assert!(packed.contains("SPHERICAL_SURFACE") && packed.contains("MANIFOLD_SOLID_BREP"));
            assert_eq!(step_io::read_step(&packed).unwrap(), out);
            if let Some(dir) = std::env::var_os("TOMO_NATIVE_CHAIN_ORACLE_DIR") {
                let schema_label = match schema {
                    step_io::StepSchema::Ap214 => "ap214",
                    step_io::StepSchema::Ap242 => "ap242",
                };
                let pose = if placed { "placement" } else { "identity" };
                let p = std::path::PathBuf::from(dir)
                    .join(format!("native-{schema_label}-{pose}.step"));
                std::fs::write(p, packed).unwrap();
            }
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&entity).unwrap(), &source);
        let cold = s.export_checkpoint_json().unwrap();
        let mut restored = KernelSessionV2::import_checkpoint_json("rolled-cold", &cold).unwrap();
        restored.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(restored.body(&entity).unwrap(), &out);
    }
}

#[test]
fn wave_b_edge_chain_mixed_native_reversed_authored_picks_and_table_order() {
    let (body, ids) = stock(5., 0.5, 2., true);
    let face = FaceId("round".into());
    let expected = super::super::fillet_edge_chain(&body, &ids, 0.5, face.clone(), T).unwrap();
    let mut reversed = body.clone();
    for e in reversed.edges.iter_mut().filter(|e| ids.contains(&e.id)) {
        let rev = trace(e).unwrap().flip();
        e.curve = match rev {
            Trace::Line(start, end) => Curve3D::Line { start, end },
            Trace::Arc {
                center,
                from,
                to,
                radius,
            } => arc(chart(center, from, to), radius),
        };
        if matches!(rev, Trace::Arc { .. }) {
            e.domain = ANGLE;
        }
        std::mem::swap(&mut e.start, &mut e.end);
        for c in reversed.coedges.iter_mut().filter(|c| c.edge == e.id) {
            c.orientation = flipped(c.orientation);
        }
    }
    reversed.faces.reverse();
    reversed.coedges.reverse();
    reversed.edges.reverse();
    reversed.vertices.reverse();
    reversed.loops.reverse();
    let mut rev_ids = ids;
    rev_ids.reverse();
    let actual = super::super::fillet_edge_chain(&reversed, &rev_ids, 0.5, face, T).unwrap();
    assert_eq!(actual.body, expected.body);
    assert_eq!(actual.evolution, expected.evolution);
}

#[test]
fn wave_b_edge_chain_mixed_native_exact_source_owner_and_radius_refusals() {
    let (body, ids) = stock(4., 1., 3., false);
    let f = FaceId("round".into());
    for radius in [0.75, 1.25, f64::from_bits(1.0_f64.to_bits() - 1)] {
        assert!(matches!(
            super::super::fillet_edge_chain(&body, &ids, radius, f.clone(), T),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "fillet_edge_chain",
                ..
            })
        ));
    }
    let mut nonmatching = ids;
    nonmatching[0] = body
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve,Curve3D::Line{start,end}
        if start==Vec3::new(4.,0.,0.)&&end==Vec3::new(4.,0.,3.))
        })
        .unwrap()
        .id
        .clone();
    assert!(matches!(
        super::super::fillet_edge_chain(&body, &nonmatching, 1., f, T),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "fillet_edge_chain",
            ..
        })
    ));
}

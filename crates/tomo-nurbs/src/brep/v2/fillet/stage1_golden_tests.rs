//! Black-box Stage 1 acceptance. Cases use ordinary editable geometry through the
//! same public command bus as clients. Dimensions and volume oracles are in metres.
use crate::brep::v2::{
    command::{
        EdgeTargetV2, EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2, KernelStepSchemaV2,
        ShellBoundaryV2,
    },
    measure::volume_centroid,
    session::KernelSessionV2,
    step_io::read_step,
    validate::validate,
    BodyId, BrepBodyV2, Curve3D, FaceId, RigidPlacement, ShellId, ShellKind, Surface3D, TopologyId,
};
use tomo_geom::Plane;

const TOL: f64 = 1e-8;
const W: f64 = 8.;
const D: f64 = 4.;
const H: f64 = 3.;
const R: f64 = 0.25;
const T: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
enum Case {
    Round,
    Bevel,
    Sealed,
    Open,
    Offset,
}

fn base() -> (KernelSessionV2, EntityIdV2) {
    let mut s = KernelSessionV2::new("architectural-golden").unwrap();
    let id = BodyId("member".into());
    let entity = (&id).into();
    s.execute(Cmd::Box {
        id,
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: W,
        depth: D,
        height: H,
    })
    .unwrap();
    (s, entity)
}
fn command(c: Case, b: &BrepBodyV2, size: f64) -> Cmd {
    match c {
        Case::Round | Case::Bevel => {
            // Pick the longitudinal edge at y=z=0 by its geometry, not its table index.
            let e = b
                .edges
                .iter()
                .find(|e| {
                    matches!(e.curve, Curve3D::Line {start,end}
                if start.y==0. && end.y==0. && start.z==0. && end.z==0.
                && (end.x-start.x).abs()==W)
                })
                .unwrap();
            let target = EdgeTargetV2 {
                body: b.id.clone(),
                edge: e.id.clone(),
            };
            let new_face = FaceId("edge-treatment".into());
            match c {
                Case::Round => Cmd::FilletEdge {
                    target,
                    radius: size,
                    new_face,
                },
                _ => Cmd::ChamferEdge {
                    target,
                    distance: size,
                    new_face,
                },
            }
        }
        Case::Offset => Cmd::OffsetSolid {
            body: b.id.clone(),
            signed_distance: size,
        },
        Case::Open | Case::Sealed => {
            let boundary = if matches!(c, Case::Open) {
                let f = b
                    .faces
                    .iter()
                    .find(|f| {
                        matches!(f.surface, Surface3D::Plane{frame}
                    if frame.origin.z==H && frame.normal.z==1.)
                    })
                    .unwrap();
                ShellBoundaryV2::Open {
                    opening_faces: vec![f.id.clone()],
                }
            } else {
                ShellBoundaryV2::Sealed {
                    void_shell: ShellId("inner-envelope".into()),
                }
            };
            Cmd::ShellSolid {
                body: b.id.clone(),
                inward_thickness: size,
                boundary,
            }
        }
    }
}
fn golden(c: Case) {
    let (mut s, entity) = base();
    let source = s.body(&entity).unwrap().clone();
    let (size, expected) = match c {
        Case::Round => (
            R,
            W * D * H - W * R * R * (1. - std::f64::consts::FRAC_PI_4),
        ),
        Case::Bevel => (R, W * D * H - W * R * R / 2.),
        Case::Offset => (T, (W + 2. * T) * (D + 2. * T) * (H + 2. * T)),
        Case::Sealed => (T, W * D * H - (W - 2. * T) * (D - 2. * T) * (H - 2. * T)),
        Case::Open => (T, W * D * H - (W - 2. * T) * (D - 2. * T) * (H - T)),
    };
    let cmd = command(c, &source, size);
    let KernelOutputV2::Edited { change } = s.execute(cmd).unwrap().output else {
        panic!("no edit receipt")
    };
    assert_eq!(change.upserted.as_slice(), std::slice::from_ref(&entity));
    let b = s.body(&entity).unwrap().clone();
    assert_eq!(b.id, source.id);
    assert_eq!(b.placement, source.placement);
    assert!(change
        .topology
        .preserved
        .iter()
        .any(|pair| pair.from.body == source.id
            && pair.to.body == b.id
            && matches!(pair.from.entity, TopologyId::Face(_))
            && pair.from.entity == pair.to.entity));
    if matches!(c, Case::Round | Case::Bevel) {
        assert!(change.topology.created.iter().any(
            |r| r.body == b.id && r.entity == TopologyId::Face(FaceId("edge-treatment".into()))
        ));
    }
    let check = |body: &BrepBodyV2| {
        validate(body, TOL).unwrap();
        if matches!(c, Case::Bevel | Case::Round) {
            // Both ends cut back a trihedral corner, not just the side faces.
            // The two tangency points on each end must belong to one exact trim.
            for x in [0., W] {
                let endpoint = |id| body.vertices.iter().find(|v| &v.id == id).unwrap().position;
                let ab = body
                    .edges
                    .iter()
                    .find(|e| {
                        let (a, b) = (endpoint(&e.start), endpoint(&e.end));
                        a.x == x
                            && b.x == x
                            && (((a.y, a.z), (b.y, b.z)) == ((R, 0.), (0., R))
                                || ((b.y, b.z), (a.y, a.z)) == ((R, 0.), (0., R)))
                    })
                    .expect("missing straight or circular end-cap trim");
                if matches!(c, Case::Round) {
                    assert!(matches!(ab.curve, Curve3D::Arc{radius,..} if radius==R));
                } else {
                    assert!(matches!(ab.curve, Curve3D::Line { .. }));
                }
            }
        }
        assert_eq!(
            body.shells
                .iter()
                .filter(|s| s.kind == ShellKind::Outer)
                .count(),
            1
        );
        assert_eq!(
            body.shells.len(),
            if matches!(c, Case::Sealed) { 2 } else { 1 }
        );
        for u in &body.coedges {
            let twin = body
                .coedges
                .iter()
                .find(|v| Some(&v.id) == u.twin.as_ref())
                .expect("free boundary on a returned solid");
            assert_ne!(twin.id, u.id);
            assert_eq!(twin.twin.as_ref(), Some(&u.id));
            assert_eq!(u.edge, twin.edge);
        }
        let actual = volume_centroid(body, TOL).unwrap().volume;
        assert!(
            (actual - expected).abs() < TOL,
            "{c:?}: {actual} != {expected}"
        );
    };
    check(&b);
    for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
        let KernelOutputV2::Step { text } = s
            .execute(Cmd::ExportStep {
                entity: entity.clone(),
                schema,
            })
            .unwrap()
            .output
        else {
            panic!("expected STEP")
        };
        assert!(text.contains("ADVANCED_FACE("));
        assert!(!text.contains("TRIANGULATED_FACE_SET"));
        let reopened = read_step(&text).unwrap();
        assert_eq!(
            reopened, b,
            "persistent topology, trims, support and placement must survive"
        );
        check(&reopened);
    }
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.body(&entity).unwrap(), &source);
    s.execute(Cmd::Redo {}).unwrap();
    assert_eq!(s.body(&entity).unwrap(), &b);
}
#[test]
fn stage1_golden_beam_fillet() {
    golden(Case::Round)
}
#[test]
fn stage1_golden_beam_chamfer() {
    golden(Case::Bevel)
}
#[test]
fn stage1_golden_sealed_envelope() {
    golden(Case::Sealed)
}
#[test]
fn stage1_golden_top_open_envelope() {
    golden(Case::Open)
}
#[test]
fn stage1_golden_outward_offset() {
    golden(Case::Offset)
}
#[test]
fn stage1_golden_collapse_does_not_commit_or_destroy_redo() {
    for (c, bad) in [
        (Case::Round, 8.),
        (Case::Bevel, 8.),
        (Case::Sealed, H / 2.),
        (Case::Offset, -H / 2.),
        (Case::Open, H),
    ] {
        let (mut s, id) = base();
        let before = s.body(&id).unwrap().clone();
        let good = command(Case::Offset, &before, T);
        s.execute(good).unwrap();
        let redo_body = s.body(&id).unwrap().clone();
        s.execute(Cmd::Undo {}).unwrap();
        let state = (s.revision(), s.history_depths());
        let broken = command(c, &before, bad);
        assert!(
            s.execute(broken).is_err(),
            "{c:?} accepted a collapsed or overrun boundary"
        );
        assert_eq!((s.revision(), s.history_depths()), state);
        assert_eq!(s.body(&id).unwrap(), &before);
        s.execute(Cmd::Redo {}).unwrap();
        assert_eq!(s.body(&id).unwrap(), &redo_body);
    }
}

fn golden_rim(bevel: bool, top: bool) {
    let mut s = KernelSessionV2::new("column-rim").unwrap();
    let id = BodyId("column".into());
    let entity = EntityIdV2::from(&id);
    let (a, h) = (2., 5.);
    s.execute(Cmd::Cylinder {
        id: id.clone(),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        radius: a,
        height: h,
    })
    .unwrap();
    let z = if top { h } else { 0. };
    let b = s.body(&entity).unwrap();
    let rim = b
        .edges
        .iter()
        .find(|e| matches!(&e.curve,Curve3D::Circle{frame,..} if frame.origin.z==z))
        .unwrap()
        .id
        .clone();
    let face = FaceId("column-rim".into());
    let target = EdgeTargetV2 {
        body: id,
        edge: rim,
    };
    let op = if bevel {
        Cmd::ChamferEdge {
            target,
            distance: R,
            new_face: face.clone(),
        }
    } else {
        Cmd::FilletEdge {
            target,
            radius: R,
            new_face: face.clone(),
        }
    };
    s.execute(op).unwrap();
    let result = s.body(&entity).unwrap().clone();
    // Disk slices through the bevel vary linearly from a to a-r.
    // For the fillet the boundary radius is a-r+sqrt(r²-u²), where u runs 0..r.
    let pi = std::f64::consts::PI;
    let removed = if bevel {
        pi * (a * R.powi(2) - R.powi(3) / 3.)
    } else {
        pi * ((2. - pi / 2.) * a * R.powi(2) + (pi / 2. - 5. / 3.) * R.powi(3))
    };
    let expected = pi * a * a * h - removed;
    let chosen = result.faces.iter().find(|f| f.id == face).unwrap();
    if bevel {
        assert!(matches!(chosen.surface, Surface3D::Cone { .. }));
    } else {
        assert!(matches!(chosen.surface, Surface3D::Torus { .. }));
    }
    for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
        let KernelOutputV2::Step { text } = s
            .execute(Cmd::ExportStep {
                entity: entity.clone(),
                schema,
            })
            .unwrap()
            .output
        else {
            panic!("expected STEP")
        };
        assert!(text.contains(if bevel {
            "CONICAL_SURFACE("
        } else {
            "TOROIDAL_SURFACE("
        }));
        let re = read_step(&text).unwrap();
        assert_eq!(re, result);
        validate(&re, TOL).unwrap();
        let m = volume_centroid(&re, TOL).unwrap();
        assert!((m.volume - expected).abs() < TOL);
        // Same volume does not prove we selected the intended end rim.
        if top {
            assert!(m.centroid.z < h / 2.);
        } else {
            assert!(m.centroid.z > h / 2.);
        }
    }
}
#[test]
fn stage1_golden_column_rims_are_true_tori() {
    for top in [true, false] {
        golden_rim(false, top);
    }
}
#[test]
fn stage1_golden_column_rims_are_true_cones() {
    for top in [true, false] {
        golden_rim(true, top);
    }
}

#[test]
fn i1_two_original_rims_have_independent_analytic_metrics() {
    use std::f64::consts::{PI, FRAC_PI_2};
    for bevel in [true, false] {
        let (r, h, db, dt) = (2.0_f64, 5.0_f64, 0.25_f64, 0.5_f64);
        let id = BodyId("i1-cylinder".into());
        let entity = EntityIdV2::from(&id);
        let mut s = KernelSessionV2::new("i1-two-rims").unwrap();
        s.execute(Cmd::Cylinder { id:id.clone(), placement:RigidPlacement::try_from(Plane::xy()).unwrap(), radius:r, height:h }).unwrap();
        let original = s.body(&entity).unwrap().clone();
        let rings = [0.,h].map(|z| original.edges.iter().find(|e|matches!(&e.curve,Curve3D::Circle{frame,..} if frame.origin.z==z)).unwrap().id.clone());
        let mut states = vec![original];
        for (i,d) in [db,dt].into_iter().enumerate() {
            let target = EdgeTargetV2 { body:id.clone(), edge:rings[i].clone() };
            let new_face = FaceId(format!("rim-{i}"));
            let cmd = if bevel { Cmd::ChamferEdge{target,distance:d,new_face} } else { Cmd::FilletEdge{target,radius:d,new_face} };
            s.execute(cmd).unwrap();
            states.push(s.body(&entity).unwrap().clone());
        }
        let b = states.last().unwrap();
        validate(b,TOL).unwrap();
        assert_eq!(b.faces.len(),5);
        assert_eq!(b.faces.iter().filter(|f|if bevel{matches!(f.surface,Surface3D::Cone{..})}else{matches!(f.surface,Surface3D::Torus{..})}).count(),2);
        let end=|d:f64| {
            let a=r-d;
            if bevel {
                (r*d*d-d.powi(3)/3.,r*d.powi(3)/3.-d.powi(4)/12.,PI*(2.*r-d)*d*2f64.sqrt())
            } else {
                let v=r*r*d-(a*a*d+PI*a*d*d/2.+2.*d.powi(3)/3.);
                let ms=r*r*d*d/2.-(a*a*d*d/2.+2.*a*d.powi(3)/3.+d.powi(4)/4.);
                (v,d*v-ms,2.*PI*d*(FRAC_PI_2*a+d))
            }
        };
        let (vb,mb,ab)=end(db); let (vt,mt,at)=end(dt); let den=r*r*h-vb-vt;
        let m=crate::brep::v2::measure::measure(b).unwrap();
        assert!((m.volume-PI*den).abs()<1e-9);
        assert!((m.centroid.z-(r*r*h*h/2.-mb-h*vt+mt)/den).abs()<1e-9);
        assert!((m.area-(2.*PI*r*(h-db-dt)+PI*((r-db).powi(2)+(r-dt).powi(2))+ab+at)).abs()<1e-9);
        let archive=s.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("i1-rim-cold",&archive).unwrap();
        for schema in [KernelStepSchemaV2::Ap214,KernelStepSchemaV2::Ap242] {
            let KernelOutputV2::Step{text}=cold.execute(Cmd::ExportStep{entity:entity.clone(),schema}).unwrap().output else{panic!()};
            assert_eq!(&read_step(&text).unwrap(),b);
        }
        for i in (0..2).rev(){cold.execute(Cmd::Undo{}).unwrap();assert_eq!(cold.body(&entity).unwrap(),&states[i]);}
        for i in 1..=2{cold.execute(Cmd::Redo{}).unwrap();assert_eq!(cold.body(&entity).unwrap(),&states[i]);}
    }
}

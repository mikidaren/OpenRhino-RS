use super::*;
use crate::brep::v2::measure::measure;
use crate::brep::v2::primitives::{create_box, create_cylinder};
const T: f64 = 1e-9;

fn rotate(p: Vec3) -> Vec3 {
    Vec3::new(p.y, p.z, p.x)
}
fn reposition(b: &mut BrepBodyV2) {
    let shift = Vec3::new(2., -3., 7.);
    let point = |p| rotate(p) + shift;
    let frame = |p: Plane| Plane {
        origin: point(p.origin),
        x_axis: rotate(p.x_axis),
        y_axis: rotate(p.y_axis),
        normal: rotate(p.normal),
    };
    for v in &mut b.vertices {
        v.position = point(v.position);
    }
    for e in &mut b.edges {
        match &mut e.curve {
            Curve3D::Line { start, end } => {
                *start = point(*start);
                *end = point(*end);
            }
            Curve3D::Circle { frame: f, .. } => *f = frame(*f),
            _ => panic!("unexpected fixture curve"),
        }
    }
    for f in &mut b.faces {
        match &mut f.surface {
            Surface3D::Cylinder { frame: f, .. } | Surface3D::Plane { frame: f } => *f = frame(*f),
            _ => panic!("unexpected fixture surface"),
        }
    }
}

fn source_and_cutter(radial_length: f64) -> (BrepBodyV2, FaceId, BrepBodyV2, FaceId) {
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(128., 256., -64.),
        ..Plane::xy()
    })
    .unwrap();
    let mut source = create_cylinder(BodyId("authored cylinder".into()), pose, 1.5, 8.).unwrap();
    let mut cutter = create_box(
        BodyId("finite cutter".into()),
        pose,
        radial_length,
        radial_length,
        12.,
    )
    .unwrap();
    for v in &mut cutter.vertices {
        v.position = v.position + Vec3::new(-radial_length / 2., -radial_length / 2., 2.);
    }
    for e in &mut cutter.edges {
        let Curve3D::Line { start, end } = &mut e.curve else {
            panic!()
        };
        *start = *start + Vec3::new(-radial_length / 2., -radial_length / 2., 2.);
        *end = *end + Vec3::new(-radial_length / 2., -radial_length / 2., 2.);
    }
    for f in &mut cutter.faces {
        let Surface3D::Plane { frame } = &mut f.surface else {
            panic!()
        };
        frame.origin = frame.origin + Vec3::new(-radial_length / 2., -radial_length / 2., 2.);
    }
    reposition(&mut source);
    reposition(&mut cutter);
    let wall = source
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .unwrap()
        .id
        .clone();
    let tool = cutter
        .faces
        .iter()
        .find(|f| {
            matches!(f.surface,Surface3D::Plane{frame}
        if frame.normal==Vec3::new(0.,-1.,0.)&&frame.origin.y==-1.)
        })
        .unwrap()
        .id
        .clone();
    (source, wall, cutter, tool)
}
fn split(
    source: &BrepBodyV2,
    wall: &FaceId,
    cutter: &BrepBodyV2,
    tool: &FaceId,
) -> CylinderWallSplit {
    let SupportIntersection::Transverse(branches) =
        intersect_supports(source, wall, cutter, tool).unwrap()
    else {
        panic!("actual support SSI must be transverse")
    };
    split_cylinder_wall(source, wall, &branches[0], 0, T).unwrap()
}

#[test]
fn cylinder_stitch_actual_perpendicular_split_retains_raw_seam_master_and_opposed_disk_owners() {
    let (source, wall, cutter, tool) = source_and_cutter(8.);
    let cut = split(&source, &wall, &cutter, &tool);
    assert_eq!(cut.section.axial(), 2.);
    let original = source
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Line { .. }))
        .unwrap();
    let cap = FaceId("selected actual cutter disk".into());
    for (keep, v) in [(true, 2.), (false, 6.)] {
        let out = stitch_axis_cylinder_cut(&source, &cutter, &cut, keep, cap.clone(), T).unwrap();
        assert_eq!(out.body.placement, source.placement);
        assert_eq!(out.body.shells[0].id, source.shells[0].id);
        assert_eq!(
            (
                out.body.faces.len(),
                out.body.edges.len(),
                out.body.coedges.len()
            ),
            (3, 3, 6)
        );
        let seam = out.body.edges.iter().find(|e| e.id == original.id).unwrap();
        assert_eq!(seam.curve, original.curve);
        assert_eq!(
            seam.domain,
            if keep {
                ParameterRange { min: 0., max: 0.25 }
            } else {
                ParameterRange { min: 0.25, max: 1. }
            }
        );
        let owners = out
            .body
            .coedges
            .iter()
            .filter(|c| c.edge == seam.id)
            .collect::<Vec<_>>();
        assert_eq!(owners.len(), 2);
        assert_eq!(owners[0].twin.as_ref(), Some(&owners[1].id));
        assert_ne!(owners[0].orientation, owners[1].orientation);
        let l = out
            .lineage
            .iter()
            .find(|r| r.output.entity == TopologyId::Face(cap.clone()))
            .unwrap();
        assert_eq!(
            l.sources,
            [qualified(&cutter.id, TopologyId::Face(tool.clone()))]
        );
        assert!(
            (measure(&out.body).unwrap().volume - std::f64::consts::PI * 2.25 * v).abs() < 1e-10
        );
        let raw = serde_json::to_string(&out.body).unwrap();
        assert_eq!(migrate::decode_v2_json(&raw).unwrap(), out.body);
    }
}

#[test]
fn cylinder_stitch_refuses_finite_tool_side_intrusion_and_spoofed_split_owners() {
    let (s, w, c, t) = source_and_cutter(2.);
    let receipt = split(&s, &w, &c, &t);
    assert!(matches!(
        stitch_axis_cylinder_cut(&s, &c, &receipt, true, FaceId("cut".into()), T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let (s, w, c, t) = source_and_cutter(8.);
    let receipt = split(&s, &w, &c, &t);
    let mut impostor = c.clone();
    impostor.id = BodyId("impostor with copied raw IDs".into());
    assert!(matches!(
        stitch_axis_cylinder_cut(&s, &impostor, &receipt, true, FaceId("cut".into()), T),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
    assert!(stitch_axis_cylinder_cut(&s, &c, &receipt, true, w, T).is_err());
}

#[test]
fn cylinder_stitch_symbolic_phase_rejects_a_one_ulp_shrunken_turn() {
    for k in [-4, -3, -2, -1, 0, 1, 2, 3, 4] {
        let a = f64::from(k) * FRAC_PI_2;
        let b = a + TAU;
        assert!(full_span(ParameterRange { min: a, max: b }).is_ok());
        assert!(
            full_span(ParameterRange {
                min: a,
                max: b.next_down()
            })
            .is_err()
        );
    }
}

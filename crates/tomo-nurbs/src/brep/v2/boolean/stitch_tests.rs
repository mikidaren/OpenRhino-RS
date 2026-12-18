use super::*;
use crate::brep::v2::measure::measure;
use crate::brep::v2::primitives::create_box;

fn sample() -> (BrepBodyV2, Vec<StitchFace>) {
    let base = create_box(
        BodyId("left".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        3.,
        4.,
    )
    .unwrap();
    let source = |entity| {
        vec![TopologyRef {
            body: BodyId("left".into()),
            entity,
        }]
    };
    let vertex = |id: &VertexId| {
        let v = base.vertices.iter().find(|v| &v.id == id).unwrap();
        StitchVertex {
            key: v.id.0.clone(),
            position: v.position,
            sources: source(TopologyId::Vertex(v.id.clone())),
        }
    };
    let faces = base
        .faces
        .iter()
        .map(|f| {
            let l = base
                .loops
                .iter()
                .find(|l| Some(&l.id) == f.outer_loop.as_ref())
                .unwrap();
            let boundary = l
                .coedges
                .iter()
                .map(|id| {
                    let c = base.coedges.iter().find(|c| &c.id == id).unwrap();
                    let e = base.edges.iter().find(|e| e.id == c.edge).unwrap();
                    StitchUse {
                        rail: StitchRail {
                            key: e.id.0.clone(),
                            start: vertex(&e.start),
                            end: vertex(&e.end),
                            curve: e.curve.clone(),
                            domain: e.domain,
                            sources: source(TopologyId::Edge(e.id.clone())),
                        },
                        orientation: c.orientation,
                        pcurve: c.pcurve.clone(),
                        sources: source(TopologyId::Coedge(c.id.clone())),
                    }
                })
                .collect();
            StitchFace {
                key: f.id.0.clone(),
                surface: f.surface.clone(),
                domain: f.domain,
                orientation: f.orientation,
                boundary,
                sources: source(TopologyId::Face(f.id.clone())),
                loop_sources: source(TopologyId::Loop(l.id.clone())),
            }
        })
        .collect();
    (base, faces)
}
fn id() -> BodyId {
    BodyId("left".into())
}

#[test]
fn stitch_exact_box_opposite_twins_full_source_receipts_and_deterministic_order() {
    let (b, mut faces) = sample();
    let old = faces[0].boundary[0].rail.sources[0].entity.clone();
    faces[0].boundary[0].rail.sources.push(TopologyRef {
        body: BodyId("right".into()),
        entity: old,
    });
    let x = stitch_selected_shell(id(), b.placement, &faces, 1e-9).unwrap();
    let y = {
        faces.reverse();
        for f in &mut faces {
            f.boundary.rotate_left(1);
        }
        stitch_selected_shell(id(), b.placement, &faces, 1e-9).unwrap()
    };
    assert_eq!(x, y);
    assert_eq!(
        serde_json::to_vec(&x.body).unwrap(),
        serde_json::to_vec(&y.body).unwrap()
    );
    assert_eq!(x.body.slices_count(), (8, 12, 6, 24));
    assert_eq!(measure(&x.body).unwrap().volume, 24.);
    assert_eq!(x.lineage.len(), 1 + 6 + 6 + 24 + 12 + 8);
    assert!(x.lineage.iter().all(|r| r.output.body == id()));
    assert!(x.lineage.iter().any(|r| r.sources.len() == 2
        && r.sources[0].entity == r.sources[1].entity
        && r.sources[0].body != r.sources[1].body));
    for c in &x.body.coedges {
        let twin = x
            .body
            .coedges
            .iter()
            .find(|d| Some(&d.id) == c.twin.as_ref())
            .unwrap();
        assert_eq!(twin.twin.as_ref(), Some(&c.id));
        assert_ne!(twin.orientation, c.orientation);
        assert_eq!(twin.edge, c.edge);
    }
}

trait TestCounts {
    fn slices_count(&self) -> (usize, usize, usize, usize);
}
impl TestCounts for BrepBodyV2 {
    fn slices_count(&self) -> (usize, usize, usize, usize) {
        (
            self.vertices.len(),
            self.edges.len(),
            self.faces.len(),
            self.coedges.len(),
        )
    }
}

#[test]
fn stitch_refuses_nonzero_lift_below_model_tolerance_even_when_uv_ring_closes() {
    let (b, mut faces) = sample();
    let f = &mut faces[0];
    let last = f.boundary.len() - 1;
    let PCurve2D::Line { start, .. } = &mut f.boundary[0].pcurve else {
        panic!()
    };
    start[0] += 2f64.powi(-36);
    let maybe = *start;
    let PCurve2D::Line { end, .. } = &mut f.boundary[last].pcurve else {
        panic!()
    };
    *end = maybe;
    let result = stitch_selected_shell(id(), b.placement, &faces, 1e-8);
    assert!(
        matches!(result,Err(BrepV2Error::InvalidGeometry{reason,..}) if reason.contains("does not exactly lift"))
    );
}

#[test]
fn stitch_refuses_open_or_same_direction_rail_instead_of_merging_or_healing() {
    let (b, mut faces) = sample();
    faces[0].boundary[0].rail.key.push_str(":other");
    let open = stitch_selected_shell(id(), b.placement, &faces, 1e-9);
    assert!(
        matches!(open,Err(BrepV2Error::InvalidTopology{reason,..}) if reason.contains("open rail"))
    );
    let (_, mut faces) = sample();
    let f = &mut faces[0];
    f.boundary.reverse();
    for u in &mut f.boundary {
        u.orientation = if u.orientation == Orientation::Forward {
            Orientation::Reversed
        } else {
            Orientation::Forward
        };
        let PCurve2D::Line { start, end, .. } = &mut u.pcurve else {
            panic!()
        };
        std::mem::swap(start, end);
    }
    let inverted = stitch_selected_shell(id(), b.placement, &faces, 1e-9);
    assert!(
        matches!(inverted,Err(BrepV2Error::InvalidTopology{reason,..}) if reason.contains("opposite uses"))
    );
}

#[test]
fn stitch_rejects_aliases_and_curved_support_without_triangulating() {
    let (b, mut faces) = sample();
    faces[0].boundary[0].rail.start.key.push_str(":another");
    let result = stitch_selected_shell(id(), b.placement, &faces, 1e-9);
    assert!(
        matches!(result,Err(BrepV2Error::InvalidTopology{reason,..}) if reason.contains("different vertex keys"))
    );
    let (_, mut faces) = sample();
    faces[0].surface = Surface3D::Sphere {
        frame: Plane::xy(),
        radius: 1.,
    };
    assert!(matches!(
        stitch_selected_shell(id(), b.placement, &faces, 1e-9),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
}

#[test]
fn stitch_affine_lift_uses_exact_dyadics_and_refuses_arithmetic_overflow() {
    let p = Plane {
        origin: Vec3::new(1., 0., 0.),
        ..Plane::xy()
    };
    let min = f64::from_bits(1);
    assert_eq!(lift(p, [0., 0.], Vec3::new(1., 0., 0.)), Some(true));
    assert_eq!(
        lift(p, [2f64.powi(-100), 0.], Vec3::new(1., 0., 0.)),
        Some(false)
    );
    assert_eq!(lift(p, [min, 0.], Vec3::new(1., 0., 0.)), None);
    assert_eq!(
        lift(Plane::xy(), [min, 0.], Vec3::new(min, 0., 0.)),
        Some(true)
    );
}

#[test]
fn stitch_selected_host_fragments_with_an_independently_owned_cut_support() {
    // Independent test-side selection: intersect the host x<=2 box with
    // x<=1, using the opposing x=1 support authored by the tool.
    // The stitcher receives reduced fragments, not either whole body.
    let (host, mut faces) = sample();
    let tool = create_box(
        BodyId("tool".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::unit_x(),
            ..Plane::xy()
        })
        .unwrap(),
        1.,
        3.,
        4.,
    )
    .unwrap();
    let cutter = tool
        .faces
        .iter()
        .find(|f| {
            matches!(f.surface,
        Surface3D::Plane{frame} if frame.normal==Vec3::unit_x()*-1. && frame.origin.x==0.)
        })
        .unwrap();
    let mut cut_id = None;
    for f in &mut faces {
        let Surface3D::Plane { frame } = &mut f.surface else {
            panic!()
        };
        let restrict = |mut p: Vec3| {
            if p.x == 2. {
                p.x = 1.;
            }
            p
        };
        if frame.normal == Vec3::unit_x() {
            f.sources = vec![TopologyRef {
                body: tool.id.clone(),
                entity: TopologyId::Face(cutter.id.clone()),
            }];
            cut_id = Some(face_id(&f.key));
        }
        frame.origin = restrict(frame.origin);
        let scale_u = if frame.x_axis.x.abs() == 1. { 0.5 } else { 1. };
        let scale_v = if frame.y_axis.x.abs() == 1. { 0.5 } else { 1. };
        f.domain.u.min *= scale_u;
        f.domain.u.max *= scale_u;
        f.domain.v.min *= scale_v;
        f.domain.v.max *= scale_v;
        for u in &mut f.boundary {
            u.rail.start.position = restrict(u.rail.start.position);
            u.rail.end.position = restrict(u.rail.end.position);
            u.rail.curve = Curve3D::Line {
                start: u.rail.start.position,
                end: u.rail.end.position,
            };
            let PCurve2D::Line { start, end, .. } = &mut u.pcurve else {
                panic!()
            };
            start[0] *= scale_u;
            end[0] *= scale_u;
            start[1] *= scale_v;
            end[1] *= scale_v;
        }
    }
    let stitched = stitch_selected_shell(id(), host.placement, &faces, 1e-9).unwrap();
    assert_eq!(measure(&stitched.body).unwrap().volume, 12.);
    let cut = TopologyId::Face(cut_id.unwrap());
    assert_eq!(
        stitched
            .lineage
            .iter()
            .find(|r| r.output.entity == cut)
            .unwrap()
            .sources,
        [TopologyRef {
            body: tool.id,
            entity: TopologyId::Face(cutter.id.clone())
        }]
    );
}

#[test]
fn stitch_accepts_noncardinal_planar_charts_when_the_authored_lift_is_exact() {
    let (host, mut faces) = sample();
    // Approximate orthonormal coefficients on one modest dyadic lattice.
    // Every resulting affine vertex/UV lift is exactly representable; no
    // comparison relies on a tolerance or prior snapping.
    let q = 2f64.powi(48);
    let c = (0.6 * q).round() / q;
    let s = (0.8 * q).round() / q;
    let rotate = |p: Vec3| Vec3::new(c * p.x - s * p.y, s * p.x + c * p.y, p.z);
    for f in &mut faces {
        let Surface3D::Plane { frame } = &mut f.surface else {
            panic!()
        };
        *frame = Plane {
            origin: rotate(frame.origin),
            x_axis: rotate(frame.x_axis),
            y_axis: rotate(frame.y_axis),
            normal: rotate(frame.normal),
        };
        for u in &mut f.boundary {
            u.rail.start.position = rotate(u.rail.start.position);
            u.rail.end.position = rotate(u.rail.end.position);
            u.rail.curve = Curve3D::Line {
                start: u.rail.start.position,
                end: u.rail.end.position,
            };
        }
    }
    let output = stitch_selected_shell(id(), host.placement, &faces, 1e-9).unwrap();
    assert_eq!(output.body.slices_count(), (8, 12, 6, 24));
    assert!((measure(&output.body).unwrap().volume - 24.).abs() < 1e-8);
}

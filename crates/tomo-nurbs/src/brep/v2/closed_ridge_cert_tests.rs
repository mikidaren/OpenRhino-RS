//! Independent provisional fixture for a closed two-panel curved ridge.
//! Wire/data and analytic incidence audit only: this does not call the present
//! production closed-shell validator, tessellator, measurer or STEP codecs.
use crate::brep::v2::{
    migrate::decode_v2_json, tessellate::BodyDisplay, BodyId, BrepBodyV2, BrepSchemaV2, Coedge,
    CoedgeId, Curve3D, Edge, EdgeId, Face, FaceId, Loop, LoopId, Orientation, PCurve2D,
    ParameterRange, RigidPlacement, Shell, ShellId, ShellKind, Surface3D, SurfaceDomain, Vertex,
    VertexId,
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const TWO: ParameterRange = ParameterRange { min: 0., max: 2. };
const KU: [f64; 6] = [0., 0., 0., 1., 1., 1.];
const KV: [f64; 4] = [0., 0., 1., 1.];
const RIDGE: &str = "ridge:shared-master";
type Use = (&'static str, bool);

fn vertex(id: &str, xyz: [f64; 3]) -> Vertex {
    Vertex {
        id: VertexId(id.into()),
        position: Vec3::new(xyz[0], xyz[1], xyz[2]),
    }
}

fn frame(origin: Vec3, x: Vec3, y: Vec3) -> Plane {
    Plane {
        origin,
        x_axis: x,
        y_axis: y,
        normal: x.cross(y),
    }
}

fn panel(y0: usize, w: f64) -> NurbsSurface {
    let mut controls = Vec::new();
    for x in 0..3 {
        for y in y0..=y0 + 1 {
            let middle = x == 1 && y == 1;
            controls.push(ControlPoint::new(
                Vec3::new(x as f64, y as f64, if middle { 2.5 } else { 2. }),
                if middle { w } else { 1. },
            ));
        }
    }
    NurbsSurface::new(2, 1, KU.to_vec(), KV.to_vec(), 3, 2, controls).unwrap()
}

pub fn fixture(w: f64) -> BrepBodyV2 {
    assert!(w == 1. || w == 1.5);
    let vertices = [
        ("b0", [0., 0., 0.]),
        ("b1", [2., 0., 0.]),
        ("b2", [2., 2., 0.]),
        ("b3", [0., 2., 0.]),
        ("t0", [0., 0., 2.]),
        ("t1", [2., 0., 2.]),
        ("t2", [2., 2., 2.]),
        ("t3", [0., 2., 2.]),
        ("rx0", [0., 1., 2.]),
        ("rx2", [2., 1., 2.]),
    ]
    .map(|(id, xyz)| vertex(id, xyz))
    .to_vec();
    let point = |id: &str| vertices.iter().find(|v| v.id.0 == id).unwrap().position;
    let mut edges = [
        ("bs", "b0", "b1"),
        ("be", "b1", "b2"),
        ("bn", "b2", "b3"),
        ("bw", "b3", "b0"),
        ("p0", "b0", "t0"),
        ("p1", "b1", "t1"),
        ("p2", "b2", "t2"),
        ("p3", "b3", "t3"),
        ("ts", "t0", "t1"),
        ("te0", "t1", "rx2"),
        ("te1", "rx2", "t2"),
        ("tn", "t2", "t3"),
        ("tw1", "t3", "rx0"),
        ("tw0", "rx0", "t0"),
    ]
    .map(|(id, from, to)| Edge {
        id: EdgeId(id.into()),
        start: VertexId(from.into()),
        end: VertexId(to.into()),
        curve: Curve3D::Line {
            start: point(from),
            end: point(to),
        },
        domain: UNIT,
    })
    .to_vec();
    edges.push(Edge {
        id: EdgeId(RIDGE.into()),
        start: VertexId("rx0".into()),
        end: VertexId("rx2".into()),
        curve: Curve3D::NurbsCurve {
            curve: NurbsCurve::new(
                2,
                KU.to_vec(),
                vec![
                    ControlPoint::new(Vec3::new(0., 1., 2.), 1.),
                    ControlPoint::new(Vec3::new(1., 1., 2.5), w),
                    ControlPoint::new(Vec3::new(2., 1., 2.), 1.),
                ],
                false,
            )
            .unwrap(),
        },
        domain: UNIT,
    });
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    let z = Vec3::unit_z();
    let plane = |frame| Surface3D::Plane { frame };
    // Every ring is physically outward. The floor chart itself still faces +z,
    // so the floor face is marked Reversed; its four coedges run in reverse.
    let face_specs: [(&str, Surface3D, bool, &[Use]); 7] = [
        (
            "floor",
            plane(Plane::xy()),
            false,
            &[("bw", false), ("bn", false), ("be", false), ("bs", false)],
        ),
        (
            "wall:s",
            plane(frame(point("b0"), x, z)),
            true,
            &[("bs", true), ("p1", true), ("ts", false), ("p0", false)],
        ),
        (
            "wall:e",
            plane(frame(point("b1"), y, z)),
            true,
            &[
                ("be", true),
                ("p2", true),
                ("te1", false),
                ("te0", false),
                ("p1", false),
            ],
        ),
        (
            "wall:n",
            plane(frame(point("b2"), -x, z)),
            true,
            &[("bn", true), ("p3", true), ("tn", false), ("p2", false)],
        ),
        (
            "wall:w",
            plane(frame(point("b3"), -y, z)),
            true,
            &[
                ("bw", true),
                ("p0", true),
                ("tw0", false),
                ("tw1", false),
                ("p3", false),
            ],
        ),
        (
            "roof:s",
            Surface3D::NurbsSurface {
                surface: panel(0, w),
            },
            true,
            &[("ts", true), ("te0", true), (RIDGE, false), ("tw0", true)],
        ),
        (
            "roof:n",
            Surface3D::NurbsSurface {
                surface: panel(1, w),
            },
            true,
            &[(RIDGE, true), ("te1", true), ("tn", true), ("tw1", true)],
        ),
    ];
    let mut faces = Vec::new();
    let mut loops = Vec::new();
    let mut coedges = Vec::new();
    let mut by_edge = BTreeMap::<&str, Vec<usize>>::new();
    for (name, surface, forward, uses) in face_specs {
        let lid = LoopId(format!("loop:{name}"));
        let to_uv = |p: Vec3| match &surface {
            Surface3D::Plane { frame } => {
                let d = p - frame.origin;
                [d.dot(frame.x_axis), d.dot(frame.y_axis)]
            }
            // These are endpoint chart coordinates, not a claimed linear
            // inversion of the rational interior projection.
            _ => [p.x / 2., p.y - if name == "roof:n" { 1. } else { 0. }],
        };
        let mut ring = Vec::new();
        for (i, &(key, sense)) in uses.iter().enumerate() {
            let e = edges.iter().find(|e| e.id.0 == key).unwrap();
            let mut uv = [to_uv(point(&e.start.0)), to_uv(point(&e.end.0))];
            let orientation = if sense {
                Orientation::Forward
            } else {
                uv.swap(0, 1);
                Orientation::Reversed
            };
            let id = CoedgeId(format!("coedge:{name}:{i}"));
            by_edge.entry(key).or_default().push(coedges.len());
            ring.push(id.clone());
            coedges.push(Coedge {
                id,
                edge: e.id.clone(),
                twin: None,
                orientation,
                pcurve: PCurve2D::Line {
                    start: uv[0],
                    end: uv[1],
                    domain: UNIT,
                },
            });
        }
        loops.push(Loop {
            id: lid.clone(),
            coedges: ring,
        });
        let domain = if name.starts_with("roof:") { UNIT } else { TWO };
        faces.push(Face {
            id: FaceId(name.into()),
            surface,
            domain: SurfaceDomain {
                u: domain,
                v: domain,
            },
            orientation: if forward {
                Orientation::Forward
            } else {
                Orientation::Reversed
            },
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
    }
    assert_eq!(by_edge.len(), 15);
    for uses in by_edge.values() {
        let [a, b] = uses.as_slice() else {
            panic!("not a closed manifold edge");
        };
        assert_ne!(coedges[*a].orientation, coedges[*b].orientation);
        let (a_id, b_id) = (coedges[*a].id.clone(), coedges[*b].id.clone());
        coedges[*a].twin = Some(b_id);
        coedges[*b].twin = Some(a_id);
    }
    let shell = Shell {
        id: ShellId("shell:roof-solid".into()),
        kind: ShellKind::Outer,
        faces: faces.iter().map(|f| f.id.clone()).collect(),
    };
    BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId(format!("closed-two-panel-ridge-w{w}")),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        shells: vec![shell],
        faces,
        loops,
        coedges,
        edges,
        vertices,
    }
}

fn curve_point(edge: &Edge, t: f64) -> Vec3 {
    match &edge.curve {
        Curve3D::Line { start, end } => start.lerp(*end, t),
        Curve3D::NurbsCurve { curve } => curve.evaluate(t),
        _ => panic!("fixture has only straight edges and a rational ridge"),
    }
}

pub fn audit_exact_authorship(b: &BrepBodyV2, w: f64) {
    assert_eq!(
        (
            b.shells.len(),
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (1, 10, 15, 7, 7, 30)
    );
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    let ridge = b.edges.iter().find(|e| e.id.0 == RIDGE).unwrap();
    for face in &b.faces {
        let ring = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == face.outer_loop.as_ref())
            .unwrap();
        let mut chain = Vec::new();
        for id in &ring.coedges {
            let c = b.coedges.iter().find(|c| &c.id == id).unwrap();
            let e = b.edges.iter().find(|e| e.id == c.edge).unwrap();
            let twin = b
                .coedges
                .iter()
                .find(|t| Some(&t.id) == c.twin.as_ref())
                .unwrap();
            assert_eq!(twin.twin.as_ref(), Some(id));
            assert_eq!(twin.edge, c.edge);
            assert_ne!(twin.orientation, c.orientation);
            let forward = c.orientation == Orientation::Forward;
            chain.push(if forward {
                (&e.start, &e.end)
            } else {
                (&e.end, &e.start)
            });
            let PCurve2D::Line { start, end, domain } = c.pcurve else {
                panic!("not an iso/linear chart");
            };
            assert_eq!(domain, UNIT);
            if e.id == ridge.id {
                match face.id.0.as_str() {
                    "roof:s" => assert_eq!((start, end, forward), ([1., 1.], [0., 1.], false)),
                    "roof:n" => assert_eq!((start, end, forward), ([0., 0.], [1., 0.], true)),
                    _ => panic!("curved ridge used on an exterior wall"),
                }
            }
            for t in [0., 0.125, 0.25, 0.5, 0.75, 0.875, 1.] {
                let uv = [
                    start[0] + t * (end[0] - start[0]),
                    start[1] + t * (end[1] - start[1]),
                ];
                let lift = match &face.surface {
                    Surface3D::Plane { frame } => frame.point_at(uv[0], uv[1]),
                    Surface3D::NurbsSurface { surface } => surface.evaluate(uv[0], uv[1]),
                    _ => panic!("unexpected support"),
                };
                assert!(
                    lift.distance(curve_point(e, if forward { t } else { 1. - t })) < 1e-12,
                    "{} chart does not lift to authored {}",
                    face.id.0,
                    e.id.0
                );
            }
        }
        assert!(chain
            .iter()
            .enumerate()
            .all(|(i, p)| p.1 == chain[(i + 1) % chain.len()].0));
    }
    let exact = if w == 1. {
        Vec3::new(0.5, 1., 35. / 16.)
    } else {
        Vec3::new(11. / 19., 1., 85. / 38.)
    };
    assert!(curve_point(ridge, 0.25).distance(exact) < 1e-12);
    let archive = serde_json::to_string(b).unwrap();
    let restored = decode_v2_json(&archive).unwrap();
    assert_eq!(&restored, b);
    assert_eq!(
        serde_json::to_string(&restored).unwrap().as_bytes(),
        archive.as_bytes()
    );
}

/// FUTURE milestone assertion. Call only after the closed-shell tessellator
/// supports this fixture: compare actual packed triangles against the master
/// wire and against each other, not just a count or sampled UV closeness.
pub fn require_actual_ridge_samples(display: &BodyDisplay) {
    type SegmentBits = [[u32; 3]; 2];
    let key = |a: [f32; 3], b: [f32; 3]| -> SegmentBits {
        assert_ne!(a, b);
        let mut key = [a.map(f32::to_bits), b.map(f32::to_bits)];
        key.sort_unstable();
        key
    };
    let wire: BTreeSet<_> = display
        .mesh
        .edges
        .chunks_exact(2)
        .zip(&display.edge_segment_ids)
        .filter(|(_, id)| id.0 == RIDGE)
        .map(|(p, _)| key(p[0], p[1]))
        .collect();
    assert!(
        wire.len() > 1,
        "a curved ridge must not be represented by one chord"
    );
    for face in ["roof:s", "roof:n"] {
        let mut seam = BTreeSet::new();
        for (tri, id) in display
            .mesh
            .indices
            .chunks_exact(3)
            .zip(&display.triangle_face_ids)
        {
            if id.0 != face {
                continue;
            }
            let p = [tri[0], tri[1], tri[2]].map(|i| display.mesh.positions[i as usize]);
            for (a, z) in [(0, 1), (1, 2), (2, 0)] {
                if (p[a][1] - 1.).abs() < 1e-6 && (p[z][1] - 1.).abs() < 1e-6 {
                    assert!(
                        seam.insert(key(p[a], p[z])),
                        "duplicate ridge use in {face}"
                    );
                }
            }
        }
        assert_eq!(
            seam, wire,
            "{face} must use the actual master edge segments"
        );
    }
}

#[path = "closed_ridge_strict_negatives.rs"]
mod strict_negatives;

#[test]
fn closed_ridge_unit_weight_validates_exact_master_and_strict_archive() {
    let b = fixture(1.);
    audit_exact_authorship(&b, 1.);
    crate::brep::v2::validate::validate(&b, 1e-9).unwrap();
    let archive = serde_json::to_string(&b).unwrap();
    let reopened = decode_v2_json(&archive).unwrap();
    assert_eq!(&reopened, &b);
    crate::brep::v2::validate::validate(&reopened, 1e-9).unwrap();
}

#[test]
fn closed_ridge_display_reuses_master_wire_and_refines_at_two_chord_tolerances() {
    use crate::brep::v2::tessellate::tessellate;
    let b = fixture(1.);
    let coarse = tessellate(&b, 0.08).unwrap();
    let fine = tessellate(&b, 0.02).unwrap();
    for display in [&coarse, &fine] {
        require_actual_ridge_samples(display);
        for f in &b.faces {
            assert!(display.triangle_face_ids.contains(&f.id));
        }
        for e in &b.edges {
            assert!(display.edge_segment_ids.contains(&e.id));
        }
    }
    assert!(fine.mesh.indices.len() > coarse.mesh.indices.len());
}

#[test]
fn closed_ridge_public_moments_area_interval_and_extrema_use_the_exact_shell() {
    use crate::brep::v2::measure::{spline_area_bounds, spline_bounds, volume_centroid};
    let b = fixture(1.);
    let moments = volume_centroid(&b, 1e-9).unwrap();
    assert!((moments.volume - 25. / 3.).abs() <= 1e-10);
    assert!(moments.centroid.distance(Vec3::new(1., 1., 391. / 375.)) <= 1e-10);
    let bounds = spline_bounds(&b, 1e-9, 1e-6).unwrap();
    for (i, max) in [2., 2., 2.25].into_iter().enumerate() {
        assert!(bounds.min_lo[i] <= 0. && bounds.min_hi[i] >= 0.);
        assert!(bounds.max_lo[i] <= max && bounds.max_hi[i] >= max);
        assert!(bounds.min_hi[i] - bounds.min_lo[i] <= 1e-6);
        assert!(bounds.max_hi[i] - bounds.max_lo[i] <= 1e-6);
    }
    let area = spline_area_bounds(&b, 1e-9, 0.002).unwrap();
    // The floor and vertical walls total 20 m². Independent validation
    // integrates both graph bands, not any mesh fan: total ~24.11989717943.
    let reference = 24.11989717943103;
    assert!(
        area.lower <= reference && reference <= area.upper,
        "{area:?}"
    );
    assert!(
        area.lower >= 24. && area.upper <= 24. + 11. / 90. && area.upper - area.lower <= 0.002,
        "{area:?}"
    );
}

#[path = "closed_ridge_six_eaves_tests.rs"]
pub(in crate::brep::v2) mod six_eaves_tests;

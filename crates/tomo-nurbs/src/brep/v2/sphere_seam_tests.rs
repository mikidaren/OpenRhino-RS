//! Proof-only carrier. No replacement validator, tessellation, STEP overrides,
//! production command hook, or special shape constructor. This fixture sews
//! real kernel DTOs and independently checks their traces before asking the
//! official validator and STEP writer for a decision.
use crate::brep::v2::{
    step_io,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate, *,
};
use std::f64::consts::FRAC_PI_2 as Q;
use tomo_geom::{Plane, Vec3};

const T: f64 = 1e-8;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const ANGLE: ParameterRange = ParameterRange { min: 0., max: Q };
const RETAINED: [usize; 5] = [0, 1, 2, 3, 7];
const PAIRS: [(usize, usize); 14] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 0),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
    (4, 5),
    (5, 6),
    (4, 7),
    (5, 8),
    (6, 8),
    (8, 7),
];
const LOOPS: [&[i8]; 7] = [
    &[-4, -3, -2, -1],
    &[5, 11, -8, 4],
    &[1, 6, -9, -5],
    &[8, -14, -13, -7, 3],
    &[2, 7, -10, -6],
    &[9, 12, 14, -11],
    &[10, 13, -12],
];

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn chart(origin: Vec3, x: Vec3, y: Vec3) -> Plane {
    Plane {
        origin,
        x_axis: x,
        y_axis: y,
        normal: x.cross(y),
    }
}
fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn cartesian(c: Plane, q: Vec3) -> [f64; 2] {
    let d = q - c.origin;
    [d.dot(c.x_axis), d.dot(c.y_axis)]
}
fn circle_frame(f: Plane, angle: f64) -> Vec3 {
    match (-8_i32..=8)
        .find(|i| angle == f64::from(*i) * Q)
        .unwrap()
        .rem_euclid(4)
    {
        0 => f.x_axis,
        1 => f.y_axis,
        2 => -f.x_axis,
        _ => -f.y_axis,
    }
}
fn arc(f: Plane, r: f64) -> Curve3D {
    Curve3D::Arc {
        frame: f,
        radius: r,
        angles: ANGLE,
    }
}
fn linear(start: [f64; 2], end: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start,
        end,
        domain: UNIT,
    }
}
fn plane_use(f: Plane, e: &Edge, orientation: Orientation, from: Vec3, to: Vec3) -> PCurve2D {
    match e.curve {
        Curve3D::Line { .. } => linear(cartesian(f, from), cartesian(f, to)),
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => {
            let quadrant = |n| {
                [f.x_axis, f.y_axis, -f.x_axis, -f.y_axis]
                    .iter()
                    .position(|v| *v == n)
                    .unwrap()
            };
            let start = quadrant(circle_frame(frame, angles.min));
            let end = quadrant(circle_frame(frame, angles.max));
            let (lo, reflect) = if (end + 4 - start) % 4 == 1 {
                (start, false)
            } else {
                assert_eq!((start + 4 - end) % 4, 1);
                (end, true)
            };
            PCurve2D::Arc {
                center: cartesian(f, frame.origin),
                radius,
                angles: range(lo as f64 * Q, (lo + 1) as f64 * Q),
                reversed: (orientation == Orientation::Reversed) ^ reflect,
            }
        }
        _ => panic!("contract permits only analytic line and quarter-arc trims"),
    }
}

fn make_source(l: f64, r: f64, h: f64, placed: bool) -> BrepBodyV2 {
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
    let mut input = create_extrude_profile(
        BodyId("actual-two-picked-rims".into()),
        &profile,
        p(0., 0., h),
        T,
    )
    .unwrap();
    if placed {
        input.placement =
            RigidPlacement::try_from(chart(p(40., -17., 8.), Vec3::unit_y(), Vec3::unit_z()))
                .unwrap();
    }
    input
}

fn geometry<'a>(source: &'a BrepBodyV2, l: f64, r: f64, h: f64) -> [&'a Edge; 2] {
    let station = p(l, 0., h);
    let by_id = |id: &VertexId| {
        source
            .vertices
            .iter()
            .find(|v| &v.id == id)
            .unwrap()
            .position
    };
    let (line, turn) = (
        source
            .edges
            .iter()
            .find(|e| {
                matches!(e.curve,Curve3D::Line{start,end}
        if (start==p(0.,0.,h) && end==station)||(end==p(0.,0.,h)&&start==station))
            })
            .unwrap(),
        source
            .edges
            .iter()
            .find(|e| {
                matches!(e.curve,Curve3D::Arc{frame,radius,..}
        if frame.origin==p(l,r,h) && radius==r)
            })
            .unwrap(),
    );
    assert_eq!(
        [by_id(&turn.start), by_id(&turn.end)],
        [station, p(l + r, r, h)]
    );
    assert_eq!(
        line.end, turn.start,
        "selected edge IDs share a real topological station"
    );
    assert!(matches!(&turn.curve,Curve3D::Arc{frame,angles,..}
        if circle_frame(*frame,angles.min)==-Vec3::unit_y() && circle_frame(*frame,angles.max)==Vec3::unit_x()));
    [line, turn]
}

fn materialize(source: &BrepBodyV2, picked: [&Edge; 2]) -> BrepBodyV2 {
    validate::validate(source, T).unwrap();
    let [line, e_arc] = picked;
    let Curve3D::Line { start, end } = line.curve else {
        panic!("selected analytic line")
    };
    let Curve3D::Arc {
        frame,
        radius: r,
        angles,
    } = e_arc.curve
    else {
        panic!("selected analytic quarter-arc")
    };
    let (l, h) = (end.x - start.x, end.z);
    let u = h - r;
    let z = p(0., 0., 0.);
    let (x, y, k) = (Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z());
    assert!(l > T && r > T && u > T);
    assert_eq!(start, p(0., 0., h));
    assert_eq!(frame.origin, p(l, r, h));
    assert_eq!(end, p(l, 0., h));
    assert_eq!(line.end, e_arc.start);
    assert_eq!(angles.max - angles.min, Q);
    assert_eq!(circle_frame(frame, angles.min).cross(frame.normal), -x);
    assert_eq!(h - u, r);
    assert_eq!((l + r) - r, l);
    let points = [
        z,
        p(l, 0., 0.),
        p(l + r, r, 0.),
        p(0., r, 0.),
        p(0., 0., u),
        p(l, 0., u),
        p(l + r, r, u),
        p(0., r, h),
        p(l, r, h),
    ];
    let pos = |id: &VertexId| {
        source
            .vertices
            .iter()
            .find(|v| &v.id == id)
            .unwrap()
            .position
    };
    let vids: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, &position)| {
            source
                .vertices
                .iter()
                .find(|v| v.position == position)
                .map(|v| v.id.clone())
                .unwrap_or_else(|| VertexId(format!("{}:actual-fillet-point:{i}", source.id.0)))
        })
        .collect();
    assert_eq!(
        vids.iter().collect::<std::collections::BTreeSet<_>>().len(),
        9
    );
    let mut edge_reverse = [false; 14];
    let edges: Vec<_> = PAIRS
        .iter()
        .enumerate()
        .map(|(i, &(a, b))| {
            if RETAINED.contains(&i) {
                let old = source
                    .edges
                    .iter()
                    .find(|e| {
                        let pair = (pos(&e.start), pos(&e.end));
                        pair == (points[a], points[b]) || pair == (points[b], points[a])
                    })
                    .unwrap()
                    .clone();
                edge_reverse[i] = pos(&old.start) == points[b];
                return old;
            }
            let curve = match i + 1 {
                10 => arc(chart(p(l, r, u), -y, x), r),
                11 => arc(chart(p(0., r, u), -y, k), r),
                12 => arc(chart(p(l, r, u), -y, k), r),
                13 => arc(chart(p(l, r, u), x, k), r),
                _ => Curve3D::Line {
                    start: points[a],
                    end: points[b],
                },
            };
            let domain = if matches!(curve, Curve3D::Arc { .. }) {
                ANGLE
            } else {
                UNIT
            };
            Edge {
                id: EdgeId(format!("{}:actual-fillet-edge:{}", source.id.0, i + 1)),
                start: vids[a].clone(),
                end: vids[b].clone(),
                curve,
                domain,
            }
        })
        .collect();

    let get_plane = |normal: Vec3, on: Vec3| {
        source
            .faces
            .iter()
            .find(|f| {
                matches!(f.surface,Surface3D::Plane{frame}
            if (if f.orientation==Orientation::Forward {frame.normal}else{-frame.normal})==normal
                && (on-frame.origin).dot(normal)==0.)
            })
            .unwrap()
    };
    let old_walls = [
        get_plane(-k, z),
        get_plane(-x, z),
        get_plane(-y, z),
        get_plane(y, p(0., r, 0.)),
    ];
    let curved_source=source.faces.iter().find(|f| matches!(f.surface,Surface3D::ExtrudedSurface{profile:Curve3D::Arc{radius,..},..} if radius==r)).unwrap();
    let surfaces = [
        old_walls[0].surface.clone(),
        old_walls[1].surface.clone(),
        old_walls[2].surface.clone(),
        old_walls[3].surface.clone(),
        Surface3D::Cylinder {
            frame: chart(p(l, r, 0.), -y, x),
            radius: r,
        },
        Surface3D::ExtrudedSurface {
            profile: arc(chart(p(l, r, u), -y, k), r),
            displacement: -x * l,
        },
        Surface3D::Sphere {
            frame: chart(p(l, r, u), -y, x),
            radius: r,
        },
    ];
    let ids = [
        old_walls[0].id.clone(),
        old_walls[1].id.clone(),
        old_walls[2].id.clone(),
        old_walls[3].id.clone(),
        curved_source.id.clone(),
        FaceId("actual-new-straight-roll".into()),
        FaceId("actual-new-spherical-transition".into()),
    ];

    let cid = |signed: i8| CoedgeId(format!("{}:actual-fillet-use:{signed}", source.id.0));
    let mut coedges = Vec::new();
    let mut loops = Vec::new();
    let mut faces = Vec::new();
    let vtx_label = |i: usize, vi: usize| -> [f64; 2] {
        match (i, vi) {
            (4, 1) => [0., 0.],
            (4, 2) => [Q, 0.],
            (4, 6) => [Q, u],
            (4, 5) => [0., u],
            (5, 4) => [0., 1.],
            (5, 5) => [0., 0.],
            (5, 8) => [Q, 0.],
            (5, 7) => [Q, 1.],
            (6, 5) => [0., 0.],
            (6, 6) => [Q, 0.],
            _ => panic!("vertex has no generic angle label in this proof"),
        }
    };
    for (i, ring) in LOOPS.iter().enumerate() {
        let lid = LoopId(format!("{}:actual-fillet-loop:{i}", source.id.0));
        let mut lows = [f64::INFINITY; 2];
        let mut highs = [f64::NEG_INFINITY; 2];
        for &signed in *ring {
            let idx = usize::from(signed.unsigned_abs()) - 1;
            let (a, b) = PAIRS[idx];
            let (from, to) = if signed > 0 { (a, b) } else { (b, a) };
            let orientation = if (signed > 0) ^ edge_reverse[idx] {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            let pcurve = match surfaces[i] {
                Surface3D::Plane { frame } => {
                    for id in [from, to] {
                        let uv = cartesian(frame, points[id]);
                        for d in 0..2 {
                            lows[d] = lows[d].min(uv[d]);
                            highs[d] = highs[d].max(uv[d]);
                        }
                    }
                    plane_use(frame, &edges[idx], orientation, points[from], points[to])
                }
                Surface3D::Sphere { .. } if signed == 13 => linear([Q, 0.], [Q, Q]),
                Surface3D::Sphere { .. } if signed == -12 => linear([0., Q], [0., 0.]),
                _ => linear(vtx_label(i, from), vtx_label(i, to)),
            };
            coedges.push(Coedge {
                id: cid(signed),
                edge: edges[idx].id.clone(),
                twin: Some(cid(-signed)),
                orientation,
                pcurve,
            });
        }
        let domain = match i {
            4 => SurfaceDomain {
                u: ANGLE,
                v: range(0., u),
            },
            5 => SurfaceDomain { u: ANGLE, v: UNIT },
            6 => SurfaceDomain { u: ANGLE, v: ANGLE },
            _ => SurfaceDomain {
                u: range(lows[0], highs[0]),
                v: range(lows[1], highs[1]),
            },
        };
        loops.push(Loop {
            id: lid.clone(),
            coedges: ring.iter().map(|&i| cid(i)).collect(),
        });
        faces.push(Face {
            id: ids[i].clone(),
            surface: surfaces[i].clone(),
            domain,
            orientation: if i < 4 {
                old_walls[i].orientation
            } else {
                Orientation::Forward
            },
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
    }
    BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: source.id.clone(),
        placement: source.placement,
        shells: vec![Shell {
            id: source.shells[0].id.clone(),
            kind: ShellKind::Outer,
            faces: ids.to_vec(),
        }],
        faces,
        loops,
        coedges,
        edges,
        vertices: vids
            .into_iter()
            .zip(points)
            .map(|(id, position)| Vertex { id, position })
            .collect(),
    }
}

#[derive(Debug, PartialEq)]
enum WholeTrace {
    Segment(Vec3, Vec3),
    QuarterRun {
        center: Vec3,
        radial: Vec3,
        tangent: Vec3,
        radius: f64,
        quarters: i32,
    },
}

fn cardinal_quarter(a: f64) -> i32 {
    (-8i32..=8)
        .find(|&i| a == f64::from(i) * Q)
        .expect("non-cardinal proof token")
}
fn axes(x: Vec3, y: Vec3, i: i32) -> Vec3 {
    [x, y, -x, -y][i.rem_euclid(4) as usize]
}
fn circle_run(origin: Vec3, x: Vec3, y: Vec3, radius: f64, a: f64, b: f64) -> WholeTrace {
    let (i, j) = (cardinal_quarter(a), cardinal_quarter(b));
    assert_ne!(i, j, "proof cannot invent a collapsed physical edge");
    WholeTrace::QuarterRun {
        center: origin,
        radial: axes(x, y, i),
        tangent: axes(x, y, i + 1) * f64::from((j - i).signum()),
        radius,
        quarters: (j - i).abs(),
    }
}

fn whole_master(e: &Edge, o: Orientation) -> WholeTrace {
    let f = o == Orientation::Forward;
    match e.curve {
        Curve3D::Line { start, end } => {
            if f {
                WholeTrace::Segment(start, end)
            } else {
                WholeTrace::Segment(end, start)
            }
        }
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => {
            let (a, b) = if f {
                (angles.min, angles.max)
            } else {
                (angles.max, angles.min)
            };
            circle_run(frame.origin, frame.x_axis, frame.y_axis, radius, a, b)
        }
        _ => panic!("nonanalytic proof master"),
    }
}

fn whole_lift(f: &Face, c: &Coedge) -> WholeTrace {
    match (&f.surface, &c.pcurve) {
        (Surface3D::Plane { frame }, PCurve2D::Line { start, end, .. }) => WholeTrace::Segment(
            frame.point_at(start[0], start[1]),
            frame.point_at(end[0], end[1]),
        ),
        (
            Surface3D::Plane { frame },
            PCurve2D::Arc {
                center,
                radius,
                angles,
                reversed,
            },
        ) => {
            let (a, b) = if *reversed {
                (angles.max, angles.min)
            } else {
                (angles.min, angles.max)
            };
            circle_run(
                frame.point_at(center[0], center[1]),
                frame.x_axis,
                frame.y_axis,
                *radius,
                a,
                b,
            )
        }
        (Surface3D::Cylinder { frame, radius }, PCurve2D::Line { start, end, .. }) => {
            if start[0] == end[0] {
                let radial = axes(frame.x_axis, frame.y_axis, cardinal_quarter(start[0]));
                let at = |v| frame.origin + radial * *radius + frame.normal * v;
                WholeTrace::Segment(at(start[1]), at(end[1]))
            } else {
                assert_eq!(start[1], end[1]);
                circle_run(
                    frame.origin + frame.normal * start[1],
                    frame.x_axis,
                    frame.y_axis,
                    *radius,
                    start[0],
                    end[0],
                )
            }
        }
        (
            Surface3D::ExtrudedSurface {
                profile: Curve3D::Arc { frame, radius, .. },
                displacement,
            },
            PCurve2D::Line { start, end, .. },
        ) => {
            if start[0] == end[0] {
                let radial = axes(frame.x_axis, frame.y_axis, cardinal_quarter(start[0]));
                let at = |v| frame.origin + radial * *radius + *displacement * v;
                WholeTrace::Segment(at(start[1]), at(end[1]))
            } else {
                assert_eq!(start[1], end[1]);
                circle_run(
                    frame.origin + *displacement * start[1],
                    frame.x_axis,
                    frame.y_axis,
                    *radius,
                    start[0],
                    end[0],
                )
            }
        }
        (Surface3D::Sphere { frame, radius }, PCurve2D::Line { start, end, .. }) => {
            if start[0] == end[0] {
                let radial = axes(frame.x_axis, frame.y_axis, cardinal_quarter(start[0]));
                circle_run(
                    frame.origin,
                    radial,
                    frame.normal,
                    *radius,
                    start[1],
                    end[1],
                )
            } else {
                assert_eq!(
                    (start[1], end[1]),
                    (0., 0.),
                    "upper pole UV side isn't a physical edge"
                );
                circle_run(
                    frame.origin,
                    frame.x_axis,
                    frame.y_axis,
                    *radius,
                    start[0],
                    end[0],
                )
            }
        }
        _ => panic!("unproven whole-interval harmonic trace"),
    }
}

fn analytically_check_lifts(candidate: &BrepBodyV2) {
    let ring_at = |f: &Face| {
        candidate
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .unwrap()
    };
    let co_at = |id: &CoedgeId| candidate.coedges.iter().find(|c| &c.id == id).unwrap();
    let edge_at = |id: &EdgeId| candidate.edges.iter().find(|e| &e.id == id).unwrap();
    let vtx = |id: &VertexId| {
        candidate
            .vertices
            .iter()
            .find(|n| &n.id == id)
            .unwrap()
            .position
    };
    for face in &candidate.faces {
        let ring = ring_at(face);
        let lift = |uv: [f64; 2]| match &face.surface {
            Surface3D::Plane { frame } => frame.point_at(uv[0], uv[1]),
            Surface3D::Cylinder { frame, radius } => {
                frame.origin
                    + (frame.x_axis * uv[0].cos() + frame.y_axis * uv[0].sin()) * *radius
                    + frame.normal * uv[1]
            }
            Surface3D::Sphere { frame, radius } => {
                frame.origin
                    + ((frame.x_axis * uv[0].cos() + frame.y_axis * uv[0].sin()) * uv[1].cos()
                        + frame.normal * uv[1].sin())
                        * *radius
            }
            Surface3D::ExtrudedSurface {
                profile: Curve3D::Arc { frame, radius, .. },
                displacement,
            } => {
                frame.origin
                    + (frame.x_axis * uv[0].cos() + frame.y_axis * uv[0].sin()) * *radius
                    + *displacement * uv[1]
            }
            _ => panic!("unexpected proof surface"),
        };
        for (i, cid) in ring.coedges.iter().enumerate() {
            let c = co_at(cid);
            let twin = co_at(c.twin.as_ref().unwrap());
            let next = co_at(&ring.coedges[(i + 1) % ring.coedges.len()]);
            let e = edge_at(&c.edge);
            let q = edge_at(&next.edge);
            assert_eq!(twin.twin.as_ref(), Some(&c.id));
            assert_eq!(twin.edge, c.edge);
            assert_ne!(twin.orientation, c.orientation);
            assert_eq!(
                whole_lift(face, c),
                whole_master(e, c.orientation),
                "whole analytic trace, not point samples, must identify the owned master"
            );
            let (a, b) = if c.orientation == Orientation::Forward {
                (&e.start, &e.end)
            } else {
                (&e.end, &e.start)
            };
            let n = if next.orientation == Orientation::Forward {
                &q.start
            } else {
                &q.end
            };
            assert_eq!(
                b, n,
                "curve trimming must close at its single persisted vertex"
            );
            for t in [0., 0.125, 0.25, 0.5, 0.75, 0.875, 1.] {
                let uv = match c.pcurve {
                    PCurve2D::Line { start, end, .. } => [
                        start[0] + (end[0] - start[0]) * t,
                        start[1] + (end[1] - start[1]) * t,
                    ],
                    PCurve2D::Arc {
                        center,
                        radius,
                        angles,
                        reversed,
                    } => {
                        let s = if reversed { 1. - t } else { t };
                        let u = angles.min + (angles.max - angles.min) * s;
                        [center[0] + radius * u.cos(), center[1] + radius * u.sin()]
                    }
                    _ => panic!("not a proof pcurve"),
                };
                let s = if c.orientation == Orientation::Forward {
                    t
                } else {
                    1. - t
                };
                let actual = match e.curve {
                    Curve3D::Line { start, end } => start + (end - start) * s,
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    } => {
                        let angle = angles.min + (angles.max - angles.min) * s;
                        frame.origin
                            + (frame.x_axis * angle.cos() + frame.y_axis * angle.sin()) * radius
                    }
                    _ => panic!("not a proof edge"),
                };
                assert!(
                    lift(uv).distance(actual) < 1.0e-12,
                    "{} {:?} {t}: {:?} != {actual:?}",
                    face.id.0,
                    e.id,
                    lift(uv)
                );
                if t == 0. {
                    assert!(vtx(a).distance(actual) < 1.0e-12);
                }
                if t == 1. {
                    assert!(vtx(b).distance(actual) < 1.0e-12);
                }
            }
        }
    }
}

#[test]
fn wave_b_exact_spherical_seam_accepts_closed_carriers_without_edit_or_step_claim() {
    for (l, r, h, placed) in [(4., 1., 3., false), (2.5, 0.5, 1.75, true)] {
        let source = make_source(l, r, h, placed);
        let candidate = materialize(&source, geometry(&source, l, r, h));
        analytically_check_lifts(&candidate);
        validate::validate(&candidate, T).unwrap();
        assert!(matches!(
            crate::brep::v2::measure::measure(&candidate),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "measure",
                ..
            })
        ));
        assert!(crate::brep::v2::tessellate::tessellate(&candidate, 1e-3).is_ok());
    }
}
#[test]
fn wave_b_exact_spherical_seam_ignores_labels_record_order_and_ring_start() {
    let source = make_source(4., 1., 3., true);
    let candidate = materialize(&source, geometry(&source, 4., 1., 3.));
    let mut value = serde_json::to_value(candidate).unwrap();
    let mut names = std::collections::BTreeMap::new();
    for kind in ["vertices", "edges", "coedges", "loops", "faces", "shells"] {
        #[allow(clippy::needless_range_loop)]
        for k in 0..value[kind].as_array().unwrap().len() {
            names.insert(
                value[kind][k]["id"].as_str().unwrap().to_owned(),
                format!("{kind}-anonymized-{k}"),
            );
        }
        value[kind].as_array_mut().unwrap().reverse();
    }
    fn rename(v: &mut serde_json::Value, names: &std::collections::BTreeMap<String, String>) {
        match v {
            serde_json::Value::String(s) => {
                if let Some(n) = names.get(s) {
                    *s = n.clone();
                }
            }
            serde_json::Value::Array(a) => {
                for item in a {
                    rename(item, names)
                }
            }
            serde_json::Value::Object(o) => {
                for item in o.values_mut() {
                    rename(item, names)
                }
            }
            _ => {}
        }
    }
    rename(&mut value, &names);
    for l in value["loops"].as_array_mut().unwrap() {
        l["coedges"].as_array_mut().unwrap().rotate_left(1);
    }
    let renamed = serde_json::from_value(value).unwrap();
    validate::validate(&renamed, T).unwrap();
}
#[test]
fn wave_b_exact_spherical_seam_rejects_polar_uv_bridge_and_nearby_sphere() {
    let source = make_source(4., 1., 3., false);
    let candidate = materialize(&source, geometry(&source, 4., 1., 3.));
    let mut leaked = candidate.clone();
    let ring = leaked
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Sphere { .. }))
        .unwrap()
        .outer_loop
        .clone()
        .unwrap();
    let meridian = &leaked.loops.iter().find(|l| l.id == ring).unwrap().coedges[1];
    leaked
        .coedges
        .iter_mut()
        .find(|c| c.id == *meridian)
        .unwrap()
        .pcurve = linear([0., Q], [Q, Q]);
    assert!(matches!(
        validate::validate(&leaked, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));

    let mut rounded = candidate.clone();
    let Some(Surface3D::Sphere { radius, .. }) = rounded
        .faces
        .iter_mut()
        .map(|f| &mut f.surface)
        .find(|s| matches!(s, Surface3D::Sphere { .. }))
    else {
        panic!("test without sphere");
    };
    *radius = f64::from_bits(radius.to_bits() + 1);
    assert!(matches!(
        validate::validate(&rounded, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let mut detached = candidate;
    let pole = detached
        .vertices
        .iter()
        .find(|v| v.position == p(4., 1., 3.))
        .unwrap()
        .clone();
    let plane_only_duplicate = VertexId("duplicate-pole".into());
    let incoming = detached
        .edges
        .iter_mut()
        .find(|e| e.end == pole.id)
        .unwrap();
    incoming.end = plane_only_duplicate.clone();
    detached.vertices.push(Vertex {
        id: plane_only_duplicate,
        position: pole.position,
    });
    assert!(matches!(
        validate::validate(&detached, T),
        Err(BrepV2Error::InvalidTopology { .. })
    ));
}

fn drift_spherical_uv(step: &str) -> String {
    let by_id: std::collections::BTreeMap<_, _> = step
        .lines()
        .filter_map(|row| row.split_once('='))
        .filter(|(id, _)| id.starts_with('#'))
        .collect();
    let (surface, _) = by_id
        .iter()
        .find(|(_, row)| row.starts_with("SPHERICAL_SURFACE("))
        .unwrap();
    let prefix = format!("PCURVE('',{surface},");
    for rep in by_id
        .values()
        .filter_map(|row| row.strip_prefix(&prefix))
        .filter_map(|v| v.strip_suffix(");"))
    {
        let curve = by_id[rep]
            .strip_prefix("DEFINITIONAL_REPRESENTATION('',(")
            .unwrap()
            .split_once("),")
            .unwrap()
            .0;
        let xy = by_id[curve]
            .strip_prefix("B_SPLINE_CURVE_WITH_KNOTS('',1,(")
            .unwrap()
            .split_once("),")
            .unwrap()
            .0;
        for id in xy.split(',') {
            let point = by_id[id]
                .strip_prefix("CARTESIAN_POINT('',(")
                .unwrap()
                .strip_suffix("));")
                .unwrap();
            let (u, v) = point.split_once(',').unwrap();
            if v.parse::<f64>().unwrap() == Q {
                return step.replacen(
                    &format!("{id}={}", by_id[id]),
                    &format!("{id}=CARTESIAN_POINT('',({u},{}));", Q * 0.75),
                    1,
                );
            }
        }
    }
    panic!("no actual polar boundary parameter in serialized surface")
}

#[test]
fn wave_b_exact_spherical_seam_step_ap214_ap242_roundtrip_and_rejects_uv_tamper() {
    for (l, r, h, placed) in [(4., 1., 3., false), (2.5, 0.5, 1.75, true)] {
        let stock = make_source(l, r, h, placed);
        let expected = materialize(&stock, geometry(&stock, l, r, h));
        for (label, schema) in [
            ("ap214", step_io::StepSchema::Ap214),
            ("ap242", step_io::StepSchema::Ap242),
        ] {
            let raw = step_io::write_step(&expected, schema).unwrap();
            for (entity, n) in [
                ("SPHERICAL_SURFACE(", 1),
                ("CYLINDRICAL_SURFACE(", 1),
                ("SURFACE_OF_LINEAR_EXTRUSION(", 1),
                ("MANIFOLD_SOLID_BREP(", 1),
                ("PCURVE(", 28),
                ("CLOSED_SHELL(", 1),
            ] {
                assert_eq!(raw.matches(entity).count(), n, "{label}: {entity}");
            }
            let actual = step_io::read_step(&raw).unwrap();
            validate::validate(&actual, T).unwrap();
            analytically_check_lifts(&actual);
            assert_eq!(actual.placement, expected.placement);
            assert_eq!(actual.id, expected.id);
            assert_eq!(actual.vertices.len(), expected.vertices.len());
            let by_key = |b: &BrepBodyV2| {
                b.vertices
                    .iter()
                    .map(|v| (v.id.clone(), v.position))
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            assert_eq!(by_key(&actual), by_key(&expected));
            let masters = |b: &BrepBodyV2| {
                b.edges
                    .iter()
                    .map(|e| (e.id.clone(), e.clone()))
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            assert_eq!(masters(&actual), masters(&expected));
            let supports = |b: &BrepBodyV2| {
                b.faces
                    .iter()
                    .map(|f| (f.id.clone(), (f.orientation, f.surface.clone())))
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            assert_eq!(supports(&actual), supports(&expected));
            let altered = drift_spherical_uv(&raw);
            assert_ne!(altered, raw);
            assert!(
                step_io::read_step(&altered).is_err(),
                "uncertified polar trim admitted ({label})"
            );
            if let Some(dir) = std::env::var_os("TOMO_SPHERE_STEP_ORACLE_DIR") {
                let dir = std::path::PathBuf::from(dir);
                let ordinal = if placed { "placement" } else { "identity" };
                std::fs::write(dir.join(format!("{label}-{ordinal}.step")), raw).unwrap();
            }
        }
    }
}

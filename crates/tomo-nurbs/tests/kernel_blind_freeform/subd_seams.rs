//! Independent uniform-cubic and polynomial-volume oracles for native seams.
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        boolean::ops::BooleanOpV2,
        command::{
            EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2, PreviewLeaseV2,
        },
        extra_subd_ops::{conversion_quality, ExtraSubdOpV2},
        measure, native_subd, primitives,
        session::KernelSessionV2,
        sweep_extrude, tessellate, validate, BodyId, BrepBodyV2, Curve3D, Orientation,
        RigidPlacement, ShellKind, SubdDisplayModeV2, Surface3D,
    },
    ControlPoint, NurbsSurface,
};
use tomo_subd::{edge_key, SubDMesh};

const TOL: f64 = 1e-9;
const X: [f64; 5] = [0., 0.12, 0.37, 1.09, 1.97];
const Y: [f64; 5] = [0., 0.19, 0.54, 0.91, 1.6];

fn id(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}

fn pose() -> RigidPlacement {
    RigidPlacement::try_from(Plane::from_origin_normal(
        Vec3::new(2717.173, -4251.619, 217.187),
        Vec3::new(0.317, -0.419, 1.),
    ))
    .unwrap()
}

fn pole(i: usize, j: usize) -> Vec3 {
    let (x, y) = (X[i], Y[j]);
    let z = 0.071 * x * x + 0.033 * x * y - 0.053 * y * y + 0.016 * ((i % 2) * (j % 2)) as f64;
    Vec3::new(x, y, z)
}

fn decimal_cage(rotated_charts: bool) -> SubDMesh {
    let mut cage = SubDMesh::new("nonuniform-decimal-open-graph");
    for i in 0..5 {
        for j in 0..5 {
            cage.vertices.push(pole(i, j));
            if i < 4 && j < 4 {
                let a = 5 * i + j;
                let mut q = [a, a + 5, a + 6, a + 1];
                if rotated_charts {
                    q.rotate_left((2 * i + j + i * j) % 4);
                }
                cage.faces.push(q.to_vec());
            }
        }
    }
    cage
}

fn uniform_cubic(t: f64) -> ([f64; 4], [f64; 4], [f64; 4]) {
    let (t2, t3, r) = (t * t, t * t * t, 1. - t);
    (
        [
            r * r * r / 6.,
            (3. * t3 - 6. * t2 + 4.) / 6.,
            (-3. * t3 + 3. * t2 + 3. * t + 1.) / 6.,
            t3 / 6.,
        ],
        [
            -0.5 * r * r,
            (9. * t2 - 12. * t) / 6.,
            (-9. * t2 + 6. * t + 3.) / 6.,
            0.5 * t2,
        ],
        [r, 3. * t - 2., 1. - 3. * t, t],
    )
}

// Evaluate the original uniform cubic B-spline basis and its jet, not the
// restriction matrix, generated Bézier controls, or surface evaluator.
fn expected_limit(i: usize, j: usize, u: f64, v: f64) -> [Vec3; 6] {
    let (bu, du, ddu) = uniform_cubic(u);
    let (bv, dv, ddv) = uniform_cubic(v);
    let mut jet = [Vec3::zero(); 6];
    for a in 0..4 {
        for b in 0..4 {
            let p = pole(i - 1 + a, j - 1 + b);
            for (q, weight) in jet.iter_mut().zip([
                bu[a] * bv[b],
                du[a] * bv[b],
                bu[a] * dv[b],
                ddu[a] * bv[b],
                bu[a] * ddv[b],
                du[a] * dv[b],
            ]) {
                *q = *q + p * weight;
            }
        }
    }
    jet
}

fn check_chart(surface: &NurbsSurface, i: usize, j: usize, ring: &[usize]) {
    let lattice = |k: usize| [(k / 5) as f64, (k % 5) as f64];
    let [x0, y0] = lattice(ring[0]);
    let [x1, y1] = lattice(ring[1]);
    let [x3, y3] = lattice(ring[3]);
    let (a, b, c, d) = (x1 - x0, y1 - y0, x3 - x0, y3 - y0);
    for (s, t) in [(0., 0.), (0.23, 0.61), (1., 0.37), (0.53, 1.), (1., 1.)] {
        let (u, v) = (x0 - i as f64 + a * s + c * t, y0 - j as f64 + b * s + d * t);
        let [p, pu, pv, puu, pvv, puv] = expected_limit(i, j, u, v);
        let want = [
            p,
            pu * a + pv * b,
            pu * c + pv * d,
            puu * (a * a) + pvv * (b * b) + puv * (2. * a * b),
            puu * (c * c) + pvv * (d * d) + puv * (2. * c * d),
            puu * (a * c) + pvv * (b * d) + puv * (a * d + b * c),
        ];
        let (p, ps, pt, pss, ptt, pst) = surface.second_derivatives_with_mixed(s, t);
        for (k, (have, want)) in [p, ps, pt, pss, ptt, pst].into_iter().zip(want).enumerate() {
            assert!(
                have.distance(want) <= 1e-13,
                "jet {k} at {i}/{j}: {have:?} vs {want:?}"
            );
        }
    }
}

fn preview(s: &mut KernelSessionV2, edit: Cmd) -> PreviewLeaseV2 {
    let revision = s.revision();
    let res = s
        .execute(Cmd::Preview {
            owner: "native-freeform".into(),
            base_revision: revision,
            edit: Box::new(edit),
        })
        .expect("native edit preview");
    assert_eq!(res.revision, revision);
    let KernelOutputV2::Preview { lease, .. } = res.output else {
        panic!("missing preview lease")
    };
    lease
}

fn draft<'a>(s: &'a KernelSessionV2, lease: &PreviewLeaseV2, name: &str) -> &'a BrepBodyV2 {
    let Some(KernelEntityV2::Body { body }) = s.preview_entity(lease, &id(name)).unwrap() else {
        panic!("missing preview body {name}");
    };
    body
}

#[test]
fn native_decimal_subd_regular_patches_share_the_complete_same_master_in_either_chart_order() {
    for rotated in [false, true] {
        let cage = decimal_cage(rotated);
        let source = native_subd::from_cage(
            BodyId("decimal-cage".into()),
            pose(),
            &cage,
            SubdDisplayModeV2::Smooth,
        )
        .unwrap();
        let op = ExtraSubdOpV2::ToNurbs {
            sources: vec![source.id.clone()],
            delete_input: false,
            tolerance: TOL,
        };
        let quality = conversion_quality(&op, "seams", |_| Ok(source.clone())).unwrap();
        let q = &quality[0]["quality"];
        assert_eq!(q["source_faces"], 16);
        assert_eq!(q["exact_regular_faces"], 4);
        assert_eq!(q["approximated_source_faces"], 12);
        assert!(q["roundoff_upper_m"].as_f64().unwrap() <= TOL);
        assert!(!q["tolerance_reached"].as_bool().unwrap()); // Do not conflate the boundary with exact regular interiors.
        let mut s = KernelSessionV2::new("native-regular-seam").unwrap();
        s.import_bodies_atomic_at(0, vec![source.clone()]).unwrap();
        let lease = preview(
            &mut s,
            Cmd::ExtraSubdOp {
                op,
                output_prefix: "seams".into(),
                layer: None,
                object_ids: None,
            },
        );
        let mut shared = BTreeMap::new();
        let mut pairs = 0;
        let mut saved = Vec::new();
        for (i, j) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
            let k = 4 * i + j;
            let row = &q["coverage"][k];
            assert_eq!(row["regular_exact_span"], true);
            assert_eq!(row["output_ids"].as_array().unwrap().len(), 1);
            let name = row["output_ids"][0].as_str().unwrap();
            let body = draft(&s, &lease, name);
            let ring = &cage.faces[k];
            assert_eq!(body.placement, source.placement);
            assert!(matches!(body.shells.as_slice(), [sh] if sh.kind == ShellKind::Open));
            let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
                panic!()
            };
            assert_eq!((surface.degree_u, surface.degree_v), (3, 3));
            check_chart(surface, i, j, ring);
            for side in 0..4 {
                let (a, b) = (ring[side], ring[(side + 1) % 4]);
                let use_id = &body.loops[0].coedges[side];
                let u = body.coedges.iter().find(|u| &u.id == use_id).unwrap();
                let edge = body.edges.iter().find(|e| e.id == u.edge).unwrap();
                let Curve3D::NurbsCurve { curve } = &edge.curve else {
                    panic!("not a native NURBS master")
                };
                assert_eq!(curve.degree, 3);
                assert_eq!(curve.knots, [0., 0., 0., 0., 1., 1., 1., 1.]);
                let mut bits = curve
                    .control_points
                    .iter()
                    .map(|p| {
                        [
                            p.pos.x.to_bits(),
                            p.pos.y.to_bits(),
                            p.pos.z.to_bits(),
                            p.weight.to_bits(),
                        ]
                    })
                    .collect::<Vec<_>>();
                if (u.orientation == Orientation::Reversed) != (a > b) {
                    bits.reverse();
                }
                if let Some(previous) = shared.insert(edge_key(a, b), bits.clone()) {
                    assert_eq!(
                        previous, bits,
                        "authored source edge {a}/{b} cracked, rotated={rotated}"
                    );
                    pairs += 1;
                }
            }
            let display = tessellate::tessellate(body, 1e-4).unwrap();
            assert!(body
                .edges
                .iter()
                .all(|e| display.edge_segment_ids.contains(&e.id)));
            saved.push((name.to_owned(), body.clone()));
        }
        assert_eq!(pairs, 4); // Two row and two column seams, including reversed chart axes.
        let revision = s.revision();
        assert_eq!(
            s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
            revision + 1
        );
        let archive = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold-regular-seam", &archive).unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id("decimal-cage")).unwrap(), &source);
        assert!(saved.iter().all(|(n, _)| cold.body(&id(n)).is_err()));
        cold.execute(Cmd::Redo {}).unwrap();
        for (n, b) in saved {
            assert_eq!(cold.body(&id(&n)).unwrap(), &b);
        }
    }
}

const W: f64 = 8.;
const D: f64 = 4.;
const K: [f64; 6] = [0., 0., 0., 1., 1., 1.];

fn bilinear(u: f64, v: f64) -> f64 {
    2. + u + 0.5 * v + 0.25 * u * v
}

fn height(u: f64, v: f64) -> f64 {
    bilinear(u, v) + 0.5 * u * (1. - u) * v * (1. - v)
}

// Independent 8-point Gauss-Legendre integration: exact through degree 15
// for the volume/moment polynomials; ample precision for the smooth area.
fn integral(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    const S: [f64; 4] = [
        0.1834346424956498,
        0.525532409916329,
        0.7966664774136267,
        0.9602898564975363,
    ];
    const W: [f64; 4] = [
        0.362683783378362,
        0.3137066458778873,
        0.2223810344533745,
        0.1012285362903763,
    ];
    let center = (a + b) * 0.5;
    let half = (b - a) * 0.5;
    half * (0..4)
        .map(|i| W[i] * (f(center - half * S[i]) + f(center + half * S[i])))
        .sum::<f64>()
}

type Rect = [f64; 4];
fn over(rects: &[Rect], f: impl Fn(f64, f64) -> f64) -> f64 {
    rects
        .iter()
        .map(|&[u0, u1, v0, v1]| integral(u0, u1, |u| integral(v0, v1, |v| f(u, v))))
        .sum()
}

fn roof_measure(b: &BrepBodyV2, rects: &[Rect], loop_: &[[f64; 2]]) {
    let vol = W * D * over(rects, height);
    let moment = Vec3::new(
        W * D * over(rects, |u, v| W * u * height(u, v)),
        W * D * over(rects, |u, v| D * v * height(u, v)),
        W * D * over(rects, |u, v| 0.5 * height(u, v).powi(2)),
    );
    let want_c = pose().world_point(moment * (1. / vol)).unwrap();
    let roof_area = over(rects, |u, v| {
        let hx = D * (1. + 0.25 * v + 0.5 * (1. - 2. * u) * v * (1. - v));
        let hy = W * (0.5 + 0.25 * u + 0.5 * u * (1. - u) * (1. - 2. * v));
        ((W * D).powi(2) + hx * hx + hy * hy).sqrt()
    });
    let wall_area = (0..loop_.len())
        .map(|i| {
            let [u0, v0] = loop_[i];
            let [u1, v1] = loop_[(i + 1) % loop_.len()];
            let length = (W * (u1 - u0)).hypot(D * (v1 - v0));
            length * integral(0., 1., |s| height(u0 + (u1 - u0) * s, v0 + (v1 - v0) * s))
        })
        .sum::<f64>();
    let want_area = W * D * over(rects, |_, _| 1.) + roof_area + wall_area;
    let m = measure::volume_centroid(b, TOL).unwrap();
    assert!((m.volume - vol).abs() < 2e-10, "volume {m:?} != {vol}");
    assert!(m.centroid.distance(want_c) < TOL);
    let area = measure::spline_area_bounds(b, TOL, 0.02).unwrap();
    assert!(
        area.lower - 1e-10 <= want_area && want_area <= area.upper + 1e-10,
        "{area:?} vs {want_area}"
    );
    assert!(area.upper - area.lower <= 0.02);
}

#[test]
fn tilted_common_placement_warped_heightfield_boolean_keeps_exact_roofs_and_true_boundary() {
    let f = pose();
    let controls = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                let (u, v) = (0.5 * i as f64, 0.5 * j as f64);
                // The only extra coefficient is B^2_1(u) B^2_1(v) / 8:
                // the original eaves are straight, the actual cut eaves bow.
                let extra = if (i, j) == (1, 1) { 0.125 } else { 0. };
                ControlPoint::unweighted(Vec3::new(W * u, D * v, bilinear(u, v) + extra))
            })
        })
        .collect();
    let surface = NurbsSurface::new(2, 2, K.to_vec(), K.to_vec(), 3, 3, controls).unwrap();
    let stock = sweep_extrude::create_heightfield_solid(
        BodyId("roof".into()),
        f.frame(),
        W,
        D,
        &surface,
        TOL,
    )
    .unwrap();
    let tool = primitives::create_box(BodyId("cutter".into()), f, W / 2., D / 2., 8.).unwrap();
    let inside = [[0., 0.5, 0., 0.5]];
    let inside_ring = [[0., 0.], [0.5, 0.], [0.5, 0.5], [0., 0.5]];
    let outside = [[0., 0.5, 0.5, 1.], [0.5, 1., 0., 0.5], [0.5, 1., 0.5, 1.]];
    let outside_ring = [
        [0.5, 0.],
        [1., 0.],
        [1., 1.],
        [0., 1.],
        [0., 0.5],
        [0.5, 0.5],
    ];
    for (op, rects, outline) in [
        (
            BooleanOpV2::Intersection,
            inside.as_slice(),
            inside_ring.as_slice(),
        ),
        (
            BooleanOpV2::Difference,
            outside.as_slice(),
            outside_ring.as_slice(),
        ),
    ] {
        let mut s = KernelSessionV2::new("tilted-heightfield").unwrap();
        s.import_bodies_atomic_at(0, vec![stock.clone(), tool.clone()])
            .unwrap();
        let lease = preview(
            &mut s,
            Cmd::Boolean {
                left: stock.id.clone(),
                right: tool.id.clone(),
                operation: op,
            },
        );
        let b = draft(&s, &lease, "roof");
        assert_eq!(b.placement, f);
        assert!(matches!(b.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer));
        assert_eq!(b.vertices.len() + b.faces.len(), b.edges.len() + 2);
        validate::validate(b, TOL).unwrap();
        for c in &b.coedges {
            let twin = b
                .coedges
                .iter()
                .find(|t| Some(&t.id) == c.twin.as_ref())
                .unwrap();
            assert_eq!(twin.twin.as_ref(), Some(&c.id));
            assert_eq!(twin.edge, c.edge);
            assert_ne!(twin.orientation, c.orientation);
        }
        let roofs = b
            .faces
            .iter()
            .filter_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface } => Some(surface),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(roofs.len(), rects.len());
        for r in roofs {
            let p = r.evaluate(0.37, 0.61);
            assert!((p.z - height(p.x / W, p.y / D)).abs() < 2e-14);
        }
        roof_measure(b, rects, outline);
        let expected = b.clone();
        assert_eq!(s.body(&id("roof")).unwrap(), &stock);
        let revision = s.revision();
        assert_eq!(
            s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
            revision + 1
        );
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold-roof",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id("roof")).unwrap(), &stock);
        assert_eq!(cold.body(&id("cutter")).unwrap(), &tool);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id("roof")).unwrap(), &expected);
    }
}

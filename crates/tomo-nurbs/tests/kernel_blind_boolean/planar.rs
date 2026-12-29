//! Randomized near-coplanar and oblique-prism probes through the native Boolean command.
//! Oracle geometry is computed from the input dimensions, independently of B-Rep operators.
use std::{
    collections::{BTreeMap, BTreeSet},
    panic::{catch_unwind, AssertUnwindSafe},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2::{self, Difference, Intersection, Union},
    command::KernelCommandV2,
    measure::measure,
    session::KernelSessionV2,
    validate::validate,
    BodyId, BrepBodyV2, Curve3D, RigidPlacement, ShellKind, Surface3D,
};

const TOL: f64 = 1e-9;
const CASES: usize = 18;
const OPS: [BooleanOpV2; 3] = [Union, Intersection, Difference];

struct SplitMix64(u64);

impl SplitMix64 {
    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        lo + (hi - lo) * ((z ^ (z >> 31)) >> 11) as f64 * (1.0 / (1_u64 << 53) as f64)
    }
}

#[derive(Clone, Copy, Debug)]
struct Prism {
    frame: Plane,
    dims: [f64; 3],
}

#[derive(Clone, Copy, Debug)]
struct Mass {
    volume: f64,
    area: f64,
    first_moment: Vec3,
}

impl Default for Mass {
    fn default() -> Self {
        Self {
            volume: 0.,
            area: 0.,
            first_moment: Vec3::new(0., 0., 0.),
        }
    }
}

impl Mass {
    fn centroid(self) -> Vec3 {
        self.first_moment * (1. / self.volume)
    }
}

fn has(op: BooleanOpV2, a: bool, b: bool) -> bool {
    match op {
        Union => a || b,
        Intersection => a && b,
        Difference => a && !b,
    }
}

// Orthogonal partition oracle. Each open grid cell has constant set membership;
// each transition contributes exactly one exposed face. No hull or trim code.
fn grid_oracle(a: Prism, b: Prism, op: BooleanOpV2) -> Mass {
    let origin = |p: Prism| [p.frame.origin.x, p.frame.origin.y, p.frame.origin.z];
    let x = origin(a);
    let y = origin(b);
    let hi = |low: [f64; 3], d: [f64; 3]| std::array::from_fn(|j| low[j] + d[j]);
    let ax = hi(x, a.dims);
    let by = hi(y, b.dims);
    let levels: [Vec<f64>; 3] = std::array::from_fn(|j| {
        let mut v = vec![x[j], y[j], ax[j], by[j]];
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    });
    let member = |idx: [usize; 3]| {
        if (0..3).any(|j| idx[j] + 1 >= levels[j].len()) {
            return false;
        }
        let contains = |l: [f64; 3], h: [f64; 3]| {
            (0..3).all(|j| levels[j][idx[j]] >= l[j] && levels[j][idx[j] + 1] <= h[j])
        };
        has(op, contains(x, ax), contains(y, by))
    };
    let mut out = Mass::default();
    for i in 0..levels[0].len() - 1 {
        for j in 0..levels[1].len() - 1 {
            for k in 0..levels[2].len() - 1 {
                let id = [i, j, k];
                if !member(id) {
                    continue;
                }
                let d: [f64; 3] = std::array::from_fn(|n| levels[n][id[n] + 1] - levels[n][id[n]]);
                let c: [f64; 3] = std::array::from_fn(|n| levels[n][id[n]] + d[n] / 2.);
                let v = d.iter().product::<f64>();
                out.volume += v;
                out.first_moment = out.first_moment + Vec3::new(c[0], c[1], c[2]) * v;
                for n in 0..3 {
                    let face = d[(n + 1) % 3] * d[(n + 2) % 3];
                    let mut peer = id;
                    peer[n] += 1;
                    if !member(peer) {
                        out.area += face;
                    }
                    if id[n] == 0 {
                        out.area += face;
                    } else {
                        peer[n] -= 2;
                        if !member(peer) {
                            out.area += face;
                        }
                    }
                }
            }
        }
    }
    out
}

fn world_vector(frame: Plane, p: Vec3) -> Vec3 {
    frame.x_axis * p.x + frame.y_axis * p.y + frame.normal * p.z
}

#[derive(Clone, Copy)]
struct Halfspace {
    outward: Vec3,
    support: f64,
}

fn supports(p: Prism) -> [Halfspace; 6] {
    let axes = [p.frame.x_axis, p.frame.y_axis, p.frame.normal];
    std::array::from_fn(|i| {
        let j = i / 2;
        let e = axes[j];
        let o = e.dot(p.frame.origin);
        if i % 2 == 0 {
            Halfspace {
                outward: -e,
                support: -o,
            }
        } else {
            Halfspace {
                outward: e,
                support: o + p.dims[j],
            }
        }
    })
}

// Independent intersection oracle: enumerate triple-plane corners of the
// convex half-space arrangement, integrate each supporting face by outward
// signed tetrahedra. No kernel trimming, welding or topology participates.
fn convex_oracle(a: Prism, b: Prism, op: BooleanOpV2) -> Mass {
    // Separate oracle roundoff epsilons; never used as kernel edit tolerance.
    const ORACLE_EPS: f64 = 1e-11;
    let planes: Vec<_> = supports(a).into_iter().chain(supports(b)).collect();
    let mut vertices: Vec<Vec3> = Vec::new();
    for i in 0..planes.len() {
        let Halfspace {
            outward: u,
            support: d,
        } = planes[i];
        for j in i + 1..planes.len() {
            let Halfspace {
                outward: v,
                support: e,
            } = planes[j];
            for &Halfspace {
                outward: w,
                support: f,
            } in &planes[j + 1..]
            {
                let vw = v.cross(w);
                let det = u.dot(vw);
                if det.abs() <= ORACLE_EPS {
                    continue;
                }
                let p = (vw * d + w.cross(u) * e + u.cross(v) * f) * (1. / det);
                if planes
                    .iter()
                    .all(|h| h.outward.dot(p) <= h.support + ORACLE_EPS)
                    && vertices.iter().all(|v| (p - *v).length() > ORACLE_EPS)
                {
                    vertices.push(p);
                }
            }
        }
    }
    let mean = |points: &[Vec3]| {
        points
            .iter()
            .copied()
            .fold(Vec3::new(0., 0., 0.), |a, b| a + b)
            * (1. / points.len() as f64)
    };
    assert!(
        vertices.len() >= 4,
        "generated prisms have nonempty convex intersection"
    );
    let anchor = mean(&vertices);
    let mut i = Mass::default();
    let mut inside = [0.; 2];
    for (k, h) in planes.iter().enumerate() {
        let n = h.outward;
        let mut ring: Vec<_> = vertices
            .iter()
            .copied()
            .filter(|p| (n.dot(*p) - h.support).abs() <= ORACLE_EPS)
            .collect();
        if ring.len() < 3 {
            continue;
        }
        let center = mean(&ring);
        let trial = if n.z.abs() < 0.9 {
            Vec3::unit_z()
        } else {
            Vec3::unit_x()
        };
        let x = trial.cross(n).normalize();
        let y = n.cross(x);
        let angle = |p: Vec3| (p - center).dot(y).atan2((p - center).dot(x));
        ring.sort_by(|a, b| angle(*a).total_cmp(&angle(*b)));
        let p = ring[0];
        for edge in ring[1..].windows(2) {
            let [q, r] = [edge[0], edge[1]];
            let twice_area = (q - p).cross(r - p);
            let area = twice_area.length() / 2.;
            let volume = (p - anchor).dot(twice_area) / 6.;
            i.area += area;
            i.volume += volume;
            i.first_moment = i.first_moment + (anchor + p + q + r) * (volume / 4.);
            inside[k / 6] += area;
        }
    }
    let box_mass = |p: Prism| {
        let [x, y, z] = p.dims;
        let volume = x * y * z;
        let center = p.frame.origin + world_vector(p.frame, Vec3::new(x / 2., y / 2., z / 2.));
        Mass {
            volume,
            area: 2. * (x * y + y * z + z * x),
            first_moment: center * volume,
        }
    };
    let am = box_mass(a);
    let bm = box_mass(b);
    // Transverse supports: exactly one input owns each overlap face.
    match op {
        Union => Mass {
            volume: am.volume + bm.volume - i.volume,
            area: am.area + bm.area - inside[0] - inside[1],
            first_moment: am.first_moment + bm.first_moment - i.first_moment,
        },
        Intersection => i,
        Difference => Mass {
            volume: am.volume - i.volume,
            area: am.area - inside[0] + inside[1],
            first_moment: am.first_moment - i.first_moment,
        },
    }
}

fn box_command(id: &str, p: Prism) -> KernelCommandV2 {
    KernelCommandV2::Box {
        id: BodyId(id.into()),
        placement: RigidPlacement::try_from(p.frame).expect("right-handed orthonormal blind frame"),
        width: p.dims[0],
        depth: p.dims[1],
        height: p.dims[2],
    }
}

fn native_mass(b: &BrepBodyV2, voids: usize) -> Result<Mass, String> {
    validate(b, TOL).map_err(|e| e.to_string())?;
    if b.shells.len() != 1 + voids
        || b.shells
            .iter()
            .filter(|s| s.kind == ShellKind::Outer)
            .count()
            != 1
        || b.shells
            .iter()
            .filter(|s| s.kind == ShellKind::Void)
            .count()
            != voids
    {
        return Err(format!(
            "expected one Outer and {voids} Void shells, got {:?}",
            b.shells
        ));
    }
    if b.faces
        .iter()
        .any(|f| !matches!(f.surface, Surface3D::Plane { .. }) || f.outer_loop.is_none())
        || b.edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err("output is not a trimmed exact planar B-Rep with line edges".into());
    }
    let mut edge_uses = BTreeMap::new();
    for c in &b.coedges {
        edge_uses.entry(&c.edge).or_insert_with(Vec::new).push(c);
    }
    if edge_uses.len() != b.edges.len()
        || edge_uses.values().any(|v| {
            v.len() != 2
                || v[0].orientation == v[1].orientation
                || v[0].twin.as_ref() != Some(&v[1].id)
                || v[1].twin.as_ref() != Some(&v[0].id)
        })
    {
        return Err("an edge lacks two opposite reciprocal coedge uses".into());
    }
    // Euler by connected shell, including inner wires and enclosed voids.
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let faces: BTreeMap<_, _> = b.faces.iter().map(|f| (&f.id, f)).collect();
    for shell in &b.shells {
        let mut vertices = BTreeSet::new();
        let mut used_edges = BTreeSet::new();
        let mut faces_chi = 0isize;
        for id in &shell.faces {
            let face = faces[id];
            faces_chi += 1 - face.inner_loops.len() as isize;
            for loop_id in face.outer_loop.iter().chain(&face.inner_loops) {
                for coedge_id in &loops[loop_id].coedges {
                    let edge = edges[&coedges[coedge_id].edge];
                    used_edges.insert(&edge.id);
                    vertices.insert(&edge.start);
                    vertices.insert(&edge.end);
                }
            }
        }
        let chi = vertices.len() as isize - used_edges.len() as isize + faces_chi;
        if chi != 2 {
            return Err(format!("expected genus zero, V−E+sum(1−face holes)={chi}"));
        }
    }
    let m = measure(b).map_err(|e| e.to_string())?;
    if !m.volume.is_finite()
        || m.volume <= 0.
        || !m.area.is_finite()
        || m.area <= 0.
        || ![m.centroid.x, m.centroid.y, m.centroid.z]
            .iter()
            .all(|v| v.is_finite())
    {
        return Err("non-positive or non-finite mass properties".into());
    }
    Ok(Mass {
        volume: m.volume,
        area: m.area,
        first_moment: m.centroid * m.volume,
    })
}

enum CheckError {
    Topology(String),
    Oracle(String),
}

fn verify(
    s: &KernelSessionV2,
    expect: Mass,
    bodies: usize,
    voids: usize,
    untouched_tool: bool,
) -> Result<Mass, CheckError> {
    let mut got = Mass::default();
    let mut n = 0;
    for (eid, e) in s.entities() {
        if untouched_tool && eid.0 == "right" {
            continue;
        }
        let b = e
            .body()
            .ok_or_else(|| CheckError::Topology("unexpected non-body result".into()))?;
        let m = native_mass(b, voids).map_err(CheckError::Topology)?;
        got.volume += m.volume;
        got.area += m.area;
        got.first_moment = got.first_moment + m.first_moment;
        n += 1;
    }
    if n != bodies {
        return Err(CheckError::Topology(format!(
            "{n} bodies, expected {bodies}"
        )));
    }
    // Fixed measurement budgets (SI) independent of baseline outcomes.
    if (got.volume - expect.volume).abs() > 1e-8
        || (got.area - expect.area).abs() > 2e-8
        || (expect.volume > 0. && (got.centroid() - expect.centroid()).length() > 1e-8)
    {
        return Err(CheckError::Oracle(format!(
            "got {got:?}, expected {expect:?}"
        )));
    }
    Ok(got)
}

#[derive(Default)]
struct Counts {
    constructed: usize,
    identity: usize,
    empty: usize,
    refused: usize,
    panic: usize,
    invalid: usize,
    mismatch: usize,
}

fn run(
    counts: &mut Counts,
    class: &str,
    i: usize,
    a: Prism,
    b: Prism,
    op: BooleanOpV2,
    expect: Mass,
    bodies: usize,
    voids: usize,
    untouched_tool: bool,
) {
    let mut s = KernelSessionV2::new("kernel-blind-planar").expect("native session");
    let edit = KernelCommandV2::Boolean {
        operation: op,
        left: BodyId("left".into()),
        right: BodyId("right".into()),
    };
    for cmd in [box_command("left", a), box_command("right", b)] {
        s.execute(cmd)
            .expect("blind input is a legal positive-volume prism");
    }
    let before = s
        .entities()
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect::<Vec<_>>();
    let revision = s.revision();
    let output = catch_unwind(AssertUnwindSafe(|| s.execute(edit)));
    let (status, actual) = match output {
        Err(_) => {
            counts.panic += 1;
            eprintln!("{class}[{i}] {op:?}: panic; {a:?} {b:?}");
            ("panic", None)
        }
        Ok(Err(e)) => {
            counts.refused += 1;
            eprintln!("{class}[{i}] {op:?}: refusal: {e}; {a:?} {b:?}");
            ("refusal", None)
        }
        Ok(Ok(_)) => match verify(&s, expect, bodies, voids, untouched_tool) {
            Err(CheckError::Topology(e)) => {
                counts.invalid += 1;
                eprintln!("{class}[{i}] {op:?}: invalid result: {e}; {a:?} {b:?}");
                ("invalid", None)
            }
            Err(CheckError::Oracle(e)) => {
                counts.mismatch += 1;
                eprintln!("{class}[{i}] {op:?}: oracle mismatch: {e}; {a:?} {b:?}");
                ("mismatch", None)
            }
            Ok(mass) => {
                let unchanged = s.entities().eq(before.iter().map(|(id, e)| (id, e)))
                    && s.revision() == revision;
                let expect_identity = untouched_tool || op == Union && bodies == 2;
                let outcome = if expect_identity && !unchanged {
                    counts.invalid += 1;
                    eprintln!("{class}[{i}] {op:?}: a no-op changed exact input or revision");
                    "invalid"
                } else if bodies == 0 {
                    counts.empty += 1;
                    "expected_empty"
                } else if unchanged {
                    counts.identity += 1;
                    "identity"
                } else {
                    counts.constructed += 1;
                    "constructed"
                };
                (outcome, (outcome != "invalid").then_some(mass))
            }
        },
    };
    if std::env::var_os("TOMO_KERNEL_BLIND_ORACLE_ROWS").is_some() {
        let as_json = |m: Mass| {
            serde_json::json!({
                "volume": m.volume,
                "area": m.area,
                "centroid": (m.volume > 0.).then(|| m.centroid()),
            })
        };
        println!(
            "kernel_blind_oracle {}",
            serde_json::json!({
                "class": class,
                "index": i,
                "commands": [box_command("left", a), box_command("right", b), KernelCommandV2::Boolean {
                    operation: op, left: BodyId("left".into()), right: BodyId("right".into()),
                }],
                "bodies": bodies,
                "euler_per_body": 2 * (1 + voids),
                "expected": as_json(expect),
                "actual": actual.map(as_json),
                "status": status,
            })
        );
    }
}

fn report(class: &str, seed: u64, counts: Counts, expected: [usize; 3]) {
    println!(
        "kernel_blind {class} seed={seed:#018x} samples={} accepted_oracle={} constructed={} identity={} expected_empty={} refused={} panic={} invalid={} mismatch={}",
        counts.constructed + counts.identity + counts.empty + counts.refused + counts.panic + counts.invalid + counts.mismatch,
        counts.constructed + counts.identity + counts.empty,
        counts.constructed,
        counts.identity,
        counts.empty,
        counts.refused,
        counts.panic,
        counts.invalid,
        counts.mismatch
    );
    assert_eq!(
        counts.refused + counts.panic + counts.invalid + counts.mismatch,
        0,
        "{class}: a legal edit refused, gave a wrong result, or panicked"
    );
    assert_eq!(
        [counts.constructed, counts.identity, counts.empty],
        expected,
        "{class}: changed constructed / identity / empty result counts"
    );
}

#[test]
fn boolean_coplanar_and_quasi_coplanar() {
    const SEED: u64 = 0xc875_9b36_1f2e_bac4;
    let mut rng = SplitMix64(SEED);
    let mut counts = Counts::default();
    for i in 0..CASES {
        let o = Vec3::new(
            rng.between(-3., 3.),
            rng.between(-4., 4.),
            rng.between(-1., 1.),
        );
        let a = Prism {
            frame: Plane {
                origin: o,
                ..Plane::xy()
            },
            dims: [
                rng.between(2.7, 4.9),
                rng.between(2.1, 3.5),
                rng.between(1.7, 3.1),
            ],
        };
        let delta = if i % 3 == 0 {
            0.
        } else {
            let d = 10_f64.powf(rng.between(-5., -2.));
            if i % 3 == 1 {
                d
            } else {
                -d
            }
        };
        let attach = i % 6 >= 3;
        let ox = if attach {
            a.dims[0] + delta
        } else {
            a.dims[0] * 0.63
        };
        // Pick exact contact on the authored coordinate by using the same addition
        // as the grid oracle; all nonzero offsets are well above rounding.
        let b = Prism {
            frame: Plane {
                origin: o + Vec3::new(ox, a.dims[1] * 0.31, if attach { 0. } else { delta }),
                ..Plane::xy()
            },
            dims: [rng.between(1.1, 1.5), a.dims[1] * 0.57, a.dims[2] * 0.63],
        };
        for op in OPS {
            let untouched = attach && delta >= 0. && op == Difference;
            let n = if attach && delta >= 0. && op == Intersection {
                0
            } else if attach && delta > 0. && op == Union {
                2
            } else {
                1
            };
            let ap = a.frame.origin;
            let bp = b.frame.origin;
            let al = [ap.x, ap.y, ap.z];
            let bl = [bp.x, bp.y, bp.z];
            let cavity = op == Difference
                && (0..3).all(|k| al[k] < bl[k] && bl[k] + b.dims[k] < al[k] + a.dims[k]);
            run(
                &mut counts,
                "coplanar",
                i,
                a,
                b,
                op,
                grid_oracle(a, b, op),
                n,
                usize::from(cavity),
                untouched,
            );
        }
    }
    report("coplanar", SEED, counts, [39, 9, 6]);
}

fn tilted_frame(origin: Vec3, yaw: f64, pitch: f64) -> Plane {
    let (s, c) = yaw.sin_cos();
    let (p, q) = pitch.sin_cos();
    Plane {
        origin,
        x_axis: Vec3::new(c * q, s * q, -p),
        y_axis: Vec3::new(-s, c, 0.),
        normal: Vec3::new(c * p, s * p, q),
    }
}

fn orient_in(frame: Plane, local: Plane) -> Plane {
    Plane {
        origin: frame.origin + world_vector(frame, local.origin),
        x_axis: world_vector(frame, local.x_axis),
        y_axis: world_vector(frame, local.y_axis),
        normal: world_vector(frame, local.normal),
    }
}

#[test]
fn boolean_relative_rotation_in_oblique_frame() {
    const SEED: u64 = 0x4d60_2ac4_907b_0762;
    let mut rng = SplitMix64(SEED);
    let mut counts = Counts::default();
    for i in 0..CASES {
        let origin = Vec3::new(
            rng.between(-5., 5.),
            rng.between(-5., 5.),
            rng.between(-5., 5.),
        );
        let base = tilted_frame(origin, rng.between(-1.2, 1.2), rng.between(0.13, 0.91));
        let width = rng.between(3.17, 4.68);
        let depth = rng.between(2.8, 4.2);
        let height = rng.between(1.9, 3.1);
        let o = Vec3::new(
            width - rng.between(0.17, 0.43),
            depth * 0.42,
            height * rng.between(0.22, 0.51),
        );
        let yaw = rng.between(-0.65, 0.65);
        let pitch = if i % 2 == 0 {
            0.
        } else {
            rng.between(0.13, 0.39)
        };
        let a = Prism {
            frame: base,
            dims: [width, depth, height],
        };
        let b = Prism {
            frame: orient_in(base, tilted_frame(o, yaw, pitch)),
            dims: [
                rng.between(0.71, 1.07),
                rng.between(0.59, 0.89),
                height * 0.86,
            ],
        };
        for op in OPS {
            let expect = convex_oracle(a, b, op);
            run(&mut counts, "oblique", i, a, b, op, expect, 1, 0, false);
        }
    }
    report("oblique", SEED, counts, [54, 0, 0]);
}

// A valid, shallow skew cut across a roof/stock datum. The side on the hinge
// can remain at exactly the datum without making the complete supports coplanar.
#[test]
fn boolean_near_parallel_supports_are_not_coincident() {
    const SEED: u64 = 0x768b_9df5_082e_0aa1;
    let mut rng = SplitMix64(SEED);
    let mut counts = Counts::default();
    for i in 0..12 {
        let o = Vec3::new(
            rng.between(-2., 2.),
            rng.between(-2., 2.),
            rng.between(-1., 1.),
        );
        let a = Prism {
            frame: Plane {
                origin: o,
                ..Plane::xy()
            },
            dims: [
                rng.between(3.2, 4.8),
                rng.between(2.3, 3.2),
                rng.between(1.7, 2.8),
            ],
        };
        let w = a.dims[0] * 0.43;
        let pitch = rng.between(2.5e-5, 3.2e-4);
        let offset = match i % 3 {
            0 => 0.,
            1 => 0.21 * pitch * w,
            _ => -0.21 * pitch * w,
        };
        let base = o + Vec3::new(a.dims[0] * 0.29, a.dims[1] * 0.27, a.dims[2] + offset);
        let b = Prism {
            frame: tilted_frame(base, 0., pitch),
            dims: [w, a.dims[1] * 0.46, rng.between(0.8, 1.6)],
        };
        for op in OPS {
            run(
                &mut counts,
                "tilted_seam",
                i,
                a,
                b,
                op,
                convex_oracle(a, b, op),
                1,
                0,
                false,
            );
        }
    }
    report("tilted_seam", SEED, counts, [36, 0, 0]);
}

//! Independent 3D half-space oracle for genuinely non-parallel stock and cutter.
//! Faces of the convex intersection are reconstructed from plane triples;
//! tetrahedral moment integration is oracle-only, never a modeling fallback.
use std::{
    collections::BTreeMap,
    panic::{catch_unwind, AssertUnwindSafe},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2::{self, Difference, Intersection, Union},
    command::KernelCommandV2,
    measure::measure,
    session::KernelSessionV2,
    validate::validate,
    BodyId, Curve3D, RigidPlacement, ShellKind, Surface3D,
};

const SEED: u64 = 0x475c_9e13_71c2_a36b;
const N: usize = 16;
const TOL: f64 = 1e-9;
struct Rng(u64);
impl Rng {
    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut v = self.0;
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
        lo + (hi - lo) * ((v ^ (v >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}
#[derive(Clone, Copy, Debug)]
struct Prism {
    p: Plane,
    d: [f64; 3],
}
#[derive(Clone, Copy, Debug)]
struct Mass {
    volume: f64,
    area: f64,
    moment: Vec3,
}
#[derive(Clone, Copy)]
struct Half {
    n: Vec3,
    h: f64,
    from_a: bool,
}
fn zero() -> Vec3 {
    Vec3::new(0., 0., 0.)
}
fn solid_mass(b: Prism) -> Mass {
    let [x, y, z] = b.d;
    let volume = x * y * z;
    let c = b.p.origin + b.p.x_axis * (x / 2.) + b.p.y_axis * (y / 2.) + b.p.normal * (z / 2.);
    Mass {
        volume,
        area: 2. * (x * y + y * z + x * z),
        moment: c * volume,
    }
}
fn planes(b: Prism, from_a: bool) -> Vec<Half> {
    [b.p.x_axis, b.p.y_axis, b.p.normal]
        .into_iter()
        .zip(b.d)
        .flat_map(|(n, d)| {
            [
                Half {
                    n: n * (-1.),
                    h: -n.dot(b.p.origin),
                    from_a,
                },
                Half {
                    n,
                    h: n.dot(b.p.origin) + d,
                    from_a,
                },
            ]
        })
        .collect()
}
fn intersection(a: Prism, b: Prism) -> (Mass, f64, f64) {
    let h: Vec<_> = planes(a, true)
        .into_iter()
        .chain(planes(b, false))
        .collect();
    let mut vertices: Vec<Vec3> = Vec::new();
    for i in 0..h.len() {
        for j in i + 1..h.len() {
            for k in j + 1..h.len() {
                let (p, q, r) = (h[i], h[j], h[k]);
                let d = p.n.dot(q.n.cross(r.n));
                if d.abs() < 1e-12 {
                    continue;
                }
                let x =
                    (q.n.cross(r.n) * p.h + r.n.cross(p.n) * q.h + p.n.cross(q.n) * r.h) * (1. / d);
                if h.iter().all(|p| p.n.dot(x) <= p.h + 1e-11)
                    && vertices.iter().all(|&v| v.distance(x) > 1e-10)
                {
                    vertices.push(x);
                }
            }
        }
    }
    assert!(
        vertices.len() >= 4,
        "generator must have positive-volume overlap"
    );
    let center = vertices.iter().copied().fold(zero(), |a, b| a + b) * (1. / vertices.len() as f64);
    let mut m = Mass {
        volume: 0.,
        area: 0.,
        moment: zero(),
    };
    let mut inside_a = 0.;
    let mut inside_b = 0.;
    for p in h {
        let mut face: Vec<_> = vertices
            .iter()
            .copied()
            .filter(|&v| (p.n.dot(v) - p.h).abs() < 1e-10)
            .collect();
        if face.len() < 3 {
            continue;
        }
        let c = face.iter().copied().fold(zero(), |a, b| a + b) * (1. / face.len() as f64);
        let x = (face[0] - c).normalize();
        let y = p.n.cross(x);
        let angle = |v: Vec3| {
            let q = v - c;
            q.dot(y).atan2(q.dot(x))
        };
        face.sort_by(|a, b| angle(*a).total_cmp(&angle(*b)));
        let mut area = 0.;
        for i in 1..face.len() - 1 {
            let (u, v, w) = (face[0], face[i], face[i + 1]);
            let cross = (v - u).cross(w - u);
            area += cross.length() / 2.;
            let volume = (u - center).dot((v - center).cross(w - center)) / 6.;
            assert!(volume >= -1e-12, "outward face winding");
            m.volume += volume;
            m.moment = m.moment + (center + u + v + w) * (volume / 4.);
        }
        m.area += area;
        if p.from_a {
            inside_a += area
        } else {
            inside_b += area
        }
    }
    assert!(m.volume > 0. && inside_a > 0. && inside_b > 0.);
    (m, inside_a, inside_b)
}
fn oracle(a: Prism, b: Prism, op: BooleanOpV2) -> Mass {
    let (ma, mb) = (solid_mass(a), solid_mass(b));
    let (i, ia, ib) = intersection(a, b);
    match op {
        Intersection => i,
        Union => Mass {
            volume: ma.volume + mb.volume - i.volume,
            area: ma.area + mb.area - i.area,
            moment: ma.moment + mb.moment - i.moment,
        },
        Difference => Mass {
            volume: ma.volume - i.volume,
            area: ma.area - ia + ib,
            moment: ma.moment - i.moment,
        },
    }
}
fn frame(center: Vec3, d: [f64; 3], yaw: f64, pitch: f64, roll: f64) -> Plane {
    let (s, c) = yaw.sin_cos();
    let (p, q) = pitch.sin_cos();
    let (r, t) = roll.sin_cos();
    let x = Vec3::new(c * q, s * q, -p);
    let y = Vec3::new(-s, c, 0.);
    let z = x.cross(y);
    let y2 = y * t + z * r;
    let z2 = x.cross(y2);
    Plane {
        origin: center - x * (d[0] / 2.) - y2 * (d[1] / 2.) - z2 * (d[2] / 2.),
        x_axis: x,
        y_axis: y2,
        normal: z2,
    }
}
fn commands(a: Prism, b: Prism, op: BooleanOpV2) -> Vec<KernelCommandV2> {
    [("stock", a), ("tool", b)]
        .into_iter()
        .map(|(id, v)| KernelCommandV2::Box {
            id: BodyId(id.into()),
            placement: RigidPlacement::try_from(v.p).expect("orthonormal seed"),
            width: v.d[0],
            depth: v.d[1],
            height: v.d[2],
        })
        .chain([KernelCommandV2::Boolean {
            left: BodyId("stock".into()),
            right: BodyId("tool".into()),
            operation: op,
        }])
        .collect()
}
fn check(s: &KernelSessionV2, want: Mass) -> Result<(), (&'static str, String)> {
    let bodies: Vec<_> = s.entities().filter_map(|(_, e)| e.body()).collect();
    if bodies.len() != 1 {
        return Err(("topology", format!("{} result bodies", bodies.len())));
    }
    let b = bodies[0];
    validate(b, TOL).map_err(|e| ("topology", e.to_string()))?;
    if !matches!(b.shells.as_slice(),[x] if x.kind==ShellKind::Outer)
        || b.faces
            .iter()
            .any(|f| f.outer_loop.is_none() || !matches!(f.surface, Surface3D::Plane { .. }))
        || b.edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(("topology", "not one exact planar closed shell".into()));
    }
    let mut uses = BTreeMap::new();
    for c in &b.coedges {
        uses.entry(&c.edge).or_insert_with(Vec::new).push(c)
    }
    if uses.len() != b.edges.len()
        || uses.values().any(|v| {
            v.len() != 2
                || v[0].orientation == v[1].orientation
                || v[0].twin.as_ref() != Some(&v[1].id)
                || v[1].twin.as_ref() != Some(&v[0].id)
        })
    {
        return Err(("topology", "unpaired/same-sense edge".into()));
    }
    let chi = b.vertices.len() as isize - b.edges.len() as isize
        + b.faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as isize)
            .sum::<isize>();
    if chi != 2 {
        return Err(("topology", format!("chi={chi} expected 2")));
    }
    let got = measure(b).map_err(|e| ("oracle", e.to_string()))?;
    let c = want.moment * (1. / want.volume);
    if !got.volume.is_finite()
        || !got.area.is_finite()
        || !got.centroid.distance(c).is_finite()
        || (got.volume - want.volume).abs() > 1e-8
        || (got.area - want.area).abs() > 2e-8
        || got.centroid.distance(c) > 1e-8
    {
        return Err(("oracle", format!("want={want:?}, got={got:?}")));
    }
    Ok(())
}
#[test]
fn boolean_independent_three_axis_tilt() {
    let mut rng = Rng(SEED);
    let (mut pass, mut refusal, mut panic, mut topology, mut mismatch) = (0, 0, 0, 0, 0);
    for index in 0..N {
        let d = [
            rng.between(3.0, 3.4),
            rng.between(2.8, 3.0),
            rng.between(2.6, 2.9),
        ];
        let a = Prism {
            p: frame(zero(), d, 0., 0., 0.),
            d,
        };
        let d = [
            rng.between(1.1, 1.5),
            rng.between(0.8, 1.1),
            rng.between(0.9, 1.3),
        ];
        let b = Prism {
            p: frame(
                Vec3::new(
                    a.d[0] / 2. - 0.14,
                    rng.between(-0.28, 0.28),
                    rng.between(-0.31, 0.31),
                ),
                d,
                rng.between(0.15, 0.77),
                rng.between(0.17, 0.69),
                rng.between(-0.57, -0.13),
            ),
            d,
        };
        for op in [Union, Intersection, Difference] {
            let want = oracle(a, b, op);
            let mut cmds = commands(a, b, op);
            let boolean = cmds.pop().unwrap();
            let mut s = KernelSessionV2::new("kernel-blind-spatial").unwrap();
            for cmd in cmds {
                s.execute(cmd).expect("valid input stock/cutter");
            }
            let (kind, detail) = match catch_unwind(AssertUnwindSafe(|| s.execute(boolean))) {
                Err(_) => {
                    panic += 1;
                    ("panic", "unexpected unwind".into())
                }
                Ok(Err(e)) => {
                    refusal += 1;
                    ("refusal", e.to_string())
                }
                Ok(Ok(_)) => match check(&s, want) {
                    Ok(()) => {
                        pass += 1;
                        ("accepted_oracle", String::new())
                    }
                    Err(("topology", e)) => {
                        topology += 1;
                        ("topology", e)
                    }
                    Err((_, e)) => {
                        mismatch += 1;
                        ("oracle", e)
                    }
                },
            };
            if std::env::var_os("TOMO_KERNEL_BLIND_ORACLE_ROWS").is_some() {
                let actual = if kind == "accepted_oracle" {
                    let b = s.entities().find_map(|(_, e)| e.body()).unwrap();
                    let m = measure(b).unwrap();
                    serde_json::json!({"volume":m.volume,"area":m.area,"centroid":m.centroid})
                } else {
                    serde_json::Value::Null
                };
                println!(
                    "kernel_blind_oracle {}",
                    serde_json::json!({
                        "class":"spatial","index":index,"commands":commands(a,b,op),
                        "bodies":1,"euler_per_body":2,
                        "expected":{"volume":want.volume,"area":want.area,"centroid":want.moment*(1./want.volume)},
                        "actual":actual,"status":kind
                    })
                );
            }
            if kind == "accepted_oracle" {
                continue;
            }
            eprintln!("kernel_blind_failure class=spatial i={index} op={op:?} kind={kind} detail={detail}; commands={}; expected={{\"volume\":{},\"area\":{},\"centroid\":{},\"euler\":2}}",
                serde_json::to_string(&commands(a,b,op)).unwrap(),want.volume,want.area,serde_json::to_string(&(want.moment*(1./want.volume))).unwrap());
        }
    }
    println!("kernel_blind spatial seed={SEED:#018x} samples={} accepted_oracle={pass} valid={pass} expected_empty=0 refused={refusal} panic={panic} invalid={topology} mismatch={mismatch}",N*3);
    assert_eq!(
        panic + topology + mismatch,
        0,
        "native wrong result or panic"
    );
    assert_eq!(
        pass,
        N * 3,
        "do not regress the 48 certified three-axis operations"
    );
}

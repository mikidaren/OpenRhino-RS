//! Native-session Boolean tasks. The oracle integrates exact rectangular
//! cells and an analytic slanted end cut, never the kernel's output mesh.
use serde_json::json;
use std::{collections::BTreeMap, panic::catch_unwind};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2::{self, Difference, Intersection, Union},
    command::{KernelCommandV2, KernelOutputV2},
    measure::{measure, MassProperties},
    session::{KernelSessionErrorV2, KernelSessionV2},
    validate::validate,
    BodyId, BrepBodyV2, Curve3D, RigidPlacement, ShellKind, Surface3D,
};

const TOL: f64 = 1e-9;
const TASKS: usize = 18;

#[derive(Clone, Copy, Debug)]
struct Box3 {
    lo: [f64; 3],
    hi: [f64; 3],
}

impl Box3 {
    fn new(lo: [f64; 3], size: [f64; 3]) -> Self {
        Self {
            lo,
            hi: std::array::from_fn(|i| lo[i] + size[i]),
        }
    }
    fn spans(self) -> [f64; 3] {
        std::array::from_fn(|i| self.hi[i] - self.lo[i])
    }
    fn contains(self, p: [f64; 3]) -> bool {
        (0..3).all(|i| self.lo[i] < p[i] && p[i] < self.hi[i])
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Moments {
    volume: f64,
    area: f64,
    moment: Vec3,
}

impl Moments {
    fn box_properties(b: Box3) -> Self {
        let [dx, dy, dz] = b.spans();
        let volume = dx * dy * dz;
        Self {
            volume,
            area: 2. * (dx * dy + dx * dz + dy * dz),
            moment: as_vec(std::array::from_fn(|i| (b.lo[i] + b.hi[i]) * 0.5)) * volume,
        }
    }
}

fn as_vec([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}

fn datum(origin: [f64; 3], angle: f64) -> Plane {
    let (s, c) = angle.sin_cos();
    Plane {
        origin: as_vec(origin),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-s, c, 0.),
        normal: Vec3::unit_z(),
    }
}

fn direction(frame: Plane, v: Vec3) -> Vec3 {
    frame.x_axis * v.x + frame.y_axis * v.y + frame.normal * v.z
}

fn authored_box(id: &str, b: Box3, frame: Plane) -> KernelCommandV2 {
    let placement = RigidPlacement::try_from(Plane {
        origin: frame.origin + direction(frame, as_vec(b.lo)),
        ..frame
    })
    .expect("oracle generated a valid box frame");
    let [width, depth, height] = b.spans();
    KernelCommandV2::Box {
        id: BodyId(id.into()),
        placement,
        width,
        depth,
        height,
    }
}

// The endpoint partition is a test-only integration domain. It is wholly
// derived from the input shape definition, not from output coordinates,
// edge welding, face clipping, or the kernel's mass properties.
fn integrate(boxes: &[Box3], contains: impl Fn([f64; 3]) -> bool) -> Moments {
    let breaks: [Vec<f64>; 3] = std::array::from_fn(|axis| {
        let mut planes = boxes
            .iter()
            .flat_map(|b| [b.lo[axis], b.hi[axis]])
            .collect::<Vec<_>>();
        planes.sort_by(f64::total_cmp);
        planes.dedup();
        planes
    });
    let spans: [Vec<(f64, f64)>; 3] =
        std::array::from_fn(|i| breaks[i].windows(2).map(|w| (w[0], w[1])).collect());
    let midpoint = |index: [usize; 3]| -> [f64; 3] {
        std::array::from_fn(|axis| {
            let (a, b) = spans[axis][index[axis]];
            (a + b) * 0.5
        })
    };
    let mut result = Moments::default();
    for x in 0..spans[0].len() {
        for y in 0..spans[1].len() {
            for z in 0..spans[2].len() {
                let i = [x, y, z];
                let p = midpoint(i);
                if !contains(p) {
                    continue;
                }
                let d: [f64; 3] = std::array::from_fn(|axis| {
                    let (a, b) = spans[axis][i[axis]];
                    b - a
                });
                let volume = d.iter().product::<f64>();
                result.volume += volume;
                result.moment = result.moment + as_vec(p) * volume;
                for axis in 0..3 {
                    let face_area = d[(axis + 1) % 3] * d[(axis + 2) % 3];
                    for neighbour in [
                        i[axis].checked_sub(1),
                        Some(i[axis] + 1).filter(|&j| j < spans[axis].len()),
                    ] {
                        let inside = neighbour.is_some_and(|j| {
                            let mut n = i;
                            n[axis] = j;
                            contains(midpoint(n))
                        });
                        if !inside {
                            result.area += face_area;
                        }
                    }
                }
            }
        }
    }
    result
}

struct Random(u64);
impl Random {
    // SplitMix64 with frozen seed; all dimensions use authored decimal units.
    fn decimal(&mut self, min: i64, max: i64, power: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        let tick = min + ((z ^ (z >> 31)) % (max - min + 1) as u64) as i64;
        tick as f64 / power
    }
}

#[derive(Debug)]
enum Failure {
    Refusal(String),
    Invalid(String),
}

fn verify(
    b: &BrepBodyV2,
    want: Moments,
    frame: Plane,
    euler: isize,
) -> Result<MassProperties, String> {
    validate(b, TOL).map_err(|e| format!("invalid B-Rep: {e}"))?;
    if !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || b.faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || b.edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err("expected a single closed planar, line-trimmed B-Rep".into());
    }
    let coedges = b
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let mut edge_count = BTreeMap::new();
    for c in &b.coedges {
        *edge_count.entry(&c.edge).or_insert(0) += 1;
        if !c
            .twin
            .as_ref()
            .and_then(|id| coedges.get(id))
            .is_some_and(|twin| {
                twin.twin.as_ref() == Some(&c.id)
                    && twin.edge == c.edge
                    && twin.orientation != c.orientation
            })
        {
            return Err(format!("open/nonmanifold/inconsistent edge: {:?}", c.edge));
        }
    }
    if edge_count.len() != b.edges.len() || edge_count.values().any(|&n| n != 2) {
        return Err("not exactly two directed uses per edge".into());
    }
    // A face with h inner loops contributes (1-h), not 1, to Euler.
    let holes = b.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>() as isize;
    let got_euler =
        b.vertices.len() as isize - b.edges.len() as isize + b.faces.len() as isize - holes;
    if got_euler != euler {
        return Err(format!("Euler {got_euler}, expected {euler}"));
    }
    let got = measure(b).map_err(|e| format!("exact mass measures unavailable: {e}"))?;
    let target_centroid = frame.origin + direction(frame, want.moment * (1. / want.volume));
    // Do not use an absolute one-cubic-metre floor: that would erase small
    // material errors in the thin members. Allow a small dimensional floor
    // for representable kilometre-offset inputs, not a model tolerance change.
    let vol_tol = (want.volume.abs() * 2e-8).max(5e-12);
    let area_tol = (want.area.abs() * 2e-8).max(5e-11);
    let center_error = (got.centroid - target_centroid).length();
    if !(got.volume.is_finite()
        && (got.volume - want.volume).abs() <= vol_tol
        && got.area.is_finite()
        && (got.area - want.area).abs() <= area_tol
        && center_error.is_finite()
        && center_error <= 2e-8)
    {
        return Err(format!(
            "oracle mismatch: volume {:e} expected {:e}, area {:e} expected {:e}, centroid error {center_error:e}",
            got.volume, want.volume, got.area, want.area
        ));
    }
    Ok(got)
}

fn stock_session(operands: impl IntoIterator<Item = KernelCommandV2>) -> KernelSessionV2 {
    let mut session = KernelSessionV2::new("blind-chain-scale").expect("valid session");
    for command in operands {
        session
            .execute(command)
            .expect("certified valid test operands");
    }
    session
}

struct Replay<'a> {
    class: &'static str,
    seed: u64,
    operands: &'a [KernelCommandV2],
    commands: Vec<KernelCommandV2>,
    occt_regularized: Option<serde_json::Value>,
}

impl<'a> Replay<'a> {
    fn new(class: &'static str, seed: u64, operands: &'a [KernelCommandV2]) -> Self {
        Self {
            class,
            seed,
            operands,
            commands: vec![operands[0].clone()],
            occt_regularized: None,
        }
    }

    fn emit(
        &mut self,
        stage: usize,
        cmd: &KernelCommandV2,
        expected: Moments,
        centroid: Vec3,
        euler: isize,
        result: &Result<MassProperties, Failure>,
    ) {
        if std::env::var_os("TOMO_KERNEL_BLIND_ORACLE_ROWS").is_none() {
            return;
        }
        self.commands.push(self.operands[stage + 1].clone());
        self.commands.push(cmd.clone());
        let (status, detail) = match result {
            Ok(_) => ("accepted_oracle", None),
            Err(Failure::Refusal(e)) => ("refused", Some(e)),
            Err(Failure::Invalid(e)) => ("invalid", Some(e)),
        };
        let actual = result.as_ref().ok().map(|m| {
            json!({
                "volume": m.volume, "area": m.area, "centroid": m.centroid
            })
        });
        println!(
            "kernel_blind_oracle {}",
            json!({
                "class": self.class, "index": format!("{:012x}/{stage}", self.seed),
                "commands": self.commands, "bodies": 1, "euler_per_body": euler,
                "expected": {"volume": expected.volume, "area": expected.area, "centroid": centroid},
                "actual": actual, "status": status, "detail": detail,
                "occt_regularized": self.occt_regularized
            })
        );
    }
}

fn run_boolean(
    replay: &mut Replay<'_>,
    s: &mut KernelSessionV2,
    stage: usize,
    operation: BooleanOpV2,
    pending: usize,
    want: Moments,
    frame: Plane,
    euler: isize,
) -> Result<(), Failure> {
    let old_revision = s.revision();
    let command = KernelCommandV2::Boolean {
        left: BodyId("stock".into()),
        right: BodyId(format!("tool-{stage}")),
        operation,
    };
    let result = (|| {
        let output = match s.execute(command.clone()) {
            Ok(reply) => reply.output,
            Err(e @ KernelSessionErrorV2::Geometry(_)) if s.revision() == old_revision => {
                return Err(Failure::Refusal(format!(
                    "stage {stage} {operation:?}: {e}"
                )));
            }
            Err(e) => {
                return Err(Failure::Invalid(format!(
                    "stage {stage}: unexpected session failure: {e}"
                )))
            }
        };
        if !matches!(output, KernelOutputV2::Edited { .. }) || s.revision() != old_revision + 1 {
            return Err(Failure::Invalid(format!(
                "stage {stage}: expected one material edit"
            )));
        }
        let products = s
            .entities()
            .filter_map(|(id, entity)| {
                // Future cutters are intact, not results.
                let future = (stage + 1..stage + 1 + pending).any(|i| id.0 == format!("tool-{i}"));
                (!future).then(|| entity.body()).flatten()
            })
            .collect::<Vec<_>>();
        let [product] = products.as_slice() else {
            return Err(Failure::Invalid(format!(
                "stage {stage}: expected one result, got {}",
                products.len()
            )));
        };
        verify(product, want, frame, euler)
            .map_err(|e| Failure::Invalid(format!("stage {stage}: {e}")))
    })();
    let centroid = frame.origin + direction(frame, want.moment * (1. / want.volume));
    replay.emit(stage, &command, want, centroid, euler, &result);
    result.map(|_| ())
}

fn compare_oracles(a: Moments, b: Moments) {
    assert!((a.volume - b.volume).abs() <= 2e-12 * a.volume.abs().max(1.0));
    assert!((a.area - b.area).abs() <= 2e-12 * a.area.abs().max(1.0));
    assert!((a.moment - b.moment).length() <= 2e-11 * a.moment.length().max(1.0));
}

fn chain(mut rng: Random, rotated: bool) -> Result<(), Failure> {
    let rng_seed = rng.0;
    let (l, t, h) = (
        rng.decimal(1211, 1367, 100.),
        rng.decimal(31, 57, 100.),
        rng.decimal(376, 419, 100.),
    );
    let stock = Box3::new([0.; 3], [l, t, h]);
    let w = |rng: &mut Random| rng.decimal(77, 133, 100.);
    let cuts = [
        Box3::new(
            [rng.decimal(68, 89, 100.), -0.27, -0.29],
            [w(&mut rng), t + 0.58, rng.decimal(231, 262, 100.) + 0.29],
        ),
        Box3::new(
            [
                rng.decimal(327, 366, 100.),
                -0.32,
                rng.decimal(61, 84, 100.),
            ],
            [w(&mut rng), t + 0.63, rng.decimal(122, 168, 100.)],
        ),
        Box3::new(
            [
                rng.decimal(593, 637, 100.),
                -0.13,
                rng.decimal(91, 122, 100.),
            ],
            [w(&mut rng), t + 0.47, rng.decimal(96, 146, 100.)],
        ),
        // A blind service recess doesn't tunnel through the rear face.
        Box3::new(
            [
                rng.decimal(849, 888, 100.),
                -0.17,
                rng.decimal(123, 142, 100.),
            ],
            [
                w(&mut rng) * 0.47,
                0.17 + t * 0.43,
                rng.decimal(32, 61, 100.),
            ],
        ),
    ];
    let angle = if rotated {
        rng.decimal(17, 63, 100.)
    } else {
        0.
    };
    let frame = datum([0.3, -1.7, std::f64::consts::PI], angle);
    let mut operands = vec![authored_box("stock", stock, frame)];
    for (i, b) in cuts.into_iter().enumerate() {
        operands.push(authored_box(&format!("tool-{i}"), b, frame));
    }

    // Tool's x=0 face cuts x = l - inset + slope*z through the wall.
    let slope = rng.decimal(111, 197, 1000.);
    let inset = rng.decimal(113, 142, 100.);
    let c = 1. / (1. + slope * slope).sqrt();
    let s = slope * c;
    let tool_frame = Plane {
        origin: frame.origin + direction(frame, Vec3::new(l - inset - 0.41 * slope, -0.27, -0.41)),
        x_axis: direction(frame, Vec3::new(c, 0., -s)),
        y_axis: frame.y_axis,
        normal: direction(frame, Vec3::new(s, 0., c)),
    };
    operands.push(authored_box(
        "tool-4",
        Box3::new([0.; 3], [3.1, t + 0.63, (h + 0.83 + 3.1 * s) / c]),
        tool_frame,
    ));
    let mut live = stock_session(operands.iter().cloned());
    let mut replay = Replay::new("chain", rng_seed, &operands);

    let mut closed = Moments::box_properties(stock);
    for (i, b) in cuts.into_iter().enumerate() {
        let removed = Box3 {
            lo: std::array::from_fn(|j| stock.lo[j].max(b.lo[j])),
            hi: std::array::from_fn(|j| stock.hi[j].min(b.hi[j])),
        };
        let m = Moments::box_properties(removed);
        let [dx, dy, dz] = removed.spans();
        closed.volume -= m.volume;
        closed.moment = closed.moment - m.moment;
        // Door replaces a bottom boundary with head reveal; through windows
        // remove facade and rear; blind recess replaces front with its back.
        closed.area += match i {
            0 => 2. * t * dz - 2. * dx * dz,
            1 | 2 => 2. * t * (dx + dz) - 2. * dx * dz,
            _ => 2. * dy * (dx + dz),
        };
        let mut solids = vec![stock];
        solids.extend_from_slice(&cuts[..=i]);
        let cell = integrate(&solids, |p| {
            stock.contains(p) && !cuts[..=i].iter().any(|b| b.contains(p))
        });
        compare_oracles(closed, cell);
        let euler = [2, 0, -2, -2][i];
        run_boolean(
            &mut replay,
            &mut live,
            i,
            Difference,
            4 - i,
            closed,
            frame,
            euler,
        )?;
    }

    let cut_area = inset * h - slope * h * h * 0.5;
    let z_moment = inset * h * h * 0.5 - slope * h * h * h / 3.;
    let x_moment = l * cut_area
        - 0.5 * (inset * inset * h - inset * slope * h * h + slope * slope * h * h * h / 3.);
    // Independent 3-node Gauss-Legendre cross-check in z. The exact
    // polynomial is only degree 2, so quadrature has no truncation error.
    let (mut q_area, mut q_x, mut q_z) = (0., 0., 0.);
    for (node, weight) in [
        (-(3_f64 / 5.).sqrt(), 5. / 9.),
        (0., 8. / 9.),
        ((3_f64 / 5.).sqrt(), 5. / 9.),
    ] {
        let z = (node + 1.) * h * 0.5;
        let width = inset - slope * z;
        let jac = h * 0.5 * weight;
        q_area += width * jac;
        q_x += (l - width * 0.5) * width * jac;
        q_z += z * width * jac;
    }
    for (exact, q) in [(cut_area, q_area), (x_moment, q_x), (z_moment, q_z)] {
        assert!((exact - q).abs() < 1e-12);
    }
    closed.volume -= t * cut_area;
    closed.moment = closed.moment - Vec3::new(t * x_moment, t * t * cut_area * 0.5, t * z_moment);
    closed.area +=
        -2. * cut_area + t * h * ((1. + slope * slope).sqrt() - 1.) - t * (2. * inset - slope * h);
    run_boolean(&mut replay, &mut live, 4, Difference, 0, closed, frame, -2)
}

#[derive(Clone, Copy)]
enum PairKind {
    Survey,
    Thin,
}

fn pair(kind: PairKind, mut rng: Random, i: usize, op: BooleanOpV2) -> Result<(), Failure> {
    let rng_seed = rng.0;
    let (a, b, frame) = match kind {
        PairKind::Survey => {
            let origin = match i {
                0 => [3500.37, -2180.13, 42.6],
                1 => [9987.3, -7410.13, 42.6],
                _ => {
                    let span = rng.decimal(10037, 997317, 100.);
                    [
                        if i % 2 == 0 { span } else { -span },
                        -span * 0.53 - 0.13,
                        42.6,
                    ]
                }
            };
            let angle = if i % 3 == 0 {
                0.
            } else {
                rng.decimal(117, 846, 1000.)
            };
            let stock = Box3::new(
                [0.; 3],
                [
                    rng.decimal(383, 647, 100.),
                    rng.decimal(263, 372, 100.),
                    rng.decimal(312, 467, 100.),
                ],
            );
            let tool = Box3::new(
                [
                    rng.decimal(173, 261, 100.),
                    rng.decimal(-187, -73, 100.),
                    rng.decimal(93, 169, 100.),
                ],
                [
                    rng.decimal(133, 272, 100.),
                    rng.decimal(301, 393, 100.),
                    rng.decimal(133, 271, 100.),
                ],
            );
            (stock, tool, datum(origin, angle))
        }
        PairKind::Thin => {
            let (dx, dy, dz) = (
                rng.decimal(1187, 1247, 100.),
                rng.decimal(2111, 2939, 1000.),
                rng.decimal(91, 113, 10000.),
            );
            let stock = Box3::new([0.; 3], [dx, dy, dz]);
            // One end of a long narrow member crosses the panel thickness,
            // the other leaves overhang. No artificial grid/dyadic alignment.
            let b_y = rng.decimal(-59, -21, 100.);
            let tool = Box3::new(
                [rng.decimal(493, 647, 100.), b_y, -dz * 0.37],
                [
                    rng.decimal(83, 151, 10000.),
                    rng.decimal(762, 1783, 1000.),
                    dz * 1.91,
                ],
            );
            let angle = if i % 3 == 0 {
                0.
            } else {
                rng.decimal(117, 846, 1000.)
            };
            (stock, tool, datum([0.3, -1.7, std::f64::consts::PI], angle))
        }
    };
    let operands = [
        authored_box("stock", a, frame),
        authored_box("tool-0", b, frame),
    ];
    let KernelCommandV2::Box {
        placement,
        width,
        depth,
        height,
        ..
    } = &operands[1]
    else {
        unreachable!("box generator returned a different command");
    };
    let delta = placement.frame().origin - frame.origin;
    // Project the actually transmitted placement, not the pre-translation
    // design coordinates. A sub-ULP rear skin survives in these stored
    // operands even when the nominal local interval touched the rear face.
    let x = frame.x_axis;
    let y = frame.y_axis;
    let represented = [
        x.x.mul_add(delta.x, x.y * delta.y) / x.dot(x),
        y.x.mul_add(delta.x, y.y * delta.y) / y.dot(y),
        delta.z,
    ];
    let b = Box3::new(represented, [*width, *depth, *height]);
    let want = integrate(&[a, b], |p| match op {
        Intersection => a.contains(p) && b.contains(p),
        Union => a.contains(p) || b.contains(p),
        Difference => a.contains(p) && !b.contains(p),
    });
    let clipped = Box3 {
        lo: std::array::from_fn(|j| a.lo[j].max(b.lo[j])),
        hi: std::array::from_fn(|j| a.hi[j].min(b.hi[j])),
    };
    let (ma, mb, mcut) = (
        Moments::box_properties(a),
        Moments::box_properties(b),
        Moments::box_properties(clipped),
    );
    let (volume, moment) = match op {
        Intersection => (mcut.volume, mcut.moment),
        Union => (
            ma.volume + mb.volume - mcut.volume,
            ma.moment + mb.moment - mcut.moment,
        ),
        Difference => (ma.volume - mcut.volume, ma.moment - mcut.moment),
    };
    assert!(clipped.spans().iter().all(|d| *d > 0.));
    assert!((want.volume - volume).abs() < 2e-12 * volume.abs().max(1.));
    assert!((want.moment - moment).length() < 2e-11 * moment.length().max(1.));
    let mut live = stock_session(operands.iter().cloned());
    let class = match kind {
        PairKind::Survey => "survey",
        PairKind::Thin => "thin",
    };
    let mut replay = Replay::new(class, rng_seed, &operands);
    // A through bore has genus one only when its front/rear apertures
    // remain disjoint on the material boundary. A side/top break joins
    // those apertures and instead leaves one open-sided notch.
    let bore_profile = op == Difference
        && b.lo[1] < a.lo[1]
        && [0, 2]
            .into_iter()
            .all(|j| b.lo[j] > a.lo[j] && b.hi[j] < a.hi[j]);
    let rear_skin = a.hi[1] - b.hi[1];
    let through_bore = bore_profile && rear_skin <= 0.;
    if bore_profile && rear_skin > 0. && rear_skin < TOL {
        // OCCT merges the nearly coincident support under its modeling
        // precision; that is a second, regularized result, not authority
        // to treat the stored input as having an actual through bore.
        let mut regularized = b;
        regularized.hi[1] = a.hi[1];
        let m = integrate(&[a, regularized], |p| {
            a.contains(p) && !regularized.contains(p)
        });
        replay.occt_regularized = Some(json!({
            "rear_skin_m": rear_skin, "euler":0,
            "volume":m.volume, "area":m.area,
            "centroid":frame.origin + direction(frame, m.moment * (1./m.volume)),
        }));
    }
    run_boolean(
        &mut replay,
        &mut live,
        0,
        op,
        0,
        want,
        frame,
        if through_bore { 0 } else { 2 },
    )
}

#[derive(Default)]
struct Count {
    accepted: usize,
    refused: usize,
    panic: usize,
    invalid: usize,
}

impl Count {
    fn observe(
        &mut self,
        label: &str,
        f: impl FnOnce() -> Result<(), Failure> + std::panic::UnwindSafe,
    ) {
        match catch_unwind(f) {
            Ok(Ok(())) => self.accepted += 1,
            Ok(Err(Failure::Refusal(e))) => {
                self.refused += 1;
                eprintln!("KERNEL_BLIND_FAILURE sample={label} class=refusal detail={e}");
            }
            Ok(Err(Failure::Invalid(e))) => {
                self.invalid += 1;
                eprintln!("KERNEL_BLIND_FAILURE sample={label} class=invalid detail={e}");
            }
            Err(_) => {
                self.panic += 1;
                eprintln!("KERNEL_BLIND_FAILURE sample={label} class=panic");
            }
        }
    }
    fn report(self, name: &str, minimum_accepted: usize) {
        let count = self.accepted + self.refused + self.panic + self.invalid;
        eprintln!(
            "KERNEL_BLIND category={name} valid={count} accepted={} refused={} panic={} invalid={}",
            self.accepted, self.refused, self.panic, self.invalid
        );
        assert_eq!(self.panic, 0, "{name}: native-task panic");
        assert!(
            self.accepted >= minimum_accepted,
            "{name}: native success regression"
        );
        assert_eq!(
            self.invalid, 0,
            "{name}: accepted results must agree with independent oracle"
        );
    }
}

#[test]
fn nested_multi_aperture_and_slanted_end_cut() {
    let mut count = Count::default();
    for i in 0..TASKS {
        let seed = 0x914c_42c2_7000_u64 + i as u64;
        count.observe(&format!("chain/{seed:012x}"), || {
            chain(Random(seed), i % 2 != 0)
        });
    }
    count.report("chain", TASKS);
}

fn measure_pairs(kind: PairKind, name: &str, base_seed: u64, minimum_accepted: usize) {
    let mut count = Count::default();
    for i in 0..TASKS {
        let seed = base_seed + i as u64;
        for op in [Difference, Union, Intersection] {
            count.observe(&format!("{name}/{seed:012x}/{op:?}"), || {
                pair(kind, Random(seed), i, op)
            });
        }
    }
    count.report(name, minimum_accepted);
}

#[test]
fn decimal_survey_coordinates() {
    measure_pairs(PairKind::Survey, "survey", 0x816f_3371_8300, TASKS * 3 - 3);
}

#[test]
fn twelve_metre_panel_and_thin_member() {
    measure_pairs(PairKind::Thin, "thin", 0x326a_7c71_6800, TASKS * 3);
}

//! Independent seeded native edge-feature probes. The feature commands,
//! transforms and imported segment ownership use the real public session.
#[path = "fillet_actual.rs"]
mod actual_geometry;
#[path = "fillet_oracle.rs"]
mod oracle;

use oracle::Mass;
use std::{
    collections::BTreeMap,
    panic::{catch_unwind, AssertUnwindSafe},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{
        ChamferEdgeMemberV2, EdgeTargetV2, EntityIdV2, FilletEdgeMemberV2, KernelCommandV2 as Cmd,
        KernelOutputV2,
    },
    fillet::edge_chamfer::ChamferStarMemberV2,
    measure::{measure, volume_centroid},
    primitives::create_box,
    session::{
        session_batch_types::{BatchTargetV2, BatchTransformV2},
        KernelSessionErrorV2, KernelSessionV2,
    },
    session_document::AuthoredProfileV2,
    sweep_extrude::ProfileSegment,
    validate::validate,
    BodyId, BrepBodyV2, Coedge, CoedgeId, Curve3D, Edge, EdgeId, FaceId, Orientation, PCurve2D,
    ParameterRange, RigidPlacement, ShellKind, Surface3D, Vertex, VertexId,
};

const TOL: f64 = 1e-9;
const PICK: f64 = 2e-8;
const CASES: usize = 8;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

struct Seed(u64);

impl Seed {
    fn sample(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        lo + (hi - lo) * (1. / (1_u64 << 53) as f64) * ((z ^ (z >> 31)) >> 11) as f64
    }

    fn dims(&mut self, i: usize) -> [f64; 3] {
        if i == 0 {
            [4., 3., 2.]
        } else {
            [
                self.sample(1.8, 4.9),
                self.sample(1.6, 3.95),
                self.sample(1.7, 5.13),
            ]
        }
    }

    fn placement(&mut self, i: usize) -> RigidPlacement {
        if i == 0 {
            return RigidPlacement::try_from(Plane::xy()).unwrap();
        }
        let (s, c) = self.sample(-1.27, 1.31).sin_cos();
        let (p, q) = self.sample(-0.35, 0.42).sin_cos();
        let x_axis = Vec3::new(c * q, s * q, -p);
        let y_axis = Vec3::new(-s, c, 0.);
        let origin = if i % 3 == 0 {
            Vec3::new(
                self.sample(110., 9246.),
                self.sample(-8932., -110.),
                self.sample(31., 87.),
            )
        } else {
            Vec3::new(
                self.sample(-4., 4.),
                self.sample(-4., 4.),
                self.sample(-1., 2.),
            )
        };
        RigidPlacement::try_from(Plane {
            origin,
            x_axis,
            y_axis,
            normal: x_axis.cross(y_axis),
        })
        .unwrap()
    }
}

fn stock_id() -> BodyId {
    BodyId("member".into())
}
fn entity_id() -> EntityIdV2 {
    EntityIdV2("member".into())
}
fn fresh(i: usize) -> FaceId {
    FaceId(format!("edge-treatment-{i}"))
}

fn stock_box(w: [f64; 3], placement: RigidPlacement) -> Cmd {
    Cmd::Box {
        id: stock_id(),
        placement,
        width: w[0],
        depth: w[1],
        height: w[2],
    }
}

fn natural_box_mass([w, d, h]: [f64; 3]) -> Mass {
    Mass {
        volume: w * d * h,
        area: 2. * (w * d + d * h + h * w),
        centroid: Vec3::new(w / 2., d / 2., h / 2.),
    }
}

fn world(pos: RigidPlacement, p: Vec3) -> Vec3 {
    pos.world_point(p).expect("finite fixture point")
}

fn target(edge: EdgeId) -> EdgeTargetV2 {
    EdgeTargetV2 {
        body: stock_id(),
        edge,
    }
}

// Select a real master from its two independently prescribed world endpoints,
// never by assumed table index, assigned ID order, or an approximate AABB.
fn edge_at(body: &BrepBodyV2, p: Vec3, q: Vec3) -> Result<EdgeId, String> {
    let found: Vec<_> = body
        .edges
        .iter()
        .filter(|e| {
            let Curve3D::Line { start, end } = e.curve else {
                return false;
            };
            let (a, b) = (world(body.placement, start), world(body.placement, end));
            (a.distance(p) <= PICK && b.distance(q) <= PICK)
                || (a.distance(q) <= PICK && b.distance(p) <= PICK)
        })
        .collect();
    let [one] = found.as_slice() else {
        return Err(format!(
            "expected one selected rail at {p:?} to {q:?}, found {}",
            found.len()
        ));
    };
    Ok(one.id.clone())
}

fn line_up(body: &BrepBodyV2, pose: RigidPlacement, rail: Vec3) -> Result<EdgeId, String> {
    edge_at(body, world(pose, Vec3::zero()), world(pose, rail))
}

fn star_edges(
    body: &BrepBodyV2,
    dim: [f64; 3],
    pose: RigidPlacement,
) -> Result<Vec<EdgeId>, String> {
    [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
        .into_iter()
        .zip(dim)
        .map(|(e, d)| line_up(body, pose, e * d))
        .collect()
}

fn top_edges(
    body: &BrepBodyV2,
    [w, d, h]: [f64; 3],
    pose: RigidPlacement,
) -> Result<Vec<EdgeId>, String> {
    let points = [
        Vec3::new(0., 0., h),
        Vec3::new(w, 0., h),
        Vec3::new(w, d, h),
        Vec3::new(0., d, h),
    ];
    (0..4)
        .map(|i| {
            edge_at(
                body,
                world(pose, points[i]),
                world(pose, points[(i + 1) % 4]),
            )
        })
        .collect()
}

fn chain(edges: Vec<EdgeId>, radius: f64) -> Cmd {
    Cmd::FilletEdgeChain {
        body: stock_id(),
        edges,
        radius,
        new_face: fresh(0),
    }
}

fn rounded(edge: EdgeId, radius: f64) -> Cmd {
    Cmd::FilletEdge {
        target: target(edge),
        radius,
        new_face: fresh(0),
    }
}

fn bevel(edge: EdgeId, distance: f64) -> Cmd {
    Cmd::ChamferEdge {
        target: target(edge),
        distance,
        new_face: fresh(0),
    }
}

fn batch_round(edges: Vec<EdgeId>, radius: f64) -> Cmd {
    Cmd::FilletEdges {
        members: edges
            .into_iter()
            .enumerate()
            .map(|(i, edge)| FilletEdgeMemberV2 {
                target: target(edge),
                radius,
                new_face: fresh(i),
            })
            .collect(),
    }
}

fn batch_bevel(edges: Vec<EdgeId>, distance: f64) -> Cmd {
    Cmd::ChamferEdges {
        members: edges
            .into_iter()
            .enumerate()
            .map(|(i, edge)| ChamferEdgeMemberV2 {
                target: target(edge),
                distance,
                new_face: fresh(i),
            })
            .collect(),
    }
}

fn bevel_star(edges: Vec<EdgeId>, setback: [f64; 3], miter: bool) -> Cmd {
    Cmd::ChamferEdgeStar {
        body: stock_id(),
        members: edges
            .into_iter()
            .zip(setback)
            .enumerate()
            .map(|(i, (edge, setback))| ChamferStarMemberV2 {
                edge,
                setback,
                new_face: fresh(i),
            })
            .collect(),
        corner_face: miter.then(|| FaceId("corner-miter".into())),
    }
}

#[derive(Clone, Copy, Debug)]
enum SurfaceWitness {
    Roll,
    Rim,
    Sphere,
    Bevel,
    Variable,
}

fn check_topology(b: &BrepBodyV2, witness: SurfaceWitness) -> Result<(), String> {
    validate(b, TOL).map_err(|e| e.to_string())?;
    if !matches!(&b.shells[..], [s] if s.kind == ShellKind::Outer && s.faces.len() == b.faces.len())
    {
        return Err("not one complete closed outer shell".into());
    }
    let mut uses = BTreeMap::new();
    for c in &b.coedges {
        uses.entry(&c.edge).or_insert_with(Vec::new).push(c);
    }
    if uses.len() != b.edges.len()
        || uses.values().any(|v| {
            v.len() != 2
                || v[0].orientation == v[1].orientation
                || v[0].twin.as_ref() != Some(&v[1].id)
                || v[1].twin.as_ref() != Some(&v[0].id)
        })
    {
        return Err("open or same-directed coedge pair".into());
    }
    let euler = b.vertices.len() as isize - b.edges.len() as isize
        + b.faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as isize)
            .sum::<isize>();
    if euler != 2 {
        return Err(format!("V−E+F adjusted for holes = {euler}; expected 2"));
    }
    let curved = b
        .faces
        .iter()
        .filter(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        .count();
    let sphere = b
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Sphere { .. }))
        .count();
    let okay = match witness {
        SurfaceWitness::Roll | SurfaceWitness::Variable => curved == 1,
        SurfaceWitness::Rim => curved == 4,
        SurfaceWitness::Sphere => curved == 4 && sphere == 1,
        SurfaceWitness::Bevel => curved == 0,
    };
    if !okay {
        return Err(format!(
            "{witness:?} requires its analytic supports, got {curved} curved / {sphere} spherical"
        ));
    }
    Ok(())
}

fn readback(b: &BrepBodyV2, variable: bool) -> Result<Mass, String> {
    let m = measure(b).map_err(|e| e.to_string())?;
    if variable {
        let old = volume_centroid(b, TOL).map_err(|e| e.to_string())?;
        let area = actual_geometry::variable_area(b)?;
        if (m.area - area).abs() > 2e-9 * area.max(1.)
            || (m.volume - old.volume).abs() > 1e-10 * old.volume.max(1.)
            || m.centroid.distance(old.centroid) > 1e-9
        {
            return Err("native variable mass disagrees with the actual tensor area or existing moments".into());
        }
    }
    Ok(Mass { volume: m.volume, area: m.area, centroid: m.centroid })
}

fn compare_mass(m: Mass, expected: Mass, pose: RigidPlacement) -> Result<Mass, String> {
    let want = world(pose, expected.centroid);
    if ![m.volume, m.area, m.centroid.x, m.centroid.y, m.centroid.z]
        .iter()
        .all(|x| x.is_finite())
        || (m.volume - expected.volume).abs() > 2e-9 * expected.volume.max(1.)
        || (m.area - expected.area).abs() > 3e-9 * expected.area.max(1.)
        || m.centroid.distance(want) > 2e-8
    {
        return Err(format!(
            "expected {expected:?}, world center {want:?}; got {m:?}"
        ));
    }
    Ok(m)
}

enum CheckError {
    Wrong(String),
    Unmeasured(String),
}

#[derive(Default)]
struct Counts {
    requested: usize,
    setup_refusal: usize,
    attempted: usize,
    accepted: usize,
    refused: usize,
    unmeasured: usize,
    panic: usize,
    wrong: usize,
}

struct Fixture {
    commands: Vec<Cmd>,
    pose: RigidPlacement,
    stock: Mass,
    expected: Mass,
}

fn emit(
    family: &str,
    i: usize,
    f: &Fixture,
    command: Option<&Cmd>,
    outcome: &str,
    actual: Option<Mass>,
) {
    if std::env::var_os("TOMO_KERNEL_BLIND_ORACLE_ROWS").is_some() {
        let expected = f.expected;
        let actual = actual.map(|m| {
            serde_json::json!({
                "volume":m.volume, "area":m.area, "centroid":m.centroid
            })
        });
        println!(
            "kernel_blind_feature_oracle {}",
            serde_json::json!({
                "family":family, "index":i, "setup":f.commands, "command":command, "status":outcome,
                "expected":{"volume":expected.volume,"area":expected.area,"centroid":world(f.pose,expected.centroid),"euler":2},
                "actual":actual
            })
        );
    }
}

fn probe(
    counts: &mut Counts,
    family: &str,
    i: usize,
    f: Fixture,
    witness: SurfaceWitness,
    pick: impl FnOnce(&BrepBodyV2) -> Result<Cmd, String>,
) {
    counts.requested += 1;
    let mut session = KernelSessionV2::new("blind-edge-feature").unwrap();
    let setup = catch_unwind(AssertUnwindSafe(|| {
        for cmd in f.commands.iter().cloned() {
            session.execute(cmd)?;
        }
        Ok::<_, tomo_nurbs::brep::v2::session::KernelSessionErrorV2>(())
    }));
    match setup {
        Err(_) => {
            counts.panic += 1;
            eprintln!("{family}[{i}] setup panicked");
            return;
        }
        Ok(Err(e)) => {
            counts.setup_refusal += 1;
            eprintln!("{family}[{i}] valid stock setup refused: {e}");
            emit(family, i, &f, None, "setup_refusal", None);
            return;
        }
        Ok(Ok(())) => {}
    }
    let body = session
        .body(&entity_id())
        .expect("stock published by setup");
    let command = match readback(body, false)
        .and_then(|m| compare_mass(m, f.stock, f.pose))
        .and_then(|_| pick(body))
    {
        Ok(command) => command,
        Err(e) => {
            counts.wrong += 1;
            eprintln!("{family}[{i}] wrong stock/selection: {e}");
            return;
        }
    };
    let before = session
        .export_checkpoint_json()
        .expect("exact readable stock checkpoint");
    let rev = session.revision();
    let history = session.history_depths();
    counts.attempted += 1;
    let result = catch_unwind(AssertUnwindSafe(|| session.execute(command.clone())));
    let (status, output) = match result {
        Err(_) => {
            counts.panic += 1;
            eprintln!("{family}[{i}] feature panicked");
            ("panic", None)
        }
        Ok(Err(error)) => {
            if matches!(&error, KernelSessionErrorV2::Geometry(_))
                && session.revision() == rev
                && session.history_depths() == history
                && session.export_checkpoint_json().unwrap() == before
            {
                counts.refused += 1;
                eprintln!("{family}[{i}] controlled refusal: {error}");
                ("refusal", None)
            } else {
                counts.wrong += 1;
                eprintln!("{family}[{i}] refusal changed the native document");
                ("wrong", None)
            }
        }
        Ok(Ok(reply)) => {
            let result = match reply.output {
                KernelOutputV2::Edited { change }
                    if reply.revision == rev + 1
                        && change.upserted == [entity_id()]
                        && change.removed.is_empty()
                        && session.entities().count() == 1 =>
                {
                    let output = session
                        .body(&entity_id())
                        .map_err(|e| CheckError::Wrong(e.to_string()));
                    output.and_then(|b| {
                        check_topology(b, witness).map_err(CheckError::Wrong)?;
                        let m = readback(b, matches!(witness, SurfaceWitness::Variable))
                            .map_err(CheckError::Unmeasured)?;
                        compare_mass(m, f.expected, f.pose).map_err(CheckError::Wrong)
                    })
                }
                _ => Err(CheckError::Wrong(
                    "not one atomic native replacement of the authored body".into(),
                )),
            };
            match result {
                Ok(m) => {
                    counts.accepted += 1;
                    ("accepted_oracle", Some(m))
                }
                Err(CheckError::Wrong(e)) => {
                    counts.wrong += 1;
                    eprintln!("{family}[{i}] invalid exact result: {e}");
                    ("wrong", None)
                }
                Err(CheckError::Unmeasured(e)) => {
                    counts.unmeasured += 1;
                    eprintln!("{family}[{i}] closed topology, but mass could not be independently verified: {e}");
                    ("unmeasured", None)
                }
            }
        }
    };
    emit(family, i, &f, Some(&command), status, output);
}

fn report(family: &str, seed: u64, c: Counts) {
    println!(
        "kernel_blind_feature family={family} seed={seed:#018x} requested={} setup_refusal={} attempted={} accepted={} refusal={} unmeasured={} panic={} wrong={}",
        c.requested, c.setup_refusal, c.attempted, c.accepted, c.refused, c.unmeasured, c.panic, c.wrong
    );
    assert_eq!(c.panic + c.wrong, 0, "{family}: wrong result or panic");
}

fn simple(dim: [f64; 3], pose: RigidPlacement, expected: Mass) -> Fixture {
    Fixture {
        commands: vec![stock_box(dim, pose)],
        pose,
        stock: natural_box_mass(dim),
        expected,
    }
}

// Author real B-Rep stations on one master, not a display polyline. Replace
// both directed pcurves together, with shared edge IDs and reverse twins.
fn segments(body: &mut BrepBodyV2, selected: &EdgeId, a: f64, b: f64) -> Vec<EdgeId> {
    let src = body
        .edges
        .iter()
        .find(|e| &e.id == selected)
        .unwrap()
        .clone();
    let Curve3D::Line { start, end } = src.curve else {
        panic!("linear stock edge")
    };
    let ts = [0., a, b, 1.];
    let points = ts.map(|t| start + (end - start) * t);
    let vertices = [
        src.start,
        VertexId("station-1".into()),
        VertexId("station-2".into()),
        src.end,
    ];
    for i in 1..3 {
        body.vertices.push(Vertex {
            id: vertices[i].clone(),
            position: points[i],
        });
    }
    let ids = (0..3)
        .map(|i| EdgeId(format!("source-span-{i}")))
        .collect::<Vec<_>>();
    let old = body
        .coedges
        .iter()
        .filter(|c| &c.edge == selected)
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(old.len(), 2);
    body.edges.retain(|e| &e.id != selected);
    body.coedges.retain(|c| &c.edge != selected);
    let use_id = |owner, span| CoedgeId(format!("span-use-{owner}-{span}"));
    for (i, id) in ids.iter().enumerate() {
        // A reversed middle master checks directed continuity, not row order.
        let (u, v) = if i == 1 { (i + 1, i) } else { (i, i + 1) };
        body.edges.push(Edge {
            id: id.clone(),
            start: vertices[u].clone(),
            end: vertices[v].clone(),
            curve: Curve3D::Line {
                start: points[u],
                end: points[v],
            },
            domain: UNIT,
        });
    }
    for (owner, old) in old.into_iter().enumerate() {
        let forward = old.orientation == Orientation::Forward;
        let PCurve2D::Line { start, end, .. } = old.pcurve else {
            panic!("linear stock trim")
        };
        let uv = |t: f64| std::array::from_fn(|i| start[i] + (end[i] - start[i]) * t);
        let order = if forward { [0, 1, 2] } else { [2, 1, 0] };
        for span in order {
            let (p, q) = if forward {
                (ts[span], ts[span + 1])
            } else {
                (1. - ts[span + 1], 1. - ts[span])
            };
            let orientation = if forward ^ (span == 1) {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            body.coedges.push(Coedge {
                id: use_id(owner, span),
                edge: ids[span].clone(),
                twin: Some(use_id(1 - owner, span)),
                orientation,
                pcurve: PCurve2D::Line {
                    start: uv(p),
                    end: uv(q),
                    domain: UNIT,
                },
            });
        }
        let ring = body
            .loops
            .iter_mut()
            .find(|l| l.coedges.contains(&old.id))
            .unwrap();
        let at = ring.coedges.iter().position(|id| *id == old.id).unwrap();
        ring.coedges
            .splice(at..=at, order.map(|span| use_id(owner, span)));
    }
    ids
}

#[test]
fn native_straight_owned_chain_round_and_bevel() {
    const SEED: u64 = 0x1458_9b3a_d7e6_2fa0;
    let mut rng = Seed(SEED);
    let (mut round_count, mut bevel_count) = (Counts::default(), Counts::default());
    for i in 0..CASES {
        let dim = rng.dims(i);
        let [w, d, h] = dim;
        let pose = rng.placement(i);
        let size = if i == 0 { 0.25 } else { rng.sample(0.13, 0.48) };
        let mut body = create_box(stock_id(), pose, w, d, h).unwrap();
        let rail = line_up(&body, pose, Vec3::unit_z() * h).unwrap();
        let p = if i == 0 { 0.25 } else { rng.sample(0.14, 0.39) };
        let q = if i == 0 { 0.75 } else { rng.sample(0.61, 0.88) };
        let mut edges = segments(&mut body, &rail, p, q);
        if i % 2 == 1 {
            edges.reverse();
        }
        let archive = serde_json::to_string(&body).unwrap();
        for roll in [true, false] {
            let f = Fixture {
                commands: vec![Cmd::ImportBrep {
                    archive: archive.clone(),
                }],
                pose,
                stock: natural_box_mass(dim),
                expected: oracle::prism_edge(
                    Vec3::unit_x() * w,
                    Vec3::unit_y() * d,
                    Vec3::unit_z() * h,
                    size,
                    roll,
                ),
            };
            let (c, family, witness) = if roll {
                (
                    &mut round_count,
                    "fillet_straight_chain",
                    SurfaceWitness::Roll,
                )
            } else {
                (
                    &mut bevel_count,
                    "chamfer_straight_chain",
                    SurfaceWitness::Bevel,
                )
            };
            probe(c, family, i, f, witness, |_| {
                Ok(if roll {
                    chain(edges.clone(), size)
                } else {
                    batch_bevel(edges.clone(), size)
                })
            });
        }
    }
    let bevel_accepted = bevel_count.accepted;
    report("fillet_straight_chain", SEED, round_count);
    report("chamfer_straight_chain", SEED, bevel_count);
    assert_eq!(bevel_accepted, CASES, "all authored three-span bevels must succeed");
}

#[test]
fn native_turning_top_rim_chain_batch_and_bevel() {
    const SEED: u64 = 0x8fe2_455b_663d_7813;
    let mut rng = Seed(SEED);
    let mut counts: [Counts; 3] = std::array::from_fn(|_| Counts::default());
    let labels = [
        "fillet_ordered_perimeter",
        "fillet_batch_perimeter",
        "chamfer_perimeter",
    ];
    for i in 0..CASES {
        let dim = rng.dims(i);
        let [w, d, h] = dim;
        let pose = rng.placement(i);
        let r = if i == 0 { 0.25 } else { rng.sample(0.10, 0.46) };
        for k in 0..3 {
            let rounded = k != 2;
            let expected = oracle::top_rim(w, d, h, r, rounded);
            let witness = if rounded {
                SurfaceWitness::Rim
            } else {
                SurfaceWitness::Bevel
            };
            probe(
                &mut counts[k],
                labels[k],
                i,
                simple(dim, pose, expected),
                witness,
                |b| {
                    let mut edges = top_edges(b, dim, pose)?;
                    if i % 2 == 1 {
                        edges.reverse();
                    }
                    Ok(match k {
                        0 => chain(edges, r),
                        1 => batch_round(edges, r),
                        _ => batch_bevel(edges, r),
                    })
                },
            );
        }
    }
    for (label, c) in labels.into_iter().zip(counts) {
        report(label, SEED, c);
    }
}

#[test]
fn native_three_rail_corner_round_unequal_chamfer_and_miter() {
    const SEED: u64 = 0xd189_275f_5a96_d9ba;
    let mut rng = Seed(SEED);
    let mut counts: [Counts; 3] = std::array::from_fn(|_| Counts::default());
    let labels = [
        "fillet_three_rail_sphere",
        "chamfer_unequal_rail_star",
        "chamfer_equal_star_miter",
    ];
    let mut missed = Vec::new();
    for i in 0..CASES {
        let dim = rng.dims(i);
        let pose = rng.placement(i);
        let r = if i == 0 { 0.25 } else { rng.sample(0.11, 0.40) };
        let uneven = if i == 0 {
            [0.25, 0.3125, 0.375]
        } else {
            [0.91 * r, r, 1.12 * r]
        };
        let expected = [
            oracle::spherical_corner(dim, r),
            oracle::chamfer_star(dim, uneven, false),
            oracle::chamfer_star(dim, [r; 3], true),
        ];
        for k in 0..3 {
            let witness = if k == 0 {
                SurfaceWitness::Sphere
            } else {
                SurfaceWitness::Bevel
            };
            let accepted_before = counts[k].accepted;
            probe(
                &mut counts[k],
                labels[k],
                i,
                simple(dim, pose, expected[k]),
                witness,
                |b| {
                    let edges = star_edges(b, dim, pose)?;
                    Ok(match k {
                        0 => chain(edges, r),
                        1 => bevel_star(edges, uneven, false),
                        _ => bevel_star(edges, [r; 3], true),
                    })
                },
            );
            // Unequal rows 6/7 require a nonrepresentable stored corner.
            // Keep them in the oracle but require every exact row to work.
            if (k != 1 || i < 6) && counts[k].accepted == accepted_before {
                missed.push((labels[k], i));
            }
        }
    }
    for (label, c) in labels.into_iter().zip(counts) {
        report(label, SEED, c);
    }
    assert!(missed.is_empty(), "native exact three-rail cases did not succeed: {missed:?}");
}

#[test]
fn native_variable_radius_close_to_geometric_limit() {
    const SEED: u64 = 0x9241_2bc1_5b83_160f;
    let mut rng = Seed(SEED);
    let mut counts = Counts::default();
    for i in 0..CASES {
        let dim = rng.dims(i);
        let [w, d, h] = dim;
        let pose = rng.placement(i);
        let min = w.min(d);
        let margin = if i == 0 {
            0.25
        } else {
            10_f64.powf(rng.sample(-4.0, -1.85))
        };
        let (bottom, top) = if i % 2 == 0 {
            (0.25, min - margin)
        } else {
            (min - margin, 0.37)
        };
        let expected = oracle::variable(w, d, h, bottom, top);
        probe(
            &mut counts,
            "variable_near_limit",
            i,
            simple(dim, pose, expected),
            SurfaceWitness::Variable,
            |b| {
                let id = line_up(b, pose, Vec3::unit_z() * h)?;
                let e = b.edges.iter().find(|e| e.id == id).unwrap();
                let Curve3D::Line { start, .. } = e.curve else {
                    return Err("selected rail is not a line".into());
                };
                let starts_low = world(b.placement, start).distance(pose.frame().origin) < PICK;
                let (start_radius, end_radius) = if starts_low {
                    (bottom, top)
                } else {
                    (top, bottom)
                };
                Ok(Cmd::VariableFilletEdge {
                    target: target(id),
                    start_radius,
                    end_radius,
                    new_face: fresh(0),
                })
            },
        );
    }
    let accepted = counts.accepted;
    report("variable_near_limit", SEED, counts);
    assert_eq!(accepted, CASES, "all legal frozen radius ramps must close");
}

fn stock_prism(a: Vec3, b: Vec3, rail: Vec3) -> Mass {
    Mass {
        volume: a.cross(b).dot(rail),
        area: 2. * (a.cross(b).length() + a.cross(rail).length() + b.cross(rail).length()),
        centroid: (a + b + rail) * 0.5,
    }
}

fn extrude(a: Vec3, b: Vec3, rail: Vec3, pose: RigidPlacement) -> Cmd {
    let points = [[0., 0.], [a.x, a.y], [a.x + b.x, a.y + b.y], [b.x, b.y]];
    let outer = (0..4)
        .map(|i| ProfileSegment::Line {
            start: points[i],
            end: points[(i + 1) % 4],
        })
        .collect();
    Cmd::ExtrudeProfile {
        id: stock_id(),
        profile: AuthoredProfileV2 {
            frame: pose,
            outer,
            holes: vec![],
        },
        displacement: pose.world_vector(rail).unwrap(),
    }
}

#[test]
fn native_scale1d_and_slanted_extrusion_oblique_rails() {
    const SEED: u64 = 0xb9a8_de12_4f38_05b7;
    let mut rng = Seed(SEED);
    let mut counts: [Counts; 4] = std::array::from_fn(|_| Counts::default());
    let labels = [
        "fillet_scale1d",
        "chamfer_scale1d",
        "fillet_slanted_extrusion",
        "chamfer_slanted_extrusion",
    ];
    for i in 0..CASES {
        let dim = rng.dims(i);
        let [w, d, h] = dim;
        let pose = rng.placement(i);
        let angle = rng.sample(0.37, 0.86);
        let (sn, cs) = angle.sin_cos();
        let u = Vec3::new(cs, sn, 0.);
        let fac = if i % 2 == 0 {
            rng.sample(0.54, 0.83)
        } else {
            rng.sample(1.27, 1.71)
        };
        let move_along = |p: Vec3| p + u * ((fac - 1.) * u.dot(p));
        for k in 0..4 {
            let roll = k % 2 == 0;
            let (a, b, rail, commands) = if k < 2 {
                let a = move_along(Vec3::unit_x() * w);
                let b = move_along(Vec3::unit_y() * d);
                let rail = Vec3::unit_z() * h;
                (
                    a,
                    b,
                    rail,
                    vec![
                        stock_box(dim, pose),
                        Cmd::TransformBatch {
                            targets: vec![BatchTargetV2::Entity { id: entity_id() }],
                            transform: BatchTransformV2::ScaleAxis {
                                world_pivot: pose.frame().origin,
                                world_axis: pose.world_vector(u).unwrap(),
                                factor: fac,
                            },
                        },
                    ],
                )
            } else {
                let a = Vec3::unit_x() * w;
                let b = Vec3::new(d * 0.17, d, 0.);
                let rail = Vec3::new(h * 0.31, -h * 0.23, h);
                (a, b, rail, vec![extrude(a, b, rail, pose)])
            };
            let size = 0.13 + 0.019 * i as f64;
            let f = Fixture {
                commands,
                pose,
                stock: stock_prism(a, b, rail),
                expected: oracle::prism_edge(a, b, rail, size, roll),
            };
            let witness = if roll {
                SurfaceWitness::Roll
            } else {
                SurfaceWitness::Bevel
            };
            probe(&mut counts[k], labels[k], i, f, witness, |b| {
                let edge = line_up(b, pose, rail)?;
                Ok(if roll {
                    rounded(edge, size)
                } else {
                    bevel(edge, size)
                })
            });
        }
    }
    for (label, c) in labels.into_iter().zip(counts) {
        let accepted = c.accepted;
        report(label, SEED, c);
        assert_eq!(accepted, CASES, "{label}: all legal slanted or scaled source rails must close");
    }
}

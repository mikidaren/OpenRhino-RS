//! Seeded native Shell/OffsetSolid cases. The mass oracle constructs no
//! output B-Rep: it integrates authored affine cells and swept polygons.
use serde_json::{json, Value};
use std::{collections::BTreeMap, panic::catch_unwind};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{
        EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2, OffsetSolidMemberV2, ShellBoundaryV2,
        ShellSolidMemberV2,
    },
    measure::{measure, MassProperties},
    session::{
        session_batch_types::{BatchTargetV2, BatchTransformV2},
        session_document::AuthoredProfileV2,
        KernelSessionErrorV2, KernelSessionV2,
    },
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::ProfileSegment,
    validate::validate,
    BodyId, BrepBodyV2, Curve3D, FaceId, Orientation, RigidPlacement, ShellId, ShellKind,
    Surface3D,
};

const TOL: f64 = 1e-9;
const CASES: usize = 12;
const AFFINE_SEED: u64 = 0x640e_f132_3900_d00a;
const PRISM_SEED: u64 = 0xfa3e_4a2b_5780_2e85;
const APERTURE_SEED: u64 = 0x529d_0aa4_d982_34a3;
type P = [f64; 2];

fn id() -> BodyId {
    BodyId("stock".into())
}
fn entity() -> EntityIdV2 {
    EntityIdV2::from(&id())
}

#[derive(Clone, Copy)]
struct Rng(u64);
impl Rng {
    fn tick(&mut self, min: i64, max: i64, scale: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (min + ((z ^ (z >> 31)) % (max - min + 1) as u64) as i64) as f64 / scale
    }
}

#[derive(Clone, Copy)]
struct Mass {
    volume: f64,
    area: f64,
    center: Vec3,
}
impl Mass {
    fn hollow(self, inner: Self, open_area: f64) -> Self {
        let volume = self.volume - inner.volume;
        assert!(volume > 0., "oracle cavity consumes the source");
        Self {
            volume,
            area: self.area + inner.area - 2. * open_area,
            center: (self.center * self.volume - inner.center * inner.volume) * (1. / volume),
        }
    }
    fn value(self) -> Value {
        json!({"volume":self.volume,"area":self.area,"centroid":self.center})
    }
}

#[derive(Clone, Copy)]
struct Oracle {
    mass: Mass,
    euler: isize,
    voids: usize,
}

#[derive(Clone, Copy, Debug)]
enum Route {
    Scalar,
    Batch,
    Openings,
}
#[derive(Clone, Debug)]
enum Edit {
    Shell {
        route: Route,
        thickness: f64,
        open_normals: Vec<Vec3>,
    },
    Offset(f64),
}
impl Edit {
    fn command(&self, stock: &BrepBodyV2) -> Result<Cmd, String> {
        Ok(match self {
            Self::Shell {
                route,
                thickness,
                open_normals,
            } => {
                let opening_faces = open_normals
                    .iter()
                    .map(|&n| pick_face(stock, n))
                    .collect::<Result<Vec<_>, _>>()?;
                if matches!(route, Route::Openings) {
                    Cmd::ShellWithOpenings {
                        body: id(),
                        opening_faces,
                        inward_thickness: *thickness,
                    }
                } else {
                    let boundary = if opening_faces.is_empty() {
                        ShellBoundaryV2::Sealed {
                            void_shell: ShellId("oracle-cavity".into()),
                        }
                    } else {
                        ShellBoundaryV2::Open { opening_faces }
                    };
                    match route {
                        Route::Scalar => Cmd::ShellSolid {
                            body: id(),
                            inward_thickness: *thickness,
                            boundary,
                        },
                        Route::Batch => Cmd::ShellSolids {
                            members: vec![ShellSolidMemberV2 {
                                body: id(),
                                inward_thickness: *thickness,
                                boundary,
                            }],
                        },
                        Route::Openings => unreachable!(),
                    }
                }
            }
            Self::Offset(signed_distance) => Cmd::OffsetSolids {
                members: vec![OffsetSolidMemberV2 {
                    body: id(),
                    signed_distance: *signed_distance,
                }],
            },
        })
    }
}

fn pick_face(body: &BrepBodyV2, normal: Vec3) -> Result<FaceId, String> {
    let mut candidates = body.faces.iter().filter_map(|f| {
        let Surface3D::Plane { frame } = f.surface else {
            return None;
        };
        let local = if f.orientation == Orientation::Forward {
            frame.normal
        } else {
            -frame.normal
        };
        let world = body.placement.world_vector(local).ok()?;
        (world.dot(normal) >= 1. - 1e-10).then(|| f.id.clone())
    });
    match (candidates.next(), candidates.next()) {
        (Some(face), None) => Ok(face),
        _ => Err(format!(
            "authored support did not select exactly one face: {normal:?}"
        )),
    }
}

struct Case {
    category: &'static str,
    index: usize,
    setup: Vec<Cmd>,
    edit: Edit,
    expected: Oracle,
    // Independent geometry descriptor for optional external kernel replay.
    recipe: Value,
}

#[derive(Default)]
struct Counts {
    constructed: usize,
    identity: usize,
    empty: usize,
    refused: usize,
    panic: usize,
    wrong: usize,
    unmeasured: usize,
    setup_failed: usize,
}
impl Counts {
    fn report(self, category: &str, seed: u64) {
        let valid = self.constructed
            + self.identity
            + self.empty
            + self.refused
            + self.wrong
            + self.unmeasured
            + self.panic;
        eprintln!(
            "kernel_blind_shell {category} seed={seed:#018x} samples={} valid={valid} constructed={} identity={} empty={} refused={} panic={} wrong={} unmeasured={} setup_failed={}",
            valid+self.setup_failed, self.constructed,self.identity,self.empty,self.refused,self.panic,self.wrong,self.unmeasured,self.setup_failed,
        );
        assert_eq!(self.panic, 0, "kernel panic in {category}");
        assert_eq!(
            self.wrong + self.identity + self.empty,
            0,
            "wrong result in {category}"
        );
        assert_eq!(
            self.constructed,
            valid + self.setup_failed,
            "known-positive Shell/OffsetSolid regression in {category}"
        );
    }
}

#[derive(Debug)]
enum VerificationError {
    Wrong(String),
    Unmeasured(String),
}

fn verify(body: &BrepBodyV2, want: Oracle) -> Result<MassProperties, VerificationError> {
    use VerificationError::Wrong;
    validate(body, TOL).map_err(|e| Wrong(e.to_string()))?;
    if body.shells.len() != want.voids + 1
        || body
            .shells
            .iter()
            .filter(|s| s.kind == ShellKind::Void)
            .count()
            != want.voids
        || body
            .shells
            .iter()
            .filter(|s| s.kind == ShellKind::Outer)
            .count()
            != 1
        || body
            .faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || body
            .edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(Wrong("unexpected closed planar shell structure".into()));
    }
    let uses = body
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let mut use_count = BTreeMap::new();
    for c in &body.coedges {
        *use_count.entry(&c.edge).or_insert(0) += 1;
        if !c
            .twin
            .as_ref()
            .and_then(|id| uses.get(id))
            .is_some_and(|t| {
                t.twin.as_ref() == Some(&c.id) && t.edge == c.edge && t.orientation != c.orientation
            })
        {
            return Err(Wrong(format!("open or inconsistent edge {:?}", c.edge)));
        }
    }
    if use_count.len() != body.edges.len() || use_count.values().any(|&n| n != 2) {
        return Err(Wrong("expected two opposite uses of every edge".into()));
    }
    let chi = body.vertices.len() as isize - body.edges.len() as isize
        + body
            .faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as isize)
            .sum::<isize>();
    if chi != want.euler {
        return Err(Wrong(format!("Euler {chi}, expected {}", want.euler)));
    }
    let got = measure(body).map_err(|e| VerificationError::Unmeasured(e.to_string()))?;
    let m = want.mass;
    if !((got.volume - m.volume).abs() <= (2e-8 * m.volume).max(2e-10)
        && (got.area - m.area).abs() <= (2e-8 * m.area).max(2e-9)
        && got.centroid.distance(m.center) <= 3e-8)
    {
        return Err(Wrong(format!(
            "mass mismatch V {} vs {}, A {} vs {}, C {:?} vs {:?}",
            got.volume, m.volume, got.area, m.area, got.centroid, m.center
        )));
    }
    Ok(got)
}

fn setup(commands: &[Cmd]) -> Result<KernelSessionV2, String> {
    let mut live = KernelSessionV2::new("blind-shell").map_err(|e| e.to_string())?;
    for cmd in commands {
        live.execute(cmd.clone())
            .map_err(|e| format!("setup {cmd:?}: {e}"))?;
    }
    // A failed stock constructor or consuming Boolean is not a shell refusal.
    let stock = live.body(&entity()).map_err(|e| e.to_string())?;
    validate(stock, TOL).map_err(|e| e.to_string())?;
    if live.entities().count() != 1 {
        return Err("setup did not produce the requested single stock".into());
    }
    Ok(live)
}

enum Score {
    Constructed(MassProperties),
    Identity,
    Empty,
    Refused(String),
    Wrong(String),
    Unmeasured(String),
    SetupFailed(String),
}
fn evaluate(c: &Case, command: &mut Option<Cmd>) -> Score {
    let mut live = match setup(&c.setup) {
        Ok(s) => s,
        Err(e) => return Score::SetupFailed(e),
    };
    let stock = live.body(&entity()).expect("setup stock").clone();
    let edit = match c.edit.command(&stock) {
        Ok(edit) => edit,
        Err(e) => return Score::SetupFailed(e),
    };
    *command = Some(edit.clone());
    let revision = live.revision();
    match live.execute(edit) {
        Err(e @ KernelSessionErrorV2::Geometry(_))
            if live.revision() == revision
                && live.body(&entity()).ok() == Some(&stock)
                && live.entities().count() == 1 =>
        {
            return Score::Refused(e.to_string())
        }
        Err(e) => return Score::Wrong(format!("unexpected error or mutation: {e}")),
        Ok(r)
            if !matches!(r.output, KernelOutputV2::Edited { .. }) || r.revision != revision + 1 =>
        {
            return if live.body(&entity()).ok() == Some(&stock) {
                Score::Identity
            } else {
                Score::Wrong("not one native edit".into())
            };
        }
        Ok(_) => {}
    }
    if live.entities().count() == 0 {
        return Score::Empty;
    }
    let Ok(body) = live.body(&entity()) else {
        return Score::Wrong("lost native body ID".into());
    };
    if live.entities().count() != 1 {
        return Score::Wrong("unexpected result body count".into());
    }
    if body == &stock {
        return Score::Identity;
    }
    match verify(body, c.expected) {
        Ok(m) => Score::Constructed(m),
        Err(VerificationError::Wrong(e)) => Score::Wrong(e),
        Err(VerificationError::Unmeasured(e)) => Score::Unmeasured(e),
    }
}

fn score(c: &Case, results: &mut Counts) {
    let mut command = None;
    let answer = catch_unwind(std::panic::AssertUnwindSafe(|| evaluate(c, &mut command)));
    let mut actual = None;
    let (status, detail) = match answer {
        Ok(Score::Constructed(m)) => {
            results.constructed += 1;
            actual = Some(json!({"volume":m.volume,"area":m.area,"centroid":m.centroid}));
            ("constructed", None)
        }
        Ok(Score::Identity) => {
            results.identity += 1;
            ("identity", None)
        }
        Ok(Score::Empty) => {
            results.empty += 1;
            ("empty", None)
        }
        Ok(Score::Refused(e)) => {
            results.refused += 1;
            ("refused", Some(e))
        }
        Ok(Score::Wrong(e)) => {
            results.wrong += 1;
            ("wrong", Some(e))
        }
        Ok(Score::Unmeasured(e)) => {
            results.unmeasured += 1;
            ("unmeasured", Some(e))
        }
        Ok(Score::SetupFailed(e)) => {
            results.setup_failed += 1;
            ("setup_failed", Some(e))
        }
        Err(_) => {
            results.panic += 1;
            ("panic", None)
        }
    };
    if status != "constructed" {
        eprintln!(
            "kernel_blind_shell_failure {}[{}] {:?}: {status} {detail:?}",
            c.category, c.index, c.edit
        );
    }
    if std::env::var_os("TOMO_KERNEL_BLIND_ORACLE_ROWS").is_some() {
        let commands = c.setup.iter().chain(command.iter()).collect::<Vec<_>>();
        println!(
            "kernel_blind_shell_oracle {}",
            json!({
                "class":c.category,"index":c.index,"commands":commands,
                "expected":c.expected.mass.value(),"euler":c.expected.euler,"voids":c.expected.voids,
                "recipe":c.recipe,"actual":actual,"status":status,"detail":detail
            })
        );
    }
}

fn frame(origin: Vec3, roll: f64, pitch: f64, yaw: f64) -> Plane {
    let (sr, cr) = roll.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    let x = Vec3::new(cy * cp, sy * cp, -sp);
    let y = Vec3::new(cy * sp * sr - sy * cr, sy * sp * sr + cy * cr, cp * sr);
    Plane {
        origin,
        x_axis: x,
        y_axis: y,
        normal: x.cross(y),
    }
}

#[derive(Clone, Copy)]
struct Affine {
    origin: Vec3,
    edges: [Vec3; 3],
}
impl Affine {
    fn volume(self) -> f64 {
        self.edges[0].dot(self.edges[1].cross(self.edges[2])).abs()
    }
    fn face(self, i: usize) -> Vec3 {
        self.edges[(i + 1) % 3].cross(self.edges[(i + 2) % 3])
    }
    fn depth(self, i: usize) -> f64 {
        self.volume() / self.face(i).length()
    }
    fn mass(self, limits: [[f64; 2]; 3]) -> Mass {
        let d: [f64; 3] = std::array::from_fn(|i| limits[i][1] - limits[i][0]);
        assert!(d.iter().all(|&v| v > 0.));
        Mass {
            volume: self.volume() * d.iter().product::<f64>(),
            area: 2.
                * (0..3)
                    .map(|i| self.face(i).length() * d[(i + 1) % 3] * d[(i + 2) % 3])
                    .sum::<f64>(),
            center: (0..3).fold(self.origin, |p, i| {
                p + self.edges[i] * ((limits[i][0] + limits[i][1]) * 0.5)
            }),
        }
    }
    fn recipe(self, inner: Option<[[f64; 2]; 3]>, outer: [[f64; 2]; 3]) -> Value {
        json!({"kind":"affine_cell","origin":self.origin,"edges":self.edges,"outer":outer,"inner":inner})
    }
}

fn affine_cases(i: usize) -> Vec<Case> {
    let mut rng = Rng(AFFINE_SEED + i as u64);
    let p = Vec3::new(3500.37, -2180.13, 42.6);
    let plane = frame(
        p,
        rng.tick(17, 73, 100.),
        rng.tick(16, 61, 100.),
        rng.tick(19, 83, 100.),
    );
    let dims = [
        rng.tick(583, 713, 100.),
        rng.tick(321, 419, 100.),
        rng.tick(193, 239, 100.),
    ];
    let factor = rng.tick(117, 153, 100.);
    let unit = Vec3::new(1., 2., 3.).normalize();
    let stretch = |v: Vec3| v + unit * ((factor - 1.) * unit.dot(v));
    let base = [plane.x_axis, plane.y_axis, plane.normal];
    let cell = Affine {
        origin: p,
        edges: std::array::from_fn(|j| stretch(base[j] * dims[j])),
    };
    assert!(
        cell.edges[0]
            .normalize()
            .dot(cell.edges[2].normalize())
            .abs()
            > 1e-4
    );
    let setup = vec![
        Cmd::Box {
            id: id(),
            placement: RigidPlacement::try_from(plane).unwrap(),
            width: dims[0],
            depth: dims[1],
            height: dims[2],
        },
        Cmd::TransformBatch {
            targets: vec![BatchTargetV2::Entity { id: entity() }],
            transform: BatchTransformV2::ScaleAxis {
                world_pivot: p,
                world_axis: unit,
                factor,
            },
        },
    ];
    let outer = [[0., 1.]; 3];
    let mut out = vec![];
    let wall = rng.tick(113, 241, 1000.);
    for (route, selected, chi) in [
        (Route::Batch, vec![], 4),
        (Route::Batch, vec![(2, 1)], 2),
        (Route::Batch, vec![(2, 0), (2, 1)], 0),
        (Route::Batch, vec![(2, 1), (0, 1)], 2),
        (Route::Batch, vec![(2, 1), (0, 1), (1, 1)], 2),
        (Route::Scalar, vec![(2, 1), (0, 1)], 2),
        (Route::Openings, vec![(2, 1), (0, 1)], 2),
    ] {
        let cut = std::array::from_fn(|j| {
            let f = wall / cell.depth(j);
            [
                if selected.contains(&(j, 0)) { 0. } else { f },
                if selected.contains(&(j, 1)) {
                    1.
                } else {
                    1. - f
                },
            ]
        });
        let open_area = selected
            .iter()
            .map(|&(i, _)| {
                let x = cut[(i + 1) % 3];
                let y = cut[(i + 2) % 3];
                cell.face(i).length() * (x[1] - x[0]) * (y[1] - y[0])
            })
            .sum();
        let open_normals = selected
            .iter()
            .map(|&(i, j)| cell.face(i).normalize() * if j == 0 { -1. } else { 1. })
            .collect();
        let category = match route {
            Route::Batch => "affine_shell_batch",
            Route::Scalar => "affine_shell_scalar",
            Route::Openings => "affine_shell_openings",
        };
        out.push(Case {
            category,
            index: i,
            setup: setup.clone(),
            edit: Edit::Shell {
                route,
                thickness: wall,
                open_normals,
            },
            recipe: cell.recipe(Some(cut), outer),
            expected: Oracle {
                mass: cell.mass(outer).hollow(cell.mass(cut), open_area),
                euler: chi,
                voids: usize::from(selected.is_empty()),
            },
        });
    }
    let min = (0..3).map(|j| cell.depth(j)).fold(f64::INFINITY, f64::min);
    let near = -(min - rng.tick(4, 20, 1000.)) * 0.5;
    for (category, d) in [
        ("affine_offset_out", 0.173),
        ("affine_offset_in", -0.149),
        ("affine_offset_near_limit", near),
    ] {
        let result = std::array::from_fn(|j| [-d / cell.depth(j), 1. + d / cell.depth(j)]);
        out.push(Case {
            category,
            index: i,
            setup: setup.clone(),
            edit: Edit::Offset(d),
            expected: Oracle {
                mass: cell.mass(result),
                euler: 2,
                voids: 0,
            },
            recipe: cell.recipe(None, result),
        });
    }
    out
}

fn lines(ring: &[P]) -> Vec<ProfileSegment> {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect()
}
fn extrude(name: &str, ring: &[P], holes: &[Vec<P>], origin: Vec3, sweep: Vec3) -> Cmd {
    Cmd::ExtrudeProfile {
        id: BodyId(name.into()),
        profile: AuthoredProfileV2 {
            frame: RigidPlacement::try_from(Plane {
                origin,
                ..Plane::xy()
            })
            .unwrap(),
            outer: lines(ring),
            holes: holes.iter().map(|r| lines(r)).collect(),
        },
        displacement: sweep,
    }
}
fn rect(x: f64, y: f64, w: f64, d: f64) -> Vec<P> {
    vec![[x, y], [x + w, y], [x + w, y + d], [x, y + d]]
}
fn pairs(ring: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

fn area_centroid(ring: &[P]) -> (f64, Vec3) {
    let (a, m) = pairs(ring).fold((0., Vec3::zero()), |(a, m), (p, q)| {
        let cross = p[0] * q[1] - p[1] * q[0];
        (
            a + cross,
            m + Vec3::new(p[0] + q[0], p[1] + q[1], 0.) * cross,
        )
    });
    assert!(a > 0.);
    (a * 0.5, m * (1. / (3. * a)))
}

fn prism_mass(outer: &[P], hole: Option<&[P]>, origin: Vec3, w: Vec3, z: [f64; 2]) -> (Mass, f64) {
    let (a, m) = area_centroid(outer);
    let q = (z[1] - z[0]) / w.z;
    let strip = |r: &[P]| {
        pairs(r)
            .map(|(p, v)| Vec3::new(v[0] - p[0], v[1] - p[1], 0.).cross(w).length() * q)
            .sum::<f64>()
    };
    let mut area = strip(outer);
    let (h, c) = hole.map_or((0., Vec3::zero()), |r| {
        area += strip(r);
        area_centroid(r)
    });
    let cap = a - h;
    let center = origin + (m * a - c * h) * (1. / cap) + w * ((z[0] + z[1]) / (2. * w.z));
    (
        Mass {
            volume: cap * (z[1] - z[0]),
            area: 2. * cap + area,
            center,
        },
        cap,
    )
}

// A line-support oracle for the known topology-preserving displacement
// recipes of the tests. This is not an implementation of B-Rep offset:
// only an authored ring is integrated; moved native addresses never enter it.
fn shifted_ring(ring: &[P], w: Vec3, signed: f64, stationary: Option<usize>) -> Vec<P> {
    let rows = pairs(ring)
        .enumerate()
        .map(|(i, (a, b))| {
            let (x, y) = (b[1] - a[1], a[0] - b[0]);
            let span = (a[0] * x + a[1] * y)
                + if stationary == Some(i) {
                    0.
                } else {
                    signed * (x * x + y * y + ((x * w.x + y * w.y) / w.z).powi(2)).sqrt()
                };
            (x, y, span)
        })
        .collect::<Vec<_>>();
    (0..rows.len())
        .map(|i| {
            let (x, y, a) = rows[(i + rows.len() - 1) % rows.len()];
            let (u, v, b) = rows[i];
            let d = x * v - y * u;
            [(a * v - y * b) / d, (x * b - a * u) / d]
        })
        .collect()
}

fn prism_case(i: usize, beveled: bool, shell: bool) -> Case {
    let mut rng = Rng(PRISM_SEED + i as u64);
    let (l, d, h) = (
        rng.tick(583, 693, 100.),
        rng.tick(361, 459, 100.),
        rng.tick(277, 349, 100.),
    );
    let origin = Vec3::new(0.3, -1.7, 3.14159);
    let (ring, w, setup, side) = if beveled {
        let (x, y) = (rng.tick(69, 127, 100.), rng.tick(61, 141, 100.));
        let bevel = [
            [-0.41, -0.43],
            [x * (1. + 0.43 / y), -0.43],
            [-0.41, y * (1. + 0.41 / x)],
        ];
        let stock = Cmd::Box {
            id: id(),
            placement: RigidPlacement::try_from(Plane {
                origin,
                ..Plane::xy()
            })
            .unwrap(),
            width: l,
            depth: d,
            height: h,
        };
        let tool = extrude(
            "wedge",
            &bevel,
            &[],
            origin - Vec3::new(0., 0., 0.37),
            Vec3::new(0., 0., h + 0.81),
        );
        (
            vec![[x, 0.], [l, 0.], [l, d], [0., d], [0., y]],
            Vec3::new(0., 0., h),
            vec![
                stock,
                tool,
                Cmd::Boolean {
                    operation: BooleanOpV2::Difference,
                    left: id(),
                    right: BodyId("wedge".into()),
                },
            ],
            Some((4, Vec3::new(-1. / x, -1. / y, 0.).normalize())),
        )
    } else {
        let inner_w = rng.tick(213, 271, 100.);
        let inner_d = rng.tick(131, 172, 100.);
        let ring = vec![
            [0., 0.],
            [l, 0.],
            [l, inner_d],
            [inner_w, inner_d],
            [inner_w, d],
            [0., d],
        ];
        let w = Vec3::new(rng.tick(27, 55, 100.), -rng.tick(31, 67, 100.), h);
        let stock = extrude("stock", &ring, &[], origin, w);
        (ring, w, vec![stock], None)
    };
    let t = rng.tick(103, 267, 1000.);
    let (processed, z, expected, edit, category) = if shell {
        let signed = -t;
        let inner = shifted_ring(&ring, w, signed, side.map(|s| s.0));
        let z = [t, h];
        let (inside, cap) = prism_mass(&inner, None, origin, w, z);
        let mut openings = vec![Vec3::unit_z()];
        let mut aperture = cap;
        if let Some((j, n)) = side {
            let (a, b) = (inner[j], inner[(j + 1) % inner.len()]);
            aperture += Vec3::new(b[0] - a[0], b[1] - a[1], 0.).cross(w).length() * (h - t) / h;
            openings.push(n);
        }
        (
            inner,
            z,
            prism_mass(&ring, None, origin, w, [0., h])
                .0
                .hollow(inside, aperture),
            Edit::Shell {
                route: Route::Batch,
                thickness: t,
                open_normals: openings,
            },
            if beveled {
                "beveled_shell"
            } else {
                "oblique_l_shell"
            },
        )
    } else {
        let signed = if i % 2 == 0 { t } else { -t };
        let ring = shifted_ring(&ring, w, signed, None);
        let z = [-signed, h + signed];
        let mass = prism_mass(&ring, None, origin, w, z).0;
        (
            ring,
            z,
            mass,
            Edit::Offset(signed),
            if beveled {
                "beveled_offset"
            } else {
                "oblique_l_offset"
            },
        )
    };
    Case {
        category,
        index: i,
        setup,
        edit,
        expected: Oracle {
            mass: expected,
            euler: 2,
            voids: 0,
        },
        recipe: json!({"kind":"swept_profile","origin":origin,"sweep":w,"input_profile":ring,
            "input_z":[0.,h],"processed_profile":processed,"processed_z":z,"subtract":shell}),
    }
}

fn aperture_cases(i: usize) -> Vec<Case> {
    let mut rng = Rng(APERTURE_SEED + i as u64);
    let (l, d, h) = (
        rng.tick(549, 713, 100.),
        rng.tick(294, 421, 100.),
        rng.tick(277, 393, 1000.),
    );
    let (x, y, w, b) = (
        rng.tick(121, 194, 100.),
        rng.tick(57, 103, 100.),
        rng.tick(83, 111, 100.),
        rng.tick(131, 159, 100.),
    );
    let origin = Vec3::new(0.3, -1.7, 3.14159);
    let sweep = Vec3::new(0., 0., h);
    let outer = rect(0., 0., l, d);
    let hole = rect(x, y, w, b);
    let profile = || extrude("stock", &outer, &[hole.clone()], origin, sweep);
    let mut setup = vec![profile()];
    if i % 2 != 0 {
        setup = vec![
            Cmd::Box {
                id: id(),
                placement: RigidPlacement::try_from(Plane {
                    origin,
                    ..Plane::xy()
                })
                .unwrap(),
                width: l,
                depth: d,
                height: h,
            },
            extrude(
                "window",
                &hole,
                &[],
                origin - Vec3::new(0., 0., 0.31),
                Vec3::new(0., 0., h + 0.63),
            ),
            Cmd::Boolean {
                operation: BooleanOpV2::Difference,
                left: id(),
                right: BodyId("window".into()),
            },
        ];
    }
    let mut out = vec![];
    let outer_mass = prism_mass(&outer, Some(&hole), origin, sweep, [0., h]).0;
    for (open, category) in [
        (false, "perforated_shell_sealed"),
        (true, "perforated_shell_open"),
    ] {
        let t = rng.tick(14, 37, 1000.);
        let inner = rect(t, t, l - 2. * t, d - 2. * t);
        let passage = rect(x - t, y - t, w + 2. * t, b + 2. * t);
        let z = [t, if open { h } else { h - t }];
        let (inner_mass, inner_cap) = prism_mass(&inner, Some(&passage), origin, sweep, z);
        out.push(Case{category,index:i,setup:setup.clone(),
            edit:Edit::Shell{route:Route::Batch,thickness:t,
                open_normals:if open{vec![Vec3::unit_z()]}else{vec![]}},
            expected:Oracle{mass:outer_mass.hollow(inner_mass,if open{inner_cap}else{0.}),euler:0,voids:usize::from(!open)},
            recipe:json!({"kind":"swept_profile","origin":origin,"sweep":sweep,"input_profile":outer,
                "input_hole":hole,"input_z":[0.,h],
                "processed_profile":inner,"processed_hole":passage,"processed_z":z,"subtract":true})
        });
    }
    for (category, change) in [
        ("perforated_offset_in", -0.027),
        ("perforated_offset_out", 0.033),
    ] {
        let boundary = rect(-change, -change, l + 2. * change, d + 2. * change);
        let opening = rect(x + change, y + change, w - 2. * change, b - 2. * change);
        let z = [-change, h + change];
        out.push(Case{category,index:i,setup:setup.clone(),edit:Edit::Offset(change),
            expected:Oracle{mass:prism_mass(&boundary,Some(&opening),origin,sweep,z).0,euler:0,voids:0},
            recipe:json!({"kind":"swept_profile","origin":origin,"sweep":sweep,"input_profile":outer,
                "input_hole":hole,"input_z":[0.,h],
                "processed_profile":boundary,"processed_hole":opening,"processed_z":z,"subtract":false})
        });
    }
    out
}

fn group(samples: impl IntoIterator<Item = Case>, seed: u64, expected_total: usize) {
    let mut all = BTreeMap::<_, Counts>::new();
    for case in samples {
        score(&case, all.entry(case.category).or_default());
    }
    let measured = all.values().map(|count| count.constructed).sum::<usize>();
    for (category, count) in all {
        count.report(category, seed);
    }
    assert_eq!(measured, expected_total, "seeded positive sample count");
}

#[test]
fn shell_affine_rigid_scale_axis_and_physical_clearance() {
    group((0..CASES).flat_map(affine_cases), AFFINE_SEED, 120);
}

#[test]
fn shell_after_oblique_extrusion_and_native_bevel_difference() {
    group(
        (0..CASES).flat_map(|i| {
            [
                prism_case(i, false, false),
                prism_case(i, false, true),
                prism_case(i, true, false),
                prism_case(i, true, true),
            ]
        }),
        PRISM_SEED,
        48,
    );
}

#[test]
fn shell_and_offset_through_wall_openings() {
    group((0..CASES).flat_map(aperture_cases), APERTURE_SEED, 48);
}

#[test]
fn shell_invalid_thickness_has_no_native_mutation() {
    let case = affine_cases(0).remove(0);
    let mut live = setup(&case.setup).expect("valid control stock");
    let before = live.export_checkpoint_json().unwrap();
    for thickness in [0., -0.3, 20.] {
        let edit = Edit::Shell {
            route: Route::Batch,
            thickness,
            open_normals: vec![],
        }
        .command(live.body(&entity()).unwrap())
        .unwrap();
        assert!(matches!(
            live.execute(edit),
            Err(KernelSessionErrorV2::Geometry(_))
        ));
        assert_eq!(live.export_checkpoint_json().unwrap(), before);
    }
    eprintln!("kernel_blind_shell invalid_controls=3 controlled=3 panic=0");
}

// A witness gate is independent of the statistics above. A passing native
// operation alone says nothing about cold history, STEP or subsequent cuts.
#[test]
fn shell_preview_and_exchange_evidence_is_separate() {
    let case = affine_cases(0).remove(3);
    let mut live = setup(&case.setup).expect("valid stock");
    let initial = live.export_checkpoint_json().unwrap();
    let rev = live.revision();
    let edit = case.edit.command(live.body(&entity()).unwrap()).unwrap();
    let stage = live.execute(Cmd::Preview {
        owner: "shell-blind-preview".into(),
        base_revision: rev,
        edit: Box::new(edit),
    });
    let lease = match stage {
        Ok(reply) => {
            let KernelOutputV2::Preview { lease, .. } = reply.output else {
                panic!("not a native preview")
            };
            lease
        }
        Err(KernelSessionErrorV2::Geometry(e)) => {
            assert_eq!(live.export_checkpoint_json().unwrap(), initial);
            eprintln!("kernel_blind_shell_witness preview=refused cold=unattempted step=unattempted detail={e}");
            return;
        }
        Err(e) => panic!("unexpected preview error: {e}"),
    };
    assert_eq!(live.export_checkpoint_json().unwrap(), initial);
    let product = live
        .preview_entity(&lease, &entity())
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    verify(&product, case.expected).unwrap();
    live.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(live.revision(), rev + 1);
    assert_eq!(live.body(&entity()).unwrap(), &product);
    live.execute(Cmd::Undo {}).unwrap();
    let cp = live.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("shell-blind-cold", &cp).unwrap();
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&entity()).unwrap(), &product);
    for (schema, name) in [(StepSchema::Ap214, "AP214"), (StepSchema::Ap242, "AP242")] {
        match write_step(&product,schema) {
            Ok(step)=>{
                assert!(step.contains("MANIFOLD_SOLID_BREP") && !step.contains("FACETED_BREP"));
                match read_step(&step) {
                    Ok(restored)=>{
                        verify(&restored,case.expected).unwrap();
                        eprintln!("kernel_blind_shell_witness preview=passed cold=passed step={name}_readback_passed");
                    }
                    Err(e)=>eprintln!("kernel_blind_shell_witness preview=passed cold=passed step={name}_readback_unavailable detail={e}"),
                }
            }
            Err(e)=>eprintln!("kernel_blind_shell_witness preview=passed cold=passed step={name}_write_unavailable detail={e}"),
        }
    }
}

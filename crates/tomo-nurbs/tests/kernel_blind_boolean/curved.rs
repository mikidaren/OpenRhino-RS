//! Blind stock/cutter constructors and independent formulae. These oracles
//! never read mass or trim geometry from an input/model result to get truth.
use std::{
    collections::BTreeMap,
    f64::consts::{PI, TAU},
    panic::{catch_unwind, AssertUnwindSafe},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    measure::measure,
    primitives::{create_cone, create_cylinder, create_sphere},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, RigidPlacement, ShellKind, Surface3D,
};

const TOL: f64 = 1e-9;
const SAMPLES: usize = 12;
const SEED: u64 = 0x1b0a_7ad1_e3a3_72c6;

struct SplitMix(u64);

impl SplitMix {
    fn sample(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut v = self.0;
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        v ^= v >> 31;
        lo + (hi - lo) * (v >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn placement(&mut self) -> RigidPlacement {
        let angle = self.sample(0.19, 2.39);
        let tilt = self.sample(-0.31, 0.54);
        let (s, c) = angle.sin_cos();
        let (p, q) = tilt.sin_cos();
        let x = Vec3::new(c * q, s * q, -p);
        let y = Vec3::new(-s, c, 0.);
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(
                self.sample(100.37, 9999.31),
                self.sample(-9999.13, -100.39),
                self.sample(41.3, 153.7),
            ),
            x_axis: x,
            y_axis: y,
            normal: x.cross(y),
        })
        .expect("constructed an orthonormal frame")
    }
}

#[derive(Clone, Copy, Debug)]
struct Expected {
    volume: f64,
    area: f64,
    center: Vec3,
    euler: isize,
}

impl Expected {
    fn check_topology(self, b: &BrepBodyV2) -> Result<(), String> {
        validate(b, TOL).map_err(|e| e.to_string())?;
        if !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer && s.faces.len() == b.faces.len()) {
            return Err("not one complete closed outer shell".into());
        }
        let uses = b.coedges.iter().map(|c| (&c.id, c)).collect::<BTreeMap<_, _>>();
        for c in &b.coedges {
            let twin = c.twin.as_ref().and_then(|id| uses.get(id));
            if !twin.is_some_and(|twin| {
                twin.id != c.id
                    && twin.twin.as_ref() == Some(&c.id)
                    && twin.edge == c.edge
                    && twin.orientation != c.orientation
            }) {
                return Err("unpaired or same-sense edge".into());
            }
        }
        // Explicit face attachments are disks minus holes. A natural
        // untrimmed spherical face covers S² without a cellular 0-skeleton.
        let natural_sphere = matches!(b.faces.as_slice(), [f]
            if matches!(f.surface, Surface3D::Sphere { .. }) && f.outer_loop.is_none());
        let euler = if natural_sphere {
            2
        } else {
            b.vertices.len() as isize - b.edges.len() as isize
                + b.faces
                    .iter()
                    .map(|f| 1 - f.inner_loops.len() as isize)
                    .sum::<isize>()
        };
        if euler != self.euler {
            return Err(format!("Euler: {euler} != {}", self.euler));
        }
        Ok(())
    }

    fn check_mass(self, b: &BrepBodyV2, placement: RigidPlacement) -> Result<(), String> {
        let m = measure(b).map_err(|e| format!("closed body measure: {e}"))?;
        let center = placement.world_point(self.center).map_err(|e| e.to_string())?;
        let volume_err = (m.volume - self.volume).abs();
        let area_err = (m.area - self.area).abs();
        let center_err = m.centroid.distance(center);
        if ![volume_err, area_err, center_err].into_iter().all(f64::is_finite)
            || volume_err > 2e-9 * self.volume.abs().max(1.)
            || area_err > 2e-9 * self.area.abs().max(1.)
            || center_err > 2e-8
        {
            return Err(format!(
                "oracle mismatch: expected={self:?}, got={m:?}; errors=({volume_err}, {area_err}, {center_err})"
            ));
        }
        Ok(())
    }
}

fn occt_row(
    case: &str,
    stock: &BrepBodyV2,
    cutter: &BrepBodyV2,
    operation: BooleanOpV2,
    expected: Option<Expected>,
    outcome: &str,
    actual: Option<&BrepBodyV2>,
) {
    if std::env::var_os("TOMO_KERNEL_BLIND_ORACLE_ROWS").is_none() {
        return;
    }
    let expected = expected.map(|e| serde_json::json!({
        "volume": e.volume,
        "area": e.area,
        "centroid": stock.placement.world_point(e.center).unwrap(),
        "euler": e.euler,
    }));
    let actual = actual.map(|b| {
        let m = measure(b).unwrap();
        serde_json::json!({"volume": m.volume, "area": m.area, "centroid": m.centroid})
    });
    println!(
        "kernel_blind_curved_oracle {}",
        serde_json::json!({
            "case": case,
            "operation": operation,
            "cut_bodies": [stock, cutter],
            "expected": expected,
            "status": outcome,
            "actual": actual,
        })
    );
}

#[derive(Default)]
struct Counts {
    solid: usize,
    identity: usize,
    empty: usize,
    refusal: usize,
    panic: usize,
    topology_fail: usize,
    oracle_fail: usize,
}

impl Counts {
    fn run(
        &mut self,
        name: &str,
        stock: &BrepBodyV2,
        cutter: &BrepBodyV2,
        operation: BooleanOpV2,
        expected: Option<Expected>,
    ) {
        let mut session = KernelSessionV2::new("curved-blind").unwrap();
        for b in [stock, cutter] {
            session.execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            }).expect("valid authored operand imports");
        }
        let revision = session.revision();
        let history = session.history_depths();
        // Isolate the real command so a kernel unwind is measured without
        // concealing the remaining deterministic samples.
        let outcome = catch_unwind(AssertUnwindSafe(|| session.execute(KernelCommandV2::Boolean {
            left: stock.id.clone(),
            right: cutter.id.clone(),
            operation,
        })));
        let fail = |kind, error: &str| {
            println!("kernel_blind_failure class=curved case={name} op={operation:?} kind={kind} error={error}");
        };
        match outcome {
            Err(_) => {
                self.panic += 1;
                fail("panic", "Boolean command unwound");
            }
            Ok(Err(e)) => {
                self.refusal += 1;
                fail("refusal", &e.to_string());
                occt_row(name, stock, cutter, operation, expected, "refused", None);
            }
            Ok(Ok(_)) => {
                let bodies = session.entities().filter_map(|(_, e)| e.body()).collect::<Vec<_>>();
                let identity = expected.is_some() && name.starts_with("tangent-");
                let verdict = match (expected, &bodies[..]) {
                    (None, []) if session.revision() == revision + 1 => {
                        self.empty += 1;
                        occt_row(name, stock, cutter, operation, expected, "empty", None);
                        return;
                    }
                    (Some(m), [b, c]) if identity
                        && session.revision() == revision
                        && session.history_depths() == history
                        && session.body(&EntityIdV2::from(&cutter.id)).is_ok_and(|tool| tool == cutter) =>
                    {
                        [*b, *c].into_iter().find(|out| *out == stock).map(|s| (m, s))
                    }
                    (Some(m), [b]) if !identity && session.revision() == revision + 1 => Some((m, *b)),
                    _ => None,
                };
                let Some((m, b)) = verdict else {
                    self.topology_fail += 1;
                    fail("topology", &format!("unexpected Boolean result bodies={} revision {}→{}", bodies.len(), revision, session.revision()));
                    return;
                };
                if let Err(e) = m.check_topology(b) {
                    self.topology_fail += 1;
                    fail("topology", &e);
                } else if let Err(e) = m.check_mass(b, stock.placement) {
                    self.oracle_fail += 1;
                    fail("oracle", &e);
                } else if identity {
                    self.identity += 1;
                    occt_row(name, stock, cutter, operation, expected, "identity", Some(b));
                } else {
                    self.solid += 1;
                    occt_row(name, stock, cutter, operation, expected, "solid", Some(b));
                }
            }
        }
    }

    fn report(self, family: &str) {
        let accepted = self.solid + self.identity + self.empty;
        let valid = accepted + self.refusal + self.panic + self.topology_fail + self.oracle_fail;
        println!(
            "kernel_blind class=curved family={family} valid={valid} accepted={accepted} solid={} identity={} empty={} refusal={} panic={} topology_fail={} oracle_fail={}",
            self.solid, self.identity, self.empty, self.refusal, self.panic, self.topology_fail, self.oracle_fail
        );
        assert_eq!(self.panic, 0, "unexpected unwind in {family}");
        assert_eq!(self.topology_fail, 0, "wrong result topology or transaction in {family}");
        assert_eq!(self.oracle_fail, 0, "wrong successful output in {family}");
    }
}

fn polygon(coords: &[[f64; 2]]) -> Vec<ProfileSegment> {
    coords
        .iter()
        .zip(coords.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect()
}

fn extrude(
    name: &str,
    placement: RigidPlacement,
    frame: Plane,
    outer: Vec<ProfileSegment>,
    displacement: Vec3,
) -> BrepBodyV2 {
    let p = PlanarProfile {
        frame,
        outer,
        holes: vec![],
    };
    let mut b = create_extrude_profile(BodyId(name.into()), &p, displacement, TOL)
        .expect("valid finite profile");
    b.placement = placement;
    validate(&b, TOL).expect("valid Boolean operand");
    b
}

fn slab(
    placement: RigidPlacement,
    cut: f64,
    tilt: f64,
    eccentricity: f64,
    radius: f64,
    height: f64,
) -> BrepBodyV2 {
    let (s, c) = tilt.sin_cos();
    let x_axis = Vec3::new(c, 0., s);
    let y_axis = Vec3::unit_y();
    let d = 4. * radius + eccentricity.abs();
    extrude(
        "curved-slab",
        placement,
        Plane {
            origin: Vec3::new(eccentricity, 0., cut),
            x_axis,
            y_axis,
            normal: x_axis.cross(y_axis),
        },
        polygon(&[[-d, -d], [d, -d], [d, d], [-d, d]]),
        Vec3::new(0., 0., height),
    )
}

#[test]
fn curved_tangent_primitive_against_finite_slab() {
    let mut rng = SplitMix(SEED);
    let mut stats = Counts::default();
    for i in 0..SAMPLES {
        let r = rng.sample(0.3, 1.73);
        let h = rng.sample(1.71, 3.14159);
        let placement = rng.placement();
        let stock_id = || BodyId("curved-stock".into());
        for (kind, stock, cut, volume, area, z) in [
            (
                "cylinder-end",
                create_cylinder(stock_id(), placement, r, h),
                h,
                PI * r * r * h,
                TAU * r * (h + r),
                h / 2.,
            ),
            (
                "cylinder-side",
                create_cylinder(stock_id(), placement, r, h),
                r,
                PI * r * r * h,
                TAU * r * (h + r),
                h / 2.,
            ),
            (
                "cone",
                create_cone(stock_id(), placement, r, h),
                h,
                PI * r * r * h / 3.,
                PI * r * (r + r.hypot(h)),
                h / 4.,
            ),
            (
                "sphere",
                create_sphere(stock_id(), placement, r),
                r,
                4. * PI * r.powi(3) / 3.,
                4. * PI * r * r,
                0.,
            ),
        ] {
            let b = stock.expect("valid primitive stock");
            let tool = if kind == "cylinder-side" {
                let d = 4. * (r + h);
                extrude(
                    "curved-slab",
                    placement,
                    Plane {
                        origin: Vec3::new(r, 0., 0.),
                        x_axis: Vec3::unit_y(),
                        y_axis: Vec3::unit_z(),
                        normal: Vec3::unit_x(),
                    },
                    polygon(&[[-d, -d], [d, -d], [d, d], [-d, d]]),
                    Vec3::new(h, 0., 0.),
                )
            } else {
                slab(placement, cut, 0., 0., r, h)
            };
            let name = format!("tangent-{kind}-{i}");
            stats.run(&name, &b, &tool, BooleanOpV2::Intersection, None);
            stats.run(
                &name,
                &b,
                &tool,
                BooleanOpV2::Difference,
                Some(Expected {
                    volume,
                    area,
                    center: Vec3::new(0., 0., z),
                    euler: 2,
                }),
            );
        }
    }
    assert_eq!((stats.identity, stats.empty), (4 * SAMPLES, 4 * SAMPLES));
    stats.report("tangent-cylinder-cone-sphere");
}

#[test]
fn curved_axial_and_eccentric_oblique_cylinder_clips() {
    for oblique in [false, true] {
        let mut rng = SplitMix(SEED ^ 0x8457);
        let mut counts = Counts::default();
        for i in 0..SAMPLES {
            let r = rng.sample(0.3, 1.7);
            let h = rng.sample(2.71, 4.13);
            let intercept = rng.sample(0.91, 1.77);
            let tilt = if oblique { rng.sample(0.075, 0.31) } else { 0. };
            let eccentricity = if oblique { rng.sample(-0.42, 0.37) } else { 0. };
            let p = rng.placement();
            let b = create_cylinder(BodyId("clip-stock".into()), p, r, h).unwrap();
            let cutter = slab(p, intercept, tilt, eccentricity, r, h + 1.7);
            // H(x) is affine on the circular disk. Integrate 1, x and x²
            // over the disk: A=πr², int(x)=0, int(x²)=πr⁴/4.
            let k = tilt.tan();
            let z = intercept - k * eccentricity;
            assert!(z > r * k.abs() && h - z > r * k.abs());
            let a = PI * r * r;
            let v = a * z;
            let m_x = k * a * r * r / 4.;
            let m_z = a * (z * z + k * k * r * r / 4.) / 2.;
            let cap_area = a * 1_f64.hypot(k);
            let name = format!("cylinder-{}-{i}", if oblique { "oblique" } else { "axial" });
            counts.run(&name, &b, &cutter, BooleanOpV2::Difference, Some(Expected {
                volume: v,
                area: a + cap_area + TAU * r * z,
                center: Vec3::new(m_x / v, 0., m_z / v),
                euler: 2,
            }));
            let u = a * (h - z);
            counts.run(&name, &b, &cutter, BooleanOpV2::Intersection, Some(Expected {
                volume: u,
                area: a + cap_area + TAU * r * (h - z),
                center: Vec3::new(-m_x / u, 0., (a * h * h / 2. - m_z) / u),
                euler: 2,
            }));
        }
        assert_eq!(counts.solid, 2 * SAMPLES);
        counts.report(if oblique { "eccentric-oblique-cylinder" } else { "axial-cylinder" });
    }
}

#[test]
fn curved_through_wall_arch_opening() {
    let mut rng = SplitMix(SEED ^ 0x6e5e);
    let mut stats = Counts::default();
    for i in 0..SAMPLES {
        let r = rng.sample(0.31, 0.78);
        let straight = rng.sample(0.81, 1.71);
        let sill = rng.sample(0.3, 0.77);
        let h = rng.sample(3.541, 4.731);
        let t = rng.sample(0.17, 0.3);
        let w = rng.sample(4.3, 6.7);
        let x = rng.sample(1.11, 3.0);
        let placement = rng.placement();
        let b = extrude(
            "arch-wall",
            placement,
            Plane::xy(),
            polygon(&[[0., 0.], [w, 0.], [w, t], [0., t]]),
            Vec3::new(0., 0., h),
        );
        let a = [x - r, sill];
        let b0 = [x + r, sill];
        let c = [x + r, sill + straight];
        let d = [x - r, sill + straight];
        let tool = extrude(
            "arch-tool",
            placement,
            Plane {
                origin: Vec3::new(0., -1.3, 0.),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_z(),
                normal: -Vec3::unit_y(),
            },
            vec![
                ProfileSegment::Line { start: a, end: b0 },
                ProfileSegment::Line { start: b0, end: c },
                ProfileSegment::Arc {
                    center: [x, sill + straight],
                    radius: r,
                    start_angle: 0.,
                    sweep_angle: PI,
                },
                ProfileSegment::Line { start: d, end: a },
            ],
            Vec3::new(0., t + 2.6, 0.),
        );
        let rect = 2. * r * straight;
        let half = 0.5 * PI * r * r;
        let aperture = rect + half;
        let first = rect * (sill + 0.5 * straight)
            + half * (sill + straight + 4. * r / (3. * PI));
        let solid = w * h * t;
        let removed = aperture * t;
        let v = solid - removed;
        stats.run(&format!("semicircular-arch-{i}"), &b, &tool, BooleanOpV2::Difference, Some(Expected {
            volume: v,
            area: 2. * (w * h + w * t + h * t) - 2. * aperture + t * (2. * r + 2. * straight + PI * r),
            center: Vec3::new((0.5 * w * solid - x * removed) / v, t / 2., (0.5 * h * solid - t * first) / v),
            euler: 0,
        }));
    }
    assert_eq!(stats.solid, SAMPLES);
    stats.report("through-wall-arch");
}

#[test]
fn curved_malformed_closed_shell_is_not_a_valid_blind_sample() {
    let mut rng = SplitMix(SEED);
    let p = rng.placement();
    let mut b = create_cylinder(BodyId("invalid-cylinder".into()), p, 0.3, 1.7).unwrap();
    b.coedges[0].twin = None;
    let mut session = KernelSessionV2::new("curved-blind-malformed").unwrap();
    let archive = serde_json::to_string(&b).unwrap();
    let result = catch_unwind(AssertUnwindSafe(|| {
        session.execute(KernelCommandV2::ImportBrep { archive })
    }));
    assert!(matches!(result, Ok(Err(_))), "{result:?}");
    assert_eq!(session.revision(), 0);
    println!("kernel_blind_invalid class=curved invalid_inputs=1 controlled=1 panic=0");
}

#[test]
fn curved_near_contact_preserves_the_positive_material_slice() {
    let placement = SplitMix(SEED).placement();
    let (r, h) = (0.3, 1.7);
    let source = create_cylinder(BodyId("contact-stock".into()), placement, r, h).unwrap();
    let above = slab(placement, h + 1e-5, 0., 0., r, h);
    let below = slab(placement, h - 1e-5, 0., 0., r, h);
    let mut counts = Counts::default();
    counts.run("tangent-separated-control", &source, &above, BooleanOpV2::Intersection, None);
    counts.run(
        "tangent-separated-control",
        &source,
        &above,
        BooleanOpV2::Difference,
        Some(Expected {
            volume: PI * r * r * h,
            area: TAU * r * (r + h),
            center: Vec3::new(0., 0., h / 2.),
            euler: 2,
        }),
    );
    let bottom = h - 1e-5;
    for (op, lo, hi) in [
        (BooleanOpV2::Intersection, bottom, h),
        (BooleanOpV2::Difference, 0., bottom),
    ] {
        counts.run(
            "near-contact-overlap-control",
            &source,
            &below,
            op,
            Some(Expected {
                volume: PI * r * r * (hi - lo),
                area: TAU * r * (r + hi - lo),
                center: Vec3::new(0., 0., (lo + hi) / 2.),
                euler: 2,
            }),
        );
    }
    assert_eq!((counts.solid, counts.identity, counts.empty), (2, 1, 1));
}

#[test]
fn curved_decimal_seam_cold_history_and_step_keep_exact_anchors() {
    use tomo_nurbs::brep::v2::{step_io::{read_step, write_step, StepSchema}, Curve3D};
    let r = 1.3177560745145231;
    let h = 2.851274571730217;
    let z = 1.118732763471841;
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let b = create_cylinder(BodyId("cold-clip-stock".into()), p, r, h).unwrap();
    let tool = slab(p, z, 0., 0., r, h + 1.7);
    let mut s = KernelSessionV2::new("cold-decimal-cylinder-cut").unwrap();
    for input in [&b, &tool] {
        s.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(input).unwrap(),
        }).unwrap();
    }
    let before = s.export_checkpoint_json().unwrap();
    s.execute(KernelCommandV2::Boolean {
        left: b.id.clone(),
        right: tool.id.clone(),
        operation: BooleanOpV2::Difference,
    }).unwrap();
    let id = EntityIdV2::from(&b.id);
    let out = s.body(&id).unwrap().clone();
    let rect = Expected {
        volume: PI * r * r * z,
        area: TAU * r * (r + z),
        center: Vec3::new(0., 0., z / 2.),
        euler: 2,
    };
    assert!(out.edges.iter().any(|e| matches!(e.curve, Curve3D::Line { start, end }
        if start == Vec3::new(r, 0., 0.) && end == Vec3::new(r, 0., z))
        && e.domain.min == 0. && e.domain.max == 1.));
    rect.check_topology(&out).unwrap();
    rect.check_mass(&out, p).unwrap();
    let archive = s.export_checkpoint_json().unwrap();
    let mut reopened = KernelSessionV2::import_checkpoint_json("returned-cut", &archive).unwrap();
    assert_eq!(reopened.body(&id).unwrap(), &out);
    reopened.execute(KernelCommandV2::Undo {}).unwrap();
    let original = KernelSessionV2::import_checkpoint_json("pre-cut", &before).unwrap();
    assert_eq!(reopened.body(&id).unwrap(), original.body(&id).unwrap());
    assert_eq!(
        reopened.body(&EntityIdV2::from(&tool.id)).unwrap(),
        original.body(&EntityIdV2::from(&tool.id)).unwrap()
    );
    reopened.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(reopened.body(&id).unwrap(), &out);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let recovered = read_step(&write_step(&out, schema).unwrap()).unwrap();
        rect.check_topology(&recovered).unwrap();
        rect.check_mass(&recovered, p).unwrap();
    }
}

#[test]
fn arched_cut_preview_keeps_original_boundary_and_cold_redo() {
    use tomo_nurbs::brep::v2::{
        command::KernelOutputV2,
        primitives::create_box,
        step_io::{read_step, write_step, StepSchema},
        BrepV2Error, Curve3D, TopologyId,
    };
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let (width, depth, height) = (4.3, 0.3, 3.7);
    let stock = create_box(
        BodyId("arched-preview-wall".into()),
        p,
        width,
        depth,
        height,
    )
    .unwrap();
    let (r, x, floor, spring) = (0.37, 1.7, 0.31, 1.41);
    let left = x - r;
    let right = x + r;
    let tool = extrude(
        "arched-preview-tool",
        p,
        Plane {
            origin: Vec3::new(0., -1., 0.),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_z(),
            normal: -Vec3::unit_y(),
        },
        vec![
            ProfileSegment::Line {
                start: [left, floor],
                end: [right, floor],
            },
            ProfileSegment::Line {
                start: [right, floor],
                end: [right, spring],
            },
            ProfileSegment::Arc {
                center: [x, spring],
                radius: r,
                start_angle: 0.,
                sweep_angle: PI,
            },
            ProfileSegment::Line {
                start: [left, spring],
                end: [left, floor],
            },
        ],
        Vec3::new(0., depth + 2., 0.),
    );
    let mut session = KernelSessionV2::new("preview-arched-difference").unwrap();
    for b in [&stock, &tool] {
        session
            .execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            })
            .unwrap();
    }
    let initial = session.export_checkpoint_json().unwrap();
    let edit = KernelCommandV2::Boolean {
        left: stock.id.clone(),
        right: tool.id.clone(),
        operation: BooleanOpV2::Difference,
    };
    let base_revision = session.revision();
    let stage = session
        .execute(KernelCommandV2::Preview {
            owner: "arched-difference".into(),
            base_revision,
            edit: Box::new(edit.clone()),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = stage.output else {
        panic!("real preview lease")
    };
    let id = EntityIdV2::from(&stock.id);
    assert_eq!(change.removed, [EntityIdV2::from(&tool.id)]);
    assert_eq!(change.upserted, [id.clone()]);
    let topology = change.topology;
    let count = |b: &BrepBodyV2| {
        1 + b.shells.len()
            + b.faces.len()
            + b.loops.len()
            + b.coedges.len()
            + b.edges.len()
            + b.vertices.len()
    };
    assert_eq!(topology.preserved.len(), count(&stock));
    assert!(topology
        .preserved
        .iter()
        .all(|p| p.from.body == stock.id && p.from == p.to));
    assert_eq!(topology.deleted.len(), count(&tool));
    assert!(topology.deleted.iter().all(|r| r.body == tool.id));
    assert_eq!(
        topology
            .created
            .iter()
            .filter(|r| matches!(r.entity, TopologyId::Face(_)))
            .count(),
        4
    );
    assert!(topology.split.is_empty() && topology.merged.is_empty());
    let out = session
        .preview_entity(&lease, &id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(session.export_checkpoint_json().unwrap(), initial);
    assert!(stock.vertices.iter().all(|v| out.vertices.contains(v)));
    assert!(stock.edges.iter().all(|e| out.edges.contains(e)));
    assert!(stock.loops.iter().all(|l| out.loops.contains(l)));
    assert!(stock.coedges.iter().all(|c| out.coedges.contains(c)));
    for f in &stock.faces {
        let after = out.faces.iter().find(|after| after.id == f.id).unwrap();
        assert_eq!(
            (
                &after.surface,
                after.domain,
                after.orientation,
                &after.outer_loop
            ),
            (&f.surface, f.domain, f.orientation, &f.outer_loop)
        );
    }
    assert_eq!(
        out.faces
            .iter()
            .filter(|f| f.inner_loops.len() == 1)
            .count(),
        2
    );
    assert_eq!(
        out.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
            .count(),
        2
    );
    let rectangular = 2. * r * (spring - floor);
    let semicircle = 0.5 * PI * r * r;
    let opening = rectangular + semicircle;
    let first_z = rectangular * (floor + spring) / 2. + semicircle * (spring + 4. * r / (3. * PI));
    let stock_v = width * depth * height;
    let removed = opening * depth;
    let expected = Expected {
        volume: stock_v - removed,
        area: 2. * (width * height + width * depth + height * depth) - 2. * opening
            + depth * (2. * r + 2. * (spring - floor) + PI * r),
        center: Vec3::new(
            (width * stock_v / 2. - x * removed) / (stock_v - removed),
            depth / 2.,
            (height * stock_v / 2. - first_z * depth) / (stock_v - removed),
        ),
        euler: 0,
    };
    expected.check_topology(&out).unwrap();
    expected.check_mass(&out, p).unwrap();
    session
        .execute(KernelCommandV2::CommitPreview { lease })
        .unwrap();
    assert_eq!(session.revision(), base_revision + 1);
    assert_eq!(session.body(&id).unwrap(), &out);
    let archive = session.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold-arched-difference", &archive).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &out);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &stock);
    assert_eq!(cold.body(&EntityIdV2::from(&tool.id)).unwrap(), &tool);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &out);

    // User-level downstream Boolean: a strictly distant stock is independent
    // of the arch's curved reveal. No shape conversion or body rewrite.
    let distant = extrude(
        "arch-distant-tool",
        p,
        Plane::xy(),
        polygon(&[[19.3, 0.], [20.4, 0.], [20.4, 0.6], [19.3, 0.6]]),
        Vec3::new(0., 0., 1.7),
    );
    for operation in [
        BooleanOpV2::Difference,
        BooleanOpV2::Union,
        BooleanOpV2::Intersection,
    ] {
        let mut next =
            KernelSessionV2::import_checkpoint_json("arched-downstream", &archive).unwrap();
        next.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&distant).unwrap(),
        })
        .unwrap();
        let revision = next.revision();
        next.execute(KernelCommandV2::Boolean {
            left: stock.id.clone(),
            right: distant.id.clone(),
            operation,
        })
        .unwrap();
        if operation == BooleanOpV2::Intersection {
            assert_eq!(next.entities().count(), 0);
            assert_eq!(next.revision(), revision + 1);
        } else {
            assert_eq!(next.body(&id).unwrap(), &out);
            assert_eq!(next.body(&EntityIdV2::from(&distant.id)).unwrap(), &distant);
            assert_eq!(next.revision(), revision);
        }
    }

    // Keep interchange coverage separate from native B-Rep acceptance.
    // A later lossless STEP implementation can pass without changing this test.
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        match write_step(&out, schema) {
            Ok(step) => assert_eq!(read_step(&step).unwrap(), out),
            Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason.contains("finite arcs require") =>
            {
                println!("arched_sweep_interchange_open schema={schema:?} reason={reason}");
            }
            Err(e) => panic!("unexpected arch STEP error for {schema:?}: {e}"),
        }
    }
}

#[test]
fn oblique_cylinder_native_preview_display_and_cold_history() {
    use std::collections::{BTreeMap, BTreeSet};
    use tomo_nurbs::brep::v2::{
        command::KernelOutputV2,
        step_io::{read_step, write_step, StepSchema},
        tessellate::tessellate,
        Curve3D,
    };
    let r = 1.7;
    let h = 3.14159;
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let stock = create_cylinder(BodyId("oblique-native-stock".into()), p, r, h).unwrap();
    let cutter = slab(p, 1.43, 0.237, -0.31, r, h + 1.7);
    let mut session = KernelSessionV2::new("oblique-native-preview").unwrap();
    for b in [&stock, &cutter] {
        session
            .execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            })
            .unwrap();
    }
    let before = session.export_checkpoint_json().unwrap();
    let revision = session.revision();
    let KernelOutputV2::Preview { lease, .. } = session
        .execute(KernelCommandV2::Preview {
            owner: "oblique-preview".into(),
            base_revision: revision,
            edit: Box::new(KernelCommandV2::Boolean {
                left: stock.id.clone(),
                right: cutter.id.clone(),
                operation: BooleanOpV2::Difference,
            }),
        })
        .unwrap()
        .output
    else {
        panic!("expected true native candidate")
    };
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    let id = EntityIdV2::from(&stock.id);
    let preview = session
        .preview_entity(&lease, &id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(
        preview
            .faces
            .iter()
            .filter(|f| matches!(&f.surface, Surface3D::NurbsSurface { surface }
        if surface.control_points.iter().map(|q| q.weight).eq([1.,1.,1.,1.,2.,2.])))
            .count(),
        4
    );
    assert_eq!(
        preview
            .edges
            .iter()
            .filter(|e| matches!(&e.curve, Curve3D::NurbsCurve { curve }
        if curve.control_points.iter().map(|q| q.weight).eq([1.,1.,2.])))
            .count(),
        8
    );
    // This is a secondary display check, not the authoritative solid
    // check. The four rational walls and both caps must draw all real picks,
    // and their packed boundary chains must meet without cracks.
    let d = tessellate(&preview, 0.011).unwrap();
    assert_eq!(
        d.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
        preview.faces.iter().map(|f| &f.id).collect()
    );
    assert_eq!(
        d.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
        preview.edges.iter().map(|e| &e.id).collect()
    );
    let mut use_count = BTreeMap::new();
    for t in d.mesh.indices.chunks_exact(3) {
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let mut key = [t[i], t[j]].map(|idx| {
                d.mesh.positions[idx as usize].map(|v| if v == 0. { 0 } else { v.to_bits() })
            });
            key.sort_unstable();
            *use_count.entry(key).or_insert(0_u8) += 1;
        }
    }
    assert!(use_count.values().all(|n| *n == 2));
    session
        .execute(KernelCommandV2::CommitPreview { lease })
        .unwrap();
    assert_eq!(session.revision(), revision + 1);
    assert_eq!(session.body(&id).unwrap(), &preview);
    let cp = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-oblique", &cp).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &preview);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &stock);
    assert_eq!(cold.body(&EntityIdV2::from(&cutter.id)).unwrap(), &cutter);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &preview);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let bytes = write_step(&preview, schema).unwrap();
        assert_eq!(read_step(&bytes).unwrap(), preview);
    }

    // A finite tool narrower than the disk introduces additional material
    // supports; it cannot publish the same whole ellipse from the infinite
    // cutting plane. If a future multi-support path solves it, compare the
    // real positive strip intersection rather than pinning a refusal.
    let (sn, cs) = 0.237_f64.sin_cos();
    let half = 0.5_f64;
    let narrow = extrude(
        "oblique-narrow-tool",
        p,
        Plane {
            origin: Vec3::new(-0.31, 0., 1.43),
            x_axis: Vec3::new(cs, 0., sn),
            y_axis: Vec3::unit_y(),
            normal: Vec3::new(-sn, 0., cs),
        },
        polygon(&[[-6., -half], [6., -half], [6., half], [-6., half]]),
        Vec3::new(0., 0., h + 1.7),
    );
    let mut finite = KernelSessionV2::new("finite-oblique-tool").unwrap();
    for b in [&stock, &narrow] {
        finite
            .execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            })
            .unwrap();
    }
    let before = finite.export_checkpoint_json().unwrap();
    match finite.execute(KernelCommandV2::Boolean {
        left: stock.id.clone(),
        right: narrow.id.clone(),
        operation: BooleanOpV2::Intersection,
    }) {
        Ok(_) => {
            let bodies: Vec<_> = finite.entities().filter_map(|(_, e)| e.body()).collect();
            let [body] = bodies[..] else {
                panic!("expected one positive finite intersection")
            };
            validate(body, TOL).unwrap();
            let strip = 2. * (half * (r * r - half * half).sqrt() + r * r * (half / r).asin());
            let volume = strip * (h - (1.43 + 0.31 * sn / cs));
            assert!((measure(body).unwrap().volume - volume).abs() < 1e-8);
        }
        Err(_) => assert_eq!(finite.export_checkpoint_json().unwrap(), before),
    }
}

#[test]
fn oblique_step_preserves_certified_encoded_axes_without_accepting_wrong_frame() {
    use tomo_nurbs::brep::v2::step_io::{read_step, write_step, StepSchema};
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let r = 1.23;
    let h = 3.14159;
    let source = create_cylinder(BodyId("one-ulp-step-stock".into()), p, r, h).unwrap();
    // Original legal off-axis blind seed: a generic extra normalization
    // moves the input coefficients even though this is a valid rigid frame.
    let x = Vec3::new(0.9948955222696975, 0., 0.10091035510643012);
    let y = Vec3::unit_y();
    assert_eq!(x.dot(x), 1_f64.next_down());
    let cutter = extrude(
        "one-ulp-step-tool",
        p,
        Plane {
            origin: Vec3::new(-0.37, 0., 1.47),
            x_axis: x,
            y_axis: y,
            normal: x.cross(y),
        },
        polygon(&[[-6., -6.], [6., -6.], [6., 6.], [-6., 6.]]),
        Vec3::new(0., 0., h + 1.7),
    );
    let mut session = KernelSessionV2::new("oblique-step-encoded-frame").unwrap();
    for b in [&source, &cutter] {
        session
            .execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            })
            .unwrap();
    }
    session
        .execute(KernelCommandV2::Boolean {
            left: source.id.clone(),
            right: cutter.id.clone(),
            operation: BooleanOpV2::Difference,
        })
        .unwrap();
    let result = session.body(&EntityIdV2::from(&source.id)).unwrap();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(result, schema).unwrap();
        assert_eq!(&read_step(&text).unwrap(), result);
        let raw = "DIRECTION('',(0.9948955222696975,0.,0.10091035510643012))";
        let wrong = text.replacen(raw, "DIRECTION('',(0.23,0.31,0.10091035510643012))", 1);
        assert_ne!(wrong, text, "expected actual encoded cap ref-direction");
        assert!(
            read_step(&wrong).is_err(),
            "invalid ratio must not authorize false cap"
        );
    }
}

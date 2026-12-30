//! An optional native UV archive on standard analytic PLANE axes. The
//! STEP geometry remains in normal PLANE, bounded LINE, NURBS and PCURVE
//! entities. A name only carries the original third basis vector and chart
//! extent, which ordinary STEP does not determine at binary precision.
use super::{metric_line_shell::Family, *};

const PREFIX: &str = "TOMO3D chart archive ";
const VERSION: &str = "TOMO3D chart archive v1:";
const Q: [f64; 6] = [0., 0., 0., 1., 1., 1.];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Profile {
    ObliqueRoll,
    MetricBevel,
    MetricLine(Family),
    ThroughArch,
}

impl Profile {
    fn name(self) -> &'static str {
        match self {
            Self::ObliqueRoll => "oblique-roll",
            Self::MetricBevel => "metric-bevel",
            Self::MetricLine(Family::Offset) => "skew-l-offset",
            Self::MetricLine(Family::Sleeve) => "skew-l-sleeve",
            Self::MetricLine(Family::Adjacent) => "adjacent-affine-shell",
            Self::ThroughArch => "through-arch",
        }
    }

    pub(super) fn certify(self, body: &BrepBodyV2) -> R<()> {
        match self {
            Self::ObliqueRoll => {
                super::super::super::fillet::oblique_edge_roll::proof(body, 1e-9)
                    .ok_or_else(|| err("plane archive is not a certified oblique roll"))??;
                Ok(())
            }
            Self::MetricBevel => metric_bevel::certify(body),
            Self::MetricLine(family) => family.certify(body),
            Self::ThroughArch => through_arch(body),
        }
    }
}

pub(super) fn profile(b: &BrepBodyV2) -> Option<Profile> {
    if b.faces.len() == 7 && Profile::ObliqueRoll.certify(b).is_ok() {
        Some(Profile::ObliqueRoll)
    } else if metric_bevel::hint(b) && Profile::MetricBevel.certify(b).is_ok() {
        Some(Profile::MetricBevel)
    } else if arch_candidate(b) && Profile::ThroughArch.certify(b).is_ok() {
        Some(Profile::ThroughArch)
    } else {
        [Family::Offset, Family::Sleeve, Family::Adjacent]
            .into_iter()
            .find(|&family| family.hint(b) && family.certify(b).is_ok())
            .map(Profile::MetricLine)
    }
}

pub(super) fn name(profile: Profile, frame: Plane, domain: SurfaceDomain) -> String {
    let y = frame.y_axis;
    format!(
        "{VERSION}{};{};{};{};{};{};{};{}",
        profile.name(),
        y.x,
        y.y,
        y.z,
        domain.u.min,
        domain.u.max,
        domain.v.min,
        domain.v.max
    )
}

fn parse(name_: &str) -> R<(Profile, Vec3, SurfaceDomain)> {
    let suffix = name_
        .strip_prefix(VERSION)
        .ok_or_else(|| err("unknown analytic chart archive version"))?;
    let mut fields = suffix.split(';');
    let profile = match fields.next() {
        Some("oblique-roll") => Profile::ObliqueRoll,
        Some("metric-bevel") => Profile::MetricBevel,
        Some("skew-l-offset") => Profile::MetricLine(Family::Offset),
        Some("skew-l-sleeve") => Profile::MetricLine(Family::Sleeve),
        Some("adjacent-affine-shell") => Profile::MetricLine(Family::Adjacent),
        Some("through-arch") => Profile::ThroughArch,
        _ => return Err(err("unknown analytic chart archive profile")),
    };
    let mut values = [0.; 7];
    for x in &mut values {
        let v = fields
            .next()
            .ok_or_else(|| err("incomplete authored chart archive"))?;
        let f = v
            .parse::<f64>()
            .map_err(|_| err("non-numeric authored chart archive value"))?;
        check(
            f.is_finite() && f.to_string() == v,
            "non-canonical authored chart archive value",
        )?;
        *x = f;
    }
    check(
        fields.next().is_none(),
        "extra authored chart archive values",
    )?;
    let [x, y, z, u0, u1, v0, v1] = values;
    check(u0 < u1 && v0 < v1, "invalid authored chart archive domain")?;
    Ok((
        profile,
        Vec3::new(x, y, z),
        SurfaceDomain {
            u: ParameterRange { min: u0, max: u1 },
            v: ParameterRange { min: v0, max: v1 },
        },
    ))
}

fn marked(v: &Val) -> Option<&str> {
    let a = v.args("AXIS2_PLACEMENT_3D", 4).ok()?;
    a[0].string().ok().filter(|s| s.starts_with(PREFIX))
}

pub(super) fn present(d: &Data) -> bool {
    d.0.values().any(|v| marked(v).is_some())
}

pub(super) struct Archive {
    pub profile: Profile,
    pub faces: BTreeMap<u64, (Plane, SurfaceDomain)>,
}

pub(super) fn read(d: &Data, faces: &[u64], scale: f64) -> R<Option<Archive>> {
    let axes: BTreeSet<_> =
        d.0.iter()
            .filter_map(|(&id, v)| marked(v).map(|_| id))
            .collect();
    if axes.is_empty() {
        return Ok(None);
    }
    let mut profile = None;
    let mut charts = BTreeMap::new();
    let mut used = BTreeSet::new();
    let mut nonplanar = 0;
    let mut linear_extrusions = 0;
    for &f in faces {
        let a = d.args(f, "ADVANCED_FACE", 4)?;
        let s = a[2].id()?;
        if !d.get(s)?.is("PLANE") {
            let support = d.get(s)?;
            if support.is("SURFACE_OF_LINEAR_EXTRUSION") {
                linear_extrusions += 1;
            } else {
                check(spline_item(support, "B_SPLINE_SURFACE_WITH_KNOTS"), "foreign archive support")?;
            }
            nonplanar += 1;
            continue;
        }
        let axis = d.args(s, "PLANE", 2)?[1].id()?;
        let raw = d.get(axis)?;
        let decl = marked(raw).ok_or_else(|| err("archived plane has no authored chart label"))?;
        check(used.insert(axis), "aliased authored chart axis")?;
        let (format, y_axis, mut domain) = parse(decl)?;
        check(
            profile.replace(format).is_none_or(|mode| mode == format),
            "mixed chart archive profiles",
        )?;
        let v = raw.args("AXIS2_PLACEMENT_3D", 4)?;
        let origin = d.triple(v[1].id()?, "CARTESIAN_POINT")? * scale;
        let normal = d.triple(v[2].id()?, "DIRECTION")?;
        let x_axis = d.triple(v[3].id()?, "DIRECTION")?;
        let frame = RigidPlacement::try_from(Plane {
            origin,
            x_axis,
            y_axis,
            normal,
        })?
        .frame();
        domain.u.min *= scale;
        domain.u.max *= scale;
        domain.v.min *= scale;
        domain.v.max *= scale;
        check(
            charts.insert(f, (frame, domain)).is_none(),
            "duplicate charted face",
        )?;
    }
    check(used == axes, "unowned authored chart axis")?;
    let profile = profile.ok_or_else(|| err("archive has no owned plane chart"))?;
    match profile {
        Profile::ObliqueRoll => check(
            charts.len() == 6 && nonplanar == 1 && linear_extrusions == 0,
            "unexpected explicit roll supports",
        )?,
        Profile::MetricBevel => check(nonplanar == 0, "nonplanar metric bevel archive")?,
        Profile::MetricLine(_) => check(nonplanar == 0, "nonplanar metric line shell archive")?,
        Profile::ThroughArch => check(
            !charts.is_empty() && nonplanar > 0 && nonplanar == linear_extrusions,
            "through-arch archive requires planar faces and owned circular extrusions",
        )?,
    }
    Ok(Some(Archive {
        profile,
        faces: charts,
    }))
}

fn arch_candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        && b.faces.iter().filter(|f| !f.inner_loops.is_empty()).count() == 2
        && b.faces.iter().any(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
}

/// A translated line/semicircle section with one or more arched voids. Axis
/// labels preserve native plane chart numbers only. Actual cap ownership,
/// side pairing and nonintersection are proved from the kernel boundary.
fn through_arch(b: &BrepBodyV2) -> R<()> {
    check(arch_candidate(b), "expected closed wall with two perforated caps")?;
    validate::validate(b, 1e-9)?;
    let mut sweeps = 0;
    let mut caps = Vec::with_capacity(2);
    for (i, face) in b.faces.iter().enumerate() {
        match &face.surface {
            Surface3D::Plane { .. } if face.inner_loops.is_empty() => {}
            Surface3D::Plane { .. } => caps.push(i),
            Surface3D::ExtrudedSurface {
                profile: Curve3D::Arc { angles, .. },
                ..
            } if face.inner_loops.is_empty() && face.domain.u == *angles && face.domain.v == UNIT
                && angles.max - angles.min == std::f64::consts::PI =>
            {
                sweeps += 1;
            }
            _ => return Err(err("unexpected through-arch face support")),
        }
    }
    let [base, top] = caps.as_slice() else {
        return Err(err("through-arch caps must be planar"));
    };
    check(
        sweeps > 0
            && [*base, *top].iter().all(|&i| sweeps == b.faces[i].inner_loops.len())
            && validate::translated_edit_caps(b, *base, 1e-9)?.is_some_and(|(other, _)| other == *top),
        "through-arch aperture sides require one common section translation",
    )?;
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    for i in [*base, *top] {
        for inner in &b.faces[i].inner_loops {
            let ring = loops.get(inner).ok_or_else(|| err("missing through-arch aperture ring"))?;
            let mut arcs = 0;
            for id in &ring.coedges {
                let c = coedges.get(id).ok_or_else(|| err("missing through-arch aperture use"))?;
                let e = edges.get(&c.edge).ok_or_else(|| err("missing through-arch aperture master"))?;
                match (&c.pcurve, &e.curve) {
                    (PCurve2D::Line { domain, .. }, Curve3D::Line { .. }) if *domain == UNIT => {}
                    (PCurve2D::Arc { .. }, Curve3D::Arc { .. }) => arcs += 1,
                    _ => return Err(err("invalid through-arch aperture segment")),
                }
            }
            check(ring.coedges.len() == 4 && arcs == 1, "aperture requires three lines and one true arc")?;
        }
    }
    Ok(())
}

pub(super) fn roll_support(s: &crate::NurbsSurface) -> bool {
    (s.degree_u, s.num_u, s.degree_v, s.num_v) == (2, 3, 1, 2)
        && s.knots_u == Q
        && s.knots_v == [0., 0., 1., 1.]
        && matches!(s.control_points.as_slice(), [a,b,c,d,e,f]
            if a.weight == 1. && b.weight == 1. && e.weight == 1. && f.weight == 1.
                && c.weight == d.weight && c.weight > 0. && c.weight < 1.)
}

pub(super) fn roll_trim(p: &PCurve2D) -> bool {
    matches!(p, PCurve2D::NurbsCurve { degree:2, knots, control_points, domain }
        if *domain == UNIT && knots.as_slice() == Q && matches!(control_points.as_slice(), [a,b,c]
             if a.weight == 1. && c.weight == 1. && b.weight > 0. && b.weight < 1.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        boolean::ops::BooleanOpV2,
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2, KernelStepSchemaV2},
        measure::measure,
        primitives::create_box,
        session::KernelSessionV2,
        step_io::{read_step, write_step},
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    };

    fn aperture(x: f64, r: f64, sill: f64, jamb: f64) -> Vec<ProfileSegment> {
        let (lo, hi, spring) = (x - r, x + r, sill + jamb);
        vec![
            ProfileSegment::Line { start: [lo, sill], end: [hi, sill] },
            ProfileSegment::Line { start: [hi, sill], end: [hi, spring] },
            ProfileSegment::Arc {
                center: [x, spring], radius: r, start_angle: 0., sweep_angle: std::f64::consts::PI,
            },
            ProfileSegment::Line { start: [lo, spring], end: [lo, sill] },
        ]
    }

    #[test]
    fn through_arch_step_keeps_analytic_aperture_and_cold_native_records() {
        const PI: f64 = std::f64::consts::PI;
        for (t, placement) in [
            (0.25, Plane::xy()),
            (0.23, Plane {
                origin: Vec3::new(731.23, -209.94, 47.),
                x_axis: Vec3::new(0.6, 0.8, 0.),
                y_axis: Vec3::new(-0.8, 0.6, 0.),
                normal: Vec3::unit_z(),
            }),
        ] {
            let placement = RigidPlacement::try_from(placement).unwrap();
            let (w, h, x, r, sill, jamb) = (5., 4., 1.7, 0.47, 0.35, 1.21);
            let y = sill + jamb;
            let stock = create_box(BodyId("wall".into()), placement, w, t, h).unwrap();
            let mut tool = create_extrude_profile(
                BodyId("arched-cutter".into()),
                &PlanarProfile {
                    frame: Plane {
                        origin: Vec3::new(0., -1., 0.),
                        x_axis: Vec3::unit_x(),
                        y_axis: Vec3::unit_z(),
                        normal: -Vec3::unit_y(),
                    },
                    outer: aperture(x, r, sill, jamb),
                    holes: vec![],
                },
                Vec3::new(0., t + 2., 0.),
                1e-9,
            ).unwrap();
            tool.placement = placement;
            let mut live = KernelSessionV2::new("arch-wall").unwrap();
            for b in [&stock, &tool] {
                live.execute(KernelCommandV2::ImportBrep {
                    archive: serde_json::to_string(b).unwrap(),
                }).unwrap();
            }
            live.execute(KernelCommandV2::Boolean {
                left: stock.id,
                right: tool.id,
                operation: BooleanOpV2::Difference,
            }).unwrap();
            let bodies = live.entities().filter_map(|(_, e)| e.body()).collect::<Vec<_>>();
            let [arch] = bodies.as_slice() else { panic!("expected one cut wall"); };
            let b = (*arch).clone();
            let entity = EntityIdV2::from(&b.id);
            assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (16, 24, 10));
            assert_eq!(b.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>(), 2);
            let m = measure(&b).unwrap();
            let rect = 2. * r * jamb;
            let half = PI * r * r / 2.;
            let v = (w * h - rect - half) * t;
            let area = 2. * (w * h + (w + h) * t - rect - half)
                + t * (2. * (r + jamb) + PI * r);
            let moment = rect * (sill + jamb / 2.) + half * (y + 4. * r / (3. * PI));
            let center = placement.world_point(Vec3::new(
                t * (w * w * h / 2. - (rect + half) * x) / v,
                t / 2.,
                t * (w * h * h / 2. - moment) / v,
            )).unwrap();
            assert!((m.volume - v).abs() < 1e-12 && (m.area - area).abs() < 1e-12);
            assert!(m.centroid.distance(center) < 1e-12);
            let live_before = live.export_checkpoint_json().unwrap();
            for (schema, wire) in [
                (KernelStepSchemaV2::Ap214, StepSchema::Ap214),
                (KernelStepSchemaV2::Ap242, StepSchema::Ap242),
            ] {
                let KernelOutputV2::Step { text } = live.execute(KernelCommandV2::ExportStep {
                    entity: entity.clone(), schema,
                }).unwrap().output else { panic!("expected actual STEP"); };
                assert_eq!(text.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 1);
                assert_eq!(text.matches("=FACE_BOUND(").count(), 2);
                assert_eq!(text.matches("=PCURVE(").count(), 48);
                assert!(!text.contains("TRIANGULATED_FACE_SET"));

                let mut opened = KernelSessionV2::new("imported-arch").unwrap();
                opened.execute(KernelCommandV2::ImportStep { text: text.clone() }).unwrap();
                let cold = KernelSessionV2::import_checkpoint_json(
                    "cold-arch", &opened.export_checkpoint_json().unwrap(),
                ).unwrap();
                let restored = cold.body(&entity).unwrap();
                assert_eq!(restored, &b);
                assert_eq!(measure(restored).unwrap(), m);
                assert_eq!(write_step(restored, wire).unwrap(), text);

                // The archive cannot authorize a forged sweep vector.
                let mut data = super::super::super::syntax::parse(&text).unwrap();
                let support = data.unique("SURFACE_OF_LINEAR_EXTRUSION").unwrap();
                let vector = data.args(support, "SURFACE_OF_LINEAR_EXTRUSION", 3).unwrap()[2]
                    .id().unwrap();
                let Val::Call(_, fields) = data.0.get_mut(&vector).unwrap() else {
                    panic!("expected a real STEP VECTOR");
                };
                fields[2] = Val::Atom(real(t * 0.5));
                assert!(super::super::super::reader::read_step_data(data).is_err());
            }
            assert_eq!(live.export_checkpoint_json().unwrap(), live_before);
        }
    }

    #[test]
    fn through_arch_step_keeps_both_apertures_in_one_owned_wall() {
        let (w, h, t) = (6., 3.5, 0.25);
        let stock = [[0., 0.], [w, 0.], [w, h], [0., h]];
        let arches = [(1.5, 0.5, 0.375, 1.125), (4.25, 0.625, 0.25, 1.5)];
        let body = create_extrude_profile(BodyId("two-arch-wall".into()), &PlanarProfile {
            frame: Plane::xy(),
            outer: stock.iter().zip(stock.iter().cycle().skip(1))
                .map(|(&start, &end)| ProfileSegment::Line { start, end }).collect(),
            holes: arches.into_iter().map(|(x, r, sill, jamb)| aperture(x, r, sill, jamb)).collect(),
        }, Vec3::new(0., 0., t), 1e-9).unwrap();
        let expected = t * (w * h - arches.iter().map(|&(_, r, _, jamb)|
            2. * r * jamb + std::f64::consts::PI * r * r / 2.).sum::<f64>());
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(&body, schema).unwrap();
            let cold = read_step(&text).unwrap();
            assert_eq!(cold, body);
            assert_eq!(text.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 2);
            assert_eq!(text.matches("=FACE_BOUND(").count(), 4);
            assert!((measure(&cold).unwrap().volume - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn slanted_roll_step_preserves_actual_conics_and_rejects_forged_plane_archive() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/failures/kernel/fillet-slanted-extrusion-elliptic-caps.json"
        )))
        .unwrap();
        let cmds: Vec<KernelCommandV2> =
            serde_json::from_value(fixture["commands"].clone()).unwrap();
        let mut s = KernelSessionV2::new("slant-step-archive").unwrap();
        for c in cmds {
            s.execute(c).unwrap();
        }
        let b = s.body(&EntityIdV2("member".into())).unwrap();
        let cap = b.faces.iter().find(|f| f.id.0 == "base").unwrap();
        let Surface3D::Plane { frame } = cap.surface else {
            panic!("expected source cap plane");
        };
        let good = label(&name(Profile::ObliqueRoll, frame, cap.domain)).unwrap();
        let mut false_extent = cap.domain;
        false_extent.u.min = false_extent.u.min + 0.4;
        let bad = label(&name(Profile::ObliqueRoll, frame, false_extent)).unwrap();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let raw = write_step(b, schema).unwrap();
            assert_eq!(raw.matches(VERSION).count(), 6);
            assert!(raw.contains("RATIONAL_B_SPLINE_SURFACE"));
            assert_eq!(raw.matches("=PCURVE(").count(), 30);
            let reopened = read_step(&raw).unwrap();
            assert_eq!(&reopened, b);
            assert_eq!(write_step(&reopened, schema).unwrap(), raw);
            assert!(raw.contains(&good));
            assert!(read_step(&raw.replacen(&good, &bad, 1)).is_err());
            assert!(read_step(&raw.replacen(&good, "''", 1)).is_err());

            // A legacy label is valid persistent data, but its lightweight
            // native dispatch must never authorize an unrelated wrong UV.
            let mut source = super::super::super::syntax::parse(&raw).unwrap();
            let shell = source.unique("CLOSED_SHELL").unwrap();
            let Val::Call(_, fields) = source.0.get_mut(&shell).unwrap() else {
                panic!("expected the actual closed shell");
            };
            let legacy = crate::brep::v2::extra_surface_ops::EXTRA_SRF_SOLID_SHELL;
            fields[0] = Val::Str(legacy.into());
            let mut named = b.clone();
            named.shells[0].id = ShellId(legacy.into());
            assert_eq!(
                super::super::super::reader::read_step_data(Data(source.0.clone())).unwrap(),
                named
            );

            let plane = source
                .0
                .values()
                .find_map(|row| {
                    let face = row.args("ADVANCED_FACE", 4).ok()?;
                    (face[0].string().ok()? == "side:0:1").then(|| face[2].id().unwrap())
                })
                .expect("untouched planar side");
            let point = source
                .0
                .values()
                .find_map(|row| {
                    let pc = row.args("PCURVE", 3).ok()?;
                    if pc[1].id().ok()? != plane {
                        return None;
                    }
                    let item = parametric_item(&source, pc[2].id().ok()?).ok()?;
                    let uv = source.args(item, "B_SPLINE_CURVE_WITH_KNOTS", 9).ok()?;
                    uv[2].refs().ok()?.first().copied()
                })
                .expect("actual planar side pcurve endpoint");
            let Val::Call(_, point) = source.0.get_mut(&point).unwrap() else {
                panic!("missing UV point");
            };
            let Val::List(uv) = &mut point[1] else {
                panic!("missing UV coordinates");
            };
            uv[0] = Val::Atom(real(uv[0].real().unwrap() + 0.001));
            assert!(super::super::super::reader::read_step_data(source).is_err());
        }
    }
}

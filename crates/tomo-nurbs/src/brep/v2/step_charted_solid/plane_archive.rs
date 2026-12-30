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
}

impl Profile {
    fn name(self) -> &'static str {
        match self {
            Self::ObliqueRoll => "oblique-roll",
            Self::MetricBevel => "metric-bevel",
            Self::MetricLine(Family::Offset) => "skew-l-offset",
            Self::MetricLine(Family::Sleeve) => "skew-l-sleeve",
            Self::MetricLine(Family::Adjacent) => "adjacent-affine-shell",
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
        }
    }
}

pub(super) fn profile(b: &BrepBodyV2) -> Option<Profile> {
    if b.faces.len() == 7 && Profile::ObliqueRoll.certify(b).is_ok() {
        Some(Profile::ObliqueRoll)
    } else if metric_bevel::hint(b) && Profile::MetricBevel.certify(b).is_ok() {
        Some(Profile::MetricBevel)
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
    for &f in faces {
        let a = d.args(f, "ADVANCED_FACE", 4)?;
        let s = a[2].id()?;
        if !d.get(s)?.is("PLANE") {
            check(
                spline_item(d.get(s)?, "B_SPLINE_SURFACE_WITH_KNOTS"),
                "foreign archive support",
            )?;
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
            charts.len() == 6 && nonplanar == 1,
            "unexpected explicit roll supports",
        )?,
        Profile::MetricBevel => check(nonplanar == 0, "nonplanar metric bevel archive")?,
        Profile::MetricLine(_) => check(nonplanar == 0, "nonplanar metric line shell archive")?,
    }
    Ok(Some(Archive {
        profile,
        faces: charts,
    }))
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
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
        step_io::{read_step, write_step},
    };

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

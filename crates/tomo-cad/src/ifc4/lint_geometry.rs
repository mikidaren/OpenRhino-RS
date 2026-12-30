//! Independently check source Body geometry. A shape outside our native
//! proof profile is unverified, not falsely called malformed IFC.
use super::{
    import_geometry::decode_body_local_source_with_angle,
    lint::{LintIssue, Severity},
    read_spf::{SpfDocument, SpfValue as V},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{measure, BodyId};

#[derive(Debug, Serialize)]
pub struct LintGeometry {
    pub volume_m3: f64,
    pub bbox_m: [[f64; 3]; 2],
    /// The represented Body is measured before separately authored openings
    /// are subtracted. This is never advertised as the host's net quantity.
    pub volume_basis: &'static str,
    pub bbox_basis: &'static str,
    /// Present for a strictly admitted factorized logical product; counts
    /// every actual native occurrence (not unique shared definitions).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_part_count: Option<usize>,
}
fn issue(
    issues: &mut Vec<LintIssue>,
    severity: Severity,
    code: &str,
    row: usize,
    message: impl Into<String>,
) {
    issues.push(LintIssue {
        severity,
        code: code.into(),
        row: Some(row),
        message: message.into(),
    });
}
fn rf(v: &V) -> Option<usize> {
    if let V::Ref(n) = v {
        Some(*n)
    } else {
        None
    }
}
fn list(v: &V) -> Option<&[V]> {
    if let V::List(a) = v {
        Some(a)
    } else {
        None
    }
}
fn num(v: &V) -> Option<f64> {
    let x = match v {
        V::Real(x) => *x,
        V::Integer(x) => *x as f64,
        _ => return None,
    };
    x.is_finite().then_some(if x == 0. { 0. } else { x })
}
fn str_is(v: &V, text: &str) -> bool {
    matches!(v,V::String(s) if s==text)
}
fn enum_is(v: &V, text: &str) -> bool {
    matches!(v,V::Enum(s) if s.trim_matches('.')==text)
}
fn vec_array(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

type Key = [u64; 3];
fn point(d: &SpfDocument, v: &V) -> Option<(Key, Vec3)> {
    let r = d.rows.get(&rf(v)?)?;
    if r.keyword != "IFCCARTESIANPOINT" || r.args.len() != 1 {
        return None;
    }
    let [x, y, z] = list(&r.args[0])? else {
        return None;
    };
    let xyz = [num(x)?, num(y)?, num(z)?];
    Some((xyz.map(f64::to_bits), Vec3::new(xyz[0], xyz[1], xyz[2])))
}
enum ShellEvidence {
    Closed,
    Open,
    Zero,
    Invalid,
    Unverified,
}

/// Verify directed edge incidence independently of native import. IFC permits
/// equal Cartesian coordinates with distinct point references: compare exact
/// geometric endpoints, not the SPF row numbers.
fn faceted_shell(d: &SpfDocument, item: usize, length_factor: Option<f64>) -> ShellEvidence {
    fn inspect(d: &SpfDocument, item: usize, length_factor: Option<f64>) -> Option<ShellEvidence> {
        let root = d.rows.get(&item)?;
        let shell = d.rows.get(&rf(root.args.first()?)?)?;
        if shell.keyword == "IFCOPENSHELL" {
            return Some(ShellEvidence::Open);
        }
        if shell.keyword != "IFCCLOSEDSHELL" {
            return None;
        }
        let faces = list(shell.args.first()?)?;
        if faces.len() < 4 {
            return Some(ShellEvidence::Open);
        }
        let mut edges = BTreeMap::<(Key, Key), (usize, usize)>::new();
        let mut origin = None;
        let mut volume6 = 0.;
        for face in faces {
            let face = d.rows.get(&rf(face)?)?;
            if face.keyword != "IFCFACE" {
                return None;
            }
            let bounds = list(face.args.first()?)?;
            if bounds.is_empty() {
                return Some(ShellEvidence::Invalid);
            }
            for bound in bounds {
                let bound = d.rows.get(&rf(bound)?)?;
                if !matches!(bound.keyword.as_str(), "IFCFACEOUTERBOUND" | "IFCFACEBOUND")
                    || bound.args.len() != 2
                {
                    return None;
                }
                let poly = d.rows.get(&rf(&bound.args[0])?)?;
                if poly.keyword != "IFCPOLYLOOP" {
                    return None;
                }
                let mut pts = list(poly.args.first()?)?
                    .iter()
                    .map(|p| point(d, p))
                    .collect::<Option<Vec<_>>>()?;
                if pts.len() < 3 {
                    return Some(ShellEvidence::Invalid);
                }
                if enum_is(&bound.args[1], "F") {
                    pts.reverse();
                } else if !enum_is(&bound.args[1], "T") {
                    return None;
                }
                let o = *origin.get_or_insert(pts[0].1);
                for ((a, _), (b, _)) in pts.iter().zip(pts.iter().cycle().skip(1)) {
                    if a == b {
                        return Some(ShellEvidence::Invalid);
                    }
                    let (key, forward) = if a < b {
                        ((*a, *b), true)
                    } else {
                        ((*b, *a), false)
                    };
                    let counts = edges.entry(key).or_default();
                    if forward {
                        counts.0 += 1;
                    } else {
                        counts.1 += 1;
                    }
                }
                let a = pts[0].1 - o;
                for k in 1..pts.len() - 1 {
                    volume6 += a.dot((pts[k].1 - o).cross(pts[k + 1].1 - o));
                }
            }
        }
        if !volume6.is_finite() {
            return Some(ShellEvidence::Unverified);
        }
        // A missing physical side leaves at least one edge with a single
        // use. Multiple coincident uses are nonmanifold, not a closed Body.
        if edges.values().any(|&v| v != (1, 1)) {
            // For a pair of extremely near but not literally equal source
            // vertices a known engineering-tolerance interpretation may
            // be valid. Retain uncertainty if exact endpoint adjacency is
            // ambiguous, while definite missing faces remain invalid.
            let mut single = Vec::new();
            for (&(a, b), &(f, r)) in &edges {
                if f + r == 1 {
                    single.push((a, b));
                } else if (f, r) != (1, 1) {
                    return Some(ShellEvidence::Open);
                }
            }
            let xyz = |k: Key| {
                Vec3::new(
                    f64::from_bits(k[0]),
                    f64::from_bits(k[1]),
                    f64::from_bits(k[2]),
                )
            };
            // Keep bounded work for dense external faceted geometry. A
            // native proof can still establish it through the decoder.
            if single.len() > 4096 {
                return Some(ShellEvidence::Unverified);
            }
            let Some(factor) = length_factor.filter(|f| f.is_finite() && *f > 0.) else {
                return Some(ShellEvidence::Unverified);
            };
            let near = |a: Key, b: Key| (xyz(a) - xyz(b)).length() * factor <= 1e-6;
            for (i, &(a, b)) in single.iter().enumerate() {
                if !single.iter().enumerate().any(|(j, &(c, e))| {
                    i != j && ((near(a, c) && near(b, e)) || (near(a, e) && near(b, c)))
                }) {
                    return Some(ShellEvidence::Open);
                }
            }
            return Some(ShellEvidence::Unverified);
        }
        if volume6 == 0. {
            return Some(ShellEvidence::Zero);
        }
        if volume6 < 0. {
            return Some(ShellEvidence::Invalid);
        }
        Some(ShellEvidence::Closed)
    }
    inspect(d, item, length_factor).unwrap_or(ShellEvidence::Unverified)
}

/// For known swept solids, prove true invalid dimensions or zero extrusion
/// before trying native admission. Other profiles remain unknown rather
/// than being rejected just because no native conversion exists.
fn invalid_sweep(d: &SpfDocument, item: usize) -> bool {
    let Some(r) = d.rows.get(&item) else {
        return true;
    };
    if r.args.len() != 4 {
        return true;
    }
    if num(&r.args[3]).is_none_or(|n| n <= 0.) {
        return true;
    }
    if let Some(dir) = rf(&r.args[2]).and_then(|n| d.rows.get(&n)) {
        if dir.keyword != "IFCDIRECTION" {
            return true;
        }
        if let Some([x, y, z]) = dir.args.first().and_then(list) {
            if num(x).is_none() || num(y).is_none() || num(z).is_none_or(|z| z == 0.) {
                return true;
            }
        } else {
            return true;
        }
    } else {
        return true;
    }
    let Some(p) = rf(&r.args[0]).and_then(|n| d.rows.get(&n)) else {
        return true;
    };
    match p.keyword.as_str() {
        "IFCRECTANGLEPROFILEDEF" => {
            p.args.len() != 5 || p.args[3..5].iter().any(|v| num(v).is_none_or(|n| n <= 0.))
        }
        "IFCCIRCLEPROFILEDEF" => p.args.len() != 4 || num(&p.args[3]).is_none_or(|n| n <= 0.),
        _ => false,
    }
}

/// Called only for material-bearing products or opening cutters. The root
/// audits genuinely bodyless decomposition parents through their members.
/// Inspect nested actual mapped material items as well as direct source
/// geometry. Shared leaf references across distinct occurrence paths remain
/// valid; cycles/duplicates in a single representation cannot certify a body.
fn invalid_material_item(
    d: &SpfDocument,
    i: usize,
    item: &super::read_spf::SpfRow,
    length_factor: Option<f64>,
    stack: &mut BTreeSet<usize>,
    checked: &mut BTreeSet<usize>,
    depth: usize,
) -> Option<&'static str> {
    match item.keyword.as_str() {
        "IFCFACETEDBREP" => match faceted_shell(d, i, length_factor) {
            ShellEvidence::Open => Some("non_closed_body"),
            ShellEvidence::Zero => Some("zero_volume_body"),
            ShellEvidence::Invalid => Some("invalid_body_orientation"),
            _ => None,
        },
        "IFCEXTRUDEDAREASOLID" if invalid_sweep(d, i) => Some("invalid_swept_body"),
        "IFCCSGSOLID"
            if item
                .args
                .first()
                .and_then(rf)
                .and_then(|n| d.rows.get(&n))
                .is_some_and(|primitive| {
                    primitive.keyword == "IFCSPHERE"
                        && primitive.args.get(1).and_then(num).is_none_or(|r| r <= 0.)
                        || primitive.keyword == "IFCBLOCK"
                            && (primitive.args.len() != 4
                                || primitive.args[1..]
                                    .iter()
                                    .any(|v| num(v).is_none_or(|n| n <= 0.)))
                }) =>
        {
            Some("zero_volume_body")
        }
        "IFCOPENSHELL" | "IFCPOLYLINE" | "IFCCARTESIANPOINT" | "IFCBOUNDINGBOX" => {
            Some("body_not_solid")
        }
        "IFCMAPPEDITEM" => {
            let result = (|| {
                let map = d.rows.get(&rf(item.args.first()?)?)?;
                if map.keyword != "IFCREPRESENTATIONMAP" || map.args.len() != 2 {
                    return Some("invalid_representation");
                }
                let shape_id = rf(&map.args[1])?;
                let shape = d.rows.get(&shape_id)?;
                if shape.keyword != "IFCSHAPEREPRESENTATION" || shape.args.len() != 4 {
                    return Some("invalid_representation");
                }
                let Some(items) = list(&shape.args[3]) else {
                    return Some("invalid_representation");
                };
                if items.is_empty() {
                    return Some("missing_body");
                }
                if depth >= 32 {
                    return None;
                }
                if !stack.insert(shape_id) {
                    return Some("invalid_representation");
                }
                if !checked.insert(shape_id) {
                    stack.remove(&shape_id);
                    return None;
                }
                let mut seen = BTreeSet::new();
                let mut issue = None;
                for child in items {
                    let Some(id) = rf(child) else {
                        issue = Some("invalid_representation");
                        break;
                    };
                    if !seen.insert(id) {
                        issue = Some("invalid_representation");
                        break;
                    }
                    let Some(row) = d.rows.get(&id) else {
                        issue = Some("invalid_representation");
                        break;
                    };
                    if let Some(code) =
                        invalid_material_item(d, id, row, length_factor, stack, checked, depth + 1)
                    {
                        issue = Some(code);
                        break;
                    }
                }
                stack.remove(&shape_id);
                issue
            })();
            result
        }
        _ => None,
    }
}

pub(super) fn check_geometry(
    d: &SpfDocument,
    product: usize,
    length_factor: Option<f64>,
    frame: Option<Plane>,
    contexts: &BTreeSet<usize>,
    angle_factor: Option<f64>,
    issues: &mut Vec<LintIssue>,
) -> Option<LintGeometry> {
    let p = d.rows.get(&product)?;
    let Some(rep) = p.args.get(6).and_then(rf) else {
        issue(
            issues,
            Severity::Invalid,
            "missing_body",
            product,
            "product has no Body representation",
        );
        return None;
    };
    let Some(shape) = d.rows.get(&rep) else {
        return None;
    };
    if shape.keyword != "IFCPRODUCTDEFINITIONSHAPE" || shape.args.len() != 3 {
        issue(
            issues,
            Severity::Invalid,
            "invalid_representation",
            product,
            "product reference does not identify a valid IfcProductDefinitionShape",
        );
        return None;
    }
    let Some(shapes) = shape.args.get(2).and_then(list) else {
        issue(
            issues,
            Severity::Invalid,
            "invalid_representation",
            product,
            "product representation has no valid shape list",
        );
        return None;
    };
    let mut body_count = 0;
    let mut invalid = false;
    for r in shapes {
        let Some((shape_id, r)) = rf(r).and_then(|n| d.rows.get(&n).map(|r| (n, r))) else {
            invalid = true;
            issue(
                issues,
                Severity::Invalid,
                "invalid_representation",
                product,
                "shape reference is missing",
            );
            continue;
        };
        if r.args.get(1).is_none_or(|v| !str_is(v, "Body")) {
            continue;
        }
        body_count += 1;
        if r.keyword != "IFCSHAPEREPRESENTATION" || r.args.len() != 4 {
            invalid = true;
            issue(
                issues,
                Severity::Invalid,
                "invalid_representation",
                product,
                format!("Body shape #{shape_id} has invalid arity or kind"),
            );
            continue;
        }
        if matches!(&r.args[2],V::String(s) if matches!(s.as_str(),"Curve2D"|"Curve3D"|"GeometricSet"|"GeometricCurveSet"|"BoundingBox"))
        {
            invalid = true;
            issue(
                issues,
                Severity::Invalid,
                "body_not_solid",
                product,
                format!("Body shape #{shape_id} consists of non-material geometry"),
            );
            continue;
        }
        let Some(items) = list(&r.args[3]) else {
            invalid = true;
            issue(
                issues,
                Severity::Invalid,
                "invalid_representation",
                product,
                "Body has no valid item list",
            );
            continue;
        };
        if items.is_empty() {
            invalid = true;
            issue(
                issues,
                Severity::Invalid,
                "missing_body",
                product,
                "Body item list is empty",
            );
        }
        let mut seen_items = BTreeSet::new();
        let mut checked_mapped_shapes = BTreeSet::new();
        for item in items {
            let Some((i, item)) = rf(item).and_then(|n| d.rows.get(&n).map(|r| (n, r))) else {
                invalid = true;
                issue(
                    issues,
                    Severity::Invalid,
                    "invalid_representation",
                    product,
                    "Body item reference missing",
                );
                continue;
            };
            if !seen_items.insert(i) {
                invalid = true;
                issue(
                    issues,
                    Severity::Invalid,
                    "invalid_representation",
                    product,
                    format!("Body repeats source material item #{i}"),
                );
                continue;
            }
            let code = invalid_material_item(
                d,
                i,
                item,
                length_factor,
                &mut BTreeSet::from([shape_id]),
                &mut checked_mapped_shapes,
                0,
            );
            if let Some(code) = code {
                invalid = true;
                issue(
                    issues,
                    Severity::Invalid,
                    code,
                    product,
                    format!(
                        "Body item #{i} ({}) is not a valid closed positive-volume material solid",
                        item.keyword
                    ),
                );
            }
        }
    }
    if body_count == 0 {
        issue(
            issues,
            Severity::Invalid,
            "missing_body",
            product,
            "Axis/reference geometry is not a material Body",
        );
        return None;
    }
    if invalid {
        return None;
    }
    let (Some(factor), Some(frame)) = (length_factor, frame) else {
        issue(
            issues,
            Severity::Unverified,
            "body_world_measure_unverified",
            product,
            "missing verified length scale or world placement",
        );
        return None;
    };
    let decoded = decode_body_local_source_with_angle(
        d,
        rep,
        frame,
        BodyId(format!("lint-{product}")),
        &mut BTreeSet::new(),
        factor,
        contexts,
        angle_factor,
    );
    match decoded {
        Ok((b, _, _)) => {
            let measured = measure::measure(&b)
                .ok()
                .map(|m| {
                    (
                        m.volume,
                        [vec_array(m.bounds.min), vec_array(m.bounds.max)],
                        "native_analytic",
                    )
                })
                .or_else(|| {
                    let v = measure::volume_centroid(&b, 1e-9).ok()?.volume;
                    let bounds = measure::spline_bounds(&b, 1e-9, 1e-6).ok()?;
                    Some((
                        v,
                        [bounds.min_lo, bounds.max_hi],
                        "certified_outer_envelope",
                    ))
                });
            if let Some((volume, bbox, bbox_basis)) = measured {
                if volume > 0. && volume.is_finite() {
                    return Some(LintGeometry {
                        volume_m3: volume,
                        bbox_m: bbox,
                        volume_basis: "represented_body_before_separate_openings",
                        bbox_basis,
                        native_part_count: None,
                    });
                }
                issue(
                    issues,
                    Severity::Invalid,
                    "zero_volume_body",
                    product,
                    "native analytic Body volume is not positive",
                );
                return None;
            }
            issue(
                issues,
                Severity::Unverified,
                "body_measure_unverified",
                product,
                "native Body material quantity or bound could not be certified",
            );
            None
        }
        Err(e) => {
            issue(
                issues,
                Severity::Unverified,
                "body_geometry_unverified",
                product,
                e.to_string(),
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::read_spf::parse_spf;
    use super::*;
    #[test]
    fn closed_body_passes_but_missing_face_and_axis_only_are_invalid() {
        let d = parse_spf(include_str!("fixtures/g4-native-cardinal-doorway.ifc")).unwrap();
        let call = |d: &SpfDocument, issues: &mut Vec<LintIssue>| {
            check_geometry(
                d,
                121,
                Some(1.),
                Some(Plane::xy()),
                &BTreeSet::from([5]),
                Some(1.),
                issues,
            )
        };
        let mut issues = vec![];
        let volume = call(&d, &mut issues).expect("actual native doorway");
        assert!(issues.is_empty(), "{issues:?}");
        assert!((volume.volume_m3 - 24.).abs() < 1e-8);
        let mut open = d.clone();
        let V::List(faces) = &mut open.rows.get_mut(&117).unwrap().args[0] else {
            panic!("shell")
        };
        faces.pop();
        assert!(call(&open, &mut issues).is_none());
        assert!(issues.iter().any(|i| i.code == "non_closed_body"));
        let mut axis = d;
        axis.rows.get_mut(&119).unwrap().args[1] = V::String("Axis".into());
        issues.clear();
        assert!(call(&axis, &mut issues).is_none());
        assert!(issues.iter().any(|i| i.code == "missing_body"));
    }
}

//! Explicit source-level diagnostics for a bounded exact curve DXF profile.
//! Never uses the legacy display tessellator.
use super::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
const CAP: usize = 200_000;
const BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ExactDxfProfileError {
    #[error(transparent)]
    Document(#[from] ExactDxfDocumentError),
    #[error("DXF encoding is not certified")]
    Encoding,
    #[error("DXF profile exceeds record or byte budget")]
    Limit,
    #[error("strict exact DXF profile omitted {0} reachable source records")]
    Incomplete(usize),
}
type P<T> = Result<T, ExactDxfProfileError>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceDisposition {
    pub ordinal: usize,
    pub line: usize,
    pub kind: String,
    pub handle: Option<String>,
    pub layer: String,
    pub occurrence_path: Vec<usize>,
    pub accepted_segments: usize,
    pub disposition: String,
    pub reason: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExactDxfProfileCurve {
    pub source_record: usize,
    pub segment: usize,
    pub curve: Curve3D,
    pub domain: ParameterRange,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExactDxfProfileReport {
    pub source_insunits: Option<i32>,
    pub resolved_units: crate::model::CadUnits,
    pub metres_per_source_unit: f64,
    pub source_records: Vec<SourceDisposition>,
    pub curves: Vec<ExactDxfProfileCurve>,
    pub unreferenced_blocks: Vec<String>,
    pub complete: bool,
}
fn invalid(reason: &'static str) -> ExactCurveError {
    ExactCurveError::Unsupported(reason)
}
fn optional(f: &[Field], code: i32, default: f64) -> R<f64> {
    scalar(f, code)?
        .map(|s| number(s, code))
        .transpose()
        .map(|v| v.unwrap_or(default))
}
fn point(f: &[Field], code: i32) -> R<Vec3> {
    Ok(Vec3::new(
        real(f, code)?,
        real(f, code + 10)?,
        optional(f, code + 20, 0.)?,
    ))
}
fn add(a: f64, b: f64) -> R<f64> {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    if s.is_finite() && e == 0. {
        Ok(if s == 0. { 0. } else { s })
    } else {
        Err(invalid("coordinate sum loses precision"))
    }
}
fn plus(a: Vec3, b: Vec3) -> R<Vec3> {
    Ok(Vec3::new(add(a.x, b.x)?, add(a.y, b.y)?, add(a.z, b.z)?))
}
fn line(a: Vec3, b: Vec3) -> R<ExactDxfCurve> {
    if a == b {
        return Err(ExactCurveError::InvalidGeometry(
            "zero-length line or conversion collapse",
        ));
    }
    Ok(ExactDxfCurve {
        curve: Curve3D::Line { start: a, end: b },
        domain: ParameterRange { min: 0., max: 1. },
    })
}
fn cardinal(n: Vec3) -> bool {
    let c = components(n);
    c.iter().filter(|x| **x == 0.).count() == 2 && c.iter().any(|x| x.abs() == 1.)
}
fn lw(f: &[Field], scale: f64) -> R<Vec<ExactDxfCurve>> {
    no_thickness(f)?;
    let flags = integer(f, 70, Some(0))?;
    if flags & !129 != 0 {
        return Err(invalid("unsupported polyline flags"));
    }
    for (c, v) in f {
        if matches!(c, 40 | 41 | 43) && number(v, *c)? != 0. {
            return Err(invalid("nonzero polyline width"));
        }
    }
    let n = oriented_normal(f)?;
    if !cardinal(n) {
        return Err(invalid("non-cardinal polyline OCS"));
    }
    let x = if n.z.abs() == 1. {
        Vec3::unit_y().cross(n)
    } else {
        Vec3::unit_z().cross(n)
    };
    let y = n.cross(x);
    let z = metric(optional(f, 38, 0.)?, scale)?;
    let mut vertices: Vec<(f64, Option<f64>, Option<f64>)> = Vec::new();
    for (code, v) in f {
        match code {
            10 => vertices.push((number(v, 10)?, None, None)),
            20 => {
                let p = vertices
                    .last_mut()
                    .ok_or(ExactCurveError::InvalidGroup(20))?;
                if p.1.replace(number(v, 20)?).is_some() {
                    return Err(ExactCurveError::DuplicateGroup(20));
                }
            }
            42 => {
                let p = vertices
                    .last_mut()
                    .ok_or(ExactCurveError::InvalidGroup(42))?;
                if p.1.is_none() || p.2.replace(number(v, 42)?).is_some() {
                    return Err(ExactCurveError::InvalidGroup(42));
                }
            }
            _ => {}
        }
    }
    if vertices.len() != integer(f, 90, None)? || vertices.len() < 2 || vertices.len() > CAP {
        return Err(invalid("invalid polyline vertex count"));
    }
    let closed = flags & 1 != 0;
    let vertices = vertices
        .into_iter()
        .map(|(a, b, c)| {
            Ok((
                metric(a, scale)?,
                metric(b.ok_or(ExactCurveError::MissingGroup(20))?, scale)?,
                c.unwrap_or(0.),
            ))
        })
        .collect::<R<Vec<_>>>()?;
    let lift = |a: f64, b: f64| x * a + y * b + n * z;
    let mut out = Vec::new();
    for i in 0..vertices.len() - usize::from(!closed) {
        let (a, b, bulge) = vertices[i];
        let (c, d, _) = vertices[(i + 1) % vertices.len()];
        if a == c && b == d {
            return Err(ExactCurveError::InvalidGeometry(
                "zero-length polyline segment",
            ));
        }
        if bulge == 0. {
            out.push(line(lift(a, b), lift(c, d))?);
            continue;
        }
        if bulge.abs() != 1. || (a == c) == (b == d) {
            return Err(invalid(
                "uncertified non-semicircular or non-cardinal bulge",
            ));
        }
        let da = add(c, -a)?;
        let db = add(d, -b)?;
        let radius = da.abs().max(db.abs()) / 2.;
        if radius <= 0. || radius * 2. != da.abs().max(db.abs()) {
            return Err(invalid("nonrepresentable half-circle radius"));
        }
        let ca = add(a, da / 2.)?;
        let cb = add(b, db / 2.)?;
        let xa = add(a, -ca)? / radius;
        let xb = add(b, -cb)? / radius;
        if !cardinal(Vec3::new(xa, xb, 0.))
            || add(c, -ca)? / radius != -xa
            || add(d, -cb)? / radius != -xb
        {
            return Err(invalid("uncertified semicircle endpoints"));
        }
        let axis = x * xa + y * xb;
        let normal = n * bulge;
        let frame = frame_from_parts(lift(ca, cb), axis, normal.cross(axis), normal)?;
        let angles = ParameterRange {
            min: 0.,
            max: std::f64::consts::PI,
        };
        out.push(ExactDxfCurve {
            curve: Curve3D::Arc {
                frame,
                radius,
                angles,
            },
            domain: angles,
        });
    }
    if !closed && vertices.last().unwrap().2 != 0. {
        return Err(invalid("nonzero terminal open-polyline bulge"));
    }
    Ok(out)
}
#[derive(Clone, Copy)]
struct Pose {
    turn: u8,
    origin: Vec3,
}
impl Pose {
    fn identity() -> Self {
        Self {
            turn: 0,
            origin: Vec3::zero(),
        }
    }
    fn direction(self, p: Vec3) -> Vec3 {
        match self.turn % 4 {
            0 => p,
            1 => Vec3::new(-p.y, p.x, p.z),
            2 => Vec3::new(-p.x, -p.y, p.z),
            _ => Vec3::new(p.y, -p.x, p.z),
        }
    }
    fn point(self, p: Vec3) -> R<Vec3> {
        plus(self.direction(p), self.origin)
    }
    fn compose(self, c: Self) -> R<Self> {
        Ok(Self {
            turn: (self.turn + c.turn) % 4,
            origin: self.point(c.origin)?,
        })
    }
    fn frame(self, f: Plane) -> R<Plane> {
        frame_from_parts(
            self.point(f.origin)?,
            self.direction(f.x_axis),
            self.direction(f.y_axis),
            self.direction(f.normal),
        )
    }
    fn curve(self, mut c: ExactDxfCurve) -> R<ExactDxfCurve> {
        c.curve = match c.curve {
            Curve3D::Line { start, end } => line(self.point(start)?, self.point(end)?)?.curve,
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => Curve3D::Arc {
                frame: self.frame(frame)?,
                radius,
                angles,
            },
            Curve3D::Circle { frame, radius } => Curve3D::Circle {
                frame: self.frame(frame)?,
                radius,
            },
            Curve3D::Ellipse {
                frame,
                radius_x,
                radius_y,
            } => Curve3D::Ellipse {
                frame: self.frame(frame)?,
                radius_x,
                radius_y,
            },
            Curve3D::NurbsCurve { mut curve } => {
                for cp in &mut curve.control_points {
                    cp.pos = self.point(cp.pos)?;
                }
                let curve = NurbsCurve::new(
                    curve.degree,
                    curve.knots,
                    curve.control_points,
                    curve.closed,
                )
                .map_err(|e| ExactCurveError::InvalidSpline(e.to_string()))?;
                Curve3D::NurbsCurve { curve }
            }
        };
        Ok(c)
    }
}
type Record<'a, 'b> = (&'a TextPair<'b>, &'a [TextPair<'b>]);
fn records<'a, 'b>(rows: &'a [TextPair<'b>]) -> P<Vec<Record<'a, 'b>>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(r) = rows.get(pos) {
        if r.code != 0 || r.value.is_empty() {
            return Err(syntax(r.line, "expected record marker").into());
        }
        let end = rows[pos + 1..]
            .iter()
            .position(|p| p.code == 0)
            .map_or(rows.len(), |i| pos + 1 + i);
        out.push((r, &rows[pos + 1..end]));
        pos = end;
        if out.len() > CAP {
            return Err(ExactDxfProfileError::Limit);
        }
    }
    Ok(out)
}
fn sections<'a, 'b>(pairs: &'a [TextPair<'b>]) -> P<BTreeMap<&'b str, &'a [TextPair<'b>]>> {
    exact_sections(pairs)?;
    let mut result = BTreeMap::new();
    let mut i = 0;
    while i < pairs.len() && !section_marker(&pairs[i], "EOF") {
        let name = &pairs[i + 1];
        let start = i + 2;
        let end = pairs[start..]
            .iter()
            .position(|p| section_marker(p, "ENDSEC"))
            .map(|n| n + start)
            .ok_or_else(|| syntax(name.line, "missing section terminator"))?;
        if result.insert(name.value, &pairs[start..end]).is_some() {
            return Err(syntax(name.line, "duplicate section").into());
        }
        i = end + 1;
    }
    Ok(result)
}
struct Block<'a, 'b> {
    base: Vec3,
    rows: Vec<Record<'a, 'b>>,
}
fn block_map<'a, 'b>(rows: &'a [TextPair<'b>], scale: f64) -> P<BTreeMap<String, Block<'a, 'b>>> {
    let mut result = BTreeMap::new();
    let mut active: Option<(String, Block<'a, 'b>)> = None;
    for (r, raw) in records(rows)? {
        match r.value {
            "BLOCK" => {
                if active.is_some() {
                    return Err(syntax(r.line, "nested BLOCK declaration").into());
                }
                let f = entity_geometry_fields(raw)
                    .map_err(|_| syntax(r.line, "invalid block header"))?;
                let name = scalar(&f, 2)
                    .map_err(|_| syntax(r.line, "invalid block name"))?
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| syntax(r.line, "missing block name"))?
                    .to_ascii_uppercase();
                let base = metric_point(
                    point(&f, 10).map_err(|_| syntax(r.line, "invalid block base"))?,
                    scale,
                )
                .map_err(|_| syntax(r.line, "invalid block metric base"))?;
                active = Some((name, Block { base, rows: vec![] }));
            }
            "ENDBLK" => {
                let (name, b) = active
                    .take()
                    .ok_or_else(|| syntax(r.line, "orphan ENDBLK"))?;
                if result.insert(name, b).is_some() {
                    return Err(syntax(r.line, "duplicate block name").into());
                }
            }
            _ => active
                .as_mut()
                .ok_or_else(|| syntax(r.line, "record outside block"))?
                .1
                .rows
                .push((r, raw)),
        }
    }
    if active.is_some() {
        return Err(syntax(1, "missing ENDBLK").into());
    }
    Ok(result)
}
struct Reader<'a, 'b> {
    scale: f64,
    blocks: &'a BTreeMap<String, Block<'a, 'b>>,
    layers: BTreeSet<String>,
    active: BTreeSet<String>,
    used: BTreeSet<String>,
    report: ExactDxfProfileReport,
}
impl Reader<'_, '_> {
    fn omit(&mut self, i: usize, reason: impl ToString) {
        self.report.complete = false;
        self.report.source_records[i].disposition = "omitted".into();
        self.report.source_records[i].reason = Some(reason.to_string());
    }
    fn visit(
        &mut self,
        row: Record<'_, '_>,
        parent: Pose,
        parent_layer: &str,
        path: &[usize],
    ) -> P<()> {
        if self.report.source_records.len() >= CAP || path.len() > 16 {
            return Err(ExactDxfProfileError::Limit);
        }
        let (r, raw) = row;
        let i = self.report.source_records.len();
        let f = entity_geometry_fields(raw);
        let mut entry = SourceDisposition {
            ordinal: i + 1,
            line: r.line,
            kind: r.value.to_ascii_uppercase(),
            handle: None,
            layer: "0".into(),
            occurrence_path: path.to_vec(),
            accepted_segments: 0,
            disposition: "pending".into(),
            reason: None,
        };
        if let Ok(f) = &f {
            entry.handle = scalar(f, 5).ok().flatten().map(str::to_string);
        }
        self.report.source_records.push(entry);
        let f = match f {
            Ok(f) => f,
            Err(e) => {
                self.omit(i, e);
                return Ok(());
            }
        };
        let layer = match scalar(&f, 8) {
            Ok(v) => v.unwrap_or("0"),
            Err(e) => {
                self.omit(i, e);
                return Ok(());
            }
        };
        let effective = if layer == "0" { parent_layer } else { layer };
        self.report.source_records[i].layer = effective.to_string();
        if effective.contains("\\U+") || !self.layers.contains(&effective.to_ascii_uppercase()) {
            self.omit(i, "missing or uncertified source layer");
            return Ok(());
        }
        if let Err(e) = require_model_space(&f) {
            self.omit(i, e);
            return Ok(());
        }
        let kind = r.value.to_ascii_uppercase();
        if kind == "INSERT" {
            let ins = (|| -> R<(String, Pose)> {
                if oriented_normal(&f)? != Vec3::unit_z()
                    || optional(&f, 41, 1.)? != 1.
                    || optional(&f, 42, 1.)? != 1.
                    || optional(&f, 43, 1.)? != 1.
                    || integer(&f, 70, Some(1))? != 1
                    || integer(&f, 71, Some(1))? != 1
                    || integer(&f, 66, Some(0))? != 0
                {
                    return Err(invalid("uncertified INSERT scale/OCS/array/attributes"));
                }
                let name = scalar(&f, 2)?
                    .ok_or(ExactCurveError::MissingGroup(2))?
                    .to_ascii_uppercase();
                let b = self
                    .blocks
                    .get(&name)
                    .ok_or(invalid("missing INSERT block"))?;
                if self.active.contains(&name) {
                    return Err(invalid("cyclic INSERT graph"));
                }
                let turn = match optional(&f, 50, 0.)? {
                    0. | 360. => 0,
                    90. => 1,
                    180. => 2,
                    270. => 3,
                    _ => return Err(invalid("uncertified INSERT rotation")),
                };
                let local = Pose {
                    turn,
                    origin: Vec3::zero(),
                };
                let t = metric_point(point(&f, 10)?, self.scale)?;
                let origin = plus(t, -local.direction(b.base))?;
                Ok((name, parent.compose(Pose { turn, origin })?))
            })();
            let (name, pose) = match ins {
                Ok(v) => v,
                Err(e) => {
                    self.omit(i, e);
                    return Ok(());
                }
            };
            self.used.insert(name.clone());
            self.active.insert(name.clone());
            let mut next = path.to_vec();
            next.push(i + 1);
            let block = self.blocks.get(&name).unwrap();
            if block.rows.is_empty() {
                self.omit(i, "empty reachable block");
            } else {
                self.report.source_records[i].disposition = "expanded".into();
                for &child in &block.rows {
                    self.visit(child, pose, effective, &next)?;
                }
            }
            self.active.remove(&name);
            return Ok(());
        }
        let geometry = (|| -> R<Vec<ExactDxfCurve>> {
            let local = match kind.as_str() {
                "LINE" => {
                    no_thickness(&f)?;
                    vec![line(
                        metric_point(point(&f, 10)?, self.scale)?,
                        metric_point(point(&f, 11)?, self.scale)?,
                    )?]
                }
                "LWPOLYLINE" => lw(&f, self.scale)?,
                "ARC" | "CIRCLE" | "ELLIPSE" | "SPLINE" => {
                    vec![read_exact_dxf_curve(&kind, &f, self.scale)?
                        .ok_or(invalid("unavailable analytic curve"))?]
                }
                _ => {
                    return Err(invalid(
                        "unsupported source entity in precise curve profile",
                    ))
                }
            };
            local.into_iter().map(|c| parent.curve(c)).collect()
        })();
        match geometry {
            Err(e) => self.omit(i, e),
            Ok(curves) => {
                if self.report.curves.len().saturating_add(curves.len()) > CAP {
                    return Err(ExactDxfProfileError::Limit);
                }
                self.report.source_records[i].accepted_segments = curves.len();
                self.report.source_records[i].disposition = "accepted".into();
                self.report
                    .curves
                    .extend(curves.into_iter().enumerate().map(|(segment, c)| {
                        ExactDxfProfileCurve {
                            source_record: i + 1,
                            segment,
                            curve: c.curve,
                            domain: c.domain,
                        }
                    }));
            }
        }
        Ok(())
    }
}
pub fn inspect_exact_dxf_geometry(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> P<ExactDxfProfileReport> {
    if input.len() > BYTES {
        return Err(ExactDxfProfileError::Limit);
    }
    let text = std::str::from_utf8(input).map_err(|_| ExactDxfProfileError::Encoding)?;
    let pairs = exact_text_pairs(text)?;
    if pairs.len() > CAP * 16 {
        return Err(ExactDxfProfileError::Limit);
    }
    let sections = sections(&pairs)?;
    let header = sections.get("HEADER").copied().unwrap_or_default();
    if !text.is_ascii() {
        let ver = header
            .windows(2)
            .find(|p| p[0].code == 9 && p[0].value == "$ACADVER" && p[1].code == 1)
            .map(|p| p[1].value);
        if !matches!(ver, Some("AC1021" | "AC1024" | "AC1027" | "AC1032")) {
            return Err(ExactDxfProfileError::Encoding);
        }
    }
    let source_insunits = document_insunits(header)?;
    let resolved_units = resolve_document_units(source_insunits, policy)?;
    let scale = resolved_units.to_meters_factor();
    let mut layers = BTreeSet::from(["0".to_string()]);
    let mut authored_layers = BTreeSet::new();
    for (r, raw) in records(sections.get("TABLES").copied().unwrap_or_default())? {
        if r.value == "LAYER" {
            let f =
                entity_geometry_fields(raw).map_err(|_| syntax(r.line, "invalid layer record"))?;
            let name = scalar(&f, 2)
                .map_err(|_| syntax(r.line, "invalid layer name"))?
                .filter(|s| !s.is_empty())
                .ok_or_else(|| syntax(r.line, "missing layer name"))?
                .to_ascii_uppercase();
            if !authored_layers.insert(name.clone()) {
                return Err(syntax(r.line, "duplicate layer name").into());
            }
            layers.insert(name);
        }
    }
    let blocks = block_map(sections.get("BLOCKS").copied().unwrap_or_default(), scale)?;
    let mut reader = Reader {
        scale,
        blocks: &blocks,
        layers,
        active: BTreeSet::new(),
        used: BTreeSet::new(),
        report: ExactDxfProfileReport {
            source_insunits,
            resolved_units,
            metres_per_source_unit: scale,
            source_records: vec![],
            curves: vec![],
            unreferenced_blocks: vec![],
            complete: true,
        },
    };
    for row in records(sections["ENTITIES"])? {
        reader.visit(row, Pose::identity(), "0", &[])?;
    }
    reader.report.unreferenced_blocks = blocks
        .keys()
        .filter(|k| !reader.used.contains(*k))
        .cloned()
        .collect();
    Ok(reader.report)
}
pub fn read_exact_dxf_geometry(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> P<ExactDxfProfileReport> {
    let r = inspect_exact_dxf_geometry(input, policy)?;
    if !r.complete {
        return Err(ExactDxfProfileError::Incomplete(
            r.source_records
                .iter()
                .filter(|x| x.reason.is_some())
                .count(),
        ));
    }
    Ok(r)
}

#[cfg(test)]
mod j2_tests {
    use super::*;
    const M: &[u8] = include_bytes!("../tests/fixtures/j2/dxf-m-geometry.dxf");
    const MM: &[u8] = include_bytes!("../tests/fixtures/j2/dxf-mm-geometry.dxf");
    const DIRTY: &[u8] = include_bytes!("../tests/fixtures/j2/dxf-m-dirty.dxf");
    #[test]
    fn genuine_independently_authored_nested_insert_bulge_and_units() {
        let mut reports = vec![];
        for f in [M, MM] {
            let r = read_exact_dxf_geometry(f, ExactDxfUnitPolicy::RequireInsunits).unwrap();
            assert!(r.complete, "{:?}", r.source_records);
            assert!(
                r.source_records
                    .iter()
                    .filter(|x| x.kind == "INSERT" && x.disposition == "expanded")
                    .count()
                    >= 2
            );
            assert!(r.curves.iter().any(|c| matches!(c.curve,Curve3D::Line{start,end} if start==Vec3::new(17.,32.,0.)&&end==Vec3::new(13.,32.,0.))));
            assert!(
                r.curves
                    .iter()
                    .filter(|c| matches!(&c.curve, Curve3D::Arc { .. }))
                    .count()
                    >= 2
            );
            reports.push(r.curves);
        }
        assert_eq!(reports[0].len(), reports[1].len());
        for (a, b) in reports[0].iter().zip(&reports[1]) {
            assert_eq!(a.curve, b.curve);
        }
    }
    #[test]
    fn genuine_dirty_source_inventory_and_strict_refusal() {
        let r = inspect_exact_dxf_geometry(DIRTY, ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(!r.complete);
        assert!(r
            .source_records
            .iter()
            .any(|x| x.kind == "TEXT" && x.disposition == "omitted"));
        assert!(r
            .source_records
            .iter()
            .any(|x| x.kind == "POINT" && x.disposition == "omitted"));
        assert!(matches!(
            read_exact_dxf_geometry(DIRTY, ExactDxfUnitPolicy::RequireInsunits),
            Err(ExactDxfProfileError::Incomplete(_))
        ));
        assert_eq!(
            r,
            inspect_exact_dxf_geometry(DIRTY, ExactDxfUnitPolicy::RequireInsunits).unwrap()
        );
    }
    #[test]
    fn invalid_line_layer_encoding_and_units_no_silent_drop() {
        let t=b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n0\n21\n0\n0\nLINE\n8\nMISSING\n10\n0\n20\n0\n11\n1\n21\n0\n0\nENDSEC\n0\nEOF\n";
        let r = inspect_exact_dxf_geometry(t, ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(!r.complete && r.curves.is_empty());
        assert_eq!(r.source_records.len(), 2);
        assert!(r.source_records.iter().all(|i| i.reason.is_some()));
        assert!(read_exact_dxf_geometry(t, ExactDxfUnitPolicy::RequireInsunits).is_err());
        assert!(inspect_exact_dxf_geometry(
            t,
            ExactDxfUnitPolicy::Explicit(crate::model::CadUnits::Millimeters)
        )
        .is_err());
        assert!(matches!(
            inspect_exact_dxf_geometry(&[0xff, 0xfe], ExactDxfUnitPolicy::RequireInsunits),
            Err(ExactDxfProfileError::Encoding)
        ));
    }
}

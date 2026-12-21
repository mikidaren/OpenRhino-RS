//! ISO 10303-21 exchange for an explicitly bounded subset of AP214/AP242.
//! Exchange a certified open/closed shell or a bounded sealed-cavity solid,
//! optionally instanced by one rigid map in one geometric context.
//! Analytic supports and certified polynomial/rational spline
//! patches use their native STEP entities; no tessellation or private geometry payload.
//! Certified explicit cylindrical side/ring coordinates use radians and metres in v2.
//! Product-occurrence graphs are unsupported even when only one prototype is present.
//! Unsupported placements, trims, derived-curve domains, schemas or representations
//! return errors, rather than flattening or quietly changing a body.
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tomo_geom::{Plane, Vec3};

#[path = "step_affine_mm.rs"]
mod affine_mm;
#[path = "step_affine_sheet.rs"]
mod affine_sheet;
#[path = "step_convex_shell.rs"]
mod convex_void;
#[path = "step_revolution.rs"]
mod revolution;
#[path = "step_sealed_box_void_writer.rs"]
mod sealed_box_void_writer;
#[path = "step_sealed_u_void_writer.rs"]
mod sealed_u_void_writer;

#[path = "step_charted_solid.rs"]
mod charted_solid;

type R<T> = Result<T, BrepV2Error>;
fn err(s: impl Into<String>) -> BrepV2Error {
    BrepV2Error::UnsupportedInterchange(s.into())
}
fn check(b: bool, s: &str) -> R<()> {
    if b {
        Ok(())
    } else {
        Err(err(s))
    }
}
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepSchema {
    Ap214,
    Ap242,
}
impl StepSchema {
    fn name(self) -> &'static str {
        match self {
            Self::Ap214 => "AUTOMOTIVE_DESIGN",
            Self::Ap242 => "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF",
        }
    }
}

#[derive(Clone, Debug)]
enum Val {
    Str(String),
    Ref(u64),
    Atom(String),
    List(Vec<Val>),
    Call(String, Vec<Val>),
}
impl Val {
    fn args(&self, name: &str, n: usize) -> R<&[Val]> {
        match self {
            Val::Call(k, a) if k == name && a.len() == n => Ok(a),
            _ => Err(err(format!("expected {name} with {n} fields"))),
        }
    }
    fn list(&self) -> R<&[Val]> {
        if let Self::List(a) = self {
            Ok(a)
        } else {
            Err(err("expected list"))
        }
    }
    fn id(&self) -> R<u64> {
        if let Self::Ref(i) = self {
            Ok(*i)
        } else {
            Err(err("expected entity reference"))
        }
    }
    fn atom(&self) -> R<&str> {
        if let Self::Atom(s) = self {
            Ok(s)
        } else {
            Err(err("expected atom"))
        }
    }
    fn string(&self) -> R<&str> {
        if let Self::Str(s) = self {
            Ok(s)
        } else {
            Err(err("expected string"))
        }
    }
    fn real(&self) -> R<f64> {
        let n = self
            .atom()?
            .parse::<f64>()
            .map_err(|_| err("expected real"))?;
        check(n.is_finite(), "nonfinite real")?;
        Ok(n)
    }
    fn sense(&self) -> R<Orientation> {
        match self.atom()? {
            ".T." => Ok(Orientation::Forward),
            ".F." => Ok(Orientation::Reversed),
            _ => Err(err("invalid logical value")),
        }
    }
    fn refs(&self) -> R<Vec<u64>> {
        self.list()?.iter().map(Val::id).collect()
    }
    fn is(&self, k: &str) -> bool {
        matches!(self,Self::Call(n,_) if n==k)
    }
}
struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}
impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            b: s.as_bytes(),
            i: 0,
        }
    }
    fn at(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn skip(&mut self) -> R<()> {
        loop {
            while self.at().is_some_and(|c| c.is_ascii_whitespace()) {
                self.i += 1;
            }
            if !self.b[self.i..].starts_with(b"/*") {
                return Ok(());
            }
            self.i += 2;
            self.i += self.b[self.i..]
                .windows(2)
                .position(|s| s == b"*/")
                .ok_or_else(|| err("unclosed comment"))?
                + 2;
        }
    }
    fn consume(&mut self, c: u8) -> R<bool> {
        self.skip()?;
        if self.at() == Some(c) {
            self.i += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn require(&mut self, c: u8) -> R<()> {
        check(self.consume(c)?, "unexpected STEP token")
    }
    fn word(&mut self) -> R<String> {
        self.skip()?;
        let s = self.i;
        while self.at().is_some_and(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'+' | b'-' | b'*' | b'$')
        }) {
            self.i += 1
        }
        check(self.i > s, "expected atom")?;
        Ok(String::from_utf8_lossy(&self.b[s..self.i]).to_ascii_uppercase())
    }
    fn header(&mut self, k: &str) -> R<()> {
        check(self.word()? == k, "unexpected section")?;
        self.require(b';')
    }
    fn reference(&mut self) -> R<u64> {
        self.require(b'#')?;
        let w = self.word()?;
        let n = w.parse().map_err(|_| err("invalid STEP id"))?;
        check(n > 0, "zero entity id")?;
        Ok(n)
    }
    fn val(&mut self, depth: u8) -> R<Val> {
        check(depth < 48, "parameter nesting limit")?;
        self.skip()?;
        if self.consume(b'\'')? {
            let mut s = String::new();
            loop {
                let b = self.at().ok_or_else(|| err("unclosed literal"))?;
                self.i += 1;
                if b == b'\'' {
                    if self.at() == Some(b'\'') {
                        self.i += 1;
                        s.push('\'');
                        continue;
                    }
                    break;
                }
                if b == b'\\' {
                    if self.at() == Some(b'\\') {
                        self.i += 1;
                        s.push('\\');
                        continue;
                    }
                    let rem = &self.b[self.i..];
                    let w = if rem.starts_with(b"X2\\") {
                        4
                    } else if rem.starts_with(b"X4\\") {
                        8
                    } else {
                        return Err(err("unsupported STEP string escape"));
                    };
                    self.i += 3;
                    let mut chars = 0;
                    loop {
                        if self.b[self.i..].starts_with(b"\\X0\\") {
                            self.i += 4;
                            break;
                        }
                        let digits = self
                            .b
                            .get(self.i..self.i + w)
                            .ok_or_else(|| err("truncated Unicode escape"))?;
                        check(
                            digits.iter().all(u8::is_ascii_hexdigit),
                            "invalid Unicode escape",
                        )?;
                        let n = u32::from_str_radix(
                            std::str::from_utf8(digits).map_err(|_| err("invalid hex"))?,
                            16,
                        )
                        .map_err(|_| err("invalid code point"))?;
                        s.push(char::from_u32(n).ok_or_else(|| err("invalid Unicode scalar"))?);
                        self.i += w;
                        chars += 1;
                    }
                    check(chars > 0, "empty Unicode escape")?;
                    continue;
                }
                if matches!(b, b'\r' | b'\n') {
                    continue;
                } // Part 21 physical line breaks do not denote literal characters.
                check(
                    (32..=126).contains(&b) && b != b'\\',
                    "unsupported STEP text encoding",
                )?;
                s.push(b as char);
            }
            return Ok(Val::Str(s));
        }
        if self.at() == Some(b'#') {
            return Ok(Val::Ref(self.reference()?));
        }
        if self.consume(b'(')? {
            return Ok(Val::List(self.seq(depth + 1, true)?));
        }
        let w = self.word()?;
        if self.consume(b'(')? {
            Ok(Val::Call(w, self.seq(depth + 1, false)?))
        } else {
            Ok(Val::Atom(w))
        }
    }
    fn seq(&mut self, depth: u8, complex: bool) -> R<Vec<Val>> {
        let mut out = Vec::new();
        if self.consume(b')')? {
            return Ok(out);
        }
        loop {
            let v = self.val(depth)?;
            let adjacent = complex && matches!(&v, Val::Call(..));
            out.push(v);
            if self.consume(b')')? {
                break;
            }
            if !self.consume(b',')? {
                check(
                    adjacent && self.at().is_some_and(|c| c.is_ascii_alphabetic()),
                    "missing comma",
                )?;
            }
        }
        Ok(out)
    }
}
struct Data(BTreeMap<u64, Val>);
impl Data {
    fn get(&self, id: u64) -> R<&Val> {
        self.0
            .get(&id)
            .ok_or_else(|| err(format!("dangling #{id}")))
    }
    fn args(&self, id: u64, k: &str, n: usize) -> R<&[Val]> {
        self.get(id)?.args(k, n)
    }
    fn unique(&self, k: &str) -> R<u64> {
        let mut a = self.0.iter().filter(|(_, x)| x.is(k));
        let id = *a.next().ok_or_else(|| err(format!("missing {k}")))?.0;
        check(a.next().is_none(), "multiple representations/solids")?;
        Ok(id)
    }
    fn triple(&self, id: u64, k: &str) -> R<Vec3> {
        let a = self.args(id, k, 2)?[1].list()?;
        check(a.len() == 3, "expected three coordinates")?;
        Ok(Vec3::new(a[0].real()?, a[1].real()?, a[2].real()?))
    }
    fn frame(&self, id: u64, scale: f64) -> R<Plane> {
        let a = self.args(id, "AXIS2_PLACEMENT_3D", 4)?;
        let o = self.triple(a[1].id()?, "CARTESIAN_POINT")? * scale;
        let z = self.triple(a[2].id()?, "DIRECTION")?.normalize();
        let x0 = self.triple(a[3].id()?, "DIRECTION")?.normalize();
        let y = z.cross(x0).normalize();
        let x = y.cross(z);
        let f = Plane {
            origin: o,
            x_axis: x,
            y_axis: y,
            normal: z,
        };
        Ok(RigidPlacement::try_from(f)?.frame())
    }
    // Inspect only the syntax tree: never recursively traverse inter-entity
    // arcs. Cycles in valid CAD ownership metadata cannot cause recursion here.
    fn verify_references(&self, v: &Val) -> R<()> {
        match v {
            Val::Ref(id) => {
                self.get(*id)?;
            }
            Val::List(a) | Val::Call(_, a) => {
                for child in a {
                    self.verify_references(child)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn product_link(&self, expected: u64, optional: bool) -> R<()> {
        let mut links = self
            .0
            .values()
            .filter(|v| v.is("SHAPE_DEFINITION_REPRESENTATION"));
        let Some(v) = links.next() else {
            return check(
                optional && !self.0.values().any(|v| v.is("PRODUCT_DEFINITION_SHAPE")),
                "missing product shape link",
            );
        };
        let a = v.args("SHAPE_DEFINITION_REPRESENTATION", 2)?;
        check(
            links.next().is_none() && a[1].id()? == expected,
            "ambiguous or detached product shape link",
        )?;
        self.args(a[0].id()?, "PRODUCT_DEFINITION_SHAPE", 3)?;
        Ok(())
    }
    fn scale(&self, id: u64) -> R<f64> {
        let ctx = self.get(id)?.list()?;
        let find = |k: &str, n: usize| -> R<&[Val]> {
            let mut it = ctx.iter().filter(|x| x.is(k));
            let a = it
                .next()
                .ok_or_else(|| err("missing geometric context"))?
                .args(k, n)?;
            check(it.next().is_none(), "duplicate context")?;
            Ok(a)
        };
        check(
            find("GEOMETRIC_REPRESENTATION_CONTEXT", 1)?[0].atom()? == "3",
            "context not 3D",
        )?;
        let mut units = Vec::new();
        let mut radians = 0;
        for uid in find("GLOBAL_UNIT_ASSIGNED_CONTEXT", 1)?[0].refs()? {
            let u = self.get(uid)?.list()?;
            if u.iter().any(|v| v.is("PLANE_ANGLE_UNIT")) {
                let si = parts(u, "SI_UNIT", 2)?;
                check(
                    si[0].atom()? == "$" && si[1].atom()? == ".RADIAN.",
                    "radian context required",
                )?;
                radians += 1;
            }
            if u.iter().any(|v| v.is("LENGTH_UNIT")) {
                let si = parts(u, "SI_UNIT", 2)?;
                check(si[1].atom()? == ".METRE.", "not an SI metre unit")?;
                units.push(match si[0].atom()? {
                    "$" => 1.,
                    ".MILLI." => 0.001,
                    ".CENTI." => 0.01,
                    _ => return Err(err("unsupported length prefix")),
                })
            }
        }
        check(units.len() == 1, "missing/ambiguous length unit")?;
        check(radians == 1, "missing or duplicate radian unit")?;
        Ok(units[0])
    }
}
// Some AP214 producers give a part one identity-placement SHAPE_REPRESENTATION
// and link it to its geometry. This is not permission to ignore assemblies
// or transformations. Both sides must be the sole representation of their
// type and share an exact geometric context.
fn certify_single_representation(
    d: &Data,
    scale: f64,
    rep_kind: &str,
    open: bool,
) -> R<RigidPlacement> {
    certify_single_representation_scoped(d, scale, rep_kind, open, None)
}

fn certify_single_representation_scoped(
    d: &Data,
    scale: f64,
    rep_kind: &str,
    open: bool,
    accepted_void_solid: Option<u64>,
) -> R<RigidPlacement> {
    let forbidden = |k: &str| {
        (k.contains("REPRESENTATION_RELATIONSHIP") && k != "SHAPE_REPRESENTATION_RELATIONSHIP")
            || matches!(
                k,
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" | "BREP_WITH_VOIDS" | "FACETED_BREP"
            )
            || (k == "SHELL_BASED_SURFACE_MODEL" && !open)
            || (k.ends_with("SHAPE_REPRESENTATION")
                && !matches!(
                    k,
                    "SHAPE_REPRESENTATION"
                        | "ADVANCED_BREP_SHAPE_REPRESENTATION"
                        | "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
                ))
    };
    let guard = |k: &str, complex: bool| -> R<()> {
        // These AP214/AP242 entities carry occurrence identity, multiplicity or
        // product structure even when the file has only one geometric prototype
        // and no explicit transform. Do not silently return that prototype.
        if matches!(
            k,
            "ASSEMBLY_COMPONENT_USAGE"
                | "MAKE_FROM_USAGE_OPTION_WITH_REFERENCE_DESIGNATOR"
                | "MULTI_LEVEL_REFERENCE_DESIGNATOR"
                | "NEXT_ASSEMBLY_USAGE_OCCURRENCE"
                | "PROMISSORY_USAGE_OCCURRENCE"
                | "QUANTIFIED_ASSEMBLY_COMPONENT_USAGE"
                | "SPECIFIED_HIGHER_USAGE_OCCURRENCE"
                | "PRODUCT_DEFINITION_OCCURRENCE"
                | "PRODUCT_DEFINITION_OCCURRENCE_REFERENCE"
                | "PRODUCT_DEFINITION_OCCURRENCE_REFERENCE_WITH_LOCAL_REPRESENTATION"
                | "PRODUCT_DEFINITION_SPECIFIED_OCCURRENCE"
        ) {
            return Err(err(format!(
                "assembly occurrence entity not supported: {k}"
            )));
        }
        if complex {
            // Sealed ownership certifies only ordinary topology instances.
            // A partial in a complex row would evade those exact censuses;
            // complex units and geometric contexts remain supported.
            check(
                accepted_void_solid.is_none()
                    || !matches!(
                        k,
                        "TOPOLOGICAL_REPRESENTATION_ITEM"
                            | "CLOSED_SHELL"
                            | "ORIENTED_CLOSED_SHELL"
                            | "OPEN_SHELL"
                            | "MANIFOLD_SOLID_BREP"
                            | "ADVANCED_FACE"
                            | "FACE_OUTER_BOUND"
                            | "FACE_BOUND"
                            | "EDGE_LOOP"
                            | "ORIENTED_EDGE"
                            | "SEAM_EDGE"
                            | "EDGE_CURVE"
                            | "VERTEX_POINT"
                    ),
                "complex topology is not supported for sealed STEP solids",
            )?;
            check(
                !forbidden(k) && k != "SHAPE_REPRESENTATION_RELATIONSHIP",
                "complex representation relationships not supported",
            )
        } else {
            check(!forbidden(k), "mixed or transformed representation")
        }
    };
    for (&id, v) in &d.0 {
        match v {
            Val::Call(k, _) if k == "BREP_WITH_VOIDS" && Some(id) == accepted_void_solid => (),
            Val::Call(k, _) => guard(k, false)?,
            Val::List(parts) => {
                for p in parts {
                    if let Val::Call(k, _) = p {
                        guard(k, true)?;
                    }
                }
            }
            _ => {}
        }
    }
    let plain =
        d.0.values()
            .filter(|v| v.is("SHAPE_REPRESENTATION"))
            .count();
    let mut rel =
        d.0.values()
            .filter(|v| v.is("SHAPE_REPRESENTATION_RELATIONSHIP"));
    let mapped = d.0.values().filter(|v| v.is("MAPPED_ITEM")).count();
    let maps = d.0.values().filter(|v| v.is("REPRESENTATION_MAP")).count();
    let Some(r) = rel.next() else {
        if mapped == 0 {
            check(plain == 0 && maps == 0, "unlinked shape representation")?;
            d.product_link(d.unique(rep_kind)?, true)?;
            return identity();
        }
        check(
            mapped == 1 && maps == 1 && plain == 1,
            "nested/multiple mapping instances",
        )?;
        let part = d.unique("SHAPE_REPRESENTATION")?;
        let outer = d.args(part, "SHAPE_REPRESENTATION", 3)?;
        let mapped_id = d.unique("MAPPED_ITEM")?;
        let items = outer[1].refs()?;
        check(
            items == [mapped_id],
            "only a single mapped part is supported",
        )?;
        let m = d.args(mapped_id, "MAPPED_ITEM", 3)?;
        let map = d.args(m[1].id()?, "REPRESENTATION_MAP", 2)?;
        let child = map[1].id()?;
        check(child == d.unique(rep_kind)?, "nested or non-BREP mapping")?;
        let local = d.args(child, rep_kind, 3)?;
        let origin = map[0].id()?;
        check(
            local[1].refs()?.contains(&origin)
                && d.frame(origin, scale)? == identity()?.frame()
                && local[2].id()? == outer[2].id()?,
            "nonidentity or cross-context mapping source",
        )?;
        d.product_link(part, false)?;
        let trans = d.args(m[2].id()?, "CARTESIAN_TRANSFORMATION_OPERATOR_3D", 8)?;
        check(
            trans[6].real()? == 1.,
            "scaled instance is not a rigid placement",
        )?;
        let dir = |i: usize| -> R<Vec3> { d.triple(trans[i].id()?, "DIRECTION") };
        return Ok(RigidPlacement::try_from(Plane {
            origin: d.triple(trans[5].id()?, "CARTESIAN_POINT")? * scale,
            x_axis: dir(3)?,
            y_axis: dir(4)?,
            normal: dir(7)?,
        })?);
    };
    check(
        mapped == 0 && maps == 0,
        "mixed relationship and mapped placement",
    )?;
    check(
        rel.next().is_none() && plain == 1,
        "multiple shape relationships",
    )?;
    let r = r.args("SHAPE_REPRESENTATION_RELATIONSHIP", 4)?;
    let parent = r[2].id()?;
    let child = r[3].id()?;
    check(
        child == d.unique(rep_kind)?,
        "unrelated shape representation",
    )?;
    let a = d.args(parent, "SHAPE_REPRESENTATION", 3)?;
    let b = d.args(child, rep_kind, 3)?;
    let items = a[1].refs()?;
    check(
        items.len() == 1
            && a[2].id()? == b[2].id()?
            && d.frame(items[0], scale)? == identity()?.frame(),
        "nonidentity parent shape or mismatched context",
    )?;
    d.product_link(parent, false)?;
    identity()
}
fn parse(text: &str) -> R<Data> {
    let mut p = Parser::new(text);
    p.header("ISO-10303-21")?;
    p.header("HEADER")?;
    p.val(0)?.args("FILE_DESCRIPTION", 2)?;
    p.require(b';')?;
    p.val(0)?.args("FILE_NAME", 7)?;
    p.require(b';')?;
    let vs = p.val(0)?;
    let schemas = vs.args("FILE_SCHEMA", 1)?[0].list()?;
    check(schemas.len() == 1, "ambiguous FILE_SCHEMA")?;
    let schema = schemas[0]
        .string()?
        .split_ascii_whitespace()
        .next()
        .unwrap_or("");
    check(
        [StepSchema::Ap214.name(), StepSchema::Ap242.name()].contains(&schema),
        "unsupported AP schema",
    )?;
    p.require(b';')?;
    p.header("ENDSEC")?;
    p.header("DATA")?;
    let mut d = BTreeMap::new();
    p.skip()?;
    while p.at() == Some(b'#') {
        let id = p.reference()?;
        p.require(b'=')?;
        let v = p.val(0)?;
        check(d.insert(id, v).is_none(), "duplicate STEP id")?;
        p.require(b';')?;
        p.skip()?;
    }
    p.header("ENDSEC")?;
    p.header("END-ISO-10303-21")?;
    p.skip()?;
    check(p.at().is_none(), "trailing data")?;
    let data = Data(d);
    for v in data.0.values() {
        data.verify_references(v)?;
    }
    Ok(data)
}
fn name(v: &Val, n: u64) -> R<String> {
    let s = v.string()?;
    Ok(if s.is_empty() {
        format!("#{n}")
    } else {
        s.to_owned()
    })
}
fn identity() -> R<RigidPlacement> {
    Ok(RigidPlacement::try_from(Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::unit_z(),
    })?)
}
// The STEP real fields are decoded to binary64. Subtract source
// coordinates before scaling lengths, so independent metre rounding cannot
// hide a difference that is present in the decoded source coordinates.
fn planar_source_vertex_on_line(
    vertex: Vec3,
    anchor: Vec3,
    ratios: Vec3,
    dir: Vec3,
    scale: f64,
) -> bool {
    let shift = vertex - anchor;
    let exact_difference = |(a, b, c): (f64, f64, f64)| {
        let e = c - a;
        c.is_finite() && (a - (c - e)) + (-b - e) == 0.
    };
    let exact_product = |a: f64, b: f64| {
        if a == 0. || b == 0. {
            return Some((0., 0.));
        }
        let p = a * b;
        // In this exponent range even the low term of TwoProduct is
        // representable, so equality cannot be a subnormal underflow alias.
        (p.is_finite() && p.abs() >= f64::MIN_POSITIVE * 9_007_199_254_740_992.)
            .then(|| (p, a.mul_add(b, -p)))
    };
    if [
        (vertex.x, anchor.x, shift.x),
        (vertex.y, anchor.y, shift.y),
        (vertex.z, anchor.z, shift.z),
    ]
    .into_iter()
    .all(exact_difference)
        && [
            (shift.x, ratios.y, shift.y, ratios.x),
            (shift.y, ratios.z, shift.z, ratios.y),
            (shift.z, ratios.x, shift.x, ratios.z),
        ]
        .into_iter()
        .all(|(a, b, c, d)| {
            exact_product(a, b)
                .zip(exact_product(c, d))
                .is_some_and(|(p, q)| p == q)
        })
    {
        // Far but exactly collinear non-cardinal anchors do not lose their
        // proof to cancellation in an approximate normalized cross product.
        return true;
    }
    let relative = shift * scale;
    let axial = [dir.x, dir.y, dir.z]
        .into_iter()
        .filter(|&x| x != 0.)
        .count()
        == 1;
    let residual = relative.cross(dir).length();
    let magnitude = if axial { residual } else { relative.length() };
    let uncertainty = 64. * f64::EPSILON * magnitude;
    (residual + uncertainty).next_up() <= 1e-9
}

fn projected(f: Plane, p: Vec3) -> R<[f64; 2]> {
    let d = p - f.origin;
    check(
        d.dot(f.normal).abs() <= 128. * f64::EPSILON * d.length().max(1.),
        "trim endpoint off supporting plane",
    )?;
    Ok([d.dot(f.x_axis), d.dot(f.y_axis)])
}
const TURN: f64 = std::f64::consts::TAU;
fn phase(frame: Plane, v: Vec3) -> f64 {
    let x = v.dot(frame.x_axis);
    let y = v.dot(frame.y_axis);
    // Do not create an extra revolution from tiny off-axis representational noise.
    if y.abs() <= 32. * f64::EPSILON * x.abs() {
        if x < 0. {
            std::f64::consts::PI
        } else {
            0.
        }
    } else {
        y.atan2(x).rem_euclid(TURN)
    }
}
fn linear(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: UNIT,
    }
}
// In canonical periodic trims, the surface lies to the left of traversal.
// A generatrix travelled upwards therefore occupies u=2π, not u=0.
// The rule concerns geometry and sense, not the order or names of entities.
fn trim(s: &Surface3D, e: &Edge, o: Orientation, face: Orientation) -> R<PCurve2D> {
    if let Surface3D::NurbsSurface { surface } = s {
        return natural_trim(surface, e, o);
    }
    let fw = o == Orientation::Forward;
    let directed = |a, b| if fw { linear(a, b) } else { linear(b, a) };
    match (s, &e.curve) {
        (Surface3D::Plane { frame }, Curve3D::Line { start, end }) => Ok(directed(
            projected(*frame, *start)?,
            projected(*frame, *end)?,
        )),
        (Surface3D::Plane { frame }, Curve3D::NurbsCurve { curve }) => {
            // Affine projection commutes with homogeneous B-spline evaluation.
            // Check every control, not merely the endpoints or samples.
            curve.validate()?;
            let (u0, u1) = curve.domain();
            check(
                !curve.closed
                    && !curve.control_points.is_empty()
                    && curve.knots.iter().take(curve.degree + 1).all(|v| *v == u0)
                    && curve
                        .knots
                        .iter()
                        .rev()
                        .take(curve.degree + 1)
                        .all(|v| *v == u1),
                "planar spline trim must be full and clamped",
            )?;
            let reversed;
            let c = if fw {
                curve
            } else {
                reversed = curve.reverse();
                reversed.validate()?;
                &reversed
            };
            let control_points = c
                .control_points
                .iter()
                .map(|p| {
                    Ok(WeightedUv {
                        position: projected(*frame, p.pos)?,
                        weight: p.weight,
                    })
                })
                .collect::<R<Vec<_>>>()?;
            Ok(PCurve2D::NurbsCurve {
                degree: c.degree,
                knots: c.knots.clone(),
                control_points,
                domain: e.domain,
            })
        }
        (Surface3D::Plane { frame }, Curve3D::Circle { frame: c, radius }) => {
            let center = projected(*frame, c.origin)?;
            check(
                frame.x_axis == c.x_axis && frame.y_axis == c.y_axis,
                "noncanonical circle on plane requires explicit 2D trim",
            )?;
            Ok(PCurve2D::Arc {
                center,
                radius: *radius,
                angles: e.domain,
                reversed: !fw,
            })
        }
        (
            Surface3D::Cylinder { frame, .. }
            | Surface3D::Cone {
                apex_frame: frame, ..
            },
            Curve3D::Line { start, end },
        ) => {
            let a = (*start - frame.origin).dot(frame.normal);
            let b = (*end - frame.origin).dot(frame.normal);
            let uphill = (b > a) == fw;
            let radial =
                |v: Vec3| v - frame.origin - frame.normal * ((v - frame.origin).dot(frame.normal));
            let (r1, r2) = (radial(*start), radial(*end));
            let phase = phase(*frame, if r1.length() > r2.length() { r1 } else { r2 });
            let u = phase
                + if uphill == (face == Orientation::Forward) {
                    TURN
                } else {
                    0.
                };
            Ok(directed([u, a], [u, b]))
        }
        (
            Surface3D::Cylinder { frame, .. }
            | Surface3D::Cone {
                apex_frame: frame, ..
            },
            Curve3D::Circle { frame: c, .. },
        ) => {
            let h = (c.origin - frame.origin).dot(frame.normal);
            if c.x_axis == frame.x_axis && c.y_axis == frame.y_axis {
                Ok(directed([e.domain.min, h], [e.domain.max, h]))
            } else if matches!(s, Surface3D::Cone { .. })
                && c.x_axis == frame.x_axis
                && c.y_axis == -frame.y_axis
                && c.normal == -frame.normal
                && e.domain.min == 0.
                && e.domain.max == TURN
            {
                Ok(directed([TURN, h], [0., h]))
            } else {
                Err(err("noncanonical axial ring"))
            }
        }
        (
            Surface3D::Sphere { frame, radius },
            Curve3D::Circle {
                frame: c,
                radius: r,
            },
        ) => {
            check(
                c == frame && radius == r,
                "sphere limited to equator trimming",
            )?;
            Ok(directed([0., 0.], [TURN, 0.]))
        }
        (
            Surface3D::Torus {
                frame,
                major_radius,
                minor_radius,
            },
            Curve3D::Circle {
                frame: c,
                radius: r,
            },
        ) => {
            if c == frame && *r == major_radius + minor_radius {
                let v = if fw == (face == Orientation::Forward) {
                    0.
                } else {
                    TURN
                };
                return Ok(directed([0., v], [TURN, v]));
            }
            check(
                c.origin == frame.origin + frame.x_axis * (*major_radius)
                    && c.x_axis == frame.x_axis
                    && c.y_axis == frame.normal
                    && *r == *minor_radius,
                "not a natural torus seam",
            )?;
            let u = if fw == (face == Orientation::Forward) {
                TURN
            } else {
                0.
            };
            Ok(directed([u, 0.], [u, TURN]))
        }
        _ => Err(err("unsupported edge/surface trimming combination")),
    }
}
fn d_plane_support(d: &Data, id: u64, scale: f64) -> R<Surface3D> {
    let a = d.args(id, "PLANE", 2)?;
    let ax = a[1].id()?;
    let mut frame = d.frame(ax, scale)?;
    let axis = d.args(ax, "AXIS2_PLACEMENT_3D", 4)?;
    let x_raw = d.triple(axis[3].id()?, "DIRECTION")?;
    let z_raw = d.triple(axis[2].id()?, "DIRECTION")?;
    let x = x_raw.normalize();
    // STEP projects the reference direction onto the normal plane. An
    // exactly orthogonal signed cardinal unit direction is already that
    // projection; two cross products can change it by one ULP on a skew wall.
    let signed_axis = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
        .into_iter()
        .any(|u| x == u || x == u * -1.);
    let authored_cardinal = [x_raw.x, x_raw.y, x_raw.z]
        .iter()
        .filter(|&&v| v != 0.)
        .count()
        == 1;
    if signed_axis && authored_cardinal && x.dot(z_raw) == 0. {
        frame.x_axis = x;
    }
    Ok(Surface3D::Plane {
        frame: RigidPlacement::try_from(frame)?.frame(),
    })
}
fn support(d: &Data, id: u64, scale: f64) -> R<Surface3D> {
    let v = d.get(id)?;
    if v.is("B_SPLINE_SURFACE_WITH_KNOTS") || matches!(v, Val::List(_)) {
        return Ok(Surface3D::NurbsSurface {
            surface: natural_surface(d, id, scale)?,
        });
    }
    let Val::Call(k, a) = v else {
        return Err(err("unsupported complex surface"));
    };
    let arity = match k.as_str() {
        "PLANE" => 2,
        "SPHERICAL_SURFACE" | "CYLINDRICAL_SURFACE" => 3,
        "CONICAL_SURFACE" | "TOROIDAL_SURFACE" => 4,
        _ => return Err(err("unsupported supporting surface")),
    };
    check(a.len() == arity, "invalid surface fields")?;
    let frame = d.frame(a[1].id()?, scale)?;
    Ok(match k.as_str() {
        "PLANE" => Surface3D::Plane { frame },
        "SPHERICAL_SURFACE" => Surface3D::Sphere {
            frame,
            radius: a[2].real()? * scale,
        },
        "CYLINDRICAL_SURFACE" => Surface3D::Cylinder {
            frame,
            radius: a[2].real()? * scale,
        },
        "CONICAL_SURFACE" => {
            check(a[2].real()? == 0., "cone placement not at apex")?;
            Surface3D::Cone {
                apex_frame: frame,
                semi_angle: a[3].real()?,
            }
        }
        _ => Surface3D::Torus {
            frame,
            major_radius: a[2].real()? * scale,
            minor_radius: a[3].real()? * scale,
        },
    })
}
fn knot_lists(ks: &[f64]) -> (String, String) {
    let mut vals = vec![];
    let mut counts = Vec::<usize>::new();
    for &v in ks {
        if vals.last() == Some(&v) {
            if let Some(n) = counts.last_mut() {
                *n += 1
            }
        } else {
            vals.push(v);
            counts.push(1)
        }
    }
    (
        counts
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(","),
        vals.into_iter().map(real).collect::<Vec<_>>().join(","),
    )
}
fn expand_knots(m: &Val, k: &Val, expect: usize) -> R<Vec<f64>> {
    let a = m.list()?;
    let b = k.list()?;
    check(a.len() == b.len() && !a.is_empty(), "knot count mismatch")?;
    let mut out = Vec::new();
    for (i, val) in a.iter().zip(b) {
        let n = i
            .atom()?
            .parse::<usize>()
            .map_err(|_| err("invalid knot multiplicity"))?;
        let v = val.real()?;
        check(
            n > 0 && n <= expect - out.len() && out.last().is_none_or(|t| *t < v),
            "invalid knot count or order",
        )?;
        out.extend(std::iter::repeat_n(v, n))
    }
    check(out.len() == expect, "wrong expanded knot length")?;
    Ok(out)
}
fn parts<'a>(p: &'a [Val], k: &str, n: usize) -> R<&'a [Val]> {
    let mut it = p.iter().filter(|v| v.is(k));
    let v = it.next().ok_or_else(|| err(format!("missing {k}")))?;
    check(it.next().is_none(), "repeated complex constituent")?;
    v.args(k, n)
}
fn spline_curve(d: &Data, id: u64, scale: f64, uv: bool) -> R<crate::NurbsCurve> {
    spline_curve_xyz(d, id, scale, uv, |p| {
        Ok(d.triple(p, "CARTESIAN_POINT")? * scale)
    })
}
fn spline_curve_xyz(
    d: &Data,
    id: u64,
    scale: f64,
    uv: bool,
    xyz: impl Fn(u64) -> R<Vec3>,
) -> R<crate::NurbsCurve> {
    let item = d.get(id)?;
    let (base, knots, weights) = if item.is("B_SPLINE_CURVE_WITH_KNOTS") {
        let a = item.args("B_SPLINE_CURVE_WITH_KNOTS", 9)?;
        (&a[1..6], &a[6..], None)
    } else {
        let p = item.list()?;
        check(p.len() == 7, "unsupported complex curve")?;
        parts(p, "BOUNDED_CURVE", 0)?;
        parts(p, "CURVE", 0)?;
        parts(p, "GEOMETRIC_REPRESENTATION_ITEM", 0)?;
        parts(p, "REPRESENTATION_ITEM", 1)?[0].string()?;
        (
            parts(p, "B_SPLINE_CURVE", 5)?,
            parts(p, "B_SPLINE_CURVE_WITH_KNOTS", 3)?,
            Some(parts(p, "RATIONAL_B_SPLINE_CURVE", 1)?[0].list()?),
        )
    };
    let deg = base[0]
        .atom()?
        .parse::<usize>()
        .map_err(|_| err("bad curve degree"))?;
    let points = base[1].list()?;
    check(
        deg > 0
            && deg < points.len()
            && base[3].atom()? == ".F."
            && matches!(base[4].atom()?, ".F." | ".U."),
        "requires open B-Spline curve",
    )?;
    let ks = expand_knots(&knots[0], &knots[1], points.len() + deg + 1)?;
    if let Some(w) = weights {
        check(w.len() == points.len(), "weight count mismatch")?
    }
    let cp = points
        .iter()
        .enumerate()
        .map(|(i, x)| {
            Ok(crate::ControlPoint::new(
                if uv {
                    let r = d.args(x.id()?, "CARTESIAN_POINT", 2)?[1].list()?;
                    check(r.len() == 2, "pcurve must have 2D controls")?;
                    Vec3::new(r[0].real()? * scale, r[1].real()? * scale, 0.)
                } else {
                    xyz(x.id()?)?
                },
                weights.map(|w| w[i].real()).transpose()?.unwrap_or(1.),
            ))
        })
        .collect::<R<Vec<_>>>()?;
    Ok(crate::NurbsCurve::new(deg, ks, cp, false)?)
}
fn write_curve(w: &mut Writer, c: &crate::NurbsCurve, uv: bool) -> R<u64> {
    c.validate()?;
    check(!c.closed, "closed spline trim requires explicit seam")?;
    let pts = c
        .control_points
        .iter()
        .map(|p| {
            if uv {
                Ok(w.put(format!(
                    "CARTESIAN_POINT('',({},{}))",
                    real(p.pos.x),
                    real(p.pos.y)
                )))
            } else {
                w.triple("CARTESIAN_POINT", p.pos)
            }
        })
        .collect::<R<Vec<_>>>()?;
    let (m, k) = knot_lists(&c.knots);
    let base = format!("{},({}),.UNSPECIFIED.,.F.,.U.", c.degree, refs(&pts));
    let knots = format!("({m}),({k}),.UNSPECIFIED.");
    Ok(if c.control_points.iter().all(|x| x.weight == 1.) {
        w.put(format!("B_SPLINE_CURVE_WITH_KNOTS('',{base},{knots})"))
    } else {
        let weights = c
            .control_points
            .iter()
            .map(|x| real(x.weight))
            .collect::<Vec<_>>()
            .join(",");
        w.put(format!("(BOUNDED_CURVE()B_SPLINE_CURVE({base})B_SPLINE_CURVE_WITH_KNOTS({knots})CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({weights}))REPRESENTATION_ITEM(''))"))
    })
}
// The coordinates of a native planar chart are both lengths; a cylinder
// chart's first coordinate is an angle and its second coordinate a length.
// Do not infer the units from face names, or from the 2D coordinate count.
enum StepTrim2d {
    Spline(crate::NurbsCurve),
    RuledIso {
        start: [f64; 2],
        end: [f64; 2],
        domain: ParameterRange,
    },
    CylinderLine {
        anchor: [f64; 2],
        axis: usize,
    },
    ConeLine {
        anchor: [f64; 2],
        axis: usize,
    },
    PlanarCircle {
        center: [f64; 2],
        radius: f64,
    },
    SweepLine {
        start: [f64; 2],
        end: [f64; 2],
    },
    FiniteArc {
        center: [f64; 2],
        radius: f64,
        angles: ParameterRange,
        reverse_basis: bool,
    },
}
fn pair(d: &Data, id: u64, kind: &str) -> R<[f64; 2]> {
    let a = d.args(id, kind, 2)?[1].list()?;
    let [u, v] = a else {
        return Err(err("expected exactly two chart coordinates"));
    };
    Ok([u.real()?, v.real()?])
}
fn finite_arc(range: ParameterRange) -> R<()> {
    check(
        range.min.is_finite()
            && range.max.is_finite()
            && range.min >= 0.
            && range.max <= TURN
            && range.max > range.min
            && range.max - range.min < TURN,
        "finite arc needs a finite increasing interval within one nonwrapped turn",
    )
}
// The outer advanced edge is SURFACE_CURVE, not TRIMMED_CURVE. Both its
// model curve and the explicit pcurve are bounded arcs with the same locus.
fn directed_arc(d: &Data, id: u64) -> R<(u64, ParameterRange, bool)> {
    let t = d.args(id, "TRIMMED_CURVE", 6)?;
    let reverse = t[4].sense()? == Orientation::Reversed;
    check(
        t[5].atom()? == ".PARAMETER.",
        "finite circle trim requires PARAMETER master",
    )?;
    let param = |v: &Val| -> R<f64> {
        let a = v.list()?;
        let [p] = a else {
            return Err(err("expected exactly one finite-arc trim value"));
        };
        p.args("PARAMETER_VALUE", 1)?[0].real()
    };
    let (first, last) = (param(&t[2])?, param(&t[3])?);
    let (min, max) = if reverse {
        (last, first)
    } else {
        (first, last)
    };
    let angles = ParameterRange { min, max };
    finite_arc(angles)?;
    Ok((t[1].id()?, angles, reverse))
}
fn trimmed_arc(d: &Data, id: u64) -> R<(u64, ParameterRange)> {
    let (basis, angles, reverse) = directed_arc(d, id)?;
    check(!reverse, "reversed finite model curve is unsupported")?;
    Ok((basis, angles))
}
fn put_trimmed_arc(w: &mut Writer, circle: u64, angles: ParameterRange) -> R<u64> {
    finite_arc(angles)?;
    Ok(w.put(format!(
        "TRIMMED_CURVE('',#{circle},(PARAMETER_VALUE({})),(PARAMETER_VALUE({})),.T.,.PARAMETER.)",
        real(angles.min),
        real(angles.max)
    )))
}
fn chart_circle(d: &Data, id: u64, scale: f64) -> R<([f64; 2], f64)> {
    let a = d.args(id, "CIRCLE", 3)?;
    let f = d.args(a[1].id()?, "AXIS2_PLACEMENT_2D", 3)?;
    let p = pair(d, f[1].id()?, "CARTESIAN_POINT")?;
    let q = pair(d, f[2].id()?, "DIRECTION")?;
    check(
        q[0] > 0. && q[1] == 0.,
        "noncanonical planar pcurve circle parameter direction",
    )?;
    Ok(([p[0] * scale, p[1] * scale], a[2].real()? * scale))
}
fn use_finite_arc(
    center: [f64; 2],
    radius: f64,
    angles: ParameterRange,
    e: &Edge,
    s: &Surface3D,
    o: Orientation,
) -> R<PCurve2D> {
    let (
        Surface3D::Plane { frame },
        Curve3D::Arc {
            frame: c,
            radius: r,
            angles: a,
        },
    ) = (s, &e.curve)
    else {
        return Err(err("finite arc pcurve requires a planar circular edge"));
    };
    check(
        frame.x_axis == c.x_axis
            && frame.y_axis == c.y_axis
            && angles == *a
            && angles == e.domain
            && radius == *r
            && center == projected(*frame, c.origin)?,
        "finite arc chart does not agree with the directed model edge",
    )?;
    Ok(PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed: o == Orientation::Reversed,
    })
}

fn trimmed_line_refs(d: &Data, id: u64) -> R<([u64; 2], u64)> {
    let a = d.args(id, "TRIMMED_CURVE", 6)?;
    check(
        a[4].sense()? == Orientation::Forward && a[5].atom()? == ".CARTESIAN.",
        "swept generator requires forward CARTESIAN line trims",
    )?;
    let refs = |v: &Val| -> R<u64> {
        let p = v.refs()?;
        let [n] = p.as_slice() else {
            return Err(err("line trim requires one Cartesian point per end"));
        };
        Ok(*n)
    };
    let basis = a[1].id()?;
    let l = d.args(basis, "LINE", 3)?;
    check(
        d.args(l[2].id()?, "VECTOR", 3)?[2].real()? > 0.,
        "nonpositive line speed",
    )?;
    Ok(([refs(&a[2])?, refs(&a[3])?], basis))
}
fn chart_line(d: &Data, id: u64) -> R<([f64; 2], [f64; 2])> {
    let ([p, q], basis) = trimmed_line_refs(d, id)?;
    let (start, end) = (
        pair(d, p, "CARTESIAN_POINT")?,
        pair(d, q, "CARTESIAN_POINT")?,
    );
    let l = d.args(basis, "LINE", 3)?;
    let anchor = pair(d, l[1].id()?, "CARTESIAN_POINT")?;
    let v = d.args(l[2].id()?, "VECTOR", 3)?;
    let dir = pair(d, v[1].id()?, "DIRECTION")?;
    let delta = [end[0] - start[0], end[1] - start[1]];
    let axis = if delta[0] > 0. && delta[1] == 0. {
        0
    } else if delta[1] > 0. && delta[0] == 0. {
        1
    } else {
        return Err(err(
            "swept chart line must be positive horizontal or vertical",
        ));
    };
    check(
        start == anchor && dir[axis] > 0. && dir[1 - axis] == 0.,
        "swept chart endpoints disagree with their line basis",
    )?;
    Ok((start, end))
}
fn put_trimmed_line(w: &mut Writer, basis: u64, start: u64, end: u64) -> u64 {
    w.put(format!(
        "TRIMMED_CURVE('',#{basis},(#{start}),(#{end}),.T.,.CARTESIAN.)"
    ))
}
fn put_chart_line(w: &mut Writer, start: [f64; 2], end: [f64; 2]) -> R<u64> {
    let du = end[0] - start[0];
    let dv = end[1] - start[1];
    check(
        start.into_iter().chain(end).all(f64::is_finite)
            && ((du > 0. && dv == 0.) || (dv > 0. && du == 0.)),
        "unsupported swept chart segment",
    )?;
    let p = w.put(format!(
        "CARTESIAN_POINT('',({},{}))",
        real(start[0]),
        real(start[1])
    ));
    let q = w.put(format!(
        "CARTESIAN_POINT('',({},{}))",
        real(end[0]),
        real(end[1])
    ));
    let dir = w.put(if du > 0. {
        "DIRECTION('',(1.,0.))"
    } else {
        "DIRECTION('',(0.,1.))"
    });
    let v = w.put(format!("VECTOR('',#{dir},{})", real(du.max(dv))));
    let l = w.put(format!("LINE('',#{p},#{v})"));
    Ok(put_trimmed_line(w, l, p, q))
}
fn normal_quarter(angles: ParameterRange, frame: Plane, delta: Vec3) -> R<f64> {
    let height = delta.dot(frame.normal);
    check(
        angles.min == 0.
            && angles.max == std::f64::consts::FRAC_PI_2
            && height.is_finite()
            && height > 0.
            && delta == frame.normal * height,
        "swept STEP profile admits only a nonperiodic outward normal quarter-circle",
    )?;
    Ok(height)
}
// The swept surface inherits the principal U domain of its STEP CIRCLE.
// A native hole wall can instead use the unique reflected signed chart.
// The extrusion vector disambiguates the two, not names or edge order.
fn reflected_chart(d: &Data, id: u64, scale: f64, d_void: bool) -> R<bool> {
    let a = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
    let c = d.args(a[1].id()?, "CIRCLE", 3)?;
    let frame = d.frame(c[1].id()?, scale)?;
    let v = d.args(a[2].id()?, "VECTOR", 3)?;
    let dir = d.triple(v[1].id()?, "DIRECTION")?.normalize();
    if d_void {
        let normal_height = dir.dot(frame.normal) * (v[2].real()? * scale);
        check(
            normal_height.is_finite() && normal_height.abs() > 1e-9,
            "D slab extrusion does not separate the caps",
        )?;
        Ok(normal_height < 0.)
    } else if dir == frame.normal {
        Ok(false)
    } else if dir == frame.normal * -1. {
        Ok(true)
    } else {
        Err(err("expected normal or reflected normal extrusion"))
    }
}
fn native_chart_u(x: f64, reflected: bool) -> R<f64> {
    // Validate the literal value BEFORE conversion. Shifting a nearby
    // value can erase a small discrepancy or conflate opposite cut rails.
    use std::f64::consts::PI;
    if x == 0. {
        Ok(if reflected { -TURN } else { 0. })
    } else if x == PI {
        Ok(if reflected { -PI } else { PI })
    } else if x == TURN {
        Ok(if reflected { -0.0 } else { TURN })
    } else {
        Err(err("nonprincipal or off-corner round-void wall coordinate"))
    }
}
// Only these four literal chart intervals are admitted for a two-wall
// circular hole. A guessed modulo shift would hide a cut in the UV loop.
fn principal_half(range: ParameterRange) -> R<ParameterRange> {
    use std::f64::consts::PI;
    let (a, b) = (range.min, range.max);
    if (a, b) == (-TURN, -PI) || (a, b) == (0., PI) {
        Ok(ParameterRange { min: 0., max: PI })
    } else if (a, b) == (-PI, 0.) || (a, b) == (PI, TURN) {
        Ok(ParameterRange { min: PI, max: TURN })
    } else {
        Err(err(
            "expected an explicit principal or mirrored semicircle chart",
        ))
    }
}
// Cardinal endpoints have one literal spelling in an admitted quarter
// chart; table lookup must happen before any arithmetic could erase a
// perturbed endpoint. STEP CIRCLE never uses the reflected negative domain.
const STEP_QUARTER_GRID: [f64; 5] = [
    0.,
    std::f64::consts::FRAC_PI_2,
    std::f64::consts::PI,
    3. * std::f64::consts::FRAC_PI_2,
    TURN,
];
const REFLECTED_QUARTER_GRID: [f64; 5] = [
    -TURN,
    -3. * std::f64::consts::FRAC_PI_2,
    -std::f64::consts::PI,
    -std::f64::consts::FRAC_PI_2,
    -0.,
];
fn principal_quarter(range: ParameterRange) -> R<ParameterRange> {
    for (i, principal) in STEP_QUARTER_GRID.windows(2).enumerate() {
        if [range.min, range.max] == principal
            || [range.min, range.max] == REFLECTED_QUARTER_GRID[i..=i + 1]
        {
            return Ok(ParameterRange {
                min: principal[0],
                max: principal[1],
            });
        }
    }
    Err(err("expected a cardinal quarter-circle interval"))
}
fn native_quarter_chart_u(x: f64, reflected: bool) -> R<f64> {
    let k = STEP_QUARTER_GRID
        .iter()
        .position(|&v| v == x)
        .ok_or_else(|| err("nonprincipal or noncardinal rounded-void chart coordinate"))?;
    Ok(if reflected {
        REFLECTED_QUARTER_GRID[k]
    } else {
        STEP_QUARTER_GRID[k]
    })
}

fn swept_support(
    d: &Data,
    id: u64,
    scale: f64,
    round_void: bool,
    rounded_void: bool,
    d_void: bool,
    uv: impl Iterator<Item = ([f64; 2], [f64; 2])>,
) -> R<Surface3D> {
    let a = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
    let circle = d.args(a[1].id()?, "CIRCLE", 3)?;
    let frame = d.frame(circle[1].id()?, scale)?;
    let radius = circle[2].real()? * scale;
    let vec = d.args(a[2].id()?, "VECTOR", 3)?;
    let mag = vec[2].real()? * scale;
    check(
        radius.is_finite() && radius > 0. && mag.is_finite() && mag > 0.,
        "invalid extruded circle radius or magnitude",
    )?;
    let dir = d.triple(vec[1].id()?, "DIRECTION")?.normalize();
    // The source vector direction and magnitude are both authoritative; no
    // inference from the millimetre model coordinates or a cylindrical axis.
    let displacement = dir * mag;
    let mut sides = Vec::with_capacity(4);
    for side in uv {
        check(sides.len() < 4, "surplus swept chart sides")?;
        sides.push(side);
    }
    let angles = if round_void || rounded_void {
        // Derive the literal parameter interval from the horizontal trace,
        // including the signed branch of the U chart. Full endpoints and
        // UV side ownership, not phase guessed from an edge, close this chart.
        let &(p, q) = sides
            .iter()
            .find(|(p, q)| p[1] == 0. && q[1] == 0.)
            .ok_or_else(|| err("missing bottom edge of swept circular arc"))?;
        let angles = ParameterRange {
            min: p[0],
            max: q[0],
        };
        if rounded_void {
            principal_quarter(angles)?;
        } else {
            principal_half(angles)?;
        }
        let expected = if angles.min < 0. {
            frame.normal * -1.
        } else {
            frame.normal
        };
        check(
            if d_void {
                displacement.dot(expected) > 1e-9
            } else {
                dir == expected
            },
            "extrusion vector disagrees with signed circular arc chart",
        )?;
        angles
    } else {
        let angles = ParameterRange {
            min: 0.,
            max: std::f64::consts::FRAC_PI_2,
        };
        normal_quarter(angles, frame, displacement)?;
        check(
            dir == frame.normal,
            "skew or reversed extrusion unsupported",
        )?;
        angles
    };
    let mut flags = [false; 4];
    let (u, w) = (angles.min, angles.max);
    let allowed = [
        ([u, 0.], [w, 0.]),
        ([w, 0.], [w, 1.]),
        ([u, 1.], [w, 1.]),
        ([u, 0.], [u, 1.]),
    ];
    for p in sides {
        let k = allowed
            .iter()
            .position(|x| *x == p)
            .ok_or_else(|| err("explicit swept chart is not a closed parameter rectangle"))?;
        check(!flags[k], "duplicate swept chart side")?;
        flags[k] = true;
    }
    check(flags.into_iter().all(|f| f), "incomplete swept chart")?;
    Ok(Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc {
            frame,
            radius,
            angles,
        },
        displacement,
    })
}

fn parametric_item(d: &Data, id: u64) -> R<u64> {
    let rep = d.args(id, "DEFINITIONAL_REPRESENTATION", 3)?;
    let items = rep[1].refs()?;
    check(
        items.len() == 1,
        "pcurve representation requires a single 2D curve",
    )?;
    let ctx = d.get(rep[2].id()?)?.list()?;
    check(
        ctx.len() == 3,
        "ambiguous dimensional or unit context for trim",
    )?;
    for a in parts(ctx, "REPRESENTATION_CONTEXT", 2)? {
        a.string()?;
    }
    parts(ctx, "PARAMETRIC_REPRESENTATION_CONTEXT", 0)?;
    check(
        parts(ctx, "GEOMETRIC_REPRESENTATION_CONTEXT", 1)?[0].atom()? == "2",
        "expected 2D parametric context",
    )?;
    Ok(items[0])
}

fn read_pcurve(d: &Data, id: u64, scale: f64, panels: &BTreeSet<u64>) -> R<(u64, StepTrim2d)> {
    let pc = d.args(id, "PCURVE", 3)?;
    let surf = pc[1].id()?;
    if panels.contains(&surf) {
        return Ok((
            surf,
            panel_strip::read_iso(d, parametric_item(d, pc[2].id()?)?)?,
        ));
    }
    let surf_kind = d.get(surf)?;
    let conical = surf_kind.is("CONICAL_SURFACE");
    check(
        surf_kind.is("PLANE")
            || surf_kind.is("CYLINDRICAL_SURFACE")
            || conical
            || surf_kind.is("SURFACE_OF_LINEAR_EXTRUSION"),
        "unsupported explicit chart support",
    )?;
    let item = parametric_item(d, pc[2].id()?)?;
    let cv = d.get(item)?;
    let result = if surf_kind.is("CYLINDRICAL_SURFACE") || conical {
        if conical {
            let support = d.args(surf, "CONICAL_SURFACE", 4)?;
            let slope = support[3].real()?;
            check(
                support[2].real()? == 0. && slope > 0. && slope < std::f64::consts::FRAC_PI_2,
                "conical pcurve requires an apex-based cone with a finite positive semi-angle",
            )?;
        }
        let a = cv.args("LINE", 3)?;
        let [u, v] = pair(d, a[1].id()?, "CARTESIAN_POINT")?;
        let vector = d.args(a[2].id()?, "VECTOR", 3)?;
        let speed = vector[2].real()?;
        if conical {
            // The only conical use is .CURVE_3D. with an unbounded UV
            // support line. A positive speed fixes sense, not its locus.
            check(
                speed.is_finite() && speed > 0.,
                "conical pcurve needs finite positive speed",
            )?;
        } else {
            check(
                speed == 1.,
                "cylindrical pcurve requires native positive unit parameter speed",
            )?;
        }
        let q = pair(d, vector[1].id()?, "DIRECTION")?;
        let axis = if q[0] > 0. && q[1] == 0. {
            0
        } else if q[1] > 0. && q[0] == 0. {
            1
        } else {
            return Err(err(if conical {
                "expected axis-aligned positive conical pcurve"
            } else {
                "expected axis-aligned positive cylindrical pcurve"
            }));
        };
        if conical {
            // ISO 10303-42 V is axial length: P = C + V*n +
            // V*tan(semi_angle)*(cos(U)*x + sin(U)*y) at the apex.
            // Do not substitute length along the inclined generatrix.
            StepTrim2d::ConeLine {
                anchor: [u, v * scale],
                axis,
            }
        } else {
            StepTrim2d::CylinderLine {
                anchor: [u, v * scale],
                axis,
            }
        }
    } else if surf_kind.is("SURFACE_OF_LINEAR_EXTRUSION") {
        // U is radians and V is a dimensionless displacement multiplier.
        let (start, end) = chart_line(d, item)?;
        StepTrim2d::SweepLine { start, end }
    } else if cv.is("CIRCLE") {
        let (center, radius) = chart_circle(d, item, scale)?;
        StepTrim2d::PlanarCircle { center, radius }
    } else if cv.is("TRIMMED_CURVE") {
        let (basis, angles, reverse_basis) = directed_arc(d, item)?;
        let (center, radius) = chart_circle(d, basis, scale)?;
        StepTrim2d::FiniteArc {
            center,
            radius,
            angles,
            reverse_basis,
        }
    } else {
        StepTrim2d::Spline(spline_curve(d, item, scale, true)?)
    };
    Ok((surf, result))
}
// Permits only final-digit exchange quantization in length fields; the shared
// validator independently checks the full geometric lift with its metre tolerance.
fn chart_length_close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 64. * f64::EPSILON * a.abs().max(b.abs()).max(1.)
}
fn analytic_trim_matches(
    actual: &StepTrim2d,
    expected: &PCurve2D,
    e: &Edge,
    s: &Surface3D,
    dir: Orientation,
) -> bool {
    match (actual, expected, &e.curve, s) {
        (
            StepTrim2d::CylinderLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Circle { .. },
            Surface3D::Cylinder { radius, .. },
        ) if *axis == 0 && start[1] == end[1] => {
            let p = if dir == Orientation::Forward {
                start
            } else {
                end
            };
            // Bound angle both in radians and in physical units. STEP
            // decimal rounding of a full turn is accepted, not chart shifts.
            (anchor[0] - p[0]).abs() <= 1e-11
                && (anchor[0] - p[0]).abs() * radius <= 1e-9
                && chart_length_close(anchor[1], p[1])
        }
        (
            StepTrim2d::CylinderLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Line { .. },
            Surface3D::Cylinder { radius, .. },
        ) if *axis == 1 && start[0] == end[0] => {
            let (p, q) = if dir == Orientation::Forward {
                (start, end)
            } else {
                (end, start)
            };
            q[1] > p[1]
                && (anchor[0] - p[0]).abs() <= 1e-11
                && (anchor[0] - p[0]).abs() * radius <= 1e-9
                && chart_length_close(anchor[1], p[1])
                && e.domain == UNIT
        }
        (
            StepTrim2d::ConeLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Circle { .. },
            Surface3D::Cone { semi_angle, .. },
        ) if *axis == 0 && start[1] == end[1] => {
            let p = if dir == Orientation::Forward {
                start
            } else {
                end
            };
            let slope = semi_angle.tan();
            let radius = p[1] * slope;
            let du = (anchor[0] - p[0]).abs().next_up();
            let dv = (anchor[1] - p[1]).abs().next_up();
            // A constant V change shifts both the axial position and radius.
            // The sum of the separate distance bounds must fit the budget;
            // a shallow cone can amplify a final-digit axial discrepancy.
            let angular = (du * radius.next_up()).next_up();
            let slanted = (dv * (1. + slope.abs().next_up()).next_up()).next_up();
            radius.is_finite()
                && radius > 0.
                && (anchor[0] - p[0]).abs() <= 1e-11
                && (angular + slanted).next_up() <= 1e-9
                && chart_length_close(anchor[1], p[1])
        }
        (
            StepTrim2d::ConeLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Line { .. },
            Surface3D::Cone { semi_angle, .. },
        ) if *axis == 1 && start[0] == end[0] => {
            let (p, q) = if dir == Orientation::Forward {
                (start, end)
            } else {
                (end, start)
            };
            // U agreement must hold at the largest radius, not just
            // at the coincident apex where every meridian meets.
            let radius = q[1] * semi_angle.tan();
            p[1] == 0.
                && q[1] > p[1]
                && radius.is_finite()
                && radius > 0.
                && (anchor[0] - p[0]).abs() <= 1e-11
                && (anchor[0] - p[0]).abs() * radius <= 1e-9
                && chart_length_close(anchor[1], p[1])
                && e.domain == UNIT
        }
        (
            StepTrim2d::PlanarCircle { center, radius: r },
            PCurve2D::Arc {
                center: c,
                radius: r0,
                ..
            },
            Curve3D::Circle { .. },
            Surface3D::Plane { .. },
        ) => {
            r.is_finite()
                && *r > 0.
                && c.iter()
                    .zip(center)
                    .all(|(a, b)| chart_length_close(*a, *b))
                && chart_length_close(*r, *r0)
        }
        _ => false,
    }
}

// ISO 10303-42 surface_curve carries curves in edge-forward sense; an
// ORIENTED_EDGE supplies the coedge sense. In the admitted planar profile,
// sharing the same positive rational basis makes the maximum lifted control
// residual an upper bound on the geometric disagreement over the entire trim.
fn authored_trim(
    pc: &crate::NurbsCurve,
    edge: &Edge,
    s: &Surface3D,
    orientation: Orientation,
) -> R<PCurve2D> {
    let (Surface3D::Plane { frame }, Curve3D::NurbsCurve { curve }) = (s, &edge.curve) else {
        return Err(err("explicit pcurve on unsupported edge or support"));
    };
    check(
        curve.degree == pc.degree
            && curve.knots == pc.knots
            && curve.control_points.len() == pc.control_points.len(),
        "pcurve and model spline use different bases",
    )?;
    let (lo, hi) = pc.domain();
    check(
        !pc.closed
            && pc.knots.iter().take(pc.degree + 1).all(|x| *x == lo)
            && pc.knots.iter().rev().take(pc.degree + 1).all(|x| *x == hi),
        "explicit pcurve requires clamped full edge domain",
    )?;
    for (p, q) in curve.control_points.iter().zip(&pc.control_points) {
        check(
            p.weight == q.weight && frame.point_at(q.pos.x, q.pos.y).distance(p.pos) <= 1e-9,
            "pcurve does not match model spline over full control net",
        )?;
    }
    let c = if orientation == Orientation::Forward {
        pc.clone()
    } else {
        pc.reverse()
    };
    c.validate()?;
    Ok(PCurve2D::NurbsCurve {
        degree: c.degree,
        knots: c.knots,
        domain: edge.domain,
        control_points: c
            .control_points
            .iter()
            .map(|q| WeightedUv {
                position: [q.pos.x, q.pos.y],
                weight: q.weight,
            })
            .collect(),
    })
}
fn natural_trim(s: &crate::NurbsSurface, e: &Edge, o: Orientation) -> R<PCurve2D> {
    let (u, v) = (s.domain_u(), s.domain_v());
    let uv = [[u.0, v.0], [u.1, v.0], [u.1, v.1], [u.0, v.1]];
    let (a, b) = match &e.curve {
        Curve3D::Line { start, end } => (*start, *end),
        Curve3D::NurbsCurve { curve } => (curve.start_point(), curve.end_point()),
        _ => return Err(err("unsupported natural trim")),
    };
    let corners = [
        s.control_points[0].pos,
        s.control_points[(s.num_u - 1) * s.num_v].pos,
        s.control_points[s.num_u * s.num_v - 1].pos,
        s.control_points[s.num_v - 1].pos,
    ];
    let match_corner = |point: Vec3| -> R<usize> {
        let mut matches = corners
            .iter()
            .enumerate()
            .filter(|(_, c)| c.distance(point) <= 1e-9);
        let i = matches
            .next()
            .ok_or_else(|| err("non-natural NURBS trim endpoint"))?
            .0;
        check(matches.next().is_none(), "ambiguous NURBS trim endpoints")?;
        Ok(i)
    };
    let (i, j) = (match_corner(a)?, match_corner(b)?);
    check(
        (i + 1) % 4 == j || (j + 1) % 4 == i,
        "edge crosses rather than bounds patch",
    )?;
    // This proposes the parameter-side only. Before returning a body the shared
    // validator compares bases, knots, controls and weights across its full length.
    Ok(if o == Orientation::Forward {
        linear(uv[i], uv[j])
    } else {
        linear(uv[j], uv[i])
    })
}

fn natural_surface(data: &Data, id: u64, scale: f64) -> R<crate::NurbsSurface> {
    natural_surface_xyz(data, id, |p| Ok(data.triple(p, "CARTESIAN_POINT")? * scale))
}
fn natural_surface_xyz(
    data: &Data,
    id: u64,
    xyz: impl Fn(u64) -> R<Vec3>,
) -> R<crate::NurbsSurface> {
    let value = data.get(id)?;
    let (base, knots, weight) = if value.is("B_SPLINE_SURFACE_WITH_KNOTS") {
        let a = value.args("B_SPLINE_SURFACE_WITH_KNOTS", 13)?;
        (&a[1..8], &a[8..13], None)
    } else {
        let parts = value.list()?;
        let part = |k: &str, n: usize| -> R<&[Val]> {
            let mut it = parts.iter().filter(|v| v.is(k));
            let v = it.next().ok_or_else(|| err(format!("missing {k}")))?;
            check(it.next().is_none(), "repeated complex constituent")?;
            v.args(k, n)
        };
        check(parts.len() == 7, "unknown complex surface subtype")?;
        part("BOUNDED_SURFACE", 0)?;
        part("SURFACE", 0)?;
        part("GEOMETRIC_REPRESENTATION_ITEM", 0)?;
        part("REPRESENTATION_ITEM", 1)?[0].string()?;
        (
            part("B_SPLINE_SURFACE", 7)?,
            part("B_SPLINE_SURFACE_WITH_KNOTS", 5)?,
            Some(&part("RATIONAL_B_SPLINE_SURFACE", 1)?[0]),
        )
    };
    let count =
        |v: &Val| -> R<usize> { v.atom()?.parse().map_err(|_| err("invalid spline count")) };
    let du = count(&base[0])?;
    let dv = count(&base[1])?;
    let rows = base[2].list()?;
    check(!rows.is_empty(), "empty surface control grid")?;
    let nu = rows.len();
    let nv = rows[0].list()?.len();
    check(
        du > 0 && dv > 0 && du < nu && dv < nv,
        "invalid spline degree",
    )?;
    let ku = expand_knots(&knots[0], &knots[2], nu + du + 1)?;
    let kv = expand_knots(&knots[1], &knots[3], nv + dv + 1)?;
    check(
        matches!(base[4].atom()?, ".F." | ".U.")
            && matches!(base[5].atom()?, ".F." | ".U.")
            && matches!(base[6].atom()?, ".F." | ".U."),
        "closed/self-intersecting NURBS outside natural patch profile",
    )?;
    let weights = weight.map(Val::list).transpose()?;
    if let Some(w) = weights {
        check(w.len() == nu, "invalid rational surface row count")?;
    }
    let mut cp = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let pts = row.list()?;
        check(pts.len() == nv, "ragged spline net")?;
        let ws = weights.map(|w| w[i].list()).transpose()?;
        if let Some(w) = ws {
            check(w.len() == nv, "ragged weights")?
        }
        for (j, pt) in pts.iter().enumerate() {
            let p = xyz(pt.id()?)?;
            let w = ws.map(|t| t[j].real()).transpose()?.unwrap_or(1.);
            cp.push(crate::ControlPoint::new(p, w));
        }
    }
    Ok(crate::NurbsSurface::new(du, dv, ku, kv, nu, nv, cp)?)
}

fn spline_entity(w: &mut Writer, s: &crate::NurbsSurface) -> R<u64> {
    // The public Rust fields can be assembled without invoking the constructor.
    // Validate their shape without trusting caller-provided grid arithmetic.
    check(
        s.num_u.checked_mul(s.num_v) == Some(s.control_points.len())
            && s.degree_u > 0
            && s.degree_u < s.num_u
            && s.degree_v > 0
            && s.degree_v < s.num_v,
        "invalid B-spline control grid dimensions or degrees",
    )?;
    let s = crate::NurbsSurface::new(
        s.degree_u,
        s.degree_v,
        s.knots_u.clone(),
        s.knots_v.clone(),
        s.num_u,
        s.num_v,
        s.control_points.clone(),
    )?;
    let rows = s
        .control_points
        .chunks(s.num_v)
        .map(|r| -> R<String> {
            let ids = r
                .iter()
                .map(|c| w.triple("CARTESIAN_POINT", c.pos))
                .collect::<R<Vec<_>>>()?;
            Ok(format!("({})", refs(&ids)))
        })
        .collect::<R<Vec<_>>>()?
        .join(",");
    let (um, uk) = knot_lists(&s.knots_u);
    let (vm, vk) = knot_lists(&s.knots_v);
    let base = format!(
        "{},{},({rows}),.UNSPECIFIED.,.F.,.F.,.U.",
        s.degree_u, s.degree_v
    );
    let knots = format!("({um}),({vm}),({uk}),({vk}),.UNSPECIFIED.");
    Ok(if s.control_points.iter().all(|p| p.weight == 1.) {
        w.put(format!("B_SPLINE_SURFACE_WITH_KNOTS('',{base},{knots})"))
    } else {
        let weights = s
            .control_points
            .chunks(s.num_v)
            .map(|r| {
                format!(
                    "({})",
                    r.iter()
                        .map(|c| real(c.weight))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        w.put(format!("(BOUNDED_SURFACE()B_SPLINE_SURFACE({base})B_SPLINE_SURFACE_WITH_KNOTS({knots})GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({weights}))REPRESENTATION_ITEM('')SURFACE())"))
    })
}

// Only these two complete half-turns have an unambiguous inverse to the
// principal STEP angles on the reflected circle frame of our round hole.
// Do not recover signed charts by unconditionally reducing modulo a turn.
fn hole_principal(u: ParameterRange) -> Option<ParameterRange> {
    let pi = std::f64::consts::PI;
    if u.min == -TURN && u.max == -pi {
        Some(ParameterRange { min: 0., max: pi })
    } else if u.min == -pi && u.max == 0. {
        Some(ParameterRange { min: pi, max: TURN })
    } else {
        None
    }
}

// STEP points can differ from the endpoints of an explicitly bounded curve
// within the model uncertainty. This profile uses the same metre threshold
// as our emitted STEP geometric context, not the broader shell tolerance.
const ROUNDED_CAP_ENDPOINT_GAP: f64 = 1e-12;

// The cap's standard 2D circle frame and the 3D circle frame have opposite
// Y axes. Native cap parameters therefore negate (and reverse) the signed
// model interval; checking only antipodal endpoints would admit a wrong half.
fn reflected_void_cap_trim(
    center: [f64; 2],
    radius: f64,
    angles: ParameterRange,
    e: &Edge,
    s: &Surface3D,
    o: Orientation,
    rounded_void: bool,
) -> R<PCurve2D> {
    let (
        Surface3D::Plane { frame },
        Curve3D::Arc {
            frame: c,
            radius: r,
            angles: u,
        },
    ) = (s, &e.curve)
    else {
        return Err(err(
            "hole cap requires a planar face and finite circular edge",
        ));
    };
    let reflected = if rounded_void {
        u.min < 0. && principal_quarter(*u).is_ok()
    } else {
        hole_principal(*u).is_some()
    };
    check(
        reflected
            && *u == e.domain
            && angles.min == -u.max
            && angles.max == -u.min
            && frame.x_axis == c.x_axis
            && frame.y_axis * -1. == c.y_axis
            && frame.normal * -1. == c.normal
            && radius == *r
            && center == projected(*frame, c.origin)?,
        "hole cap trim disagrees with lifted model arc phase or radius",
    )?;
    Ok(PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed: o == Orientation::Forward,
    })
}

// An AXIS2_PLACEMENT has no stored Y axis: reading it reconstructs an
// orthonormal X/Y pair by cross products. The sign bit of a zero X component
// can consequently change although the direction is identical. Emit one
// spelling for zero in those direction ratios for a stable STEP document.
fn arc_axis(w: &mut Writer, mut f: Plane, round_void: bool) -> R<u64> {
    if round_void {
        let zero = |v| if v == 0. { 0. } else { v };
        f.x_axis = Vec3::new(zero(f.x_axis.x), zero(f.x_axis.y), zero(f.x_axis.z));
    }
    w.axis(f)
}

fn surface_entity(
    w: &mut Writer,
    s: &Surface3D,
    round_void: bool,
    rounded_void: bool,
    d_void: bool,
) -> R<u64> {
    if let Surface3D::NurbsSurface { surface } = s {
        return spline_entity(w, surface);
    }
    if let Surface3D::ExtrudedSurface {
        profile,
        displacement,
    } = s
    {
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = profile
        else {
            return Err(err("normal wedge requires actual analytic ARC profile"));
        };
        let reflected =
            (round_void && hole_principal(*angles).is_some()) || (rounded_void && angles.min < 0.);
        let dir = if reflected {
            frame.normal * -1.
        } else {
            frame.normal
        };
        let (direction, magnitude) = if d_void && *displacement != dir * displacement.dot(dir) {
            principal_half(*angles)?;
            let h = displacement.dot(dir);
            let mag = displacement.length();
            check(
                h.is_finite() && h > 1e-9 && mag.is_finite() && mag > 0.,
                "D slab displacement cannot be represented by a finite swept vector",
            )?;
            let ratios = Vec3::new(
                displacement.x / mag,
                displacement.y / mag,
                displacement.z / mag,
            );
            check(
                ratios.normalize() * mag == *displacement,
                "STEP D slab swept vector would change its authored displacement",
            )?;
            (ratios, mag)
        } else if round_void || rounded_void {
            if rounded_void {
                principal_quarter(*angles)?;
            } else {
                let pi = std::f64::consts::PI;
                check(
                    reflected
                        || ((angles.min == 0. && angles.max == pi)
                            || (angles.min == pi && angles.max == TURN)),
                    "unsupported through-hole sweep angle",
                )?;
            }
            let h = displacement.dot(dir);
            check(
                h.is_finite() && h > 0. && *displacement == dir * h,
                "hole side must be a normal extrusion",
            )?;
            (dir, h)
        } else {
            (dir, normal_quarter(*angles, *frame, *displacement)?)
        };
        check(
            radius.is_finite() && *radius > 0.,
            "invalid swept-circle radius",
        )?;
        let ax = arc_axis(w, *frame, round_void || rounded_void)?;
        let circle = w.put(format!("CIRCLE('',#{ax},{})", real(*radius)));
        let dir = w.triple("DIRECTION", direction)?;
        let vector = w.put(format!("VECTOR('',#{dir},{})", real(magnitude)));
        return Ok(w.put(format!(
            "SURFACE_OF_LINEAR_EXTRUSION('',#{circle},#{vector})"
        )));
    }
    let (frame, kind, params) = match s {
        Surface3D::Plane { frame } => (*frame, "PLANE", String::new()),
        Surface3D::Cylinder { frame, radius } => {
            (*frame, "CYLINDRICAL_SURFACE", format!(",{}", real(*radius)))
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } => (
            *apex_frame,
            "CONICAL_SURFACE",
            format!(",0.,{}", real(*semi_angle)),
        ),
        Surface3D::Sphere { frame, radius } => {
            (*frame, "SPHERICAL_SURFACE", format!(",{}", real(*radius)))
        }
        Surface3D::Torus {
            frame,
            major_radius,
            minor_radius,
        } => (
            *frame,
            "TOROIDAL_SURFACE",
            format!(",{},{}", real(*major_radius), real(*minor_radius)),
        ),
        _ => return Err(err("unsupported supporting surface")),
    };
    let ax = w.axis(frame)?;
    Ok(w.put(format!("{kind}('',#{ax}{params})")))
}

/// Read one supported metre-, millimetre- or centimetre-based body. Empty STEP
/// topology labels acquire their stable Part 21 instance numbers. Nonempty labels
/// are preserved. Units are resolved from the actual representation context.
/// Ingress certifies shell topology and geometry with a 1e-9 metre tolerance;
/// unsupported trims or shell arrangements remain explicit errors.
pub fn read_step(text: &str) -> R<BrepBodyV2> {
    let d = parse(text)?;
    let open =
        d.0.values()
            .any(|v| v.is("MANIFOLD_SURFACE_SHAPE_REPRESENTATION"));
    let outer =
        d.0.values()
            .any(|v| v.is("ADVANCED_BREP_SHAPE_REPRESENTATION"));
    check(
        open != outer,
        "requires exactly one shell representation kind",
    )?;
    let sealed_box = !open && d.0.values().any(|v| v.is("BREP_WITH_VOIDS"));
    let (rep_kind, body_kind, shell_kind) = if open {
        (
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            "SHELL_BASED_SURFACE_MODEL",
            "OPEN_SHELL",
        )
    } else {
        (
            "ADVANCED_BREP_SHAPE_REPRESENTATION",
            if sealed_box {
                "BREP_WITH_VOIDS"
            } else {
                "MANIFOLD_SOLID_BREP"
            },
            "CLOSED_SHELL",
        )
    };
    let repr = d.args(d.unique(rep_kind)?, rep_kind, 3)?;
    let items = repr[1].refs()?;
    let solid = d.unique(body_kind)?;
    let scale = d.scale(repr[2].id()?)?;
    for &i in &items {
        if i != solid {
            check(
                d.frame(i, scale)? == identity()?.frame(),
                "nonidentity representation placement",
            )?
        }
    }
    check(
        items.iter().filter(|&&id| id == solid).count() == 1,
        "solid absent or repeated in representation",
    )?;
    let sealed_plan = if sealed_box {
        Some(sealed_box_void_plan::certify_source_plan(&d, solid, scale)?)
    } else {
        None
    };
    let a = d.args(solid, body_kind, if sealed_box { 3 } else { 2 })?;
    let shell_id = if open {
        let ids = a[1].refs()?;
        check(ids.len() == 1, "one open shell required")?;
        ids[0]
    } else {
        a[1].id()?
    };
    let shell = d.args(shell_id, shell_kind, 2)?;
    if !open && !sealed_box && charted_solid::source_candidate(&d, shell)? {
        let placement = certify_single_representation(&d, scale, rep_kind, false)?;
        return charted_solid::read(&d, scale, shell_id, BodyId(name(&a[0], solid)?), placement);
    }

    if d.0.values().any(|v| v.is("SURFACE_OF_REVOLUTION")) {
        check(open, "revolved STEP support requires an open shell")?;
        let placement = certify_single_representation(&d, scale, rep_kind, open)?;
        return revolution::read(&d, scale, shell_id, BodyId(name(&a[0], solid)?), placement);
    }
    check(
        !d.0.values().any(|v| v.is("SEAM_EDGE")),
        "SEAM_EDGE requires the supported revolution profile",
    )?;

    if open && affine_sheet::candidate(&d, shell)? {
        let placement = certify_single_representation(&d, scale, rep_kind, open)?;
        return affine_sheet::read(&d, scale, shell_id, BodyId(name(&a[0], solid)?), placement);
    }
    let mut body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId(name(&a[0], solid)?),
        placement: identity()?,
        shells: vec![],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    };
    let mut vertex = BTreeMap::new();
    let mut edge = BTreeMap::new();
    let mut coedge = BTreeMap::new();
    let mut loops = BTreeMap::new();
    let mut faces = BTreeMap::new();
    let mut uses: HashMap<u64, Vec<u64>> = HashMap::new();
    for (&i, v) in &d.0 {
        if v.is("VERTEX_POINT") {
            let a = v.args("VERTEX_POINT", 2)?;
            let p = d.triple(a[1].id()?, "CARTESIAN_POINT")? * scale;
            check(
                [p.x, p.y, p.z].iter().all(|n| n.is_finite()),
                "invalid length conversion",
            )?;
            vertex.insert(
                i,
                Vertex {
                    id: VertexId(name(&a[0], i)?),
                    position: p,
                },
            );
        }
    }
    let mut explicit: HashMap<(u64, u64), Vec<StepTrim2d>> = HashMap::new();
    let mut analytic_edges = BTreeSet::new();
    let mut panel_edges = BTreeSet::new();
    let mut arc_edges = BTreeSet::new();
    let mut sweep_edges = BTreeSet::new();
    let sweep_count =
        d.0.values()
            .filter(|x| x.is("SURFACE_OF_LINEAR_EXTRUSION"))
            .count();
    let mut shell_faces = shell[1].refs()?;
    if let Some(plan) = &sealed_plan {
        check(
            plan.outer.shell == shell_id,
            "sealed box outer owner differs from its solid",
        )?;
        debug_assert!(d.get(plan.wrapper)?.is("ORIENTED_CLOSED_SHELL"));
        shell_faces.extend(plan.void_element.faces.iter().copied());
    }
    let panels = panel_strip::read_supports(&d, open, &shell_faces, scale)?;
    let closed_ridge = !open && !panels.is_empty();
    let mut closed_panel_uses: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut strip_seams = BTreeSet::new();
    // A single swept patch is only a dispatch hint; non-legacy shells
    // must prove complete tangent/rail ownership after decoding.
    let edge_round = sweep_count == 1
        && !open
        && shell_faces.len() > 5
        && shell_faces.iter().all(|&fi| {
            d.args(fi, "ADVANCED_FACE", 4)
                .is_ok_and(|f| f[1].refs().is_ok_and(|bounds| bounds.len() == 1))
        });
    let wedge = sweep_count == 1 && !open && (shell_faces.len() == 5 || edge_round);
    // A count is only a dispatch hint. After geometry validation, certify
    // every independently paired bore and its cap-loop/rail ownership.
    let max_sweep_faces = 2 * super::step_round_void_cert::MAX_ROUND_VOID_HOLES;
    let round_void = !open
        && (2..=max_sweep_faces).contains(&sweep_count)
        && sweep_count.is_multiple_of(2)
        && shell_faces.len() == 6 + sweep_count;
    let rounded_void = !open && sweep_count == 4 && shell_faces.len() == 14;
    let d_void = !open && sweep_count == 3 && shell_faces.len() == 12;
    let capsule = !open && sweep_count == 2 && shell_faces.len() == 6;
    // Four swept walls in this twelve-face shell are a dispatch hint only.
    // Actual outer/circular/rectangular ring ownership is certified below.
    let capsule_mixed = !open && sweep_count == 4 && shell_faces.len() == 12;
    let charted_void = round_void || rounded_void || d_void || capsule || capsule_mixed;
    let raw_positive_z = |v: Vec3| v.x == 0. && v.y == 0. && v.z.is_finite() && v.z > 0.;
    check(
        sweep_count == 0 || wedge || charted_void,
        "unsupported swept STEP shell",
    )?;
    let mut reflected_walls = BTreeMap::new();
    if charted_void {
        for (&id, _) in
            d.0.iter()
                .filter(|(_, v)| v.is("SURFACE_OF_LINEAR_EXTRUSION"))
        {
            if capsule_mixed {
                let sweep = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
                let v = d.args(sweep[2].id()?, "VECTOR", 3)?;
                check(
                    raw_positive_z(d.triple(v[1].id()?, "DIRECTION")?),
                    "mixed capsule sweep requires exact authored +Z direction",
                )?;
            }
            let reflected = reflected_chart(&d, id, scale, d_void)?;
            check(
                !capsule || !reflected,
                "capsule requires positive swept phase",
            )?;
            reflected_walls.insert(id, reflected);
        }
    }
    let mut signed_arc_charts = BTreeMap::new();
    let mut rounded_planar_trims = BTreeMap::new();
    let mut seam_wrappers = BTreeSet::new();
    let mut associated_ids = BTreeSet::new();
    let mut wrappers = BTreeSet::new();
    for (&i, v) in &d.0 {
        if v.is("EDGE_CURVE") {
            let a = v.args("EDGE_CURVE", 5)?;
            let (s, e) = (a[1].id()?, a[2].id()?);
            let start = vertex.get(&s).ok_or_else(|| err("missing start vertex"))?;
            let end = vertex.get(&e).ok_or_else(|| err("missing end vertex"))?;
            let mut gid = a[3].id()?;
            let seam = d.get(gid)?.is("SEAM_CURVE");
            let wrapped = seam || d.get(gid)?.is("SURFACE_CURVE");
            if wrapped {
                let (kind, seen) = if seam {
                    ("SEAM_CURVE", &mut seam_wrappers)
                } else {
                    ("SURFACE_CURVE", &mut wrappers)
                };
                check(seen.insert(gid), "shared curve wrapper unsupported")?;
                let sc = d.args(gid, kind, 4)?;
                let pcs = sc[2].refs()?;
                check(
                    (1..=2).contains(&pcs.len()) && (!seam || pcs.len() == 2),
                    "invalid pcurve association count",
                )?;
                let mut groups = BTreeSet::new();
                let mut analytic_count = 0;
                let mut finite_count = 0;
                let mut sweep_trim_count = 0;
                let mut strip_count = 0;
                let mut all_axial = true;
                let mut has_cone = false;
                let mut masters = Vec::new();
                for id in pcs {
                    check(associated_ids.insert(id), "reused pcurve reference")?;
                    let (surface, mut actual) = read_pcurve(&d, id, scale, &panels)?;
                    let strip = matches!(&actual, StepTrim2d::RuledIso { .. });
                    strip_count += usize::from(strip);
                    let conical = matches!(&actual, StepTrim2d::ConeLine { .. });
                    let axial = conical || matches!(&actual, StepTrim2d::CylinderLine { .. });
                    has_cone |= conical;
                    let finite = matches!(&actual, StepTrim2d::FiniteArc { .. });
                    let sweep = matches!(&actual, StepTrim2d::SweepLine { .. });
                    let analytic =
                        !finite && !sweep && !strip && !matches!(&actual, StepTrim2d::Spline(_));
                    if charted_void {
                        if let StepTrim2d::SweepLine { start, end } = &mut actual {
                            let reflected = *reflected_walls
                                .get(&surface)
                                .ok_or_else(|| err("missing extrusion direction"))?;
                            let decode_u = if rounded_void {
                                native_quarter_chart_u
                            } else {
                                native_chart_u
                            };
                            start[0] = decode_u(start[0], reflected)?;
                            end[0] = decode_u(end[0], reflected)?;
                            if start[1] == end[1] {
                                let range = ParameterRange {
                                    min: start[0],
                                    max: end[0],
                                };
                                if rounded_void {
                                    principal_quarter(range)?;
                                } else {
                                    principal_half(range)?;
                                }
                                check(
                                    signed_arc_charts.insert(i, range).is_none(),
                                    "arc must have a single swept-wall association",
                                )?;
                            }
                        }
                    }
                    sweep_trim_count += usize::from(sweep);
                    finite_count += usize::from(finite);
                    masters.push(axial);
                    analytic_count += usize::from(analytic);
                    all_axial &= axial;
                    groups.insert(surface);
                    explicit.entry((i, surface)).or_default().push(actual);
                }
                let open_cylinder = open
                    && shell_faces.len() == 1
                    && !seam
                    && masters.len() == 1
                    && !has_cone
                    && all_axial;
                if open_cylinder {
                    let m = d.get(sc[1].id()?)?;
                    check(
                        sc[3].atom()? == ".CURVE_3D."
                            && a[4].sense()? == Orientation::Forward
                            && (m.is("TRIMMED_CURVE") || m.is("LINE")),
                        "finite open cylinder requires its actual 3D master",
                    )?;
                    if m.is("TRIMMED_CURVE") {
                        arc_edges.insert(i);
                    }
                    panel_edges.insert(i);
                } else if strip_count > 0 {
                    check(!seam && strip_count==2 && masters.len()==2 && groups==panels
                        && sc[3].atom()?==".CURVE_3D." && a[4].sense()?==Orientation::Forward,
                        "ruled ridge requires two distinct actual surface owners and a forward 3D master")?;
                    strip_seams.insert(i);
                } else if sweep_trim_count > 0 {
                    check(
                        !seam
                            && (if wedge {
                                sweep_trim_count == 1 && finite_count <= 1
                            } else {
                                let has_arc_trace = signed_arc_charts.contains_key(&i);
                                match (sweep_trim_count, finite_count) {
                                    (1, 1) => charted_void && has_arc_trace,
                                    // A circular bore rail joins two swept
                                    // walls. A rounded-rect rail joins a swept
                                    // and planar wall; the latter is projected
                                    // from the same bounded 3D line.
                                    (2, 0) => {
                                        (round_void || d_void || capsule_mixed) && !has_arc_trace
                                    }
                                    (1, 0) => {
                                        (rounded_void || d_void || capsule || capsule_mixed)
                                            && !has_arc_trace
                                    }
                                    _ => false,
                                }
                            })
                            && masters.len() == finite_count + sweep_trim_count
                            && groups.len() == masters.len()
                            && sc[3].atom()? == ".CURVE_3D.",
                        "invalid explicit swept curve associations",
                    )?;
                    sweep_edges.insert(i);
                    if finite_count == 1 {
                        arc_edges.insert(i);
                    }
                } else if finite_count > 0 {
                    check(open && !seam && finite_count==1 && masters.len()==1 && shell_faces.len()==1,
                       "finite arc requires a single proper planar sheet or a bounded normal wedge")?;
                    arc_edges.insert(i);
                } else if analytic_count > 0 {
                    check(
                        analytic_count == 2
                            && (if seam {
                                groups.len() == 1 && all_axial
                            } else {
                                groups.len() == 2 && masters.iter().filter(|&&x| x).count() == 1
                            }),
                        "expected one cylindrical/conical seam or exactly one axial ring/cap pair",
                    )?;
                    analytic_edges.insert(i);
                } else {
                    check(
                        !seam && groups.len() == masters.len(),
                        "ambiguous pcurves on same surface",
                    )?;
                }
                let master = sc[3].atom()?;
                check(
                    match master {
                        ".CURVE_3D." => true,
                        ".PCURVE_S1." => !has_cone && masters.first() == Some(&true),
                        ".PCURVE_S2." => !has_cone && masters.get(1) == Some(&true),
                        _ => false,
                    },
                    "unsupported pcurve master parameterization",
                )?;
                gid = sc[1].id()?;
                if analytic_count > 0 && !open_cylinder {
                    check(
                        d.get(gid)?.is(if seam { "LINE" } else { "CIRCLE" })
                            && a[4].sense()? == Orientation::Forward,
                        "wrong 3D support kind or sense for analytic pcurve",
                    )?;
                }
            }
            let (curve, domain) = if arc_edges.contains(&i) {
                let (basis, principal) = trimmed_arc(&d, gid)?;
                let angles = if charted_void {
                    let authored = signed_arc_charts
                        .remove(&i)
                        .ok_or_else(|| err("missing explicit swept arc chart"))?;
                    let expected = if rounded_void {
                        principal_quarter(authored)?
                    } else {
                        principal_half(authored)?
                    };
                    check(
                        expected == principal,
                        "model arc lies on a different phase than the explicit swept trim",
                    )?;
                    authored
                } else {
                    principal
                };
                let circle = d.args(basis, "CIRCLE", 3)?;
                let frame = d.frame(circle[1].id()?, scale)?;
                let radius = circle[2].real()? * scale;
                check(
                    s != e
                        && a[4].sense()? == Orientation::Forward
                        && radius.is_finite()
                        && radius > 0.,
                    "invalid finite circular edge sense, endpoints or radius",
                )?;
                for (t, pos) in [(angles.min, start.position), (angles.max, end.position)] {
                    check(
                        frame
                            .point_at(radius * t.cos(), radius * t.sin())
                            .distance(pos)
                            <= 1e-9,
                        "finite circular edge disagrees with a topological vertex",
                    )?;
                }
                (
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    },
                    angles,
                )
            } else if sweep_edges.contains(&i) {
                let ([p, q], basis) = trimmed_line_refs(&d, gid)?;
                let (p_raw, q_raw) = (
                    d.triple(p, "CARTESIAN_POINT")?,
                    d.triple(q, "CARTESIAN_POINT")?,
                );
                let (p, q) = (p_raw * scale, q_raw * scale);
                let l = d.args(basis, "LINE", 3)?;
                let anchor_raw = d.triple(l[1].id()?, "CARTESIAN_POINT")?;
                let anchor = anchor_raw * scale;
                let v = d.args(l[2].id()?, "VECTOR", 3)?;
                let dir_raw = d.triple(v[1].id()?, "DIRECTION")?;
                let dir = dir_raw.normalize();
                if capsule_mixed {
                    // Check authored ratios before normalization and endpoints
                    // before metre conversion can round distinct values together.
                    check(
                        raw_positive_z(dir_raw),
                        "mixed capsule rail requires exact authored +Z LINE direction",
                    )?;
                    let vertex_raw = |id| {
                        let a = d.args(id, "VERTEX_POINT", 2)?;
                        d.triple(a[1].id()?, "CARTESIAN_POINT")
                    };
                    check(
                        anchor_raw == p_raw
                            && vertex_raw(s)? == p_raw
                            && vertex_raw(e)? == q_raw
                            && p_raw.x == q_raw.x
                            && p_raw.y == q_raw.y
                            && p_raw.z < q_raw.z,
                        "mixed capsule rail endpoints disagree with the authored +Z LINE",
                    )?;
                }
                check(
                    s != e
                        && p == start.position
                        && q == end.position
                        && p == anchor
                        && a[4].sense()? == Orientation::Forward
                        && dir.distance((q - p).normalize()) <= 1e-12,
                    "trimmed generator does not agree with its two topological endpoints",
                )?;
                if capsule {
                    check(
                        dir == Vec3::unit_z(),
                        "capsule rail requires exact authored +Z LINE direction",
                    )?;
                }
                if d_void {
                    // A relative angle alone can hide a physically displaced long rail.
                    let delta = q - p;
                    let locus = delta.cross(dir).length();
                    let axial = [dir.x, dir.y, dir.z].iter().filter(|&&x| x != 0.).count() == 1;
                    let uncertainty =
                        64. * f64::EPSILON * if axial { locus } else { delta.length() };
                    check(
                        locus + uncertainty <= 1e-9,
                        "D slab rail endpoint cannot be certified on its authored LINE",
                    )?;
                }
                (Curve3D::Line { start: p, end: q }, UNIT)
            } else if rounded_void && !wrapped && d.get(gid)?.is("TRIMMED_CURVE") {
                // An authored straight cap segment can end at a coordinate
                // differing by the last bit from its shared circular vertex.
                // Verify both representations; do not snap the exact finite
                // segment to topology and thereby change its planar trim.
                let ([p, q], basis) = trimmed_line_refs(&d, gid)?;
                let (p, q) = (
                    d.triple(p, "CARTESIAN_POINT")? * scale,
                    d.triple(q, "CARTESIAN_POINT")? * scale,
                );
                let l = d.args(basis, "LINE", 3)?;
                let anchor = d.triple(l[1].id()?, "CARTESIAN_POINT")? * scale;
                let v = d.args(l[2].id()?, "VECTOR", 3)?;
                let dir = d.triple(v[1].id()?, "DIRECTION")?.normalize();
                let delta = q - p;
                let span = delta.length();
                let axial = [dir.x, dir.y, dir.z].iter().filter(|&&x| x != 0.).count() == 1;
                let locus_error = delta.cross(dir).length();
                let error_scale = if axial { locus_error } else { span };
                let locus_bound = locus_error + 64. * f64::EPSILON * error_scale;
                check(
                    s != e
                        && span.is_finite()
                        && span > 1e-9
                        && p == anchor
                        && a[4].sense()? == Orientation::Forward
                        && dir.distance(delta.normalize()) <= 1e-12
                        && locus_bound <= ROUNDED_CAP_ENDPOINT_GAP
                        && p.distance(start.position) <= ROUNDED_CAP_ENDPOINT_GAP
                        && q.distance(end.position) <= ROUNDED_CAP_ENDPOINT_GAP,
                    "bounded planar line disagrees with its supporting line or topology",
                )?;
                rounded_planar_trims.insert(i, (0usize, 0usize));
                (Curve3D::Line { start: p, end: q }, UNIT)
            } else if d.get(gid)?.is("CIRCLE") {
                let c = d.args(gid, "CIRCLE", 3)?;
                let frame = d.frame(c[1].id()?, scale)?;
                let r = c[2].real()? * scale;
                let d = start.position - frame.origin;
                check(
                    s == e
                        && a[4].sense()? == Orientation::Forward
                        && r.is_finite()
                        && r > 0.
                        && d.dot(frame.normal).abs() <= 1e-9
                        && (d.length() - r).abs() <= 1e-9,
                    "circle requires one full turn at a valid seam vertex",
                )?;
                let phase = phase(frame, d);
                (
                    Curve3D::Circle { frame, radius: r },
                    ParameterRange {
                        min: phase,
                        max: phase + TURN,
                    },
                )
            } else if d.get(gid)?.is("B_SPLINE_CURVE_WITH_KNOTS")
                || matches!(d.get(gid)?, Val::List(_))
            {
                let c = spline_curve(&d, gid, scale, false)?;
                check(
                    a[4].sense()? == Orientation::Forward,
                    "reversed spline basis not supported",
                )?;
                let (lo, hi) = c.domain();
                (
                    Curve3D::NurbsCurve { curve: c },
                    ParameterRange { min: lo, max: hi },
                )
            } else {
                let line = d.args(gid, "LINE", 3)?;
                let anchor = d.triple(line[1].id()?, "CARTESIAN_POINT")?;
                let p = anchor * scale;
                let vector = d.args(line[2].id()?, "VECTOR", 3)?;
                check(vector[2].real()? > 0., "invalid line magnitude")?;
                let ratios = d.triple(vector[1].id()?, "DIRECTION")?;
                let dir = ratios.normalize();
                let sense = a[4].sense()?;
                let delta = end.position - start.position;
                check(
                    dir.length() > 0. && delta.length() > 0. && delta.length().is_finite(),
                    "degenerate edge",
                )?;
                let dist = start.position - p;
                check(
                    dist.cross(dir).length() <= 128. * f64::EPSILON * dist.length().max(1.),
                    "start off supporting line",
                )?;
                if !charted_void && (panels.is_empty() || closed_ridge) {
                    // Certify the raw 3D support even when its shell also
                    // contains a spline or its LINE is wrapped in SEAM_CURVE.
                    // Model-local unit conversion must not erase a real offset.
                    for id in [s, e] {
                        let v = d.args(id, "VERTEX_POINT", 2)?[1].id()?;
                        let authored = d.triple(v, "CARTESIAN_POINT")?;
                        check(
                            planar_source_vertex_on_line(authored, anchor, ratios, dir, scale),
                            "cannot certify both rail vertices on the STEP line within 1 nm",
                        )?;
                    }
                } else {
                    // A distant point on an infinite support is not a reason
                    // to enlarge the physical 1 nm ingress tolerance. Bound
                    // the cross-product roundoff as well as its residual;
                    // decline ill-conditioned proofs rather than silently
                    // snapping an untrusted STEP line to its two vertices.
                    for endpoint in [start.position, end.position] {
                        let from_anchor = endpoint - p;
                        // For an exactly coordinate-aligned basis the cross
                        // product contains only zero or signed component
                        // copies: a large along-axis parameter causes no
                        // cancellation in the perpendicular coordinates.
                        let axial = [dir.x, dir.y, dir.z].iter().filter(|&&x| x != 0.).count() == 1;
                        let residual = from_anchor.cross(dir).length();
                        let scale = if axial {
                            residual
                        } else {
                            from_anchor.length()
                        };
                        let uncertainty = 64. * f64::EPSILON * scale;
                        check(
                            residual + uncertainty <= 1e-9,
                            "cannot certify both rail vertices on the STEP line within 1 nm",
                        )?;
                    }
                }
                let expected = if sense == Orientation::Forward {
                    dir
                } else {
                    dir * (-1.)
                };
                check(
                    delta.normalize().distance(expected) < 1e-12,
                    "edge direction/sense mismatch",
                )?;
                (
                    Curve3D::Line {
                        start: start.position,
                        end: end.position,
                    },
                    UNIT,
                )
            };
            edge.insert(
                i,
                Edge {
                    id: EdgeId(name(&a[0], i)?),
                    start: start.id.clone(),
                    end: end.id.clone(),
                    curve,
                    domain,
                },
            );
        }
    }
    check(
        signed_arc_charts.is_empty(),
        "unused swept arc chart association",
    )?;
    let mut face_ids = Vec::new();
    let mut used_sweeps = BTreeSet::new();
    for fi in shell_faces {
        let a = d.args(fi, "ADVANCED_FACE", 4)?;
        let surface_id = a[2].id()?;
        let is_sweep = d.get(surface_id)?.is("SURFACE_OF_LINEAR_EXTRUSION");
        let surface = if is_sweep {
            check(
                used_sweeps.insert(surface_id),
                "one swept support cannot be reused by multiple faces",
            )?;
            // Scope each trim by both its source edge and declared supporting
            // surface. Equal-radius walls never share a parameter association.
            swept_support(
                &d,
                surface_id,
                scale,
                round_void || d_void || capsule || capsule_mixed,
                rounded_void,
                d_void,
                explicit
                    .iter()
                    .filter(|((_, sf), _)| *sf == surface_id)
                    .flat_map(|(_, v)| v.iter())
                    .filter_map(|p| match p {
                        StepTrim2d::SweepLine { start, end } => Some((*start, *end)),
                        _ => None,
                    }),
            )?
        } else if d_void && d.get(surface_id)?.is("PLANE") {
            d_plane_support(&d, surface_id, scale)?
        } else {
            support(&d, surface_id, scale)?
        };
        if wedge || charted_void {
            check(
                matches!(
                    surface,
                    Surface3D::Plane { .. } | Surface3D::ExtrudedSurface { .. }
                ),
                "unsupported support in swept STEP shell",
            )?;
        }
        let face_sense = a[3].sense()?;
        let mut outer = None;
        let mut inner = vec![];
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let bounds = a[1].refs()?;
        let one = bounds.len() == 1;
        if !one
            && !bounds
                .iter()
                .any(|id| d.get(*id).is_ok_and(|v| v.is("FACE_OUTER_BOUND")))
        {
            return Err(err("multiple bounds with no designated outer loop"));
        }
        for bi in bounds {
            let b = d.get(bi)?;
            let out = b.is("FACE_OUTER_BOUND");
            let b = b.args(
                if out {
                    "FACE_OUTER_BOUND"
                } else {
                    "FACE_BOUND"
                },
                3,
            )?;
            check(
                b[2].sense()? == Orientation::Forward,
                "reversed FACE_BOUND not supported",
            )?;
            let li = b[1].id()?;
            let l = d.args(li, "EDGE_LOOP", 2)?;
            let lid = LoopId(name(&l[0], li)?);
            if out || one {
                check(outer.replace(lid.clone()).is_none(), "two outer loops")?
            } else {
                inner.push(lid.clone())
            }
            let mut ids = Vec::new();
            let mut ends = Vec::new();
            for oi in l[1].refs()? {
                let o = d.args(oi, "ORIENTED_EDGE", 5)?;
                check(
                    o[1].atom()? == "*" && o[2].atom()? == "*",
                    "invalid derived endpoints",
                )?;
                let ei = o[3].id()?;
                let e = edge.get(&ei).ok_or_else(|| err("missing edge curve"))?;
                if let Some((cap_uses, wall_uses)) = rounded_planar_trims.get_mut(&ei) {
                    check(
                        matches!(surface, Surface3D::Plane { .. }),
                        "bounded planar line uses a nonplanar support",
                    )?;
                    if !out && !one {
                        *cap_uses += 1;
                    } else {
                        check(one, "bounded planar line belongs to a cap outer boundary")?;
                        *wall_uses += 1;
                    }
                }
                let orientation = o[4].sense()?;
                let (first, last) = if orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                ends.push((first, last));
                let key = (ei, a[2].id()?);
                let pc = if let Some(pcs) = explicit.get_mut(&key) {
                    if panel_edges.contains(&ei) {
                        let [one] = pcs.as_slice() else {
                            return Err(err("expected one open cylinder chart"));
                        };
                        let value = finite_cylinder::read(one, &surface, e, orientation)?;
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::RuledIso { start, end, domain }] = pcs.as_slice() {
                        let expected = trim(&surface, e, orientation, face_sense)?;
                        let value = if orientation == Orientation::Forward {
                            linear(*start, *end)
                        } else {
                            linear(*end, *start)
                        };
                        check(
                            strip_seams.contains(&ei)
                                && matches!(e.curve, Curve3D::NurbsCurve { .. })
                                && *domain == e.domain
                                && value == expected,
                            "ruled ridge chart has wrong owned side or master parameter domain",
                        )?;
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::Spline(curve)] = pcs.as_slice() {
                        let value = authored_trim(curve, e, &surface, orientation)?;
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::FiniteArc {
                        center,
                        radius,
                        angles,
                        reverse_basis,
                    }] = pcs.as_slice()
                    {
                        let value = if edge_round {
                            let (pc, reflection) = super::fillet::step_fillet_cert::end_chart(
                                e,
                                &surface,
                                orientation,
                            )
                            .ok_or_else(|| err("incompatible planar chart for a bounded round"))?;
                            check(matches!(&pc,PCurve2D::Arc{center:k,radius:r,angles:a,..} if k==center && r==radius && a==angles) && reflection==*reverse_basis,
                                  "round pcurve center, radius, phase or directed basis disagrees with the master")?;
                            pc
                        } else if *reverse_basis {
                            check(
                                charted_void && !capsule,
                                "reversed planar arc outside a certified opening",
                            )?;
                            reflected_void_cap_trim(
                                *center,
                                *radius,
                                *angles,
                                e,
                                &surface,
                                orientation,
                                rounded_void,
                            )?
                        } else {
                            use_finite_arc(*center, *radius, *angles, e, &surface, orientation)?
                        };
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::SweepLine { start, end }] = pcs.as_slice() {
                        check(is_sweep, "swept chart attached to a different support")?;
                        let value = if orientation == Orientation::Forward {
                            linear(*start, *end)
                        } else {
                            linear(*end, *start)
                        };
                        explicit.remove(&key);
                        value
                    } else {
                        // A closed cylindrical or apex-conical patch has
                        // a unique directed UV rectangle. Its axial limits
                        // fix the corners; the two uses of the same
                        // generator must occupy opposite chart boundaries.
                        // Never assign the seam by association-list order.
                        let expected = trim(&surface, e, orientation, face_sense)?;
                        let mut indices = pcs.iter().enumerate().filter_map(|(i, x)| {
                            analytic_trim_matches(x, &expected, e, &surface, orientation)
                                .then_some(i)
                        });
                        let j=indices.next().ok_or_else(||err("explicit chart curve disagrees with directed model edge or seam orbit"))?;
                        check(indices.next().is_none(), "ambiguous analytic pcurve orbit")?;
                        pcs.remove(j);
                        if pcs.is_empty() {
                            explicit.remove(&key);
                        }
                        expected
                    }
                } else {
                    check(
                        !panel_edges.contains(&ei)
                            && !analytic_edges.contains(&ei)
                            && !arc_edges.contains(&ei)
                            && !is_sweep
                            && !strip_seams.contains(&ei),
                        "missing explicit surface association on wrapped analytic edge",
                    )?;
                    trim(&surface, e, orientation, face_sense)?
                };
                let (min, max) = match pc {
                    PCurve2D::Line { start, end, .. } => (
                        [start[0].min(end[0]), start[1].min(end[1])],
                        [start[0].max(end[0]), start[1].max(end[1])],
                    ),
                    PCurve2D::Arc {
                        center,
                        radius,
                        angles,
                        reversed,
                    } if arc_edges.contains(&ei) => {
                        let (start_angle, sweep_angle) = if reversed {
                            (angles.max, angles.min - angles.max)
                        } else {
                            (angles.min, angles.max - angles.min)
                        };
                        super::sweep_extrude::ProfileSegment::Arc {
                            center,
                            radius,
                            start_angle,
                            sweep_angle,
                        }
                        .bounds()
                    }
                    PCurve2D::Arc { center, radius, .. } => (
                        [center[0] - radius, center[1] - radius],
                        [center[0] + radius, center[1] + radius],
                    ),
                    PCurve2D::NurbsCurve {
                        ref control_points, ..
                    } => {
                        let first = control_points
                            .first()
                            .ok_or_else(|| err("empty spline trim"))?
                            .position;
                        let last = control_points
                            .last()
                            .ok_or_else(|| err("empty spline trim"))?
                            .position;
                        let min = [first[0].min(last[0]), first[1].min(last[1])];
                        let max = [first[0].max(last[0]), first[1].max(last[1])];
                        // Positive weights keep the full curve in its control hull.
                        // When both coordinate extrema occur at interpolated endpoints,
                        // these are tight physical UV bounds, not just a control box.
                        check(
                            control_points.iter().all(|p| {
                                (0..2).all(|k| p.position[k] >= min[k] && p.position[k] <= max[k])
                            }),
                            "planar spline trim extrema not proven by its endpoints",
                        )?;
                        (min, max)
                    }
                };
                for j in 0..2 {
                    lo[j] = lo[j].min(min[j]);
                    hi[j] = hi[j].max(max[j]);
                }
                if matches!(surface, Surface3D::Sphere { .. }) {
                    let north = (orientation == Orientation::Forward)
                        == (face_sense == Orientation::Forward);
                    if north {
                        hi[1] = std::f64::consts::FRAC_PI_2
                    } else {
                        lo[1] = -std::f64::consts::FRAC_PI_2
                    }
                }
                let id = CoedgeId(name(&o[0], oi)?);
                ids.push(id.clone());
                uses.entry(ei).or_default().push(oi);
                if closed_ridge && panels.contains(&surface_id) {
                    // Record only traversed face-loop uses, never wrapper
                    // declarations. The latter must agree with these owners.
                    closed_panel_uses.entry(ei).or_default().push(surface_id);
                }
                check(
                    coedge
                        .insert(
                            oi,
                            Coedge {
                                id,
                                edge: e.id.clone(),
                                twin: None,
                                orientation,
                                pcurve: pc,
                            },
                        )
                        .is_none(),
                    "coedge used twice",
                )?;
            }
            check(
                !ends.is_empty()
                    && ends
                        .iter()
                        .zip(ends.iter().cycle().skip(1))
                        .all(|(l, r)| l.1 == r.0),
                "boundary is not a closed polygon",
            )?;
            check(
                loops
                    .insert(
                        li,
                        Loop {
                            id: lid,
                            coedges: ids,
                        },
                    )
                    .is_none(),
                "loop belongs to multiple faces",
            )?;
        }
        check(
            outer.is_some() && hi[0] > lo[0] && hi[1] > lo[1],
            "empty face",
        )?;
        let id = FaceId(name(&a[0], fi)?);
        face_ids.push(id.clone());
        check(
            faces
                .insert(
                    fi,
                    Face {
                        id,
                        surface,
                        domain: SurfaceDomain {
                            u: ParameterRange {
                                min: lo[0],
                                max: hi[0],
                            },
                            v: ParameterRange {
                                min: lo[1],
                                max: hi[1],
                            },
                        },
                        orientation: a[3].sense()?,
                        outer_loop: outer,
                        inner_loops: inner,
                    },
                )
                .is_none(),
            "duplicate face",
        )?;
    }
    check(
        explicit.is_empty(),
        "explicit pcurve doesn't belong to this edge and face",
    )?;
    if closed_ridge {
        check(
            (
                vertex.len(),
                edge.len(),
                faces.len(),
                loops.len(),
                coedge.len(),
            ) == (10, 15, 7, 7, 30)
                && closed_panel_uses.len() == 7
                && closed_panel_uses
                    .keys()
                    .all(|id| uses.get(id).is_some_and(|u| u.len() == 2)),
            "closed ruled ridge requires the bounded two-panel shell incidence",
        )?;
        let mut shared = BTreeSet::new();
        for (&id, actual) in &closed_panel_uses {
            match actual.as_slice() {
                [_] => (), // A roof-to-wall edge, not the roof-to-roof ridge.
                [a, b] if a != b && panels.contains(a) && panels.contains(b) => {
                    shared.insert(id);
                }
                _ => return Err(err("invalid actual closed ruled ridge owners")),
            }
        }
        check(
            shared.len() == 1 && shared == strip_seams,
            "closed ruled ridge requires one actual shared roof edge with both explicit charts",
        )?;
    } else if !panels.is_empty() {
        let shared = uses
            .iter()
            .filter_map(|(&edge, uses)| (uses.len() == 2).then_some(edge))
            .collect::<BTreeSet<_>>();
        check(
            shared.len() == 1 && strip_seams == shared,
            "ruled strip requires one actual shared edge with both explicit charts",
        )?;
    }
    // The rounded-opening certificate subsequently proves that the single
    // plane-wall use and the cap-inner use belong to the same opening cycle.
    check(
        rounded_planar_trims.values().all(|&n| n == (1, 1)),
        "bounded planar line must have one cap-inner and one planar wall use",
    )?;
    check(!faces.is_empty(), "empty shell")?;
    let vertex_use: BTreeSet<_> = edge.values().flat_map(|e| [&e.start, &e.end]).collect();
    check(
        vertex_use.len() == vertex.len() && edge.len() == uses.len(),
        "unused/duplicate vertices or unused edges",
    )?;
    for use_list in uses.values() {
        if open && use_list.len() == 1 {
            continue;
        }
        let [x, y] = use_list[..] else {
            return Err(err("closed shell requires two uses per edge"));
        };
        let (a, b) = (&coedge[&x], &coedge[&y]);
        check(a.orientation != b.orientation, "same-sense twin edges")?;
        let (ax, by) = (a.id.clone(), b.id.clone());
        if let Some(a) = coedge.get_mut(&x) {
            a.twin = Some(by)
        }
        if let Some(b) = coedge.get_mut(&y) {
            b.twin = Some(ax)
        }
    }
    for (k, n) in [
        ("SURFACE_CURVE", wrappers.len()),
        ("SURFACE_OF_LINEAR_EXTRUSION", used_sweeps.len()),
        ("PCURVE", associated_ids.len()),
        ("SEAM_CURVE", seam_wrappers.len()),
        ("ADVANCED_FACE", faces.len()),
        ("EDGE_LOOP", loops.len()),
        ("ORIENTED_EDGE", coedge.len()),
        (
            "CLOSED_SHELL",
            if sealed_box { 2 } else { usize::from(!open) },
        ),
        ("OPEN_SHELL", usize::from(open)),
        ("MANIFOLD_SOLID_BREP", usize::from(!open && !sealed_box)),
        ("SHELL_BASED_SURFACE_MODEL", usize::from(open)),
    ] {
        check(
            d.0.values().filter(|v| v.is(k)).count() == n,
            "orphan/surplus topology",
        )?;
    }
    body.placement = certify_single_representation_scoped(
        &d,
        scale,
        rep_kind,
        open,
        sealed_plan.as_ref().map(|p| p.solid),
    )?;
    let void_shell = if let Some(plan) = &sealed_plan {
        let vi = plan.void_element.shell;
        let raw = d.args(vi, "CLOSED_SHELL", 2)?;
        let void_faces = face_ids.split_off(plan.outer.faces.len());
        Some((
            vi,
            plan.profile,
            Shell {
                id: ShellId(name(&raw[0], vi)?),
                kind: ShellKind::Void,
                faces: void_faces,
            },
        ))
    } else {
        None
    };
    body.shells.push(Shell {
        id: ShellId(name(&shell[0], shell_id)?),
        kind: if open {
            ShellKind::Open
        } else {
            ShellKind::Outer
        },
        faces: face_ids,
    });
    let flipped = if let Some((vi, profile, cavity)) = void_shell {
        let id = cavity.id.clone();
        body.shells.push(cavity);
        if vi < shell_id {
            body.shells.swap(0, 1);
        }
        Some((id, profile))
    } else {
        None
    };
    body.vertices = vertex.into_values().collect();
    body.edges = edge.into_values().collect();
    body.coedges = coedge.into_values().collect();
    body.loops = loops.into_values().collect();
    body.faces = faces.into_values().collect();
    macro_rules! distinct {
        ($rows:expr) => {{
            let mut ids = BTreeSet::new();
            check(
                $rows.iter().all(|v| ids.insert(&v.id)),
                "duplicate persistent id",
            )?;
        }};
    }
    distinct!(body.vertices);
    distinct!(body.edges);
    distinct!(body.coedges);
    distinct!(body.loops);
    distinct!(body.faces);
    // Convert all lengths to body-local metres before certifying ownership,
    // orientation and volume. An exchange file is never a trusted solid.
    if let Some((id, profile)) = flipped {
        let convex = matches!(profile, sealed_box_void_plan::SealedVoidProfile::Convex);
        void_orientation::orient_planar_void(&mut body, &id, convex)?;
        match profile {
            sealed_box_void_plan::SealedVoidProfile::Convex => {
                convex_void::certify_native(&body)?;
            }
            sealed_box_void_plan::SealedVoidProfile::Rectangular => {
                sealed_box_void_writer::certify_native_box_void(&body)?;
            }
            sealed_box_void_plan::SealedVoidProfile::OrthogonalU => {
                sealed_u_void_writer::certify_native_u_void(&body)?;
            }
        }
    } else {
        super::validate::validate(&body, 1e-9)?;
    }
    if !panel_edges.is_empty() {
        check(
            panel_edges.len() == 4 && super::validate::finite_open_cylinder(&body),
            "every finite cylinder edge requires one owned explicit pcurve",
        )?;
    }
    if edge_round {
        check(
            super::fillet::step_fillet_cert::certified_normal_round(&body),
            "invalid round tangency, rail or cap ownership",
        )?;
    }
    if round_void {
        check(
            super::step_round_void_cert::round_void_profile(&body),
            "swept walls do not certify independent circular slab voids",
        )?;
    } else if rounded_void {
        check(
            super::step_rounded_void_cert::rounded_void_profile(&body),
            "swept and planar walls do not prove one rounded rectangle void",
        )?;
    } else if d_void {
        check(
            super::step_d_void_cert::d_void_profile(&body),
            "swept and planar walls do not certify independent D outline, bore and shaft rings",
        )?;
    } else if capsule {
        check(
            capsule_profile::certify(&body).is_some(),
            "STEP shell is outside the exact capsule profile",
        )?;
    } else if capsule_mixed {
        check(
            super::step_d_void_cert::capsule_mixed_profile(&body),
            "STEP shell is outside the exact capsule/mixed-hole ownership profile",
        )?;
    }
    Ok(body)
}
struct Writer {
    entities: Vec<String>,
    affine_mm: bool,
}
impl Writer {
    fn put(&mut self, s: impl Into<String>) -> u64 {
        self.entities.push(s.into());
        self.entities.len() as u64
    }
    fn triple(&mut self, k: &str, p: Vec3) -> R<u64> {
        check(
            [p.x, p.y, p.z].iter().all(|v| v.is_finite()),
            "nonfinite coordinate",
        )?;
        if self.affine_mm && k == "CARTESIAN_POINT" {
            let [x, y, z] = affine_mm::recovered_mm(p)
                .ok_or_else(|| err("cannot recover exact affine millimetre coordinate"))?
                .map(affine_mm::mm_literal);
            return Ok(self.put(format!("{k}('',({x},{y},{z}))")));
        }
        Ok(self.put(format!(
            "{k}('',({},{},{}))",
            real(p.x),
            real(p.y),
            real(p.z)
        )))
    }
    fn axis(&mut self, f: Plane) -> R<u64> {
        RigidPlacement::try_from(f)?;
        let o = self.triple("CARTESIAN_POINT", f.origin)?;
        let z = self.triple("DIRECTION", f.normal)?;
        let x = self.triple("DIRECTION", f.x_axis)?;
        Ok(self.put(format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})")))
    }
}
fn real(x: f64) -> String {
    let s = x.to_string().to_ascii_uppercase();
    if s.contains('.') || s.contains('E') {
        s
    } else {
        format!("{s}.")
    }
}
fn label(s: &str) -> R<String> {
    use std::fmt::Write;
    check(!s.is_empty(), "empty persistent ID")?;
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ if c.is_control() => return Err(err("control character in persistent ID")),
            _ if u32::from(c) <= 0xffff => write!(out, "\\X2\\{:04X}\\X0\\", u32::from(c))
                .map_err(|_| err("cannot encode label"))?,
            _ => write!(out, "\\X4\\{:08X}\\X0\\", u32::from(c))
                .map_err(|_| err("cannot encode label"))?,
        }
    }
    out.push('\'');
    Ok(out)
}
fn sense(o: Orientation) -> &'static str {
    if o == Orientation::Forward {
        ".T."
    } else {
        ".F."
    }
}
fn refs(ids: &[u64]) -> String {
    ids.iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",")
}
fn lookup<K: std::hash::Hash + Eq>(m: &HashMap<&K, u64>, k: &K) -> R<u64> {
    m.get(k)
        .copied()
        .ok_or_else(|| err("missing topology reference"))
}
/// Write an exact, single-body STEP file or refuse it. The planar profile
/// accepts a tight UV box and straight unit-parameter edge/UV trims. Curved
/// primitives use analytic supports, circles and exact directed periodic trims.
/// Eligible spline patches preserve control nets, weights, knots and natural boundaries. A
/// postcondition checks all IDs, trims, geometry, order, and twin relationships
/// against the newly emitted entity graph before returning bytes.
pub fn write_step(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    let s = encode_step(body, schema)?;
    let rebuilt = read_step(&s)?;
    if &rebuilt != body && (charted_solid::planar_hint(body)||charted_solid::oblique_round_hint(body)) {
        let explicit=charted_solid::write(body,schema)?;
        check(read_step(&explicit)?==*body,"explicit charted STEP must preserve every native record")?;
        return Ok(explicit);
    }
    check(&rebuilt == body,
        "persistent IDs, curve parameters, placement or trims cannot be represented losslessly in this STEP profile")?;
    Ok(s)
}
// The validated apex cone's collapsed v=0 side has no model edge. Persist
// two axial charts on its one actual generator, and conical/planar charts
// on its one actual circular rim. No chart is created from face order.
fn write_apex_cone_charts<'a>(
    w: &mut Writer,
    body: &'a BrepBodyV2,
    surfaces: &mut HashMap<&'a FaceId, u64>,
    edge_pcs: &mut HashMap<&'a EdgeId, Vec<u64>>,
) -> R<Option<EdgeId>> {
    let ([shell], [a, b]) = (body.shells.as_slice(), body.faces.as_slice()) else {
        return Ok(None);
    };
    let (skin, cap) = match (&a.surface, &b.surface) {
        (Surface3D::Cone { .. }, Surface3D::Plane { .. }) => (a, b),
        (Surface3D::Plane { .. }, Surface3D::Cone { .. }) => (b, a),
        _ => return Ok(None),
    };
    if shell.kind != ShellKind::Outer
        || (
            body.vertices.len(),
            body.edges.len(),
            body.loops.len(),
            body.coedges.len(),
        ) != (2, 2, 2, 4)
        || skin.domain.u.min != 0.
        || skin.domain.u.max != TURN
        || skin.domain.v.min != 0.
    {
        return Ok(None);
    }
    super::validate::validate(body, 1e-9)?;
    let ctx = w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
    let mut seam: Option<&EdgeId> = None;
    let mut rim: Option<&EdgeId> = None;
    for f in [skin, cap] {
        let on_cone = f.id == skin.id;
        let support = surface_entity(w, &f.surface, false, false, false)?;
        surfaces.insert(&f.id, support);
        let l = body
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .ok_or_else(|| err("missing cone face loop"))?;
        for id in &l.coedges {
            let c = body
                .coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| err("missing cone coedge"))?;
            let e = body
                .edges
                .iter()
                .find(|e| e.id == c.edge)
                .ok_or_else(|| err("missing cone edge"))?;
            check(
                trim(&f.surface, e, c.orientation, f.orientation)? == c.pcurve,
                "cone chart cannot be represented without changing the native trim",
            )?;
            let item = match (&c.pcurve, &e.curve, on_cone) {
                (PCurve2D::Line { start, end, domain }, edge, true) => {
                    check(*domain == UNIT, "foreign conical chart parameter domain")?;
                    let (p, q) = if c.orientation == Orientation::Forward {
                        (*start, *end)
                    } else {
                        (*end, *start)
                    };
                    let (axis, expected) = match edge {
                        Curve3D::Line { .. } => {
                            check(
                                p[0] == q[0] && p[1] == 0. && q[1] == skin.domain.v.max,
                                "invalid conical seam chart",
                            )?;
                            ("0.,1.", &mut seam)
                        }
                        Curve3D::Circle { .. } => {
                            check(
                                p[0] == 0. && q[0] == TURN && p[1] == q[1],
                                "invalid conical rim chart",
                            )?;
                            ("1.,0.", &mut rim)
                        }
                        _ => return Err(err("unsupported cone boundary support")),
                    };
                    check(
                        (*expected).is_none_or(|id| id == &e.id),
                        "inconsistent cone edge ownership",
                    )?;
                    *expected = Some(&e.id);
                    // V is axial length in the writer's metre context. The
                    // 2D parameter curve is an unbounded positive unit LINE;
                    // the actual 3D edge and cap determine its finite domain.
                    let pt = w.put(format!(
                        "CARTESIAN_POINT('',({},{}))",
                        real(p[0]),
                        real(p[1])
                    ));
                    let direction = w.put(format!("DIRECTION('',({axis}))"));
                    let vector = w.put(format!("VECTOR('',#{direction},1.)"));
                    w.put(format!("LINE('',#{pt},#{vector})"))
                }
                (PCurve2D::Arc { center, radius, .. }, Curve3D::Circle { .. }, false) => {
                    check(rim == Some(&e.id), "cone cap does not own the conical rim")?;
                    let pt = w.put(format!(
                        "CARTESIAN_POINT('',({},{}))",
                        real(center[0]),
                        real(center[1])
                    ));
                    let direction = w.put("DIRECTION('',(1.,0.))");
                    let frame = w.put(format!("AXIS2_PLACEMENT_2D('',#{pt},#{direction})"));
                    w.put(format!("CIRCLE('',#{frame},{})", real(*radius)))
                }
                _ => return Err(err("unsupported cone chart ownership")),
            };
            let def = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{item}),#{ctx})"));
            let chart = w.put(format!("PCURVE('',#{support},#{def})"));
            edge_pcs.entry(&e.id).or_default().push(chart);
        }
    }
    let seam = seam.ok_or_else(|| err("missing conical seam"))?;
    let rim = rim.ok_or_else(|| err("missing conical rim"))?;
    check(
        seam != rim
            && [seam, rim]
                .into_iter()
                .all(|id| edge_pcs.get(id).is_some_and(|p| p.len() == 2)),
        "cone seam and rim each require two actual chart uses",
    )?;
    Ok(Some((*seam).clone()))
}

fn encode_step(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    if charted_solid::body_candidate(body) {
        return charted_solid::write(body, schema);
    }

    let void_plan = if convex_void::candidate(body) {
        // Oblique convex solids can have the same topology counts as a legacy
        // cardinal profile. Select the support-based route before that gate.
        Some(sealed_box_void_writer::WriterPlan::from_certified_body(
            body,
            convex_void::certify_native(body)?,
        )?)
    } else if sealed_u_void_writer::candidate(body) {
        Some(sealed_u_void_writer::prepare(body)?)
    } else if body.shells.len() == 2 {
        Some(sealed_box_void_writer::WriterPlan::prepare(body)?)
    } else {
        None
    };
    // The cavity's base CLOSED_SHELL points outward in STEP. Except for
    // that emission view, all original body records remain untouched.
    let body = void_plan.as_ref().map_or(body, |plan| plan.body());
    let shell = if let Some(plan) = &void_plan {
        plan.outer()
    } else {
        let [shell] = &body.shells[..] else {
            return Err(err("exactly one outer shell required"));
        };
        check(shell.kind != ShellKind::Void, "void shell")?;
        shell
    };
    let open = shell.kind == ShellKind::Open;
    let has_arc = body
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve3D::Arc { .. }));
    let swept = body
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
        .count();
    let wedge = !open
        && body.faces.len() == 5
        && swept == 1
        && body.faces.iter().all(|f| f.inner_loops.is_empty());
    // Count is only a bounded candidate check. The indexed topology
    // certificate pairs each bore's half-walls, shared rails and cap loops.
    use super::step_round_void_cert::{round_void_profile, MAX_ROUND_VOID_HOLES};
    let round_void = (2..=2 * MAX_ROUND_VOID_HOLES).contains(&swept)
        && swept % 2 == 0
        && round_void_profile(body);
    // Four curved faces alone could be two circular bores OR four corners
    // of one rounded opening. Only the corresponding shared cert may admit it.
    let rounded_void = !open
        && !round_void
        && swept == 4
        && super::step_rounded_void_cert::rounded_void_profile(body);
    let d_void = !open && swept == 3 && super::step_d_void_cert::d_void_profile(body);
    // Counts are only a dispatch hint. The same mixed-section certificate
    // used on ingress must prove the capsule perimeter and both hole rings.
    let capsule_mixed =
        !open && !round_void && !rounded_void && swept == 4 && body.faces.len() == 12;
    if capsule_mixed {
        super::validate::validate(body, 1e-9)?;
        check(
            super::step_d_void_cert::capsule_mixed_profile(body),
            "solid is outside the certified capsule mixed-hole profile",
        )?;
    }
    // In a mixed capsule, only the bore uses reflected principal charts;
    // look up the signed interval per face/edge rather than reflecting all
    // half-turns in the same shell. The outer capsule remains positive.
    let half_turn = round_void || d_void || capsule_mixed;
    let capsule = !open && swept == 2 && body.faces.len() == 6;
    if capsule {
        super::validate::validate(body, 1e-9)?;
        check(
            capsule_profile::certify(body).is_some(),
            "solid is outside the certified capsule profile",
        )?;
    }
    let edge_round = !open
        && swept == 1
        && body.faces.len() > 5
        && super::fillet::step_fillet_cert::certified_normal_round(body);
    let swept_solid = wedge || edge_round || half_turn || rounded_void || capsule;
    if !((swept == 0 && (!has_arc || (open && body.faces.len() == 1))) || (swept_solid && has_arc))
    {
        return Err(err(format!(
            "finite arcs require a supported planar sheet, normal quarter wedge, up to {MAX_ROUND_VOID_HOLES} certified circular openings, one certified rounded rectangle, or a certified mixed D slab"
        )));
    }
    let closed_ridge = super::validate::closed_ridge_exchange_proof(body, 1e-9).transpose()?;
    // No entities are constructed until the supported profile is established.
    let mut w = Writer {
        entities: vec![],
        affine_mm: affine_sheet::emit_mm(body)?,
    };
    let revolution = if body
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::RevolvedSurface { .. }))
    {
        Some(revolution::prepare(&mut w, body)?)
    } else {
        None
    };

    let mut vs = HashMap::new();
    let mut es = HashMap::new();
    let mut cs = HashMap::new();
    let mut ls = HashMap::new();
    let mut fs = HashMap::new();
    for v in &body.vertices {
        let p = w.triple("CARTESIAN_POINT", v.position)?;
        vs.insert(
            &v.id,
            w.put(format!("VERTEX_POINT({},#{p})", label(&v.id.0)?)),
        );
    }
    let mut pre_surfaces = HashMap::new();
    let mut edge_pcs: HashMap<&EdgeId, Vec<u64>> = HashMap::new();
    if super::validate::ruled_strip_target(body) {
        panel_strip::write_seam(&mut w, body, &mut pre_surfaces, &mut edge_pcs)?;
    } else if let Some(receipt) = closed_ridge {
        use super::validate::ClosedRidgeExchangeProof;
        let proof = match receipt {
            ClosedRidgeExchangeProof::Unit(proof) => proof,
            ClosedRidgeExchangeProof::ExactThreeHalves(proof) => *proof.geometry(),
        };
        panel_strip::write_closed_seam(&mut w, body, proof, &mut pre_surfaces, &mut edge_pcs)?;
    }
    if let [face] = body.faces.as_slice() {
        if open
            && !face.inner_loops.is_empty()
            && matches!(&face.surface,Surface3D::NurbsSurface{surface:s}
                if (s.degree_u,s.num_u,s.degree_v,s.num_v)==(2,3,2,3))
        {
            affine_sheet::writer(&mut w, body, face, &mut pre_surfaces, &mut edge_pcs)?;
        }
    }

    let rounded_vertices: HashMap<_, _> = if rounded_void {
        body.vertices.iter().map(|v| (&v.id, v.position)).collect()
    } else {
        HashMap::new()
    };
    let cone_seam = write_apex_cone_charts(&mut w, body, &mut pre_surfaces, &mut edge_pcs)?;
    let mut rounded_cap_lines = BTreeSet::new();
    if (has_arc && revolution.is_none())
        || body
            .coedges
            .iter()
            .any(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
    {
        let ctx=w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
        let loops: HashMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
        let coedges: HashMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
        let edges: HashMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
        // Follow face loops once. Resolve each referenced trim through the
        // indexes above and attach its STEP PCURVE to this exact EdgeId.
        for f in &body.faces {
            let swept_face = matches!(f.surface, Surface3D::ExtrudedSurface { .. });
            let reflected_chart = if rounded_void && swept_face && f.domain.u.min < 0. {
                Some(principal_quarter(f.domain.u)?)
            } else if half_turn && swept_face {
                hole_principal(f.domain.u)
            } else {
                None
            };
            for lid in f.outer_loop.iter().chain(&f.inner_loops) {
                let l = loops.get(lid).ok_or_else(|| err("missing face loop"))?;
                let rounded_inner_cap = rounded_void
                    && matches!(f.surface, Surface3D::Plane { .. })
                    && f.inner_loops.contains(lid);
                for id in &l.coedges {
                    let c = coedges
                        .get(id)
                        .ok_or_else(|| err("missing coedge in loop"))?;
                    let e = edges
                        .get(&c.edge)
                        .ok_or_else(|| err("missing edge in coedge"))?;
                    if rounded_inner_cap && matches!(e.curve, Curve3D::Line { .. }) {
                        rounded_cap_lines.insert(&e.id);
                    }
                    if super::validate::finite_open_cylinder(body) {
                        let support = if let Some(&x) = pre_surfaces.get(&f.id) {
                            x
                        } else {
                            let x = surface_entity(&mut w, &f.surface, false, false, false)?;
                            pre_surfaces.insert(&f.id, x);
                            x
                        };
                        let pc = finite_cylinder::write(&mut w, ctx, support, c)?;
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    } else if swept_face {
                        let PCurve2D::Line { start, end, domain } = c.pcurve else {
                            return Err(err(
                                "extrusion wedge requires an explicit linear chart trace",
                            ));
                        };
                        check(domain == UNIT, "foreign swept chart parameter domain")?;
                        let support = if let Some(s) = pre_surfaces.get(&f.id) {
                            *s
                        } else {
                            let s = surface_entity(
                                &mut w,
                                &f.surface,
                                half_turn || capsule,
                                rounded_void,
                                d_void,
                            )?;
                            pre_surfaces.insert(&f.id, s);
                            s
                        };
                        let (start, end) = if c.orientation == Orientation::Forward {
                            (start, end)
                        } else {
                            (end, start)
                        };
                        // STEP circular extrusion inherits its basis parameter
                        // range [0,2π] (ISO 10303-42, 4.5.26 and 4.5.67).
                        // The two signed native half-walls use the equivalent
                        // reflected chart. Lift the complete local rectangle as
                        // one, rails included. Never wrap individual corners:
                        // U=0 and U=2π designate distinct sides of a chart.
                        let (start, end) = if let Some(principal) = reflected_chart {
                            let lift = |[u, v]: [f64; 2]| -> R<[f64; 2]> {
                                let angle = if u == f.domain.u.min {
                                    principal.min
                                } else if u == f.domain.u.max {
                                    principal.max
                                } else {
                                    return Err(err(
                                        "non-corner U on the bounded circular extrusion",
                                    ));
                                };
                                Ok([angle, v])
                            };
                            (lift(start)?, lift(end)?)
                        } else {
                            (start, end)
                        };
                        let trim = put_chart_line(&mut w, start, end)?;
                        let def =
                            w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{trim}),#{ctx})"));
                        let pc = w.put(format!("PCURVE('',#{support},#{def})"));
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    } else if matches!(e.curve, Curve3D::Arc { .. }) {
                        let PCurve2D::Arc {
                            center,
                            radius,
                            angles,
                            reversed,
                        } = c.pcurve
                        else {
                            return Err(err(
                                "finite edge is missing its authored circular chart trim",
                            ));
                        };
                        let chart = if edge_round {
                            Some(
                                super::fillet::step_fillet_cert::end_chart(
                                    e,
                                    &f.surface,
                                    c.orientation,
                                )
                                .ok_or_else(|| {
                                    err("round planar pcurve has no certified directed lift")
                                })?,
                            )
                        } else {
                            None
                        };
                        let reflected = chart.as_ref().is_some_and(|(_, r)| *r)
                            || (half_turn && hole_principal(e.domain).is_some())
                            || (rounded_void && e.domain.min < 0.);
                        let expected = if let Some((pc, _)) = chart {
                            check(
                                matches!(&pc,PCurve2D::Arc{center:k,radius:r,angles:a,..} if *k==center && *r==radius && *a==angles),
                                "round chart differs from its master arc",
                            )?;
                            pc
                        } else if reflected {
                            reflected_void_cap_trim(
                                center,
                                radius,
                                angles,
                                e,
                                &f.surface,
                                c.orientation,
                                rounded_void,
                            )?
                        } else {
                            use_finite_arc(center, radius, angles, e, &f.surface, c.orientation)?
                        };
                        check(
                            matches!(expected, PCurve2D::Arc { reversed: r, .. } if r == reversed),
                            "finite 2D curve sense not supported",
                        )?;
                        let support = if let Some(s) = pre_surfaces.get(&f.id) {
                            *s
                        } else {
                            let s = surface_entity(
                                &mut w,
                                &f.surface,
                                half_turn || capsule,
                                rounded_void,
                                d_void,
                            )?;
                            pre_surfaces.insert(&f.id, s);
                            s
                        };
                        let [x, y] = center;
                        let cp = w.put(format!("CARTESIAN_POINT('',({},{}))", real(x), real(y)));
                        let dv = w.put("DIRECTION('',(1.,0.))");
                        let xy = w.put(format!("AXIS2_PLACEMENT_2D('',#{cp},#{dv})"));
                        let cv = w.put(format!("CIRCLE('',#{xy},{})", real(radius)));
                        let trim = if reflected {
                            // Edge orientation follows the 3D support, hence decreases
                            // the angle on the reflected cap support.
                            finite_arc(angles)?;
                            w.put(format!(
                                "TRIMMED_CURVE('',#{cv},(PARAMETER_VALUE({})),(PARAMETER_VALUE({})),.F.,.PARAMETER.)",
                                real(angles.max), real(angles.min)))
                        } else {
                            put_trimmed_arc(&mut w, cv, angles)?
                        };
                        let def =
                            w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{trim}),#{ctx})"));
                        let pc = w.put(format!("PCURVE('',#{support},#{def})"));
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    } else if let PCurve2D::NurbsCurve {
                        degree,
                        knots,
                        control_points,
                        domain,
                    } = &c.pcurve
                    {
                        check(
                            matches!(f.surface, Surface3D::Plane { .. }),
                            "explicit pcurve requires planar support",
                        )?;
                        let support = if let Some(s) = pre_surfaces.get(&f.id) {
                            *s
                        } else {
                            let s = surface_entity(
                                &mut w,
                                &f.surface,
                                half_turn || capsule,
                                rounded_void,
                                d_void,
                            )?;
                            pre_surfaces.insert(&f.id, s);
                            s
                        };
                        let mut n = crate::NurbsCurve::new(
                            *degree,
                            knots.clone(),
                            control_points
                                .iter()
                                .map(|q| {
                                    crate::ControlPoint::new(
                                        Vec3::new(q.position[0], q.position[1], 0.),
                                        q.weight,
                                    )
                                })
                                .collect(),
                            false,
                        )?;
                        check(
                            n.domain() == (domain.min, domain.max),
                            "partial parameter trim unsupported",
                        )?;
                        if c.orientation == Orientation::Reversed {
                            n = n.reverse();
                        }
                        let cv = write_curve(&mut w, &n, true)?;
                        let def = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{cv}),#{ctx})"));
                        let pc = w.put(format!("PCURVE('',#{support},#{def})"));
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    }
                }
            }
        }
    }
    for e in &body.edges {
        let line = match e.curve {
            Curve3D::Line { start, end } => {
                let p = w.triple("CARTESIAN_POINT", start)?;
                let delta = end - start;
                let len = delta.length();
                check(len.is_finite() && len > 0., "degenerate edge")?;
                let dir = w.triple("DIRECTION", delta)?;
                let vec = w.put(format!("VECTOR('',#{dir},{})", real(len)));
                let line = w.put(format!("LINE('',#{p},#{vec})"));
                if let Some(charts) = edge_pcs.get(&e.id).filter(|_| swept_solid) {
                    // The bounded 3D generator uses the exact shared EdgeId.
                    // A circular bore has two curved owners and two explicit
                    // charts. A rounded rectangle rail has one curved owner
                    // and a planar neighbor whose chart is determined by its
                    // own face and the physical rail; do not invent a PCURVE.
                    check(
                        if rounded_void || capsule {
                            charts.len() == 1
                        } else if round_void {
                            charts.len() == 2
                        } else if d_void || capsule_mixed {
                            // The topology certificate locks one chart to
                            // each outer swept/planar rail and two to each
                            // shared curved bore rail. Only actual face
                            // uses emitted above contribute to this list.
                            (1..=2).contains(&charts.len())
                        } else {
                            true
                        },
                        "incorrect number of explicit wall charts on opening rail",
                    )?;
                    let q = w.triple("CARTESIAN_POINT", end)?;
                    put_trimmed_line(&mut w, line, p, q)
                } else if rounded_cap_lines.contains(&e.id) {
                    let a = *rounded_vertices
                        .get(&e.start)
                        .ok_or_else(|| err("missing rounded cap start vertex"))?;
                    let b = *rounded_vertices
                        .get(&e.end)
                        .ok_or_else(|| err("missing rounded cap end vertex"))?;
                    if a == start && b == end {
                        line
                    } else {
                        // A tangent arc endpoint can be one ULP away from the
                        // authored straight endpoint. Use explicit Cartesian
                        // trims rather than rebuilding the line from vertices.
                        check(
                            a.distance(start) <= ROUNDED_CAP_ENDPOINT_GAP
                                && b.distance(end) <= ROUNDED_CAP_ENDPOINT_GAP,
                            "rounded cap line endpoints exceed STEP uncertainty",
                        )?;
                        let q = w.triple("CARTESIAN_POINT", end)?;
                        put_trimmed_line(&mut w, line, p, q)
                    }
                } else {
                    line
                }
            }
            Curve3D::Circle { frame, radius } => {
                let ax = w.axis(frame)?;
                w.put(format!("CIRCLE('',#{ax},{})", real(radius)))
            }
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let planned = revolution.as_ref().is_some_and(|r| {
                    !r.full && r.edge_pcs.get(&e.id).is_some_and(|p| p.len() == 1)
                });
                check(
                    radius.is_finite()
                        && radius > 0.
                        && angles == e.domain
                        && (planned
                            || edge_pcs
                                .get(&e.id)
                                .is_some_and(|p| p.len() == if swept_solid { 2 } else { 1 })),
                    "finite circular edge requires a valid radius and one authored cap trim",
                )?;
                let ax = arc_axis(&mut w, frame, half_turn || rounded_void)?;
                let circle = w.put(format!("CIRCLE('',#{ax},{})", real(radius)));
                let step_angles = if rounded_void {
                    principal_quarter(angles)?
                } else if half_turn {
                    hole_principal(angles).unwrap_or(angles)
                } else {
                    angles
                };
                put_trimmed_arc(&mut w, circle, step_angles)?
            }
            Curve3D::NurbsCurve { ref curve } => {
                if let Some(plan) = revolution.as_ref().filter(|p| p.seam == &e.id) {
                    plan.meridian
                } else {
                    write_curve(&mut w, curve, false)?
                }
            }
            _ => return Err(err("unsupported edge curve")),
        };
        let line = if let Some(plan) = &revolution {
            let pcs = plan
                .edge_pcs
                .get(&e.id)
                .ok_or_else(|| err("missing revolution chart"))?;
            let kind = if plan.full && plan.seam == &e.id {
                "SEAM_CURVE"
            } else {
                "SURFACE_CURVE"
            };
            w.put(format!("{kind}('',#{line},({}),.CURVE_3D.)", refs(pcs)))
        } else if let Some(pcs) = edge_pcs.remove(&e.id) {
            check(
                (1..=2).contains(&pcs.len()),
                "unsupported pcurve multiplicity",
            )?;
            let kind = if cone_seam.as_ref() == Some(&e.id) {
                "SEAM_CURVE"
            } else {
                "SURFACE_CURVE"
            };
            w.put(format!("{kind}('',#{line},({}),.CURVE_3D.)", refs(&pcs)))
        } else {
            line
        };
        es.insert(
            &e.id,
            w.put(format!(
                "EDGE_CURVE({},#{},#{},#{line},.T.)",
                label(&e.id.0)?,
                lookup(&vs, &e.start)?,
                lookup(&vs, &e.end)?
            )),
        );
    }
    for c in &body.coedges {
        let name = label(&c.id.0)?;
        let edge = lookup(&es, &c.edge)?;
        let orientation = sense(c.orientation);
        let e = if let Some(pc) = revolution.as_ref().and_then(|p| p.seam_pcs.get(&c.id)) {
            format!("SEAM_EDGE({name},*,*,#{edge},{orientation},#{pc})")
        } else {
            format!("ORIENTED_EDGE({name},*,*,#{edge},{orientation})")
        };
        cs.insert(&c.id, w.put(e));
    }
    for l in &body.loops {
        let ids = l
            .coedges
            .iter()
            .map(|i| lookup(&cs, i))
            .collect::<R<Vec<_>>>()?;
        ls.insert(
            &l.id,
            w.put(format!("EDGE_LOOP({},({}))", label(&l.id.0)?, refs(&ids))),
        );
    }
    for f in &body.faces {
        let (s, face_sense) = if let Some(plan) = revolution.as_ref().filter(|p| p.face == &f.id) {
            // ISO 10303-42: order (angle, meridian), not the native (meridian, angle).
            (plan.support, sense(Orientation::Reversed))
        } else if let Some(id) = pre_surfaces.get(&f.id) {
            (*id, sense(f.orientation))
        } else {
            (
                surface_entity(
                    &mut w,
                    &f.surface,
                    half_turn || capsule,
                    rounded_void,
                    d_void,
                )?,
                sense(f.orientation),
            )
        };
        let ol = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| err("missing outer loop"))?;
        let mut bounds = vec![w.put(format!("FACE_OUTER_BOUND('',#{},.T.)", lookup(&ls, ol)?))];
        for l in &f.inner_loops {
            bounds.push(w.put(format!("FACE_BOUND('',#{},.T.)", lookup(&ls, l)?)))
        }
        fs.insert(
            &f.id,
            w.put(format!(
                "ADVANCED_FACE({},({}),#{s},{})",
                label(&f.id.0)?,
                refs(&bounds),
                face_sense
            )),
        );
    }
    let solid = if let Some(plan) = &void_plan {
        plan.emit(&mut w, &fs)?
    } else {
        let ids = shell
            .faces
            .iter()
            .map(|f| lookup(&fs, f))
            .collect::<R<Vec<_>>>()?;
        let shell = w.put(format!(
            "{}({},({}))",
            if open { "OPEN_SHELL" } else { "CLOSED_SHELL" },
            label(&shell.id.0)?,
            refs(&ids)
        ));
        if open {
            w.put(format!(
                "SHELL_BASED_SURFACE_MODEL({},(#{shell}))",
                label(&body.id.0)?
            ))
        } else {
            w.put(format!(
                "MANIFOLD_SOLID_BREP({},#{shell})",
                label(&body.id.0)?
            ))
        }
    };
    let fine = revolution.as_ref().is_some_and(|p| !p.full);
    finish_file(body, schema, w, solid, open, fine)
}
fn finish_file(
    body: &BrepBodyV2,
    schema: StepSchema,
    mut w: Writer,
    solid: u64,
    open: bool,
    fine: bool,
) -> R<String> {
    let mu = w.put(if w.affine_mm {
        "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))"
    } else {
        "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))"
    });
    let rad = w.put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let ster = w.put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let accuracy = if w.affine_mm || fine {
        "1.E-9"
    } else {
        "1.E-12"
    };
    let tol = w.put(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({accuracy}),#{mu},'distance_accuracy_value','')"
    ));
    let context=w.put(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{tol}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mu},#{rad},#{ster}))REPRESENTATION_CONTEXT('','3D'))"));
    let ax = w.axis(identity()?.frame())?;
    let rep = w.put(format!(
        "{}('',(#{ax},#{solid}),#{context})",
        if open {
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
        } else {
            "ADVANCED_BREP_SHAPE_REPRESENTATION"
        }
    ));
    let rep = if body.placement == identity()? {
        rep
    } else {
        let f = body.placement.frame();
        let o = w.triple("CARTESIAN_POINT", f.origin)?;
        let x = w.triple("DIRECTION", f.x_axis)?;
        let y = w.triple("DIRECTION", f.y_axis)?;
        let z = w.triple("DIRECTION", f.normal)?;
        let t = w.put(format!(
            "CARTESIAN_TRANSFORMATION_OPERATOR_3D('','','',#{x},#{y},#{o},1.,#{z})"
        ));
        let map = w.put(format!("REPRESENTATION_MAP(#{ax},#{rep})"));
        let inst = w.put(format!("MAPPED_ITEM('',#{map},#{t})"));
        w.put(format!("SHAPE_REPRESENTATION('',(#{inst}),#{context})"))
    };
    let app = w.put("APPLICATION_CONTEXT('mechanical design')");
    let (year, protocol) = match schema {
        StepSchema::Ap214 => (2000, "automotive_design"),
        StepSchema::Ap242 => (2014, "ap242_managed_model_based_3d_engineering"),
    };
    w.put(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','{protocol}',{year},#{app})"
    ));
    let pc = w.put(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let name = label(&body.id.0)?;
    let product = w.put(format!("PRODUCT({name},{name},'',(#{pc}))"));
    let pdf = w.put(format!("PRODUCT_DEFINITION_FORMATION('1','',#{product})"));
    let pdc = w.put(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let pd = w.put(format!("PRODUCT_DEFINITION('design','',#{pdf},#{pdc})"));
    let pds = w.put(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    w.put(format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
    let mut s=format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Exact B-rep geometry'),'2;1');\nFILE_NAME('body.step','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');\nFILE_SCHEMA(('{}'));\nENDSEC;\nDATA;\n",schema.name());
    use std::fmt::Write;
    for (i, v) in w.entities.iter().enumerate() {
        writeln!(s, "#{}={v};", i + 1).map_err(|_| err("cannot format STEP entity"))?;
    }
    s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(s)
}

#[cfg(test)]
#[path = "step_io_tests.rs"]
mod step_io_tests;

#[path = "step_capsule_profile.rs"]
pub(super) mod capsule_profile;

#[path = "step_ruled_strip.rs"]
mod panel_strip;

#[cfg(test)]
#[path = "step_planar_line_fence_tests.rs"]
mod planar_line_fence_tests;

#[cfg(test)]
#[path = "step_mixed_line_roof_tests.rs"]
mod mixed_line_roof_tests;

#[cfg(test)]
#[path = "step_capsule_mixed_reader_tests.rs"]
mod capsule_mixed_reader_tests;

#[cfg(test)]
#[path = "step_blind_well_mapped_tests.rs"]
mod blind_well_mapped_tests;

#[cfg(test)]
#[path = "step_apex_cone_seam_tests.rs"]
mod apex_cone_seam_tests;

#[cfg(test)]
#[path = "step_closed_ridge_reader_tests.rs"]
mod closed_ridge_reader_tests;

#[cfg(test)]
#[path = "step_closed_rational_ridge_tests.rs"]
mod closed_rational_ridge_tests;

#[cfg(test)]
#[path = "step_closed_rational_ridge_mutations.rs"]
mod rational_ridge_mutations;

#[test]
fn rational_ridge_public_step_admits_exact_units_but_not_inconsistent_owner_or_weight() {
    for raw in [
        include_str!("fixtures/closed-ridge-rational-w1p5-214-mm.stp"),
        include_str!("fixtures/closed-ridge-rational-w1p5-242-mm.stp"),
    ] {
        rational_ridge_mutations::assert_millimetre_centimetre_metre_invariant(raw);
        rational_ridge_mutations::assert_bad_ridge_bindings_refused(raw);
    }
}

#[path = "step_sealed_box_void.rs"]
mod sealed_box_void_plan;

#[path = "step_void_orientation.rs"]
mod void_orientation;

#[cfg(test)]
#[path = "step_sealed_box_public_ray_tests.rs"]
mod sealed_box_public_ray_tests;

#[cfg(test)]
#[path = "step_sealed_box_void_raw_mutations.rs"]
mod sealed_box_void_raw_mutations;

#[test]
fn sealed_box_public_step_preserves_shape_across_units_and_refuses_malformed_roles() {
    for raw in [
        include_str!("fixtures/sealed-box-with-void-214-mm.stp"),
        include_str!("fixtures/sealed-box-with-void-242-mm.stp"),
    ] {
        sealed_box_void_raw_mutations::assert_sealed_box_candidate_mutations(raw, read_step);
    }
}

#[cfg(test)]
#[path = "step_sealed_u_source_regression.rs"]
mod sealed_u_source_regression;

#[cfg(test)]
#[path = "step_sealed_u_public_role_tests.rs"]
mod sealed_u_public_role_tests;

#[path = "step_finite_cylinder.rs"]
mod finite_cylinder;

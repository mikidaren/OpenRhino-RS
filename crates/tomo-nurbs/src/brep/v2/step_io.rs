//! ISO 10303-21 exchange for an explicitly bounded subset of AP214/AP242.
//! Never falls back to a mesh. The supported profile is a single certified analytic solid
//! in one geometric context; circles, planes and quadrics remain native STEP entities.
//! Unsupported placements, trims, derived-curve domains, schemas or representations
//! return errors, rather than flattening or quietly changing a body.
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tomo_geom::{Plane, Vec3};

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
                let si = u
                    .iter()
                    .find(|v| v.is("SI_UNIT"))
                    .ok_or_else(|| err("unsupported plane angle unit"))?
                    .args("SI_UNIT", 2)?;
                check(
                    si[0].atom()? == "$" && si[1].atom()? == ".RADIAN.",
                    "radian context required",
                )?;
                radians += 1;
            }
            if u.iter().any(|v| v.is("LENGTH_UNIT")) {
                let si = u
                    .iter()
                    .find(|v| v.is("SI_UNIT"))
                    .ok_or_else(|| err("unsupported length unit"))?
                    .args("SI_UNIT", 2)?;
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
fn certify_single_representation(d: &Data, scale: f64) -> R<()> {
    let forbidden = |k: &str| {
        k == "MAPPED_ITEM"
            || (k.contains("REPRESENTATION_RELATIONSHIP")
                && k != "SHAPE_REPRESENTATION_RELATIONSHIP")
            || matches!(
                k,
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
                    | "SHELL_BASED_SURFACE_MODEL"
                    | "OPEN_SHELL"
                    | "BREP_WITH_VOIDS"
                    | "FACETED_BREP"
            )
            || (k.ends_with("SHAPE_REPRESENTATION")
                && !matches!(
                    k,
                    "SHAPE_REPRESENTATION" | "ADVANCED_BREP_SHAPE_REPRESENTATION"
                ))
    };
    for v in d.0.values() {
        match v {
            Val::Call(k, _) => check(!forbidden(k), "mixed or transformed representation")?,
            Val::List(parts) => {
                for p in parts {
                    if let Val::Call(k, _) = p {
                        check(
                            !forbidden(k) && k != "SHAPE_REPRESENTATION_RELATIONSHIP",
                            "complex representation relationships not supported",
                        )?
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
    let Some(r) = rel.next() else {
        return check(plain == 0, "unlinked shape representation");
    };
    check(
        rel.next().is_none() && plain == 1,
        "multiple shape relationships",
    )?;
    let r = r.args("SHAPE_REPRESENTATION_RELATIONSHIP", 4)?;
    let parent = r[2].id()?;
    let child = r[3].id()?;
    check(
        child == d.unique("ADVANCED_BREP_SHAPE_REPRESENTATION")?,
        "unrelated shape representation",
    )?;
    let a = d.args(parent, "SHAPE_REPRESENTATION", 3)?;
    let b = d.args(child, "ADVANCED_BREP_SHAPE_REPRESENTATION", 3)?;
    let items = a[1].refs()?;
    check(
        items.len() == 1
            && a[2].id()? == b[2].id()?
            && d.frame(items[0], scale)? == identity()?.frame(),
        "nonidentity parent shape or mismatched context",
    )?;
    let def = d.args(
        d.unique("SHAPE_DEFINITION_REPRESENTATION")?,
        "SHAPE_DEFINITION_REPRESENTATION",
        2,
    )?;
    check(
        def[1].id()? == parent,
        "shape wrapper is not the product representation",
    )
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
    Ok(Data(d))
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
    let fw = o == Orientation::Forward;
    let directed = |a, b| if fw { linear(a, b) } else { linear(b, a) };
    match (s, &e.curve) {
        (Surface3D::Plane { frame }, Curve3D::Line { start, end }) => Ok(directed(
            projected(*frame, *start)?,
            projected(*frame, *end)?,
        )),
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
            check(
                c.x_axis == frame.x_axis && c.y_axis == frame.y_axis,
                "noncanonical axial ring",
            )?;
            let h = (c.origin - frame.origin).dot(frame.normal);
            Ok(directed([e.domain.min, h], [e.domain.max, h]))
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
fn support(d: &Data, id: u64, scale: f64) -> R<Surface3D> {
    let v = d.get(id)?;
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
fn surface_entity(w: &mut Writer, s: &Surface3D) -> R<u64> {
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

/// Read one supported metre- or millimetre/centimetre-based analytic solid. Empty STEP
/// topology labels acquire their stable Part 21 instance numbers. Nonempty labels
/// are preserved. Units are resolved from the actual representation context.
/// Ingress certifies shell topology and geometry with a 1e-9 metre tolerance;
/// unsupported trims or shell arrangements remain explicit errors.
pub fn read_step(text: &str) -> R<BrepBodyV2> {
    let d = parse(text)?;
    let repr = d.args(
        d.unique("ADVANCED_BREP_SHAPE_REPRESENTATION")?,
        "ADVANCED_BREP_SHAPE_REPRESENTATION",
        3,
    )?;
    let items = repr[1].refs()?;
    let solid = d.unique("MANIFOLD_SOLID_BREP")?;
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
    let a = d.args(solid, "MANIFOLD_SOLID_BREP", 2)?;
    let shell_id = a[1].id()?;
    let shell = d.args(shell_id, "CLOSED_SHELL", 2)?;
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
    for (&i, v) in &d.0 {
        if v.is("EDGE_CURVE") {
            let a = v.args("EDGE_CURVE", 5)?;
            let (s, e) = (a[1].id()?, a[2].id()?);
            let start = vertex.get(&s).ok_or_else(|| err("missing start vertex"))?;
            let end = vertex.get(&e).ok_or_else(|| err("missing end vertex"))?;
            let gid = a[3].id()?;
            let (curve, domain) = if d.get(gid)?.is("CIRCLE") {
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
            } else {
                let line = d.args(a[3].id()?, "LINE", 3)?;
                let p = d.triple(line[1].id()?, "CARTESIAN_POINT")? * scale;
                let vector = d.args(line[2].id()?, "VECTOR", 3)?;
                check(vector[2].real()? > 0., "invalid line magnitude")?;
                let dir = d.triple(vector[1].id()?, "DIRECTION")?.normalize();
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
    let mut face_ids = Vec::new();
    for fi in shell[1].refs()? {
        let a = d.args(fi, "ADVANCED_FACE", 4)?;
        let surface = support(&d, a[2].id()?, scale)?;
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
                let orientation = o[4].sense()?;
                let (first, last) = if orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                ends.push((first, last));
                let pc = trim(&surface, e, orientation, face_sense)?;
                let (min, max) = match pc {
                    PCurve2D::Line { start, end, .. } => (
                        [start[0].min(end[0]), start[1].min(end[1])],
                        [start[0].max(end[0]), start[1].max(end[1])],
                    ),
                    PCurve2D::Arc { center, radius, .. } => (
                        [center[0] - radius, center[1] - radius],
                        [center[0] + radius, center[1] + radius],
                    ),
                    _ => return Err(err("unsupported trim range")),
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
    check(!faces.is_empty(), "empty shell")?;
    let vertex_use: BTreeSet<_> = edge.values().flat_map(|e| [&e.start, &e.end]).collect();
    check(
        vertex_use.len() == vertex.len() && edge.len() == uses.len(),
        "unused/duplicate vertices or unused edges",
    )?;
    for use_list in uses.values() {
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
        ("ADVANCED_FACE", faces.len()),
        ("EDGE_LOOP", loops.len()),
        ("ORIENTED_EDGE", coedge.len()),
        ("CLOSED_SHELL", 1),
    ] {
        check(
            d.0.values().filter(|v| v.is(k)).count() == n,
            "orphan/surplus topology",
        )?;
    }
    certify_single_representation(&d, scale)?;
    body.shells.push(Shell {
        id: ShellId(name(&shell[0], shell_id)?),
        kind: ShellKind::Outer,
        faces: face_ids,
    });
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
    super::validate::validate(&body, 1e-9)?;
    Ok(body)
}
struct Writer {
    entities: Vec<String>,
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
    check(
        !s.is_empty() && s.bytes().all(|b| (32..=126).contains(&b) && b != b'\\'),
        "empty or non-STEP-ASCII persistent ID",
    )?;
    Ok(format!("'{}'", s.replace('\'', "''")))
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
/// primitives use analytic supports, circles and exact directed periodic trims. A
/// postcondition checks all IDs, trims, geometry, order, and twin relationships
/// against the newly emitted entity graph before returning bytes.
pub fn write_step(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    let s = encode_step(body, schema)?;
    let rebuilt = read_step(&s)?;
    check(&rebuilt == body,
        "persistent IDs, curve parameters, placement or trims cannot be represented losslessly in this STEP profile")?;
    Ok(s)
}
fn encode_step(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    check(
        body.placement == identity()?,
        "nonidentity body placement requires mapped shape representation",
    )?;
    let [shell] = &body.shells[..] else {
        return Err(err("exactly one outer shell required"));
    };
    check(shell.kind == ShellKind::Outer, "open or void shell")?;
    let mut w = Writer { entities: vec![] };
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
    for e in &body.edges {
        let line = match e.curve {
            Curve3D::Line { start, end } => {
                let p = w.triple("CARTESIAN_POINT", start)?;
                let delta = end - start;
                let len = delta.length();
                check(len.is_finite() && len > 0., "degenerate edge")?;
                let dir = w.triple("DIRECTION", delta)?;
                let vec = w.put(format!("VECTOR('',#{dir},{})", real(len)));
                w.put(format!("LINE('',#{p},#{vec})"))
            }
            Curve3D::Circle { frame, radius } => {
                let ax = w.axis(frame)?;
                w.put(format!("CIRCLE('',#{ax},{})", real(radius)))
            }
            _ => return Err(err("unsupported edge curve")),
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
        cs.insert(
            &c.id,
            w.put(format!(
                "ORIENTED_EDGE({},*,*,#{},{})",
                label(&c.id.0)?,
                lookup(&es, &c.edge)?,
                sense(c.orientation)
            )),
        );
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
        let s = surface_entity(&mut w, &f.surface)?;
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
                sense(f.orientation)
            )),
        );
    }
    let ids = shell
        .faces
        .iter()
        .map(|f| lookup(&fs, f))
        .collect::<R<Vec<_>>>()?;
    let shell = w.put(format!(
        "CLOSED_SHELL({},({}))",
        label(&shell.id.0)?,
        refs(&ids)
    ));
    let solid = w.put(format!(
        "MANIFOLD_SOLID_BREP({},#{shell})",
        label(&body.id.0)?
    ));
    let mu = w.put("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))");
    let rad = w.put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let ster = w.put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let tol = w.put(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-12),#{mu},'distance_accuracy_value','')"
    ));
    let context=w.put(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{tol}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mu},#{rad},#{ster}))REPRESENTATION_CONTEXT('','3D'))"));
    let ax = w.axis(identity()?.frame())?;
    let rep = w.put(format!(
        "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{ax},#{solid}),#{context})"
    ));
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
    let mut s=format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Analytic solid B-rep'),'2;1');\nFILE_NAME('body.step','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');\nFILE_SCHEMA(('{}'));\nENDSEC;\nDATA;\n",schema.name());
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

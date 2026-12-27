use super::*;

#[derive(Clone, Debug)]
pub(super) enum Val {
    Str(String),
    Ref(u64),
    Atom(String),
    List(Vec<Val>),
    Call(String, Vec<Val>),
}
impl Val {
    pub(super) fn args(&self, name: &str, n: usize) -> R<&[Val]> {
        match self {
            Val::Call(k, a) if k == name && a.len() == n => Ok(a),
            _ => Err(err(format!("expected {name} with {n} fields"))),
        }
    }
    pub(super) fn list(&self) -> R<&[Val]> {
        if let Self::List(a) = self {
            Ok(a)
        } else {
            Err(err("expected list"))
        }
    }
    pub(super) fn id(&self) -> R<u64> {
        if let Self::Ref(i) = self {
            Ok(*i)
        } else {
            Err(err("expected entity reference"))
        }
    }
    pub(super) fn atom(&self) -> R<&str> {
        if let Self::Atom(s) = self {
            Ok(s)
        } else {
            Err(err("expected atom"))
        }
    }
    pub(super) fn string(&self) -> R<&str> {
        if let Self::Str(s) = self {
            Ok(s)
        } else {
            Err(err("expected string"))
        }
    }
    pub(super) fn real(&self) -> R<f64> {
        let n = self
            .atom()?
            .parse::<f64>()
            .map_err(|_| err("expected real"))?;
        check(n.is_finite(), "nonfinite real")?;
        Ok(n)
    }
    pub(super) fn sense(&self) -> R<Orientation> {
        match self.atom()? {
            ".T." => Ok(Orientation::Forward),
            ".F." => Ok(Orientation::Reversed),
            _ => Err(err("invalid logical value")),
        }
    }
    pub(super) fn refs(&self) -> R<Vec<u64>> {
        self.list()?.iter().map(Val::id).collect()
    }
    pub(super) fn is(&self, k: &str) -> bool {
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
pub(super) struct Data(pub(super) BTreeMap<u64, Val>);
impl Data {
    pub(super) fn get(&self, id: u64) -> R<&Val> {
        self.0
            .get(&id)
            .ok_or_else(|| err(format!("dangling #{id}")))
    }
    pub(super) fn args(&self, id: u64, k: &str, n: usize) -> R<&[Val]> {
        self.get(id)?.args(k, n)
    }
    pub(super) fn unique(&self, k: &str) -> R<u64> {
        let mut a = self.0.iter().filter(|(_, x)| x.is(k));
        let id = *a.next().ok_or_else(|| err(format!("missing {k}")))?.0;
        check(a.next().is_none(), "multiple representations/solids")?;
        Ok(id)
    }
    pub(super) fn triple(&self, id: u64, k: &str) -> R<Vec3> {
        let a = self.args(id, k, 2)?[1].list()?;
        check(a.len() == 3, "expected three coordinates")?;
        Ok(Vec3::new(a[0].real()?, a[1].real()?, a[2].real()?))
    }
    pub(super) fn frame(&self, id: u64, scale: f64) -> R<Plane> {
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
    pub(super) fn verify_references(&self, v: &Val) -> R<()> {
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
    pub(super) fn product_link(&self, expected: u64, optional: bool) -> R<()> {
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
    pub(super) fn scale(&self, id: u64) -> R<f64> {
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
                let si_scale = |u: &[Val]| -> R<f64> {
                    let si = parts(u, "SI_UNIT", 2)?;
                    check(si[1].atom()? == ".METRE.", "not an SI metre unit")?;
                    Ok(match si[0].atom()? {
                        "$" => 1.,
                        ".MICRO." => 0.000001,
                        ".MILLI." => 0.001,
                        ".CENTI." => 0.01,
                        ".KILO." => 1000.,
                        _ => return Err(err("unsupported length prefix")),
                    })
                };
                let scale = if u.iter().any(|v| v.is("CONVERSION_BASED_UNIT")) {
                    // Inch and foot use a standard dimensional measure
                    // referring to an SI base length unit, not a relabeled
                    // metre context. Apply the factor exactly once.
                    let c = parts(u, "CONVERSION_BASED_UNIT", 2)?;
                    let factor = self.get(c[1].id()?)?;
                    let a = if factor.is("LENGTH_MEASURE_WITH_UNIT") {
                        factor.args("LENGTH_MEASURE_WITH_UNIT", 2)?
                    } else {
                        parts(factor.list()?, "MEASURE_WITH_UNIT", 2)?
                    };
                    let m = a[0].args("LENGTH_MEASURE", 1)?[0].real()?;
                    let base = self.get(a[1].id()?)?.list()?;
                    check(
                        base.iter().any(|v| v.is("LENGTH_UNIT")),
                        "conversion base is not a length unit",
                    )?;
                    m * si_scale(base)?
                } else {
                    si_scale(u)?
                };
                check(
                    scale.is_finite() && scale > 0.,
                    "invalid conversion-based length unit",
                )?;
                units.push(scale)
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
pub(super) fn parse(text: &str) -> R<Data> {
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
pub(super) fn name(v: &Val, n: u64) -> R<String> {
    let s = v.string()?;
    Ok(if s.is_empty() {
        format!("#{n}")
    } else {
        s.to_owned()
    })
}
pub(super) fn identity() -> R<RigidPlacement> {
    Ok(RigidPlacement::try_from(Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::unit_z(),
    })?)
}
pub(super) fn parts<'a>(p: &'a [Val], k: &str, n: usize) -> R<&'a [Val]> {
    let mut it = p.iter().filter(|v| v.is(k));
    let v = it.next().ok_or_else(|| err(format!("missing {k}")))?;
    check(it.next().is_none(), "repeated complex constituent")?;
    v.args(k, n)
}

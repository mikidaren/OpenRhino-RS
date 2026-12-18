//! Exact lexical preflight for a bounded affine millimetre STEP profile.
//! Source predicates are integer identities, not tolerant checks on already
//! rounded f64 model coordinates.
use super::*;

const MM_GRID: i128 = 10_000;
const METRE_GRID: f64 = 10_000_000.;
const UV_GRID: i128 = 65_536;
const UV_CAP: i128 = 1_i128 << 32;

type XYZ = [i128; 3];
type UV = [i128; 2];

fn raw_fixed(s: &str, grid: i128, cap: i128) -> Option<i128> {
    let mut split = s.split(['E', 'e']);
    let literal = split.next()?;
    let exp = split
        .next()
        .map(|v| v.parse::<i32>().ok())
        .unwrap_or(Some(0))?;
    if split.next().is_some() || !(-32..=32).contains(&exp) {
        return None;
    }
    let negative = literal.starts_with('-');
    let digits = literal.strip_prefix(['+', '-']).unwrap_or(literal);
    let mut value = 0_i128;
    let mut frac = 0_i32;
    let (mut decimal, mut any) = (false, false);
    for d in digits.bytes() {
        if d == b'.' && !decimal {
            decimal = true;
            continue;
        }
        if !d.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(i128::from(d - b'0'))?;
        frac += i32::from(decimal);
        any = true;
    }
    if !any {
        return None;
    }
    let e = exp.checked_sub(frac)?;
    let mut out = value.checked_mul(grid)?;
    if e >= 0 {
        out = out.checked_mul(10_i128.checked_pow(e as u32)?)?;
    } else {
        let div = 10_i128.checked_pow((-e) as u32)?;
        if out % div != 0 {
            return None;
        }
        out /= div;
    }
    if out > cap {
        return None;
    }
    Some(if negative { -out } else { out })
}

fn coord(v: &Val, grid: i128, cap: i128) -> R<i128> {
    raw_fixed(v.atom()?, grid, cap)
        .ok_or_else(|| err("source decimal does not lie on the certified affine STEP grid"))
}
pub(super) fn mm_xyz(d: &Data, id: u64) -> R<XYZ> {
    let a = d.args(id, "CARTESIAN_POINT", 2)?[1].list()?;
    let [x, y, z] = a else {
        return Err(err("expected three source length coordinates"));
    };
    let max = 1_i128 << 47;
    Ok([
        coord(x, MM_GRID, max)?,
        coord(y, MM_GRID, max)?,
        coord(z, MM_GRID, max)?,
    ])
}
fn uv_component(v: &Val) -> R<i128> {
    coord(v, UV_GRID, UV_CAP)
}
pub(super) fn exact_uv(d: &Data, id: u64) -> R<UV> {
    let a = d.args(id, "CARTESIAN_POINT", 2)?[1].list()?;
    let [u, v] = a else {
        return Err(err("expected two source UV coordinates"));
    };
    Ok([uv_component(u)?, uv_component(v)?])
}
pub(super) fn exact_knots(v: &Val) -> R<Vec<i128>> {
    v.list()?.iter().map(uv_component).collect()
}
pub(super) fn metres(p: XYZ) -> Vec3 {
    let [x, y, z] = p.map(|q| q as f64 / METRE_GRID);
    Vec3::new(x, y, z)
}
pub(super) fn recovered_mm(p: Vec3) -> Option<XYZ> {
    let recover = |x: f64| {
        let n = (x * METRE_GRID).round();
        if !n.is_finite() || n.abs() > (1_u64 << 47) as f64 {
            return None;
        }
        let stored = n / METRE_GRID;
        (stored.to_bits() == x.to_bits() || (stored == 0. && x == 0.)).then_some(n as i128)
    };
    Some([recover(p.x)?, recover(p.y)?, recover(p.z)?])
}
pub(super) fn recovered_uv(u: [f64; 2]) -> Option<UV> {
    let recover = |x: f64| {
        let n = x * UV_GRID as f64;
        (n.is_finite() && n.abs() <= UV_CAP as f64 && n.fract() == 0.).then_some(n as i128)
    };
    Some([recover(u[0])?, recover(u[1])?])
}

pub(super) fn normalized_positive(v: &Val) -> R<(String, i32)> {
    let val = v.atom()?;
    let mut token = val.split(['E', 'e']);
    let literal = token.next().unwrap_or_default();
    let exp = token
        .next()
        .map(|v| v.parse::<i32>().ok())
        .unwrap_or(Some(0))
        .ok_or_else(|| err("invalid raw affine STEP weight exponent"))?;
    check(
        token.next().is_none() && !literal.starts_with('-'),
        "raw affine STEP weights must be positive",
    )?;
    let literal = literal.strip_prefix('+').unwrap_or(literal);
    let mut chars = String::with_capacity(literal.len());
    let mut after = false;
    let mut frac = 0i32;
    for v in literal.bytes() {
        if v == b'.' && !after {
            after = true;
            continue;
        }
        check(v.is_ascii_digit(), "invalid raw affine STEP weight literal")?;
        chars.push(v as char);
        if after {
            frac += 1;
        }
    }
    let all = chars.trim_start_matches('0');
    let digits = all.trim_end_matches('0');
    check(!digits.is_empty(), "raw affine STEP weight is zero")?;
    let exponent = exp
        .checked_sub(frac)
        .and_then(|e| e.checked_add((all.len() - digits.len()) as i32))
        .ok_or_else(|| err("raw affine STEP weight exponent overflow"))?;
    Ok((digits.to_owned(), exponent))
}
fn constant_weight<'a>(weights: impl Iterator<Item = &'a Val>, uv: bool) -> R<()> {
    let mut first = None;
    for v in weights {
        let raw = normalized_positive(v)?;
        if uv {
            check(
                raw.0 == "1" && raw.1 == 0,
                "raw affine UV weights must equal exactly one",
            )?;
        }
        if let Some(bound) = &first {
            check(
                bound == &raw,
                "affine STEP source weights differ before rounding",
            )?;
        } else {
            first = Some(raw);
        }
    }
    check(first.is_some(), "empty affine STEP raw weight list")
}
pub(super) fn exact_identity_origins(d: &Data) -> R<()> {
    for v in d.0.values() {
        if v.is("AXIS2_PLACEMENT_3D") {
            let a = v.args("AXIS2_PLACEMENT_3D", 4)?;
            check(
                mm_xyz(d, a[1].id()?)? == [0; 3],
                "source identity axis origin is not exactly zero",
            )?;
        } else if v.is("CARTESIAN_TRANSFORMATION_OPERATOR_3D") {
            let a = v.args("CARTESIAN_TRANSFORMATION_OPERATOR_3D", 8)?;
            check(
                mm_xyz(d, a[5].id()?)? == [0; 3] && normalized_positive(&a[6])? == ("1".into(), 0),
                "source mapped identity has nonzero translation or nonunit scale",
            )?;
        }
    }
    Ok(())
}
pub(super) fn curve_points(d: &Data, id: u64, uv: bool) -> R<Vec<u64>> {
    let c = d.get(id)?;
    let (p, k) = if c.is("B_SPLINE_CURVE_WITH_KNOTS") {
        let a = c.args("B_SPLINE_CURVE_WITH_KNOTS", 9)?;
        (&a[2], &a[7])
    } else {
        let a = c.list()?;
        constant_weight(
            parts(a, "RATIONAL_B_SPLINE_CURVE", 1)?[0].list()?.iter(),
            uv,
        )?;
        (
            &parts(a, "B_SPLINE_CURVE", 5)?[1],
            &parts(a, "B_SPLINE_CURVE_WITH_KNOTS", 3)?[1],
        )
    };
    exact_knots(k)?;
    p.refs()
}
pub(super) fn surface_points(d: &Data, id: u64) -> R<Vec<u64>> {
    let s = d.get(id)?;
    let (grid, u, v) = if s.is("B_SPLINE_SURFACE_WITH_KNOTS") {
        let a = s.args("B_SPLINE_SURFACE_WITH_KNOTS", 13)?;
        (&a[3], &a[10], &a[11])
    } else {
        let a = s.list()?;
        let mut weights = Vec::new();
        for row in parts(a, "RATIONAL_B_SPLINE_SURFACE", 1)?[0].list()? {
            weights.extend(row.list()?.iter());
        }
        constant_weight(weights.into_iter(), false)?;
        let k = parts(a, "B_SPLINE_SURFACE_WITH_KNOTS", 5)?;
        (&parts(a, "B_SPLINE_SURFACE", 7)?[2], &k[2], &k[3])
    };
    exact_knots(u)?;
    exact_knots(v)?;
    let mut p = Vec::new();
    for row in grid.list()? {
        p.extend(row.refs()?);
    }
    Ok(p)
}
pub(super) struct Grid {
    p: XYZ,
    du: XYZ,
    dv: XYZ,
    low: UV,
    span: UV,
}
impl Grid {
    pub(super) fn new(cp: [XYZ; 9], low: UV, high: UV) -> R<Grid> {
        let p = cp[0];
        let du = std::array::from_fn(|k| cp[6][k] - p[k]);
        let dv = std::array::from_fn(|k| cp[2][k] - p[k]);
        for u in 0..3 {
            for v in 0..3 {
                check(
                    (0..3).all(|k| {
                        2 * (cp[u * 3 + v][k] - p[k]) == u as i128 * du[k] + v as i128 * dv[k]
                    }),
                    "source millimetre support is not exactly affine",
                )?;
            }
        }
        let span = [high[0] - low[0], high[1] - low[1]];
        check(
            span[0] > 0 && span[1] > 0,
            "invalid source affine STEP chart domain",
        )?;
        Ok(Self {
            p,
            du,
            dv,
            low,
            span,
        })
    }
    pub(super) fn lift_matches(&self, uv: UV, p: XYZ) -> bool {
        let [u, v] = [uv[0] - self.low[0], uv[1] - self.low[1]];
        let [a, b] = self.span;
        // Input bounds (47-bit model, 32-bit UV) keep all products
        // and sums below signed i128 limits without truncation.
        (0..3).all(|k| (p[k] - self.p[k]) * a * b == self.du[k] * u * b + self.dv[k] * v * a)
    }
}
pub(super) fn mm_literal(n: i128) -> String {
    let sign = if n < 0 { "-" } else { "" };
    let n = n.abs();
    format!("{sign}{}.{:04}", n / MM_GRID, n % MM_GRID)
}

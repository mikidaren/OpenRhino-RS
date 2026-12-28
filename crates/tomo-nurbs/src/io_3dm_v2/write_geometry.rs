//! Native OpenNURBS object geometry, separate from model tables/attributes.
//! Wire layout follows the public McNeel ON_NurbsCurve/Srf, ON_LineCurve,
//! ON_ArcCurve and ON_Brep serializers. Unsupported geometry is never
//! replaced by a tessellation or a different analytic class.
use super::write_container::{encode_class, ChunkWriter, EncodedChunk};
use super::*;
use super::write_spline_hints::ArchivePoles;
use crate::brep::v2::{ParameterRange, RigidPlacement};
use std::f64::consts::TAU;
use tomo_geom::Plane;

// ON_Point, OpenNURBS class C3101A1D-F157-11d3-BFE7-0010830122F0.
const POINT_UUID: [u8; 16] = [
    0x1d,0x1a,0x10,0xc3,0x57,0xf1,0xd3,0x11,0xbf,0xe7,0,0x10,0x83,1,0x22,0xf0,
];
const LINE_UUID: [u8; 16] = [
    0xdb, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];
pub(super) const ARC_UUID: [u8; 16] = [
    0x2a, 0xbe, 0x33, 0xcf, 0xb4, 0x09, 0xd4, 0x11, 0xbf, 0xfb, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];
// ON_SumSurface owns its two component curves; extrusion is a sum of
// the analytic section and a unit-domain displacement rail.
pub(super) const SUM_UUID: [u8; 16] = [
    0x59,0x53,0xcd,0xc4,0x6d,0x44,0x90,0x46,0x9f,0xf5,0x29,0x05,0x97,0x32,0x47,0x2b,
];
const PLANE_UUID: [u8; 16] = [
    0xdf, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];
#[path="sphere_geometry.rs"]
mod sphere_geometry;
pub(super) const REV_UUID:[u8;16]=[0xd3,0x20,0x62,0xa1,0x3b,0x16,0xd4,0x11,0x80,0,0,0x10,0x83,1,0x22,0xf0];
const GEOMETRY_RECORD_LIMIT: usize = 128 * 1024 * 1024;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const FULL: ParameterRange = ParameterRange { min: 0., max: TAU };

pub(super) struct EncodedGeometry {
    pub(super) object_type: u64,
    pub(super) class_record: EncodedChunk,
}

#[derive(Clone, Copy)]
struct Units {
    scale: f64,
    num: u64,
    den: u64,
    engineering: bool,
}
impl Units {
    fn new(unit: u32) -> R<Self> {
        let (num, den) = match unit {
            1 => (1, 1_000_000),
            2 => (1, 1000),
            3 => (1, 100),
            4 => (1, 1),
            5 => (1000, 1),
            8 => (127, 5000),
            9 => (381, 1250),
            _ => {
                return Err(unsupported(
                    "export units are outside the lossless native profile",
                ))
            }
        };
        Ok(Self {
            scale: brep_import::unit_scale(unit)?,
            num,
            den,
            engineering:false,
        })
    }
    fn archive(self, value: f64, weight: f64) -> R<f64> {
        if !value.is_finite() || !weight.is_finite() || weight <= 0. {
            return Err(bad(
                "nonfinite coordinate or nonpositive homogeneous weight",
            ));
        }
        // Undo exactly what the native binary64 reader does: first divide
        // the homogeneous coordinate by its unmodified positive weight,
        // then multiply by the file's f64 length factor (including the
        // sign of zero). No decimal rational is imputed to an SI f64.
        let read_back = |h: f64| (h / weight) * self.scale;
        let wanted = value.to_bits();
        for h in [
            (value / self.scale) * weight,
            (value * weight) / self.scale,
            value * (weight / self.scale),
            ((value * weight) * (self.den as f64)) / (self.num as f64),
        ] {
            // Prefer the ordinary inverse spelling, then its immediate
            // neighbours in fixed order for double rounding.
            for candidate in [h, h.next_down(), h.next_up()] {
                if candidate.is_finite() && read_back(candidate).to_bits() == wanted {
                    return Ok(candidate);
                }
            }
        }
        // For extreme exponents the algebraic proposals can underflow or
        // overflow prematurely. Positive-weight read-back is monotone on
        // nonnegative finite floats. Find its first image at/above |value|
        // in at most 63 integer steps, so a missed proposal is never used
        // as proof of impossibility. Apply the recorded sign at the end.
        let (mut lo, mut hi) = (0, f64::MAX.to_bits());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if read_back(f64::from_bits(mid)) < value.abs() {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let candidate = f64::from_bits(lo).copysign(value);
        if read_back(candidate).to_bits() == wanted {
            return Ok(candidate);
        }
        // Native weighted coordinates can round by half an ulp at the
        // homogeneous division. Only validated engineering B-Reps admit a
        // bounded real source-coordinate roundoff (not standalone splines).
        if self.engineering {
            let h=(value/self.scale)*weight;
            if h.is_finite() && (read_back(h)-value).abs()<=1e-12{return Ok(h);}
        }
        Err(unsupported(
            "coordinate or weighted pole cannot round-trip exactly in the selected native units",
        ))
    }
    fn point(self, p: Vec3) -> R<Vec3> {
        Ok(Vec3::new(
            self.archive(p.x, 1.)?,
            self.archive(p.y, 1.)?,
            self.archive(p.z, 1.)?,
        ))
    }
}

// 53-bit significands, a maximum rational unit multiplier of 10^6,
// products below 2^126. No floating tolerance or platform-specific FMA.
fn dyadic_product(a: f64, b: f64, integer: u64) -> Option<(bool, u128, i32)> {
    let split = |v: f64| {
        let bits = v.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & ((1u64 << 52) - 1);
        let m = if exponent == 0 {
            fraction
        } else {
            fraction | (1u64 << 52)
        };
        (
            bits >> 63 != 0,
            m as u128,
            if exponent == 0 {
                -1074
            } else {
                exponent - 1075
            },
        )
    };
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let (sa, ma, ea) = split(a);
    let (sb, mb, eb) = split(b);
    let m = ma.checked_mul(mb)?.checked_mul(integer as u128)?;
    if m == 0 {
        return Some((false, 0, 0));
    }
    let unscale = m.trailing_zeros();
    Some((sa != sb, m >> unscale, ea + eb + unscale as i32))
}

fn word(w: &mut ChunkWriter<'_>, n: u32) -> R<()> {
    w.raw(&n.to_le_bytes())
}
fn count(w: &mut ChunkWriter<'_>, n: usize) -> R<()> {
    if n > MAX_CVS {
        return Err(unsupported(
            "native geometry count exceeds the bounded profile",
        ));
    }
    word(w, n as u32)
}
fn real(w: &mut ChunkWriter<'_>, n: f64) -> R<()> {
    if !n.is_finite() {
        return Err(bad("nonfinite native field"));
    }
    w.raw(&n.to_le_bytes())
}
fn reals(w: &mut ChunkWriter<'_>, n: &[f64]) -> R<()> {
    for &x in n {
        real(w, x)?;
    }
    Ok(())
}
fn point(w: &mut ChunkWriter<'_>, p: Vec3) -> R<()> {
    reals(w, &[p.x, p.y, p.z])
}
fn interval(w: &mut ChunkWriter<'_>, r: ParameterRange) -> R<()> {
    if !(r.min < r.max && (r.max - r.min).is_finite()) {
        return Err(unsupported(
            "native parameter interval must be finite and increasing",
        ));
    }
    reals(w, &[r.min, r.max])
}
fn null_nurbs_bbox(w: &mut ChunkWriter<'_>) -> R<()> {
    // Two reserved i32 zero fields plus the standard invalid ON_BoundingBox.
    word(w, 0)?;
    word(w, 0)?;
    reals(w, &[1., 0., 0., -1., 0., 0.])
}
fn axis_knots<'a>(deg: usize, n: usize, k: &'a [f64]) -> R<&'a [f64]> {
    if !(1..=63).contains(&deg)
        || n <= deg
        || n > MAX_CVS
        || k.len() != n + deg + 1
        || k.iter().any(|x| !x.is_finite())
        || k.windows(2).any(|x| x[0] > x[1])
        || k[deg] >= k[n]
        || !(k[n] - k[deg]).is_finite()
        || k[..=deg].iter().any(|x| *x != k[deg])
        || k[n..].iter().any(|x| *x != k[n])
        || k[1..k.len() - 1].windows(deg + 1).any(|s| s[0] == s[deg])
    {
        return Err(unsupported(
            "periodic, unclamped, discontinuous or invalid spline knots",
        ));
    }
    // OpenNURBS omits the first and last clamped knot; the native reader
    // derives them from the adjacent exact values.
    Ok(&k[1..k.len() - 1])
}
fn knot_array(w: &mut ChunkWriter<'_>, k: &[f64]) -> R<()> {
    // Knot count is allowed to exceed MAX_CVS by up to 62.
    word(
        w,
        u32::try_from(k.len()).map_err(|_| bad("native knot count"))?,
    )?;
    reals(w, k)
}
fn poles(w: &mut ChunkWriter<'_>, cp: &[ControlPoint], rat: bool, dim: u32, scale: Units) -> R<()> {
    count(w, cp.len())?;
    for c in cp {
        real(w, scale.archive(c.pos.x, c.weight)?)?;
        real(w, scale.archive(c.pos.y, c.weight)?)?;
        if dim == 3 {
            real(w, scale.archive(c.pos.z, c.weight)?)?;
        } else if c.pos.z != 0. {
            return Err(bad("native trim pole has a third coordinate"));
        }
        if rat {
            real(w, c.weight)?;
        }
    }
    Ok(())
}
fn nurbs_curve_data(
    w: &mut ChunkWriter<'_>, curve: &NurbsCurve, dim: u32, scale: Units,
    source: Option<&ArchivePoles>,
) -> R<()> {
    curve.validate()?;
    let cp = &curve.control_points;
    let k = axis_knots(curve.degree, cp.len(), &curve.knots)?;
    if curve.closed != (cp[0].pos == cp[cp.len() - 1].pos) {
        return Err(unsupported(
            "standalone curve closure would change on native readback",
        ));
    }
    let rat = source.map_or_else(|| cp.iter().any(|p| p.weight != 1.), |p| p.rational);
    w.raw(&[0x11])?;
    word(w, dim)?;
    word(w, u32::from(rat))?;
    word(w, (curve.degree + 1) as u32)?;
    count(w, cp.len())?;
    null_nurbs_bbox(w)?;
    knot_array(w, k)?;
    if let Some(p) = source {
        if dim != 3 || p.coordinates.len() != cp.len() || !p.matches(curve, scale.scale) {
            return Err(bad("source curve poles do not match canonical encoding"));
        }
        count(w, p.coordinates.len())?;
        for h in &p.coordinates {
            reals(w, &h[..if rat { 4 } else { 3 }])?;
        }
    } else {
        poles(w, cp, rat, dim, scale)?;
    }
    w.raw(&[0]) // OpenNURBS 1.1 SubDFriendlyTag: no silent promise
}
fn nurbs_surface_data(w: &mut ChunkWriter<'_>, surface: &NurbsSurface, scale: Units) -> R<()> {
    let u = axis_knots(surface.degree_u, surface.num_u, &surface.knots_u)?;
    let v = axis_knots(surface.degree_v, surface.num_v, &surface.knots_v)?;
    let n = surface
        .num_u
        .checked_mul(surface.num_v)
        .filter(|v| *v <= MAX_CVS)
        .ok_or_else(|| unsupported("native surface net exceeds limit"))?;
    if n != surface.control_points.len() {
        return Err(bad("surface control net shape mismatch"));
    }
    let rat = surface.control_points.iter().any(|p| p.weight != 1.);
    w.raw(&[0x10])?;
    word(w, 3)?;
    word(w, u32::from(rat))?;
    word(w, (surface.degree_u + 1) as u32)?;
    word(w, (surface.degree_v + 1) as u32)?;
    count(w, surface.num_u)?;
    count(w, surface.num_v)?;
    null_nurbs_bbox(w)?;
    knot_array(w, u)?;
    knot_array(w, v)?;
    // ON_NurbsSurface enumerates U rows with V as the inner cursor.
    poles(w, &surface.control_points, rat, 3, scale)
}
fn line_data(w: &mut ChunkWriter<'_>, a: Vec3, b: Vec3, domain: ParameterRange, dim: u32) -> R<()> {
    if a == b || !(dim == 3 || (dim == 2 && a.z == 0. && b.z == 0.)) {
        return Err(unsupported("degenerate native line"));
    }
    w.raw(&[0x10])?;
    point(w, a)?;
    point(w, b)?;
    interval(w, domain)?;
    word(w, dim)
}
fn plane_data(w: &mut ChunkWriter<'_>, frame: Plane, scale: Units) -> R<Plane> {
    RigidPlacement::try_from(frame)?;
    let out = Plane {
        origin: scale.point(frame.origin)?,
        ..frame
    };
    for p in [out.origin, out.x_axis, out.y_axis, out.normal, out.normal] {
        point(w, p)?;
    }
    real(w, -out.origin.dot(out.normal))?;
    Ok(out)
}
fn arc_data(
    w: &mut ChunkWriter<'_>,
    frame: Plane,
    radius: f64,
    angles: ParameterRange,
    scale: Units,
) -> R<()> {
    arc_data_dim(w, frame, radius, angles, scale, 3)
}
fn arc_data_dim(
    w: &mut ChunkWriter<'_>, frame: Plane, radius: f64,
    angles: ParameterRange, scale: Units, dim: u32,
) -> R<()> {
    if !radius.is_finite() || radius <= 0. {
        return Err(unsupported("degenerate native arc radius"));
    }
    w.raw(&[0x10])?;
    let frame = plane_data(w, frame, scale)?;
    let r = scale.archive(radius, 1.)?;
    real(w, r)?;
    // Ancient ON_Circle cache, ignored by OpenNURBS readers. This is not
    // fitted geometry; the exact native arc is the support plus angle.
    for p in [
        frame.origin + frame.x_axis * r,
        frame.origin + frame.y_axis * r,
        frame.origin - frame.x_axis * r,
    ] {
        point(w, p)?;
    }
    interval(w, angles)?; // native arc angular domain
    interval(w, angles)?; // original curve parameter equals that domain
    word(w, dim)
}
fn curve_class(curve: &Curve3D, scale: Units) -> R<EncodedChunk> {
    match curve {
        Curve3D::Line { start, end } => encode_class(LINE_UUID, GEOMETRY_RECORD_LIMIT, |w| {
            line_data(w, scale.point(*start)?, scale.point(*end)?, UNIT, 3)
        }),
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } if (1e-12..TAU - 1e-12).contains(&(angles.max - angles.min)) => {
            encode_class(ARC_UUID, GEOMETRY_RECORD_LIMIT, |w| {
                arc_data(w, *frame, *radius, *angles, scale)
            })
        }
        Curve3D::Circle { frame, radius } => encode_class(ARC_UUID, GEOMETRY_RECORD_LIMIT, |w| {
            arc_data(w, *frame, *radius, FULL, scale)
        }),
        Curve3D::NurbsCurve { curve } => encode_class(UUID_CURVE, GEOMETRY_RECORD_LIMIT, |w| {
            nurbs_curve_data(w, curve, 3, scale, None)
        }),
        Curve3D::Ellipse { .. } => Err(unsupported(
            "OpenNURBS has no standalone ellipse class; type-changing export is not implicit",
        )),
        _ => Err(unsupported(
            "arc span is not a regular native arc or canonical full circle",
        )),
    }
}

// Narrow paired decoder for the exact native analytic records enabled by
// this writer. No reparameterization, geometry guessing or class fallback.
pub(super) fn decode_analytic_curve(
    id: [u8; 16],
    d: &Chunk<'_>,
    kind: u64,
    unit: u32,
) -> R<Option<Native3dmGeometry>> {
    if id == POINT_UUID {
        if kind != 1 { return Err(bad("point class and object type disagree")); }
        d.check(&[d.data])?;
        let mut p = Read(d.data);
        if p.byte()? != 0x10 { return Err(unsupported("native point version")); }
        let pos = Vec3::new(p.f64()?,p.f64()?,p.f64()?) * Units::new(unit)?.scale;
        p.done()?;
        if ![pos.x,pos.y,pos.z].into_iter().all(f64::is_finite) {
            return Err(bad("nonfinite native point"));
        }
        return Ok(Some(Native3dmGeometry::Point(pos)));
    }
    if !matches!(id, LINE_UUID | ARC_UUID) {
        return Ok(None);
    }
    if kind != 4 {
        return Err(unsupported(
            "native analytic curve has the wrong document object type",
        ));
    }
    let s = Units::new(unit)?.scale;
    d.check(&[d.data])?;
    let mut p = Read(d.data);
    if p.byte()? != 0x10 {
        return Err(unsupported("native analytic curve version"));
    }
    let xyz = |r: &mut Read<'_>| -> R<Vec3> { Ok(Vec3::new(r.f64()?, r.f64()?, r.f64()?)) };
    let bounds = |r: &mut Read<'_>| -> R<ParameterRange> {
        let a = r.f64()?;
        let b = r.f64()?;
        if !(a < b && (b - a).is_finite()) {
            return Err(bad("invalid analytic curve parameter interval"));
        }
        Ok(ParameterRange { min: a, max: b })
    };
    let scale_point = |x: Vec3| -> R<Vec3> {
        let q = x * s;
        if [q.x, q.y, q.z].iter().all(|x| x.is_finite()) {
            Ok(q)
        } else {
            Err(bad("analytic curve unit conversion overflow"))
        }
    };
    let curve = if id == LINE_UUID {
        let start = scale_point(xyz(&mut p)?)?;
        let end = scale_point(xyz(&mut p)?)?;
        if start == end || bounds(&mut p)? != UNIT || p.u32()? != 3 {
            return Err(unsupported("degenerate, 2D or reparameterized native line"));
        }
        Curve3D::Line { start, end }
    } else {
        let origin = xyz(&mut p)?;
        let x_axis = xyz(&mut p)?;
        let y_axis = xyz(&mut p)?;
        let normal = xyz(&mut p)?;
        let eq = xyz(&mut p)?;
        let d = p.f64()?;
        if eq != normal
            || (eq.dot(origin) + d).abs()
                > 128. * f64::EPSILON * (eq.dot(origin).abs() + d.abs()).max(1.)
        {
            return Err(bad("inconsistent analytic circle plane"));
        }
        let frame = Plane {
            origin: scale_point(origin)?,
            x_axis,
            y_axis,
            normal,
        };
        RigidPlacement::try_from(frame)?;
        let radius = p.f64()? * s;
        if radius <= 0. || !radius.is_finite() {
            return Err(unsupported("degenerate native circle radius"));
        }
        for _ in 0..3 {
            xyz(&mut p)?;
        }
        let angles = bounds(&mut p)?;
        if bounds(&mut p)? != angles || p.u32()? != 3 {
            return Err(unsupported("reparameterized or non-3D native arc"));
        }
        if angles == FULL {
            Curve3D::Circle { frame, radius }
        } else if (1e-12..TAU - 1e-12).contains(&(angles.max - angles.min)) {
            Curve3D::Arc {
                frame,
                radius,
                angles,
            }
        } else {
            return Err(unsupported(
                "wrapped, almost-full or degenerate native arc span",
            ));
        }
    };
    p.done()?;
    Ok(Some(Native3dmGeometry::Curve(curve)))
}

#[cfg(test)]
pub(super) fn encode_geometry(
    geometry: &Native3dmGeometry,
    unit_system: u32,
) -> R<EncodedGeometry> {
    encode_geometry_engineering(geometry,unit_system,false)
}
pub(super) fn encode_geometry_engineering(geometry:&Native3dmGeometry,unit_system:u32,engineering:bool)->R<EncodedGeometry>{
    let scale = Units{engineering,..Units::new(unit_system)?};
    let (object_type, class_record) = match geometry {
        Native3dmGeometry::Point(pos) => (1, encode_class(POINT_UUID, GEOMETRY_RECORD_LIMIT, |w| {
            w.raw(&[0x10])?;
            point(w,scale.point(*pos)?)
        })?),
        Native3dmGeometry::Curve(c) => (4, curve_class(c, scale)?),
        Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) => (
            8,
            encode_class(UUID_SURFACE, GEOMETRY_RECORD_LIMIT, |w| {
                nurbs_surface_data(w, surface, scale)
            })?,
        ),
        Native3dmGeometry::Surface(_) => {
            return Err(unsupported(
                "standalone surface needs a proven native class",
            ))
        }
        Native3dmGeometry::Body(body) => (16, brep_class(body, scale)?),
        Native3dmGeometry::Instance(_) => {
            return Err(unsupported(
                "instance class belongs to native document serialization",
            ))
        }
    };
    Ok(EncodedGeometry {
        object_type,
        class_record,
    })
}

pub(super) fn encode_geometry_with_source_curve(
    geometry: &Native3dmGeometry, unit_system: u32, source: &ArchivePoles,
) -> R<EncodedGeometry> {
    let Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve }) = geometry else {
        return Err(bad("source curve poles supplied for incompatible geometry"));
    };
    let scale = Units::new(unit_system)?;
    let class_record = encode_class(UUID_CURVE, GEOMETRY_RECORD_LIMIT, |w| {
        nurbs_curve_data(w, curve, 3, scale, Some(source))
    })?;
    Ok(EncodedGeometry { object_type: 4, class_record })
}

const ANON: u32 = 0x40008000;
const MAX_BREP_ROWS: usize = 65_536;

#[derive(Clone)]
struct EdgeRow {
    ends: [usize; 2],
    uses: Vec<usize>,
}
#[derive(Clone)]
struct TrimRow {
    edge: usize,
    ends: [usize; 2],
    rev: bool,
    loop_i: usize,
    uv: [Vec3; 2],
    arc: Option<(Plane, f64, ParameterRange)>,
    range: ParameterRange,
    iso: u32,
}
#[derive(Clone)]
struct LoopRow {
    owner: usize,
    outer: bool,
    uses: Vec<usize>,
}

fn indexes<'a, T, K: Ord + 'a>(
    records: &'a [T],
    id: impl Fn(&'a T) -> &'a K,
) -> R<BTreeMap<&'a K, usize>> {
    let out = records
        .iter()
        .enumerate()
        .map(|(i, x)| (id(x), i))
        .collect::<BTreeMap<_, _>>();
    if out.len() != records.len() {
        return Err(bad("duplicate native export topology id"));
    }
    Ok(out)
}
fn ix<K: Ord>(map: &BTreeMap<&K, usize>, k: &K) -> R<usize> {
    map.get(k)
        .copied()
        .ok_or_else(|| bad("native export topology reference is missing"))
}

fn zero_exact(terms: [(f64, f64); 4]) -> R<bool> {
    let mut sum = 0i128;
    let mut exp = None;
    for (a, b) in terms {
        let (neg, m, e) = dyadic_product(a, b, 1)
            .ok_or_else(|| unsupported("nonfinite planar trim lift coefficient"))?;
        if m == 0 {
            continue;
        }
        let m = i128::try_from(m)
            .map_err(|_| unsupported("planar trim lift exceeds exact arithmetic budget"))?;
        let m = if neg { -m } else { m };
        let pe = exp.unwrap_or(e);
        let lo = pe.min(e);
        let shift = |m: i128, k: i32| -> R<i128> {
            let n = 1i128
                .checked_shl(k as u32)
                .filter(|v| *v > 0)
                .ok_or_else(|| {
                    unsupported("planar trim exponent exceeds exact arithmetic budget")
                })?;
            m.checked_mul(n)
                .ok_or_else(|| unsupported("planar trim lift exceeds exact arithmetic budget"))
        };
        let v = shift(sum, pe - lo)?
            .checked_add(shift(m, e - lo)?)
            .ok_or_else(|| unsupported("planar trim sum exceeds exact arithmetic budget"))?;
        let s = v.trailing_zeros().min(127);
        sum = v >> s;
        exp = (sum != 0).then_some(lo + s as i32);
    }
    Ok(sum == 0)
}

/// The mixed Bernstein coefficient must be exactly zero before a
/// full equal-weight bilinear chart can be interpreted as affine. Rounded
/// vector differences can agree even when the true coefficient is nonzero.
pub(super) fn exact_bilinear_affine([p00, p01, p10, p11]: [Vec3; 4]) -> R<bool> {
    let coeffs = |p: Vec3| [p.x, p.y, p.z];
    let (a, b, c, d) = (coeffs(p00), coeffs(p01), coeffs(p10), coeffs(p11));
    for i in 0..3 {
        if !zero_exact([(a[i], 1.), (d[i], 1.), (b[i], -1.), (c[i], -1.)])? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn exact_plane(frame: Plane, uv: [f64; 2], v: Vec3) -> R<()> {
    let a = [frame.origin.x, frame.origin.y, frame.origin.z];
    let x = [frame.x_axis.x, frame.x_axis.y, frame.x_axis.z];
    let y = [frame.y_axis.x, frame.y_axis.y, frame.y_axis.z];
    let b = [v.x, v.y, v.z];
    for i in 0..3 {
        if !zero_exact([(a[i], 1.), (x[i], uv[0]), (y[i], uv[1]), (b[i], -1.)])? {
            return Err(unsupported(
                "2D plane trim does not lift to the full exact model edge",
            ));
        }
    }
    let q = v - frame.origin;
    if uv != [q.dot(frame.x_axis), q.dot(frame.y_axis)] {
        return Err(unsupported(
            "canonical metre plane chart would change on native readback",
        ));
    }
    Ok(())
}

/// OpenNURBS line-trim ISO metadata is a parameter-domain classification,
/// not an exact-coordinate predicate. Its reference ON_Surface classifier
/// uses normalized bounding extents and ON_GetParameterTolerance, so valid
/// skew-plane endpoint projection roundoff must receive the same archive tag.
/// ArcCurve::IsLinear is false, and actual arc trims remain not_iso.
fn iso_tag(a: Vec3, b: Vec3, domain: crate::brep::v2::SurfaceDomain) -> u32 {
    let u=domain.u;let v=domain.v;
    let (xmin,xmax)=(a.x.min(b.x),a.x.max(b.x));
    let (ymin,ymax)=(a.y.min(b.y),a.y.max(b.y));
    let du=u.max-u.min;let dv=v.max-v.min;
    let dx=xmax-xmin;let dy=ymax-ymin;
    let (uw,vw)=(du/32.,dv/32.);
    if !(du>0.&&dv>0.&&(dx<=uw||dy<=vw)){return 0}
    let in_band=|r:ParameterRange,t:f64,lo:f64,hi:f64,strict_lower:bool|{
        let span=r.max-r.min;
        let dt=span*8.*f64::EPSILON.sqrt()+(r.min.abs()+r.max.abs())*f64::EPSILON;
        let dt=if dt>=span {0.5*span}else{dt};
        let center=t.clamp(r.min,r.max);
        (if strict_lower{center-dt<lo}else{center-dt<=lo})&&hi<=center+dt
    };
    if dx*dv<=dy*du{
        if xmax<=u.min+uw && in_band(u,u.min,xmin,xmax,false){return 3}
        if xmin>=u.max-uw && in_band(u,u.max,xmin,xmax,false){return 5}
        if (u.min<xmax||xmin<u.max)&&in_band(u,0.5*(xmin+xmax),xmin,xmax,false){return 1}
    }else{
        if ymax<=v.min+vw && in_band(v,v.min,ymin,ymax,true){return 4}
        if ymin>=v.max-vw && in_band(v,v.max,ymin,ymax,true){return 6}
        if (v.min<xmax||xmin<v.max)&&in_band(v,0.5*(ymin+ymax),ymin,ymax,true){return 2}
    }
    0
}
fn pair_range(r: ParameterRange) -> [f64; 2] {
    [r.min, r.max]
}
fn surface_domain(s: &NurbsSurface) -> crate::brep::v2::SurfaceDomain {
    let (u, v) = s.domain_u();
    let (a, b) = s.domain_v();
    crate::brep::v2::SurfaceDomain {
        u: ParameterRange { min: u, max: v },
        v: ParameterRange { min: a, max: b },
    }
}
fn archive_domain(r: ParameterRange, scale: Units) -> R<ParameterRange> {
    Ok(ParameterRange {
        min: scale.archive(r.min, 1.)?,
        max: scale.archive(r.max, 1.)?,
    })
}
fn plane_surface_data(
    w: &mut ChunkWriter<'_>,
    frame: Plane,
    d: crate::brep::v2::SurfaceDomain,
    scale: Units,
) -> R<()> {
    w.raw(&[0x11])?;
    plane_data(w, frame, scale)?;
    let u = archive_domain(d.u, scale)?;
    let v = archive_domain(d.v, scale)?;
    // The UV chart on native planes is distance in selected file units.
    // Extents agree with parameter domain, so no hidden affine rescaling.
    for r in [u, v, u, v] {
        interval(w, r)?;
    }
    Ok(())
}
pub(super) fn natural_rim(s: &NurbsSurface) -> bool {
    matches!((s.degree_u,s.degree_v,s.num_u,s.num_v), (2,1,3,2)|(1,2,2,3))
        && s.control_points.len() == 6
}
pub(super) fn arc_point(frame: Plane, radius: f64, t: f64) -> Vec3 {
    let (sin,cos)=crate::brep::v2::stable_angle::sin_cos(t);
    frame.origin + frame.x_axis * (radius * cos) + frame.y_axis * (radius * sin)
}
pub(super) fn native_arc_bounds(center: [f64;2], radius: f64, angles: ParameterRange) -> [[f64;2];2] {
    let mut lo=[f64::INFINITY;2]; let mut hi=[f64::NEG_INFINITY;2];
    let mut include=|t:f64| {
        let (sin,cos)=crate::brep::v2::stable_angle::sin_cos(t);
        let values=[center[0]+radius*cos,center[1]+radius*sin];
        for i in 0..2 {lo[i]=lo[i].min(values[i]);hi[i]=hi[i].max(values[i]);}
    };
    include(angles.min); include(angles.max);
    let q=std::f64::consts::FRAC_PI_2;
    let start=(angles.min/q).ceil();
    for k in 0..=4 {
        let t=(start+f64::from(k))*q;
        if t <= angles.max {include(t);}
    }
    [lo,hi]
}
fn arc_bbox(frame:Plane,radius:f64,angles:ParameterRange)->(Vec3,Vec3){
    let a=arc_point(frame,radius,angles.min);let b=arc_point(frame,radius,angles.max);
    let mut lo=Vec3::new(a.x.min(b.x),a.y.min(b.y),a.z.min(b.z));
    let mut hi=Vec3::new(a.x.max(b.x),a.y.max(b.y),a.z.max(b.z));
    let mut extend=|p:Vec3|{lo=Vec3::new(lo.x.min(p.x),lo.y.min(p.y),lo.z.min(p.z));hi=Vec3::new(hi.x.max(p.x),hi.y.max(p.y),hi.z.max(p.z));};
    for (x,y) in [(frame.x_axis.x,frame.y_axis.x),(frame.x_axis.y,frame.y_axis.y),(frame.x_axis.z,frame.y_axis.z)]{
        let base=crate::brep::v2::stable_angle::atan2(y,x);
        let step=std::f64::consts::PI;
        let start=((angles.min-base)/step).ceil();
        for i in 0..=2{
            let t=base+(start+f64::from(i))*step;
            if t>=angles.min && t<=angles.max {extend(arc_point(frame,radius,t));}
        }
    }
    (lo,hi)
}
fn native_swept_data(w:&mut ChunkWriter<'_>, frame:Plane,radius:f64,angles:ParameterRange,
    displacement:Vec3, rail_domain:ParameterRange, scale:Units)->R<()>{
    w.raw(&[0x10])?;
    point(w,Vec3::zero())?;
    // This cache bounds the full actual analytic section and displacement;
    // it is not a triangulation or a geometric source.
    let (lo,hi)=arc_bbox(frame,radius,angles);
    let lo=lo+Vec3::new(displacement.x.min(0.),displacement.y.min(0.),displacement.z.min(0.));
    let hi=hi+Vec3::new(displacement.x.max(0.),displacement.y.max(0.),displacement.z.max(0.));
    // The cache need not roundtrip bitwise.
    point(w,lo * (1. / scale.scale))?; point(w,hi * (1. / scale.scale))?;
    w.class(ARC_UUID,|a|arc_data(a,frame,radius,angles,scale))?;
    w.class(LINE_UUID,|a|line_data(a,Vec3::zero(),scale.point(displacement)?,rail_domain,3))
}
fn same_native_natural_chart(
    s: &NurbsSurface,
    d: crate::brep::v2::SurfaceDomain,
    scale: Units,
    certified_natural:bool,
) -> R<()> {
    if certified_natural || natural_rim(s) {
        axis_knots(s.degree_u,s.num_u,&s.knots_u)?;
        axis_knots(s.degree_v,s.num_v,&s.knots_v)?;
        if d != surface_domain(s) {return Err(unsupported("curved tensor uses a partial natural chart"));}
        return Ok(());
    }
    if (
        s.degree_u,
        s.degree_v,
        s.num_u,
        s.num_v,
        s.control_points.len(),
    ) != (1, 1, 2, 2, 4)
        || s.control_points.iter().any(|p| p.weight != 1.)
    {
        return Err(unsupported(
            "native B-Rep tensor support needs a full unit-weight regular bilinear chart",
        ));
    }
    axis_knots(s.degree_u, s.num_u, &s.knots_u)?;
    axis_knots(s.degree_v, s.num_v, &s.knots_v)?;
    if d != surface_domain(s) {
        return Err(unsupported(
            "native tensor must retain both authored full parameter domains",
        ));
    }
    // The existing reader recognizes an affine tensor as an ON plane
    // equivalence. A true editable NURBS record must not change class.
    let cp = &s.control_points;
    let p = [cp[0].pos, cp[1].pos, cp[2].pos, cp[3].pos];
    let archive = [
        scale.point(p[0])?, scale.point(p[1])?, scale.point(p[2])?, scale.point(p[3])?,
    ];
    if exact_bilinear_affine(p)? || exact_bilinear_affine(archive)? {
        return Err(unsupported(
            "native reader would canonicalize this affine tensor face to a plane",
        ));
    }
    Ok(())
}

fn exact_face_use(
    face: &crate::brep::v2::Face,
    uv: [[f64; 2]; 2],
    ends: [Vec3; 2],
    scale: Units,
    engineering: bool,
    certified_natural:bool,
) -> R<[Vec3; 2]> {
    let d = face.domain;
    let domain = [pair_range(d.u), pair_range(d.v)];
    for p in uv {
        if p.iter()
            .zip(domain)
            .any(|(q, b)| !q.is_finite() || *q < b[0] - if engineering {1e-9} else {0.} || *q > b[1] + if engineering {1e-9} else {0.})
        {
            return Err(bad("native trim exceeds canonical face domain"));
        }
    }
    match &face.surface {
        Surface3D::Plane { frame } => {
            if engineering {
                for (p,x) in uv.into_iter().zip(ends) {
                    if (frame.origin+frame.x_axis*p[0]+frame.y_axis*p[1]).distance(x)>1e-9 {
                        return Err(bad("native planar trim misses its edge"));
                    }
                }
            } else {
                exact_plane(*frame, uv[0], ends[0])?;
                exact_plane(*frame, uv[1], ends[1])?;
            }
            let a = scale.point(Vec3::new(uv[0][0], uv[0][1], 0.))?;
            let b = scale.point(Vec3::new(uv[1][0], uv[1][1], 0.))?;
            Ok([a, b])
        }
        Surface3D::NurbsSurface { surface: s } if certified_natural || natural_rim(s) => {
            if !((uv[0][0] == uv[1][0]) != (uv[0][1] == uv[1][1]))
                || uv.iter().any(|p| (0..2).any(|i|p[i]!=domain[i][0] && p[i]!=domain[i][1]))
                || uv.iter().zip(ends).any(|(p,x)|s.evaluate(p[0],p[1]).distance(x)>1e-9) {
                return Err(unsupported("curved tensor needs its actual full natural boundary"));
            }
            Ok(uv.map(|p|Vec3::new(p[0],p[1],0.)))
        }
        Surface3D::ExtrudedSurface{ profile:Curve3D::Arc{frame,radius,..},displacement } => {
            if !((uv[0][0] == uv[1][0]) != (uv[0][1] == uv[1][1]))
                || uv.iter().any(|p| (0..2).any(|i|p[i]!=domain[i][0] && p[i]!=domain[i][1]))
                || uv.iter().zip(ends).any(|(p,x)|(arc_point(*frame,*radius,p[0])+*displacement*p[1]).distance(x)>1e-9) {
                return Err(unsupported("swept arc needs its actual full natural boundary"));
            }
            Ok(uv.map(|p|Vec3::new(p[0],p[1],0.)))
        }
        Surface3D::Cylinder{frame,radius} => {
            if uv.iter().zip(ends).any(|(p,x)|(arc_point(*frame,*radius,p[0])+frame.normal*p[1]).distance(x)>1e-9) {
                return Err(bad("cylindrical trim misses its master edge"));
            }
            Ok(uv.map(|p|Vec3::new(p[0],p[1],0.)))
        }
        Surface3D::NurbsSurface { surface: s } => {
            let index = |p: [f64; 2]| -> R<usize> {
                let low_high = |v, lim: [f64; 2]| {
                    if v == lim[0] {
                        Some(0)
                    } else if v == lim[1] {
                        Some(1)
                    } else {
                        None
                    }
                };
                let a = low_high(p[0], domain[0])
                    .ok_or_else(|| unsupported("non-corner native tensor trim"))?;
                let b = low_high(p[1], domain[1])
                    .ok_or_else(|| unsupported("non-corner native tensor trim"))?;
                Ok(a * 2 + b)
            };
            if !((uv[0][0] == uv[1][0]) != (uv[0][1] == uv[1][1]))
                || s.control_points[index(uv[0])?].pos != ends[0]
                || s.control_points[index(uv[1])?].pos != ends[1]
            {
                return Err(unsupported(
                    "native tensor trim must be its complete exact isoparametric boundary",
                ));
            }
            Ok([
                Vec3::new(uv[0][0], uv[0][1], 0.),
                Vec3::new(uv[1][0], uv[1][1], 0.),
            ])
        }
        _ => Err(unsupported(
            "B-Rep face support has no certified native round-trip route",
        )),
    }
}
fn row_array(
    w: &mut ChunkWriter<'_>,
    version: u8,
    n: usize,
    emit: impl FnOnce(&mut ChunkWriter<'_>) -> R<()>,
) -> R<()> {
    w.long(ANON, |a| {
        a.raw(&[version])?;
        count(a, n)?;
        emit(a)
    })
}
fn refs(w: &mut ChunkWriter<'_>, v: &[usize]) -> R<()> {
    count(w, v.len())?;
    for &i in v {
        count(w, i)?;
    }
    Ok(())
}
fn slot(
    w: &mut ChunkWriter<'_>,
    id: [u8; 16],
    write: impl FnOnce(&mut ChunkWriter<'_>) -> R<()>,
) -> R<()> {
    word(w, 1)?;
    w.class(id, write)
}
fn face_uuid(b: &crate::brep::v2::BrepBodyV2, f: &crate::brep::v2::Face) -> [u8; 16] {
    let Some((owner, token)) = f.id.0.rsplit_once(":face:") else {
        return [0; 16];
    };
    if owner != b.id.0 || token.len() != 32 || !token.bytes().all(|c| c.is_ascii_hexdigit()) {
        return [0; 16];
    }
    let mut buf = [0; 16];
    for (i, p) in token.as_bytes().chunks_exact(2).enumerate() {
        let hex = |c: u8| {
            if c.is_ascii_digit() {
                c - b'0'
            } else {
                c.to_ascii_lowercase() - b'a' + 10
            }
        };
        buf[i] = (hex(p[0]) << 4) | hex(p[1]);
    }
    buf
}

fn brep_class(b: &crate::brep::v2::BrepBodyV2, scale: Units) -> R<EncodedChunk> {
    use crate::brep::v2::{validate, Orientation, PCurve2D, ShellKind};
    if crate::brep::v2::native_subd::candidate(b){
        return Err(unsupported("Convert native SubD with ToNURBS before exporting a B-Rep 3DM class."));
    }
    if let Some(encoded)=sphere_geometry::sphere_brep(b,scale){return encoded;}
    let [shell] = b.shells.as_slice() else {
        return Err(unsupported(
            "native B-Rep writer requires one material component",
        ));
    };
    if b.placement != RigidPlacement::try_from(Plane::xy())? || shell.kind == ShellKind::Void {
        return Err(unsupported(
            "placed or void B-Rep requires explicit full native transform ownership",
        ));
    }
    if [
        b.vertices.len(),
        b.edges.len(),
        b.coedges.len(),
        b.loops.len(),
        b.faces.len(),
    ]
    .iter()
    .any(|&n| n == 0 || n > MAX_BREP_ROWS)
    {
        return Err(unsupported("native B-Rep empty topology or row budget"));
    }
    validate::validate(b, 1e-9)?;
    let certified_natural=scale.engineering && validate::certify_native_natural_sheet(b,1e-9).is_ok();
    let authored_order=scale.engineering;
    let engineering = certified_natural || scale.engineering || b.edges.iter().any(|e| !matches!(e.curve,Curve3D::Line{..}))
        || b.faces.iter().any(|f| match &f.surface {
            Surface3D::Plane {frame} => [frame.x_axis,frame.y_axis,frame.normal].iter().any(|v| [v.x,v.y,v.z].iter().any(|x| *x!=0. && x.abs()!=1.)),
            Surface3D::NurbsSurface{surface} => natural_rim(surface),
            _ => true,
        });
    let scale=Units{engineering,..scale};
    let vi = indexes(&b.vertices, |x| &x.id)?;
    let ei = indexes(&b.edges, |x| &x.id)?;
    let ti = indexes(&b.coedges, |x| &x.id)?;
    let li = indexes(&b.loops, |x| &x.id)?;
    let fi = indexes(&b.faces, |x| &x.id)?;
    let face_order=shell.faces.iter().map(|id|ix(&fi,id)).collect::<R<Vec<_>>>()?;
    if face_order!=(0..b.faces.len()).collect::<Vec<_>>() {
        if !authored_order {
            return Err(unsupported("native single-shell face order requires an authored identity"));
        }
        // The actual native face table remains in the body's row order.
        // Digest-bound authored metadata restores the original shell
        // traversal permutation without rewriting standard face geometry.
        let mut sorted=face_order;sorted.sort_unstable();
        if sorted!=(0..b.faces.len()).collect::<Vec<_>>(){return Err(bad("shell face membership differs from its complete face table"));}
    }
    let points = b
        .vertices
        .iter()
        .map(|v| scale.point(v.position))
        .collect::<R<Vec<_>>>()?;
    let mut vertex_edges = vec![Vec::new(); points.len()];
    let mut edge_rows = Vec::new();
    for (i, e) in b.edges.iter().enumerate() {
        let ends = [ix(&vi, &e.start)?, ix(&vi, &e.end)?];
        let endpoints=ends.map(|i|b.vertices[i].position);
        let valid=match &e.curve {
            Curve3D::Line{start,end} => e.domain==UNIT && *start==endpoints[0] && *end==endpoints[1],
            Curve3D::Arc{frame,radius,angles} => *angles==e.domain &&
                (1e-12..TAU-1e-12).contains(&(angles.max-angles.min)) &&
                [angles.min,angles.max].into_iter().zip(endpoints).all(|(t,x)|arc_point(*frame,*radius,t).distance(x)<=1e-9),
            Curve3D::Circle{frame,radius}=>e.domain==FULL && ends[0]==ends[1] && arc_point(*frame,*radius,0.).distance(endpoints[0])<=1e-9,
            Curve3D::NurbsCurve{curve} => (certified_natural || (curve.degree==2 && curve.control_points.len()==3)) &&
                !curve.closed && curve.validate().is_ok() && axis_knots(curve.degree,curve.control_points.len(),&curve.knots).is_ok() &&
                curve.domain()==(e.domain.min,e.domain.max) &&
                [e.domain.min,e.domain.max].into_iter().zip(endpoints).all(|(t,x)|curve.evaluate(t).distance(x)<=1e-9),
            _ => false,
        };
        if !valid || (ends[0]==ends[1]&&!matches!(e.curve,Curve3D::Circle{..})) {return Err(unsupported("native B-Rep requires a complete incident line, arc or quadratic master"));}
        vertex_edges[ends[0]].push(i);
        vertex_edges[ends[1]].push(i);
        edge_rows.push(EdgeRow { ends, uses: vec![] });
    }
    let mut loop_rows = vec![None; b.loops.len()];
    let mut trim_rows = vec![None; b.coedges.len()];
    for (owner, f) in b.faces.iter().enumerate() {
        let direction = f.orientation == Orientation::Reversed;
        match &f.surface {
            Surface3D::Plane { .. } => {}
            Surface3D::Cylinder{..} if f.domain.u==FULL && f.inner_loops.is_empty()=>{},
            Surface3D::NurbsSurface { surface } => {
                if !f.inner_loops.is_empty() {
                    return Err(unsupported(
                        "holes in nonlinear native tensor caps are outside the current profile",
                    ));
                }
                same_native_natural_chart(surface, f.domain, scale,certified_natural)?;
            }
            Surface3D::ExtrudedSurface{profile:Curve3D::Arc{angles,..},displacement} if *angles==f.domain.u && f.domain.v==UNIT && displacement.length()>0. && f.inner_loops.is_empty()=>{},
            _ => return Err(unsupported(
                "native B-Rep requires planar or independently certified natural supports",
            )),
        }
        let outer = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| unsupported("native B-Rep face must have an outer trim"))?;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let loops = std::iter::once((outer, true)).chain(f.inner_loops.iter().map(|x| (x, false)));
        for (loop_id, outer) in loops {
            let l = ix(&li, loop_id)?;
            if loop_rows[l].is_some() {
                return Err(bad("two native face owners for one loop"));
            }
            let ring = &b.loops[l].coedges;
            let disk=ring.len()==1&&matches!(f.surface,Surface3D::Plane{..})&&matches!(&b.coedges[ix(&ti,&ring[0])?].pcurve,PCurve2D::Arc{angles,..} if *angles==FULL);
            if !disk && (ring.len() < 3
                || (!matches!(f.surface, Surface3D::Plane { .. }) && ring.len() != 4))
            {
                return Err(unsupported(
                    "native B-Rep trim ring arity is outside the existing reader profile",
                ));
            }
            let mut uses = ring.iter().map(|id| ix(&ti, id)).collect::<R<Vec<_>>>()?;
            if direction {
                uses.reverse();
            }
            for &i in &uses {
                let tr = &b.coedges[i];
                let edge = ix(&ei, &tr.edge)?;
                let rev = (tr.orientation == Orientation::Reversed) ^ direction;
                let [a,z]=edge_rows[edge].ends;
                let ends=if rev {[z,a]} else {[a,z]};
                let (uv,arc,range,bounds)=match &tr.pcurve {
                    PCurve2D::Line{start,end,domain} if *domain==UNIT => {
                        let xy=if direction {[*end,*start]} else {[*start,*end]};
                        let uv=exact_face_use(f,xy,ends.map(|i|b.vertices[i].position),scale,engineering,certified_natural)?;
                        let bounds=[[start[0].min(end[0]),start[1].min(end[1])],[start[0].max(end[0]),start[1].max(end[1])]];
                        (uv,None,*domain,bounds)
                    }
                    PCurve2D::Arc{center,radius,angles,reversed} if matches!(f.surface,Surface3D::Plane{..})=>{
                        let mut frame=Plane{origin:Vec3::new(center[0],center[1],0.),..Plane::xy()};
                        let mut range=*angles;
                        if *reversed ^ direction {
                            frame.y_axis=-frame.y_axis;frame.normal=-frame.normal;
                            range=ParameterRange{min:-angles.max,max:-angles.min};
                        }
                        let xy=[range.min,range.max].map(|t| {let p=arc_point(frame,*radius,t);[p.x,p.y]});
                        let uv=exact_face_use(f,xy,ends.map(|i|b.vertices[i].position),scale,true,certified_natural)?;
                        (uv,Some((frame,*radius,range)),range,native_arc_bounds(*center,*radius,*angles))
                    }
                    _=>return Err(unsupported("B-Rep trim requires its complete native line or planar arc")),
                };
                for j in 0..2 {lo[j]=lo[j].min(bounds[0][j]);hi[j]=hi[j].max(bounds[1][j]);}
                let ed = match f.surface {
                    Surface3D::Plane { .. } => crate::brep::v2::SurfaceDomain {
                        u: archive_domain(f.domain.u, scale)?,
                        v: archive_domain(f.domain.v, scale)?,
                    },
                    _ => f.domain,
                };
                if trim_rows[i]
                    .replace(TrimRow {
                        edge,
                        ends,
                        rev,
                        loop_i: l,
                        uv, arc, range,
                        iso: if arc.is_some() {0} else {iso_tag(uv[0], uv[1], ed)},
                    })
                    .is_some()
                {
                    return Err(bad("native trim shared across loops"));
                }
                edge_rows[edge].uses.push(i);
            }
            loop_rows[l] = Some(LoopRow { owner, outer, uses });
        }
        if if engineering {
            [f.domain.u,f.domain.v].into_iter().enumerate().any(|(i,r)|lo[i]<r.min-1e-9||hi[i]>r.max+1e-9)
        } else {[lo[0],hi[0]]!=pair_range(f.domain.u)||[lo[1],hi[1]]!=pair_range(f.domain.v)} {
            return Err(unsupported(
                "canonical face domain differs from its native trim extent and would be lost",
            ));
        }
    }
    let loop_rows: Vec<_> = loop_rows
        .into_iter()
        .collect::<Option<_>>()
        .ok_or_else(|| bad("detached native loop"))?;
    let trim_rows: Vec<_> = trim_rows
        .into_iter()
        .collect::<Option<_>>()
        .ok_or_else(|| bad("detached native trim"))?;
    for e in &edge_rows {
        match e.uses.as_slice() {
            [a] if b.coedges[*a].twin.is_none() => {}
            [a, z]
                if b.coedges[*a].twin.as_ref() == Some(&b.coedges[*z].id)
                    && b.coedges[*z].twin.as_ref() == Some(&b.coedges[*a].id)
                    && (loop_rows[trim_rows[*a].loop_i].owner != loop_rows[trim_rows[*z].loop_i].owner
                        || matches!(b.faces[loop_rows[trim_rows[*a].loop_i].owner].surface,Surface3D::Cylinder{..})) => {}
            _ => {
                return Err(unsupported(
                    "nonmanifold, periodic or mismatched twin uses in B-Rep writer",
                ))
            }
        }
    }
    let face_ids = b.faces.iter().map(|f| face_uuid(b, f)).collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    if face_ids.iter().any(|u| *u != [0; 16] && !seen.insert(*u)) {
        return Err(bad("duplicated authored native face UUID"));
    }
    let face_loops = b
        .faces
        .iter()
        .map(|f| {
            f.outer_loop
                .iter()
                .chain(&f.inner_loops)
                .map(|id| ix(&li, id))
                .collect::<R<Vec<_>>>()
        })
        .collect::<R<Vec<_>>>()?;
    encode_class(brep_import::CLASS_BREP, GEOMETRY_RECORD_LIMIT, |w| {
        w.raw(&[0x33])?;
        // Class slot arrays encode one genuine native object per ID.
        row_array(w, 0x10, trim_rows.len(), |a| {
            for t in &trim_rows {
                if let Some((frame,radius,angles))=t.arc {
                    slot(a,ARC_UUID,|r|arc_data_dim(r,frame,radius,angles,scale,2))?;
                } else {slot(a, LINE_UUID, |r| line_data(r, t.uv[0], t.uv[1], t.range, 2))?;}
            }
            Ok(())
        })?;
        row_array(w, 0x10, edge_rows.len(), |a| {
            for (i,e) in edge_rows.iter().enumerate() {
                match &b.edges[i].curve {
                    Curve3D::Line{..} => slot(a,LINE_UUID,|r|line_data(r,points[e.ends[0]],points[e.ends[1]],UNIT,3))?,
                    Curve3D::Arc{frame,radius,angles} => slot(a,ARC_UUID,|r|arc_data(r,*frame,*radius,*angles,scale))?,
                    Curve3D::Circle{frame,radius} => slot(a,ARC_UUID,|r|arc_data(r,*frame,*radius,FULL,scale))?,
                    Curve3D::NurbsCurve{curve} => slot(a,UUID_CURVE,|r|nurbs_curve_data(r,curve,3,scale,None))?,
                    _=>return Err(unsupported("native edge master")),
                }
            }
            Ok(())
        })?;
        row_array(w, 0x10, b.faces.len(), |a| {
            for f in &b.faces {
                match &f.surface {
                    Surface3D::Plane { frame } => slot(a, PLANE_UUID, |r| {
                        plane_surface_data(r, *frame, f.domain, scale)
                    })?,
                    Surface3D::NurbsSurface { surface } => {
                        slot(a, UUID_SURFACE, |r| nurbs_surface_data(r, surface, scale))?
                    }
                    Surface3D::ExtrudedSurface{profile:Curve3D::Arc{frame,radius,angles},displacement} =>
                        slot(a,SUM_UUID,|r|native_swept_data(r,*frame,*radius,*angles,*displacement,UNIT,scale))?,
                    Surface3D::Cylinder{frame,radius}=>{
                        let profile=Plane{origin:frame.origin+frame.normal*f.domain.v.min,..*frame};
                        let displacement=frame.normal*(f.domain.v.max-f.domain.v.min);
                        slot(a,SUM_UUID,|r|native_swept_data(r,profile,*radius,FULL,displacement,f.domain.v,scale))?
                    },
                    _ => return Err(unsupported("uncertified native surface slot")),
                }
            }
            Ok(())
        })?;
        row_array(w, 0x10, points.len(), |a| {
            for (i, &p) in points.iter().enumerate() {
                count(a, i)?;
                point(a, p)?;
                refs(a, &vertex_edges[i])?;
                real(a, 0.)?;
            }
            Ok(())
        })?;
        row_array(w, 0x10, edge_rows.len(), |a| {
            for (i, e) in edge_rows.iter().enumerate() {
                count(a, i)?;
                count(a, i)?;
                word(a, 0)?;
                interval(a, b.edges[i].domain)?;
                count(a, e.ends[0])?;
                count(a, e.ends[1])?;
                refs(a, &e.uses)?;
                real(a, 0.)?;
                interval(a, b.edges[i].domain)?;
            }
            Ok(())
        })?;
        row_array(w, 0x10, trim_rows.len(), |a| {
            for (i, c) in trim_rows.iter().enumerate() {
                count(a, i)?;
                count(a, i)?;
                interval(a, c.range)?;
                count(a, c.edge)?;
                count(a, c.ends[0])?;
                count(a, c.ends[1])?;
                word(a, u32::from(c.rev))?;
                let peer=edge_rows[c.edge].uses.iter().copied().find(|&j|j!=i);
                let seam=peer.is_some_and(|j|loop_rows[trim_rows[j].loop_i].owner==loop_rows[c.loop_i].owner);
                word(a, if seam {3}else{edge_rows[c.edge].uses.len() as u32})?;
                word(a, c.iso)?;
                count(a, c.loop_i)?;
                reals(a, &[0., 0.])?;
                interval(a, c.range)?;
                a.raw(&[0; 32])?;
                reals(a, &[0., 0.])?;
            }
            Ok(())
        })?;
        row_array(w, 0x10, loop_rows.len(), |a| {
            for (i, l) in loop_rows.iter().enumerate() {
                count(a, i)?;
                refs(a, &l.uses)?;
                word(a, if l.outer { 1 } else { 2 })?;
                count(a, l.owner)?;
            }
            Ok(())
        })?;
        row_array(w, 0x12, b.faces.len(), |a| {
            for (i, f) in b.faces.iter().enumerate() {
                count(a, i)?;
                refs(a, &face_loops[i])?;
                count(a, i)?;
                word(a, u32::from(f.orientation == Orientation::Reversed))?;
                word(a, 0)?;
            }
            for id in &face_ids {
                a.raw(id)?;
            }
            a.raw(&[0])
        })?;
        let mut lo = points[0];
        let mut hi = points[0];
        for p in &points {
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        // A rotated fillet can have an extremum between its two edge
        // vertices. Include exact analytic extrema and positive-weight hulls.
        if engineering {
            let mut extend=|p:Vec3|{let p=p*(1./scale.scale);
                lo=Vec3::new(lo.x.min(p.x),lo.y.min(p.y),lo.z.min(p.z));
                hi=Vec3::new(hi.x.max(p.x),hi.y.max(p.y),hi.z.max(p.z));
            };
            for e in &b.edges {
                match &e.curve {
                    Curve3D::Arc{frame,radius,angles}=>{let (l,h)=arc_bbox(*frame,*radius,*angles);extend(l);extend(h);},
                    Curve3D::Circle{frame,radius}=>{let(l,h)=arc_bbox(*frame,*radius,FULL);extend(l);extend(h);},
                    Curve3D::NurbsCurve{curve}=>for p in &curve.control_points{extend(p.pos);},
                    _=>{},
                }
            }
            for f in &b.faces {
                if let Surface3D::NurbsSurface{surface}=&f.surface{
                    for p in &surface.control_points{extend(p.pos);}
                }
            }
        }
        point(w, lo)?;
        point(w, hi)?;
        let no_mesh = vec![0; b.faces.len()];
        w.long(ANON, |a| a.raw(&no_mesh))?;
        w.long(ANON, |a| a.raw(&no_mesh))?;
        word(w, u32::from(shell.kind == ShellKind::Outer))?;
        w.long(ANON, |a| a.raw(&[1, 0, 0, 0, 1, 0, 0, 0, 0]))
    })
}

#[cfg(test)]
#[path = "write_geometry_tests.rs"]
mod tests;

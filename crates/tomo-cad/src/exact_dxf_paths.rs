//! Ordered exact paths. No display sampling or reconstruction from mesh/chord data.
use super::*;
const CAP: usize = 200_000;

#[derive(Debug, Clone, PartialEq)]
pub struct ExactDxfPath {
    /// DXF group 92 for a HATCH loop (including external/outermost bits).
    pub hatch_flags: Option<usize>,
    pub closed: bool,
    /// DXF group 42 on the terminal vertex of an open LWPOLYLINE. There
    /// is no following segment, so this authored value has no curve effect.
    pub unused_open_terminal_bulge: Option<f64>,
    pub segments: Vec<ExactDxfCurve>,
}

fn bad(s: &'static str) -> ExactCurveError {
    ExactCurveError::InvalidGeometry(s)
}
fn opt(f: &[Field], k: i32, v: f64) -> R<f64> {
    scalar(f, k)?
        .map(|s| number(s, k))
        .transpose()
        .map(|x| x.unwrap_or(v))
}
fn cap(n: usize) -> R<usize> {
    if n > CAP {
        Err(bad("DXF path budget exceeded"))
    } else {
        Ok(n)
    }
}

#[derive(Clone, Copy)]
struct Basis {
    p: Plane,
    scale: f64,
}
impl Basis {
    fn new(f: &[Field], scale: f64, elevation: f64) -> R<Self> {
        let n = oriented_normal(f)?;
        let x = vector(tomo_dxf_arc::ocs::ocs_x(components(n)));
        let p = frame_from_parts(n * metric(elevation, scale)?, x, n.cross(x), n)?;
        Ok(Self { p, scale })
    }
    fn point(self, x: f64, y: f64) -> R<Vec3> {
        let p = self
            .p
            .point_at(metric(x, self.scale)?, metric(y, self.scale)?);
        if components(p).iter().all(|n| n.is_finite()) {
            Ok(p)
        } else {
            Err(bad("nonfinite OCS point"))
        }
    }
}
fn segment(a: Vec3, b: Vec3) -> R<ExactDxfCurve> {
    if a == b || !vector_length(b - a).is_finite() {
        return Err(bad("collapsed or nonfinite line"));
    }
    Ok(ExactDxfCurve {
        curve: Curve3D::Line { start: a, end: b },
        domain: ParameterRange { min: 0., max: 1. },
    })
}
#[derive(Clone, Copy, PartialEq)]
struct Vertex {
    x: f64,
    y: f64,
    b: f64,
}

fn bulge(a: Vertex, b: Vertex, frame: Basis) -> R<ExactDxfCurve> {
    let start = frame.point(a.x, a.y)?;
    let end = frame.point(b.x, b.y)?;
    if a.b == 0. {
        return segment(start, end);
    }
    let dx = metric(b.x - a.x, frame.scale)?;
    let dy = metric(b.y - a.y, frame.scale)?;
    let chord = positive(dx.hypot(dy), "collapsed bulge chord")?;
    let sweep = 4. * a.b.abs().atan();
    if !(0. < sweep && sweep < TAU) {
        return Err(bad("bulge sweep is not representable"));
    }
    let h = (chord * 0.25 / a.b) - (chord * 0.25 * a.b);
    let ux = dx / chord;
    let uy = dy / chord;
    let centre =
        start + frame.p.x_axis * (dx * 0.5 - uy * h) + frame.p.y_axis * (dy * 0.5 + ux * h);
    let radial = start - centre;
    let radius = positive(vector_length(radial), "bulge radius is not representable")?;
    let x = normalized(radial).ok_or(bad("bulge start axis is not representable"))?;
    let n = frame.p.normal * a.b.signum();
    let plane = frame_from_parts(centre, x, n.cross(x), n)?;
    let reconstructed = plane.point_at(radius * sweep.cos(), radius * sweep.sin());
    let budget = chord * 1e-10;
    if start == end
        || !vector_length(reconstructed - end).is_finite()
        || vector_length(reconstructed - end) > budget
    {
        return Err(bad(
            "bulge endpoints cannot be represented to chord-relative tolerance",
        ));
    }
    let angles = ParameterRange {
        min: 0.,
        max: sweep,
    };
    Ok(ExactDxfCurve {
        curve: Curve3D::Arc {
            frame: plane,
            radius,
            angles,
        },
        domain: angles,
    })
}

// Drop exact duplicate joins only if the lost span has no authored curvature.
// For near duplicates, remove only a straight point lying on the same directed
// straight segment (tiny corners and short curved spans remain real geometry).
fn simplify(vs: Vec<Vertex>, scale: f64, closed: bool) -> R<Vec<Vertex>> {
    let mut out: Vec<Vertex> = Vec::new();
    for v in vs {
        if let Some(p) = out.last_mut() {
            if p.x == v.x && p.y == v.y {
                if p.b != 0. {
                    return Err(bad("coincident endpoints with nonzero bulge"));
                }
                p.b = v.b;
                continue;
            }
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let (ex, ey) = (v.x - b.x, v.y - b.y);
            // Avoid underflow/overflow in a cross product. Limit clean-up to axis-aligned duplicates
            // so rounded predicates never erase an intentional tiny bend.
            let same = (dx == 0. && ex == 0. && dy.signum() == ey.signum())
                || (dy == 0. && ey == 0. && dx.signum() == ex.signum());
            if a.b == 0. && b.b == 0. && same && dx.hypot(dy) * scale <= 1e-9 {
                out.pop();
            }
        }
        out.push(v);
    }
    if closed && out.len() >= 2 {
        let a = out[0];
        if let Some(&b) = out.last() {
            if a.x == b.x && a.y == b.y {
                if b.b != 0. {
                    return Err(bad("coincident closing endpoints with nonzero bulge"));
                }
                out.pop();
            }
        }
    }
    Ok(out)
}
fn path_from_vertices(
    v: Vec<Vertex>,
    closed: bool,
    frame: Basis,
    flags: Option<usize>,
) -> R<ExactDxfPath> {
    let mut v = v;
    // A bulge always describes this vertex to the next. Open paths have
    // no last-to-first segment; keep the authored value as evidence only.
    let unused_open_terminal_bulge = if !closed {
        v.last_mut().and_then(|last| {
            let authored = last.b;
            last.b = 0.;
            (authored != 0.).then_some(authored)
        })
    } else { None };
    let v = simplify(v, frame.scale, closed)?;
    if v.len() < 2 {
        return Err(bad("invalid polyline endpoints"));
    }
    if closed && v.len() == 2 && v[0].b == -v[1].b {
        return Err(bad("closed polyline retraces a single span"));
    }
    let segments = (0..v.len() - usize::from(!closed))
        .map(|i| bulge(v[i], v[(i + 1) % v.len()], frame))
        .collect::<R<_>>()?;
    Ok(ExactDxfPath {
        hatch_flags: flags,
        closed,
        unused_open_terminal_bulge,
        segments,
    })
}
fn lw_vertices(f: &[Field], scale: f64) -> R<(Vec<Vertex>, bool, Basis)> {
    no_thickness(f)?;
    let flags = integer(f, 70, Some(0))?;
    if flags & !129 != 0 {
        return Err(bad("unsupported LWPOLYLINE flags"));
    }
    let count = cap(integer(f, 90, None)?)?;
    let mut v = Vec::new();
    let (mut y, mut b) = (false, false);
    for (k, s) in f {
        match *k {
            10 => {
                if !v.is_empty() && !y {
                    return Err(ExactCurveError::MissingGroup(20));
                }
                if v.len() >= count {
                    return Err(bad("extra LWPOLYLINE vertex"));
                }
                v.push(Vertex {
                    x: number(s, 10)?,
                    y: 0.,
                    b: 0.,
                });
                y = false;
                b = false;
            }
            20 if !y && !v.is_empty() => {
                let Some(last) = v.last_mut() else {
                    return Err(ExactCurveError::InvalidGroup(20));
                };
                last.y = number(s, 20)?;
                y = true;
            }
            42 if y && !b => {
                let Some(last) = v.last_mut() else {
                    return Err(ExactCurveError::InvalidGroup(42));
                };
                last.b = number(s, 42)?;
                b = true;
            }
            20 | 42 => return Err(ExactCurveError::InvalidGroup(*k)),
            40 | 41 | 43 if number(s, *k)? != 0. => {
                return Err(ExactCurveError::Unsupported("nonzero LWPOLYLINE width"))
            }
            30 => return Err(ExactCurveError::Unsupported("LWPOLYLINE vertex Z")),
            _ => {}
        }
    }
    if v.len() != count || !y {
        return Err(bad("incomplete LWPOLYLINE vertices"));
    }
    Ok((v, flags & 1 != 0, Basis::new(f, scale, opt(f, 38, 0.)?)?))
}

fn lw(f: &[Field], scale: f64) -> R<ExactDxfPath> {
    let (vertices, closed, frame) = lw_vertices(f, scale)?;
    path_from_vertices(vertices, closed, frame, None)
}

/// Read-only support of an authored two-vertex retraced straight span.
/// The strict path rejects this as a closed path. Do not fabricate a
/// closed boundary or two coincident edges; keep the finite span once.
pub(super) fn retraced_lwpolyline_source(f: &[Field], scale: f64) -> R<ExactDxfCurve> {
    let (vertices, closed, frame) = lw_vertices(f, scale)?;
    if !closed || vertices.len() != 2 || vertices.iter().any(|v| v.b != 0.) {
        return Err(bad("not a straight two-vertex retraced source span"));
    }
    let a = vertices[0];
    let b = vertices[1];
    segment(frame.point(a.x, a.y)?, frame.point(b.x, b.y)?)
}

/// Authored OCS vertex evidence: widths and bulge apply from this vertex to
/// the next. A terminal open vertex has no outgoing span.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RawWidePolylineVertex {
    pub source_xy: [f64; 2],
    pub source_start_width: Option<f64>,
    pub source_end_width: Option<f64>,
    pub source_bulge: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RawWidePolyline {
    pub vertices: Vec<RawWidePolylineVertex>,
    pub closed: bool,
    pub source_constant_width: Option<f64>,
    pub source_elevation: f64,
    pub source_normal: [f64; 3],
}

/// Native source-only centreline; never call this from strict exact import.
/// Keep raw widths in source OCS rather than pretending that a non-uniform
/// INSERT transform leaves them as physical world widths.
pub(super) fn wide_polyline_source(f: &[Field], scale: f64) -> R<(RawWidePolyline, ExactDxfPath)> {
    let width = |value: &str, code: i32| -> R<f64> {
        let value = number(value, code)?;
        if value < 0. {
            return Err(ExactCurveError::InvalidGroup(code));
        }
        Ok(value)
    };
    let constant = scalar(f,43)?.map(|s| width(s,43)).transpose()?;
    let mut vertices: Vec<RawWidePolylineVertex> = Vec::new();
    for (code, value) in f {
        match *code {
            10 => vertices.push(RawWidePolylineVertex {
                source_xy: [number(value,10)?,0.], source_start_width: None,
                source_end_width: None, source_bulge: None,
            }),
            20 => vertices.last_mut().ok_or(ExactCurveError::InvalidGroup(20))?.source_xy[1]=number(value,20)?,
            40 | 41 | 42 => {
                let v=vertices.last_mut().ok_or(ExactCurveError::InvalidGroup(*code))?;
                let field=match *code {
                    40 => &mut v.source_start_width,
                    41 => &mut v.source_end_width,
                    _ => &mut v.source_bulge,
                };
                if field.is_some() {
                    return Err(ExactCurveError::InvalidGroup(*code));
                }
                *field=Some(if *code==42 {number(value,*code)?} else {width(value,*code)?});
            }
            _=>{}
        }
    }
    let without_width=f.iter().filter(|p| !matches!(p.0,40|41|43)).cloned().collect::<Vec<_>>();
    // The very same strict path implementation validates points, bulges, OCS,
    // ordering and open/closed topology. Only width is excluded from this
    // explicitly non-boundary centreline projection.
    let path=lw(&without_width,scale)?;
    Ok((RawWidePolyline{
        vertices, closed:path.closed, source_constant_width:constant,
        source_elevation:opt(f,38,0.)?,
        source_normal:[opt(f,210,0.)?,opt(f,220,0.)?,opt(f,230,1.)?],
    },path))
}

/// Simple legacy 2D POLYLINE: the parent plane elevation is authoritative,
/// while its physically ordered VERTEX records supply planar coordinates.
pub(super) fn legacy_2d_path(
    f:&[Field], vertices:&[([f64;3],f64)], scale:f64, closed:bool,
)->R<ExactDxfPath>{
    let vertices=vertices.iter().map(|(p,b)|Vertex{x:p[0],y:p[1],b:*b}).collect();
    path_from_vertices(vertices,closed,Basis::new(f,scale,opt(f,30,0.)?)?,None)
}

struct Cursor<'a> {
    f: &'a [Field],
    i: usize,
}
impl Cursor<'_> {
    fn peek(&self) -> Option<i32> {
        self.f.get(self.i).map(|p| p.0)
    }
    fn take(&mut self, k: i32) -> R<&str> {
        if self.peek() != Some(k) {
            return Err(ExactCurveError::MissingGroup(k));
        }
        let s = self.f[self.i].1.trim();
        self.i += 1;
        Ok(s)
    }
    fn num(&mut self, k: i32) -> R<f64> {
        number(self.take(k)?, k)
    }
    fn n(&mut self, k: i32) -> R<usize> {
        self.take(k)?
            .parse()
            .map_err(|_| ExactCurveError::InvalidGroup(k))
    }
    fn flag(&mut self, k: i32) -> R<bool> {
        match self.n(k)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(ExactCurveError::InvalidGroup(k)),
        }
    }
    fn xy(&mut self, k: i32) -> R<(f64, f64)> {
        Ok((self.num(k)?, self.num(k + 10)?))
    }
}
fn ends(c: &ExactDxfCurve, t: f64) -> Vec3 {
    match &c.curve {
        Curve3D::Line { start, end } => {
            if t == c.domain.min {
                *start
            } else {
                *end
            }
        }
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            frame.point_at(radius * t.cos(), radius * t.sin())
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => frame.point_at(radius_x * t.cos(), radius_y * t.sin()),
        Curve3D::NurbsCurve { curve } => curve.evaluate(t),
    }
}
fn curve_scale(c: &ExactDxfCurve) -> f64 {
    match &c.curve {
        Curve3D::Circle { radius, .. } | Curve3D::Arc { radius, .. } => *radius,
        Curve3D::Ellipse { radius_x, .. } => *radius_x,
        Curve3D::NurbsCurve { curve } => curve
            .control_points
            .iter()
            .map(|p| vector_length(p.pos))
            .fold(0., f64::max),
        Curve3D::Line { start, end } => vector_length(*end - *start),
    }
}
fn edge(c: &mut Cursor<'_>, frame: Basis) -> R<ExactDxfCurve> {
    let ty = c.n(72)?;
    if ty == 4 {
        return spline_edge(c, frame);
    }
    let (a, b) = c.xy(10)?;
    let p = frame.point(a, b)?;
    if ty == 1 {
        let (x, y) = c.xy(11)?;
        return segment(p, frame.point(x, y)?);
    }
    if ty != 2 && ty != 3 {
        return Err(ExactCurveError::Unsupported("unknown HATCH edge type"));
    }
    let (x, rx, ry) = if ty == 2 {
        let r = positive(
            metric(c.num(40)?, frame.scale)?,
            "invalid HATCH circle radius",
        )?;
        (frame.p.x_axis, r, r)
    } else {
        let (x, y) = c.xy(11)?;
        let major =
            frame.p.x_axis * metric(x, frame.scale)? + frame.p.y_axis * metric(y, frame.scale)?;
        let axis = normalized(major).ok_or(bad("invalid HATCH ellipse major axis"))?;
        let rx = positive(vector_length(major), "invalid HATCH ellipse major radius")?;
        let ratio = c.num(40)?;
        if !(0. < ratio && ratio <= 1.) {
            return Err(ExactCurveError::InvalidGroup(40));
        }
        (axis, rx, metric(rx, ratio)?)
    };
    let d = wrapped(c.num(50)?, c.num(51)?, 360., true)?;
    let ccw = c.flag(73)?;
    let normal = if ccw { frame.p.normal } else { -frame.p.normal };
    let plane = frame_from_parts(p, x, normal.cross(x), normal)?;
    // HATCH ellipse angles (unlike ELLIPSE trims) are polar *degrees*.
    // For clockwise edges raw values are already relative to reflected OCS Y.
    let param = |deg: f64| {
        let t = deg.to_radians();
        if ty == 2 || t == 0. || t == TAU {
            return t;
        }
        (t.sin()).atan2((ry / rx) * t.cos()).rem_euclid(TAU)
    };
    let min = param(d.min);
    let mut max = param(if d.max > 360. { d.max - 360. } else { d.max });
    if d.max > 360. {
        max += TAU
    }
    if !(max > min) {
        return Err(bad("unrepresentable HATCH conic trim"));
    }
    let domain = ParameterRange { min, max };
    let curve = if ty == 3 {
        Curve3D::Ellipse {
            frame: plane,
            radius_x: rx,
            radius_y: ry,
        }
    } else if d.max - d.min == 360. {
        Curve3D::Circle {
            frame: plane,
            radius: rx,
        }
    } else {
        Curve3D::Arc {
            frame: plane,
            radius: rx,
            angles: domain,
        }
    };
    Ok(ExactDxfCurve { curve, domain })
}
fn spline_edge(c: &mut Cursor<'_>, frame: Basis) -> R<ExactDxfCurve> {
    let degree = c.n(94)?;
    if degree > 64 {
        return Err(ExactCurveError::Unsupported(
            "HATCH spline degree exceeds evaluation budget",
        ));
    }
    let rational = c.flag(73)?;
    let periodic = c.flag(74)?;
    let nk = cap(c.n(95)?)?;
    let np = cap(c.n(96)?)?;
    let mut f = vec![
        (
            70,
            ((if rational { 4 } else { 0 }) | (if periodic { 3 } else { 0 })).to_string(),
        ),
        (71, degree.to_string()),
        (72, nk.to_string()),
        (73, np.to_string()),
    ];
    for _ in 0..nk {
        f.push((40, c.take(40)?.to_owned()))
    }
    for _ in 0..np {
        let (x, y) = c.xy(10)?;
        let p = frame.point(x, y)?;
        f.extend([
            (10, p.x.to_string()),
            (20, p.y.to_string()),
            (30, p.z.to_string()),
        ]);
        if rational {
            // HATCH group 42 is optional per control, including rational edges.
            let w = if c.peek() == Some(42) {
                c.take(42)?
            } else {
                "1"
            };
            f.push((41, w.to_owned()));
        } else if c.peek() == Some(42) && c.num(42)? != 1. {
            return Err(bad("nonunit HATCH spline weight without rational flag"));
        }
    }
    // Pre-2010 edge fit-count can be absent. Distinguish it from the
    // path-level 97 (whose successors are handles, next loop or hatch data).
    if c.peek() == Some(97)
        && c.f
            .get(c.i + 1)
            .is_some_and(|p| matches!(p.0, 11 | 12 | 13 | 72 | 97))
    {
        let nf = cap(c.n(97)?)?;
        for _ in 0..nf {
            c.xy(11)?;
        }
    }
    if c.peek() == Some(12) {
        c.xy(12)?;
    }
    if c.peek() == Some(13) {
        c.xy(13)?;
    }
    spline(&f, 1.)
}
/// For line-only hatches also reject a retraced/zero-area contour. Shift to
/// a local origin before computing signed triangle areas so survey coordinates
/// do not cancel the area of small room boundaries.
fn check_linear_ring(path: &ExactDxfPath, basis: Basis) -> R<()> {
    let mut vertices = Vec::new();
    for c in &path.segments {
        if let Curve3D::Line { start, .. } = c.curve {
            vertices.push(start)
        } else {
            return Ok(());
        }
    }
    if vertices.len() < 3 {
        return Err(bad("degenerate linear HATCH ring"));
    }
    let origin = vertices[0];
    let max = vertices
        .iter()
        .map(|v| vector_length(*v - origin))
        .fold(0., f64::max);
    if !max.is_finite() || max == 0. {
        return Err(bad("degenerate linear HATCH ring"));
    }
    let uv = |p: Vec3| {
        let d = p - origin;
        (d.dot(basis.p.x_axis) / max, d.dot(basis.p.y_axis) / max)
    };
    let mut sum = 0.;
    let mut compensation = 0.;
    for pair in vertices[1..].windows(2) {
        let (x, y) = uv(pair[0]);
        let (u, v) = uv(pair[1]);
        let area = x * v - y * u;
        let next = sum + area;
        compensation += if sum.abs() >= area.abs() {
            (sum - next) + area
        } else {
            (area - next) + sum
        };
        sum = next;
    }
    let area = sum + compensation;
    if !area.is_finite() || area == 0. {
        return Err(bad("zero signed area for linear HATCH ring"));
    }
    Ok(())
}
fn hatch(f: &[Field], scale: f64) -> R<Vec<ExactDxfPath>> {
    let boundary = f
        .iter()
        .position(|p| p.0 == 91)
        .ok_or(ExactCurveError::MissingGroup(91))?;
    let h = &f[..boundary];
    if opt(h, 10, 0.)? != 0. || opt(h, 20, 0.)? != 0. {
        return Err(bad("invalid HATCH elevation point"));
    }
    let frame = Basis::new(h, scale, opt(h, 30, 0.)?)?;
    let mut c = Cursor { f, i: boundary };
    let count = cap(c.n(91)?)?;
    if count == 0 {
        return Err(bad("empty HATCH"));
    }
    let mut out = Vec::new();
    let mut total = 0;
    for _ in 0..count {
        let flags = c.n(92)?;
        if flags & !31 != 0 {
            return Err(ExactCurveError::InvalidGroup(92));
        }
        let path = if flags & 2 != 0 {
            let bulged = c.flag(72)?;
            if !c.flag(73)? {
                return Err(bad("open HATCH polyline"));
            }
            let n = cap(c.n(93)?)?;
            let mut v = Vec::new();
            for _ in 0..n {
                let (x, y) = c.xy(10)?;
                let b = if bulged && c.peek() == Some(42) {
                    c.num(42)?
                } else {
                    0.
                };
                v.push(Vertex { x, y, b });
            }
            path_from_vertices(v, true, frame, Some(flags))?
        } else {
            let n = cap(c.n(93)?)?;
            if n == 0 {
                return Err(bad("empty HATCH edge loop"));
            }
            let mut segments = Vec::new();
            for _ in 0..n {
                segments.push(edge(&mut c, frame)?)
            }
            if let [only] = segments.as_slice() {
                // A nearly closed analytic trim is not a full circle. For a lone
                // spline require a literally shared seam; no modelling tolerance.
                let closed = match &only.curve {
                    Curve3D::Circle { .. } => true,
                    Curve3D::Ellipse { .. } => only.domain.max - only.domain.min == TAU,
                    Curve3D::NurbsCurve { .. } => {
                        ends(only, only.domain.min) == ends(only, only.domain.max)
                    }
                    _ => false,
                };
                if !closed {
                    return Err(bad("single open HATCH edge"));
                }
            }
            for (a, b) in segments.iter().zip(segments.iter().cycle().skip(1)) {
                let from = ends(a, a.domain.max);
                let to = ends(b, b.domain.min);
                let d = vector_length(from - to);
                // Line ends are authored positions, not trig/evaluator results:
                // an explicit gap between them must never be silently stitched.
                let tolerance = if matches!(a.curve, Curve3D::Line { .. })
                    && matches!(b.curve, Curve3D::Line { .. })
                {
                    0.
                } else {
                    (128.
                        * f64::EPSILON
                        * (vector_length(from)
                            .max(vector_length(to))
                            .max(curve_scale(a))
                            .max(curve_scale(b))))
                    .min(1e-9)
                };
                if !d.is_finite() || d > tolerance {
                    return Err(bad("disconnected HATCH edge loop"));
                }
            }
            ExactDxfPath {
                hatch_flags: Some(flags),
                closed: true,
                unused_open_terminal_bulge: None,
                segments,
            }
        };
        check_linear_ring(&path, frame)?;
        total = cap(total + path.segments.len())?;
        out.push(path);
        let references = cap(c.n(97)?)?;
        for _ in 0..references {
            let h = c.take(330)?;
            if h.is_empty() || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(ExactCurveError::InvalidGroup(330));
            }
        }
    }
    if c.f[c.i..]
        .iter()
        .any(|p| matches!(p.0, 91 | 92 | 93 | 97 | 330))
    {
        return Err(bad("undeclared HATCH boundary data"));
    }
    // Fields after boundary paths describe fill pattern/seed points, not edges.
    if let Some(k) = c.peek() {
        if !matches!(k, 75 | 76 | 52 | 41 | 77 | 78 | 47 | 98 | 450 | 1001..=1071) {
            return Err(bad("unexpected data after HATCH boundaries"));
        }
    }
    Ok(out)
}
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RawHatchLineEdge {
    pub source_start_xy:[f64;2],
    pub source_end_xy:[f64;2],
}
pub(super) struct HatchLineSourcePath {
    pub raw_edges:Vec<RawHatchLineEdge>,
    pub flags:usize,
    pub source_gap_lengths:Vec<f64>,
    pub zero_length_edge_count:usize,
    pub nominal_start_vertex_signed_area_source_units2:f64,
    pub segments:Vec<ExactDxfCurve>,
}
/// Read only authored line-edge HATCH loops. Zero spans are retained as
/// source observations but do not generate lines. Gaps are never stitched.
pub(super) fn hatch_line_source_paths(f:&[Field],scale:f64)->R<Vec<HatchLineSourcePath>> {
    let boundary=f.iter().position(|p|p.0==91).ok_or(ExactCurveError::MissingGroup(91))?;
    let h=&f[..boundary];
    if opt(h,10,0.)?!=0. || opt(h,20,0.)?!=0. {return Err(bad("invalid HATCH elevation point"));}
    let frame=Basis::new(h,scale,opt(h,30,0.)?)?;
    let mut c=Cursor{f,i:boundary};
    let count=cap(c.n(91)?)?;
    if count==0 {return Err(bad("empty HATCH"));}
    let mut out=Vec::new();
    for _ in 0..count {
        let flags=c.n(92)?;
        if flags&!31!=0 || flags&2!=0 {return Err(ExactCurveError::Unsupported("non-line-edge HATCH source path"));}
        let n=cap(c.n(93)?)?;
        if n==0 {return Err(bad("empty HATCH edge loop"));}
        let mut raw_edges=Vec::with_capacity(n);
        let mut segments=Vec::new();
        for _ in 0..n {
            if c.n(72)?!=1 {return Err(ExactCurveError::Unsupported("nonlinear HATCH source edge"));}
            let (x,y)=c.xy(10)?;
            let (u,v)=c.xy(11)?;
            raw_edges.push(RawHatchLineEdge{source_start_xy:[x,y],source_end_xy:[u,v]});
            if [x,y]!=[u,v] {segments.push(segment(frame.point(x,y)?,frame.point(u,v)?)?);}
        }
        let nonzero=raw_edges.iter().filter(|e|e.source_start_xy!=e.source_end_xy).collect::<Vec<_>>();
        let zero_length_edge_count=raw_edges.len()-nonzero.len();
        let source_gap_lengths=nonzero.iter().zip(nonzero.iter().cycle().skip(1)).map(|(a,b)|{
            (a.source_end_xy[0]-b.source_start_xy[0]).hypot(a.source_end_xy[1]-b.source_start_xy[1])
        }).collect::<Vec<_>>();
        let area=if nonzero.len()<3 {0.} else {
            let [x,y]=nonzero[0].source_start_xy;
            nonzero[1..].windows(2).map(|p|{
                let [a,b]=p[0].source_start_xy;let [u,v]=p[1].source_start_xy;
                (a-x)*(v-y)-(b-y)*(u-x)
            }).sum::<f64>()/2.
        };
        if !area.is_finite() || source_gap_lengths.iter().any(|v|!v.is_finite()) {return Err(bad("nonfinite HATCH source observations"));}
        let refs=cap(c.n(97)?)?;
        for _ in 0..refs{
            let handle=c.take(330)?;
            if handle.is_empty() || !handle.bytes().all(|b|b.is_ascii_hexdigit()){return Err(ExactCurveError::InvalidGroup(330));}
        }
        out.push(HatchLineSourcePath{raw_edges,flags,source_gap_lengths,zero_length_edge_count,nominal_start_vertex_signed_area_source_units2:area,segments});
    }
    if c.f[c.i..].iter().any(|p|matches!(p.0,91|92|93|97|330)){return Err(bad("undeclared HATCH boundary data"));}
    if c.peek().is_some_and(|k|!matches!(k,75|76|52|41|77|78|47|98|450|1001..=1071)){return Err(bad("unexpected data after HATCH boundaries"));}
    Ok(out)
}
/// Parse authored geometry before preview tessellation. Paths preserve source order,
/// HATCH loop partition and group 92 flags; no region/fill is inferred.
pub fn read_exact_dxf_paths(
    kind: &str,
    fields: &[(i32, String)],
    metres_per_unit: f64,
) -> R<Option<Vec<ExactDxfPath>>> {
    let sanitized = raw_geometry_fields(fields)?;
    let fields = sanitized.as_ref();
    let scale = positive(metres_per_unit, "expected finite positive metre scale")?;
    let p = match kind {
        "LWPOLYLINE" => vec![lw(fields, scale)?],
        "HATCH" => hatch(fields, scale)?,
        _ => {
            let Some(c) = read_exact_dxf_curve(kind, fields, scale)? else {
                return Ok(None);
            };
            let closed = match &c.curve {
                Curve3D::Circle { .. } => true,
                Curve3D::Ellipse { .. } => c.domain.max - c.domain.min == TAU,
                Curve3D::NurbsCurve { curve } => curve.closed,
                _ => false,
            };
            vec![ExactDxfPath {
                hatch_flags: None,
                closed,
                unused_open_terminal_bulge: None,
                segments: vec![c],
            }]
        }
    };
    Ok(Some(p))
}

#[cfg(test)]
mod terminal_bulge_tests {
    use super::*;
    fn fields(closed: bool, tail: &str) -> Vec<Field> {
        [(90,"3"), (70, if closed {"1"} else {"0"}),
            (10,"0"),(20,"0"),(42,"0.5"),(10,"4"),(20,"0"),
            (10,"4"),(20,"3"),(42,tail)].into_iter()
            .map(|(k,v)|(k,v.to_owned())).collect()
    }

    #[test]
    fn open_terminal_bulge_is_evidence_only_and_never_a_closing_arc() {
        let zero=read_exact_dxf_paths("LWPOLYLINE",&fields(false,"0"),1.).unwrap().unwrap().remove(0);
        let open=read_exact_dxf_paths("LWPOLYLINE",&fields(false,"0.75"),1.).unwrap().unwrap().remove(0);
        assert_eq!(open.unused_open_terminal_bulge,Some(0.75));
        assert_eq!(open.segments,zero.segments);
        assert_eq!(open.segments.len(),2);
        assert!(!open.closed);
        let closed=read_exact_dxf_paths("LWPOLYLINE",&fields(true,"0.75"),1.).unwrap().unwrap().remove(0);
        assert_eq!(closed.unused_open_terminal_bulge,None);
        assert_eq!(closed.segments.len(),3);
        assert!(matches!(closed.segments[2].curve,Curve3D::Arc{..}));
        assert!(read_exact_dxf_paths("LWPOLYLINE",&fields(false,"NaN"),1.).is_err());
    }

    #[test]
    fn accepted_source_row_reports_unused_terminal_bulge() {
        let input="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n5\n1\n8\n0\n90\n3\n70\n0\n10\n0\n20\n0\n42\n0.5\n10\n4\n20\n0\n10\n4\n20\n3\n42\n0.75\n0\nENDSEC\n0\nEOF\n";
        let report=super::super::exact_dxf_profile::inspect_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert_eq!(report.source_records[0].disposition,"accepted");
        assert_eq!(report.source_records[0].unused_open_terminal_bulge,Some(0.75));
        assert_eq!(report.curves.len(),2);
    }
}

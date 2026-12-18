//! Bounded exact intersections of untrimmed analytic face supports.
//! A branch is not a clipped edge and carries no inside/outside classification.
use crate::brep::v2::{
    BrepBodyV2, BrepV2Error, Face, FaceId, RigidPlacement, Surface3D, TopologyId, TopologyRef,
};
use tomo_geom::{Plane, Vec3};

type SsiResult<T> = Result<T, BrepV2Error>;
const OP: &str = "analytic_ssi";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SsiConicKind {
    Circle,
    Ellipse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SsiCurve {
    /// P(t) = origin + t*direction on the entire real line. The direction
    /// is not normalized; this is not a B-Rep edge or its [0,1] chart.
    Line { origin: Vec3, direction: Vec3 },
    /// P(t) = center + cosine*cos(t) + sine*sin(t), with t the source
    /// cylinder's increasing, unwrapped angular coordinate. The 3D trace
    /// is periodic, but the chart retains t until a caller clips its seam.
    /// The ellipse's coefficient vectors need not be its principal axes.
    Conic {
        kind: SsiConicKind,
        center: Vec3,
        cosine: Vec3,
        sine: Vec3,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SsiPlaneMap {
    chart: Plane,
    components: [usize; 2],
    determinant: f64,
    normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SsiAffineUv {
    pub origin: [f64; 2],
    pub direction: [f64; 2],
}

impl SsiPlaneMap {
    pub fn chart(&self) -> Plane {
        self.chart
    }

    /// The selected 3D component pair and its exact signed 2x2 chart
    /// determinant, for consumers carrying a symbolic rational pullback.
    pub fn projection(&self) -> ([usize; 2], f64) {
        (self.components, self.determinant)
    }

    // Project using the actual spanning chart directions, not the
    // stored approximately orthonormal frame's transpose.
    fn project_vector(&self, vector: Vec3) -> SsiResult<[f64; 2]> {
        let [i, j] = self.components;
        let v = xyz(vector);
        let x = xyz(self.chart.x_axis);
        let y = xyz(self.chart.y_axis);
        // Cardinal/triangular chart minors do not need the common
        // determinant factor, whose multiplication can lose precision
        // even when the exact simplified UV is representable.
        if y[i] == 0. {
            let u = div(v[i], x[i])?;
            return Ok([u, div(add(v[j], -mul(u, x[j])?)?, y[j])?]);
        }
        if x[i] == 0. {
            let w = div(v[i], y[i])?;
            return Ok([div(add(v[j], -mul(w, y[j])?)?, x[j])?, w]);
        }
        if y[j] == 0. {
            let u = div(v[j], x[j])?;
            return Ok([u, div(add(v[i], -mul(u, x[i])?)?, y[i])?]);
        }
        if x[j] == 0. {
            let w = div(v[j], y[j])?;
            return Ok([div(add(v[i], -mul(w, y[i])?)?, x[i])?, w]);
        }
        let u = div(mul_sub(v[i], y[j], v[j], y[i])?, self.determinant)?;
        let v = div(mul_sub(x[i], v[j], x[j], v[i])?, self.determinant)?;
        Ok([u, v])
    }

    /// Evaluate Cramer's exact rational map if both UV coordinates are
    /// representable. Off-support points and unrepresentable values refuse.
    pub fn exact_uv(&self, point: Vec3) -> SsiResult<[f64; 2]> {
        let offset = vsub(point, self.chart.origin)?;
        if dot(self.normal, offset)? != 0. {
            return Err(BrepV2Error::InvalidParameter {
                field: "point",
                reason: "point is not on the exact plane support".into(),
            });
        }
        self.project_vector(offset)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SsiParameterMap {
    /// The inverse of the original affine planar chart. Evaluate it on
    /// the common 3D trace. Exact rational coefficients need not be f64.
    Plane(SsiPlaneMap),
    /// UV(t) = (t, axial[0] + axial[1]*cos(t) + axial[2]*sin(t)).
    CylinderAngular { axial: [f64; 3] },
    /// UV(t) = (atan2(radial[1],radial[0]) modulo one turn, t).
    /// Store the exact signed radial coordinates instead of rounding an
    /// angle or choosing a seam representative before clipping.
    CylinderGenerator { radial: [f64; 2] },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SsiChart {
    pub owner: TopologyRef,
    pub map: SsiParameterMap,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SsiBranch {
    pub curve: SsiCurve,
    /// One map per input support, in the input operand order.
    pub charts: [SsiChart; 2],
}

impl SsiBranch {
    /// Expose an affine UV line for exact straight clipping. A chart
    /// whose coefficient is rational but not representable must decline.
    pub fn plane_line_map(&self, input: usize) -> SsiResult<SsiAffineUv> {
        let Some(SsiChart {
            map: SsiParameterMap::Plane(map),
            ..
        }) = self.charts.get(input)
        else {
            return Err(unsupported("requested input is not a plane chart"));
        };
        let SsiCurve::Line { origin, direction } = self.curve else {
            return Err(unsupported("intersection is not a straight line"));
        };
        if direction == Vec3::zero() || dot(map.normal, direction)? != 0. {
            return Err(BrepV2Error::InvalidParameter {
                field: "direction",
                reason: "line direction is zero or not in the exact plane support".into(),
            });
        }
        Ok(SsiAffineUv {
            origin: map.exact_uv(origin)?,
            direction: map.project_vector(direction)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SupportIntersection {
    Disjoint,
    /// Equal untrimmed supports, not proof of equal trimmed faces.
    Coincident,
    /// A single plane/cylinder generator in osculating contact, not a
    /// transverse cut. It must not enter a two-sided Boolean splitter.
    Tangent(SsiBranch),
    Transverse(Vec<SsiBranch>),
}

fn unsupported(reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}

fn precision() -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: "analytic branch coefficients or predicates are not certified in binary64".into(),
    }
}

fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn vec(a: [f64; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

fn add(a: f64, b: f64) -> SsiResult<f64> {
    if !a.is_finite() || !b.is_finite() {
        return Err(precision());
    }
    if b == 0. {
        return Ok(a);
    }
    if a == 0. {
        return Ok(b);
    }
    let sum = a + b;
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    // FastTwoSum: its exact residual must be zero.
    if sum.is_finite() && small - (sum - large) == 0. {
        Ok(sum)
    } else {
        Err(precision())
    }
}

fn mul(a: f64, b: f64) -> SsiResult<f64> {
    if !a.is_finite() || !b.is_finite() {
        return Err(precision());
    }
    if a == 0. || b == 0. || a.abs() == 1. || b.abs() == 1. {
        return Ok(a * b);
    }
    let p = a * b;
    // Below this floor an exact nonzero product residual might round to
    // zero, even under IEEE fused multiply-add. In the admitted exponent
    // range the low significand product is representable.
    if p.is_finite()
        && p.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -p) == 0.
    {
        Ok(p)
    } else {
        Err(precision())
    }
}

fn div(a: f64, b: f64) -> SsiResult<f64> {
    if !a.is_finite() || !b.is_finite() || b == 0. {
        return Err(precision());
    }
    if a == 0. || b.abs() == 1. || a.abs() == b.abs() {
        return Ok(a / b);
    }
    let q = a / b;
    if q.is_finite() && mul(q, b)? == a {
        Ok(q)
    } else {
        Err(precision())
    }
}

fn root(x: f64) -> SsiResult<f64> {
    let y = x.sqrt();
    if y.is_finite() && mul(y, y)? == x {
        Ok(y)
    } else {
        Err(precision())
    }
}

fn mul_sub(a: f64, b: f64, c: f64, d: f64) -> SsiResult<f64> {
    add(mul(a, b)?, -mul(c, d)?)
}

fn dot(a: Vec3, b: Vec3) -> SsiResult<f64> {
    add(add(mul(a.x, b.x)?, mul(a.y, b.y)?)?, mul(a.z, b.z)?)
}

fn relative_dot(n: Vec3, point: Vec3, origin: Vec3) -> SsiResult<f64> {
    // A zero normal component makes that datum immaterial to the support
    // equation. In particular, do not subtract an irrelevant survey axis.
    let mut sum = 0.;
    for ((a, p), o) in xyz(n).into_iter().zip(xyz(point)).zip(xyz(origin)) {
        if a != 0. {
            sum = add(sum, mul(a, add(p, -o)?)?)?;
        }
    }
    Ok(sum)
}

fn cross(a: Vec3, b: Vec3) -> SsiResult<Vec3> {
    Ok(Vec3::new(
        mul_sub(a.y, b.z, a.z, b.y)?,
        mul_sub(a.z, b.x, a.x, b.z)?,
        mul_sub(a.x, b.y, a.y, b.x)?,
    ))
}

fn vadd(a: Vec3, b: Vec3) -> SsiResult<Vec3> {
    Ok(Vec3::new(add(a.x, b.x)?, add(a.y, b.y)?, add(a.z, b.z)?))
}

fn vsub(a: Vec3, b: Vec3) -> SsiResult<Vec3> {
    vadd(a, -b)
}

fn vmul(a: Vec3, b: f64) -> SsiResult<Vec3> {
    Ok(Vec3::new(mul(a.x, b)?, mul(a.y, b)?, mul(a.z, b)?))
}

fn dominant(v: Vec3) -> usize {
    let a = xyz(v);
    let mut j = 0;
    for i in 1..3 {
        if a[i].abs() > a[j].abs() {
            j = i;
        }
    }
    j
}

#[derive(Clone, Copy)]
struct PreparedPlane {
    normal: Vec3,
    map: SsiPlaneMap,
}

fn plane(chart: Plane) -> SsiResult<PreparedPlane> {
    RigidPlacement::try_from(chart)?;
    let n = cross(chart.x_axis, chart.y_axis)?;
    let k = dominant(n);
    let determinant = xyz(n)[k];
    if determinant == 0. {
        return Err(precision());
    }
    // Scaling the implicit equation changes no support or chart. Exact
    // scale reduction also removes artificial near-unit coefficients,
    // e.g. an authored 45-degree plane with a rounded equal pair.
    let scale = determinant.abs();
    let normal = match (div(n.x, scale), div(n.y, scale), div(n.z, scale)) {
        (Ok(x), Ok(y), Ok(z)) => Vec3::new(x, y, z),
        _ => n,
    };
    Ok(PreparedPlane {
        normal,
        map: SsiPlaneMap {
            chart,
            components: [(k + 1) % 3, (k + 2) % 3],
            determinant,
            normal,
        },
    })
}

fn is_cardinal(v: Vec3) -> bool {
    let a = xyz(v);
    let j = dominant(v);
    a[j].abs() == 1. && a.into_iter().enumerate().all(|(k, n)| k == j || n == 0.)
}

fn cylinder(frame: Plane, radius: f64) -> SsiResult<()> {
    RigidPlacement::try_from(frame)?;
    if !radius.is_finite() || radius <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "radius",
            reason: "cylinder radius must be finite and positive".into(),
        });
    }
    if ![frame.x_axis, frame.y_axis, frame.normal]
        .into_iter()
        .all(is_cardinal)
        || cross(frame.x_axis, frame.y_axis)? != frame.normal
    {
        return Err(unsupported(
            "cylinder chart must be a right-handed signed coordinate frame",
        ));
    }
    Ok(())
}

fn branch(
    curve: SsiCurve,
    owners: &[TopologyRef; 2],
    maps: [SsiParameterMap; 2],
    swapped: bool,
) -> SsiBranch {
    let [a, b] = maps;
    let [a, b] = if swapped { [b, a] } else { [a, b] };
    SsiBranch {
        curve,
        charts: [
            SsiChart {
                owner: owners[0].clone(),
                map: a,
            },
            SsiChart {
                owner: owners[1].clone(),
                map: b,
            },
        ],
    }
}

fn plane_plane(
    left: PreparedPlane,
    right: PreparedPlane,
    owners: &[TopologyRef; 2],
) -> SsiResult<SupportIntersection> {
    let (a, b) = (left.normal, right.normal);
    let direction = cross(a, b)?;
    let c = relative_dot(b, right.map.chart.origin, left.map.chart.origin)?;
    if direction == Vec3::zero() {
        return Ok(if c == 0. {
            SupportIntersection::Coincident
        } else {
            SupportIntersection::Disjoint
        });
    }
    let k = dominant(direction);
    let [i, j] = [(k + 1) % 3, (k + 2) % 3];
    let n = xyz(a);
    let det = xyz(direction)[k];
    let mut offset = [0.; 3];
    offset[i] = div(mul(-n[j], c)?, det)?;
    offset[j] = div(mul(n[i], c)?, det)?;
    let origin = vadd(left.map.chart.origin, vec(offset))?;
    Ok(SupportIntersection::Transverse(vec![branch(
        SsiCurve::Line { origin, direction },
        owners,
        [
            SsiParameterMap::Plane(left.map),
            SsiParameterMap::Plane(right.map),
        ],
        false,
    )]))
}

fn radial_world(frame: Plane, r: [f64; 2]) -> SsiResult<Vec3> {
    vadd(
        frame.origin,
        vadd(vmul(frame.x_axis, r[0])?, vmul(frame.y_axis, r[1])?)?,
    )
}

fn plane_cylinder(
    p: PreparedPlane,
    f: Plane,
    r: f64,
    owners: &[TopologyRef; 2],
    swapped: bool,
) -> SsiResult<SupportIntersection> {
    cylinder(f, r)?;
    // In unit cylinder coordinates the plane is a*x+b*y+d*z+c=0.
    let a = dot(p.normal, f.x_axis)?;
    let b = dot(p.normal, f.y_axis)?;
    let d = dot(p.normal, f.normal)?;
    let c = relative_dot(p.normal, f.origin, p.map.chart.origin)?;
    let pm = SsiParameterMap::Plane(p.map);
    if d != 0. {
        let axial = [div(-c, d)?, div(mul(-r, a)?, d)?, div(mul(-r, b)?, d)?];
        let kind = if a == 0. && b == 0. {
            SsiConicKind::Circle
        } else {
            SsiConicKind::Ellipse
        };
        return Ok(SupportIntersection::Transverse(vec![branch(
            SsiCurve::Conic {
                kind,
                center: vadd(f.origin, vmul(f.normal, axial[0])?)?,
                cosine: vadd(vmul(f.x_axis, r)?, vmul(f.normal, axial[1])?)?,
                sine: vadd(vmul(f.y_axis, r)?, vmul(f.normal, axial[2])?)?,
            },
            owners,
            [pm, SsiParameterMap::CylinderAngular { axial }],
            swapped,
        )]));
    }
    let generator = |radial| -> SsiResult<SsiBranch> {
        Ok(branch(
            SsiCurve::Line {
                origin: radial_world(f, radial)?,
                direction: f.normal,
            },
            owners,
            [pm, SsiParameterMap::CylinderGenerator { radial }],
            swapped,
        ))
    };
    // For a cardinal radial coordinate, compare directly rather than
    // rounding or refusing the exact tangency on account of R². A plane
    // through the axis also has exact generators even for decimal R.
    if (a == 0.) != (b == 0.) {
        let (fixed, coefficient, sign) = if a != 0. {
            (0, a, a.signum())
        } else {
            (1, b, -b.signum())
        };
        let coordinate = div(-c, coefficient)?;
        let distance = coordinate.abs();
        if distance > r {
            return Ok(SupportIntersection::Disjoint);
        }
        let mut base = [0.; 2];
        base[fixed] = coordinate;
        if distance == r {
            return Ok(SupportIntersection::Tangent(generator(base)?));
        }
        let h = if distance == 0. {
            r
        } else {
            // Both algebraic factorizations are exact if admitted. Do
            // not require one particular intermediate rounding sequence.
            let square = add(r, -distance)
                .and_then(|lo| add(r, distance).and_then(|hi| mul(lo, hi)))
                .or_else(|_| add(mul(r, r)?, -mul(distance, distance)?))?;
            root(square)?
        };
        let mut other = base;
        base[1 - fixed] = -sign * h;
        other[1 - fixed] = sign * h;
        return Ok(SupportIntersection::Transverse(vec![
            generator(base)?,
            generator(other)?,
        ]));
    }
    // General axes-parallel plane: exact sign of R²||n_xy||²-c²
    // separates disjoint, tangent and two transverse generators.
    // Work in radial metres (not rounded trigonometric parameters).
    let norm_sq = add(mul(a, a)?, mul(b, b)?)?;
    let rr = mul(r, r)?;
    let disc = add(mul(rr, norm_sq)?, -mul(c, c)?)?;
    if disc < 0. {
        return Ok(SupportIntersection::Disjoint);
    }
    let base = [div(mul(-c, a)?, norm_sq)?, div(mul(-c, b)?, norm_sq)?];
    if disc == 0. {
        return Ok(SupportIntersection::Tangent(generator(base)?));
    }
    let h = div(root(disc)?, norm_sq)?;
    let dx = mul(-b, h)?;
    let dy = mul(a, h)?;
    Ok(SupportIntersection::Transverse(vec![
        generator([add(base[0], -dx)?, add(base[1], -dy)?])?,
        generator([add(base[0], dx)?, add(base[1], dy)?])?,
    ]))
}

fn source<'a>(body: &'a BrepBodyV2, id: &FaceId) -> SsiResult<(&'a Face, TopologyRef)> {
    let entity = TopologyId::Face(id.clone());
    let mut matches = body.faces.iter().filter(|f| &f.id == id);
    let Some(face) = matches.next() else {
        return Err(BrepV2Error::MissingReference(entity));
    };
    if matches.next().is_some() {
        return Err(BrepV2Error::DuplicateId(entity));
    }
    Ok((
        face,
        TopologyRef {
            body: body.id.clone(),
            entity,
        },
    ))
}

/// Intersect untrimmed supports in a common body-local coordinate system.
/// The initial exact lane requires equal placements, supports plane/plane
/// and plane/cardinal-cylinder, and declines any uncertifiable arithmetic.
/// Face domains, authored trim ownership, clipping, and Boolean membership
/// are deliberately separate from this operation.
pub fn intersect_supports(
    left: &BrepBodyV2,
    left_face: &FaceId,
    right: &BrepBodyV2,
    right_face: &FaceId,
) -> SsiResult<SupportIntersection> {
    if left.placement != right.placement {
        return Err(unsupported(
            "source bodies need an identical common rigid placement",
        ));
    }
    let (left_face, left_owner) = source(left, left_face)?;
    let (right_face, right_owner) = source(right, right_face)?;
    if left.id == right.id && !std::ptr::eq(left, right) {
        return Err(BrepV2Error::InvalidParameter {
            field: "faces",
            reason: "detached inputs cannot claim the same source body identity".into(),
        });
    }
    let owners = [left_owner, right_owner];
    match (&left_face.surface, &right_face.surface) {
        (Surface3D::Plane { frame: a }, Surface3D::Plane { frame: b }) => {
            plane_plane(plane(*a)?, plane(*b)?, &owners)
        }
        (
            Surface3D::Plane { frame },
            Surface3D::Cylinder {
                frame: f,
                radius: r,
            },
        ) => plane_cylinder(plane(*frame)?, *f, *r, &owners, false),
        (
            Surface3D::Cylinder {
                frame: f,
                radius: r,
            },
            Surface3D::Plane { frame },
        ) => plane_cylinder(plane(*frame)?, *f, *r, &owners, true),
        _ => Err(unsupported(
            "support pair is outside the analytic plane/plane and plane/cylinder lane",
        )),
    }
}

#[cfg(test)]
#[path = "ssi_analytic_tests.rs"]
mod tests;

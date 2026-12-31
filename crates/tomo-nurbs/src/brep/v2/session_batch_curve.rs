//! Certified world-coordinate operations on standalone exact curves. No
//! sampled points, approximate basis normalization, or ellipse substitution.
use super::super::projection::Dyadic;
use super::session_batch_types::{BatchAlignAnchorV2, BatchTransformV2};
use super::*;
use crate::brep::v2::command::KernelTransformAxisV2;
use tomo_geom::Plane;

fn refusal(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "exact batch curve transform",
        reason: reason.into(),
    }
    .into()
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn vec(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
fn finite(p: Vec3) -> bool {
    xyz(p).into_iter().all(f64::is_finite)
}
fn axis_index(a: KernelTransformAxisV2) -> usize {
    match a {
        KernelTransformAxisV2::X => 0,
        KernelTransformAxisV2::Y => 1,
        KernelTransformAxisV2::Z => 2,
    }
}
fn cardinal(p: Vec3) -> Result<(usize, f64)> {
    let a = xyz(p);
    if !finite(p) || a.iter().filter(|x| **x != 0.).count() != 1 {
        return Err(refusal("requires a finite nonzero cardinal direction"));
    }
    let i = a.iter().position(|x| *x != 0.).unwrap();
    Ok((i, a[i].signum()))
}
fn unit(i: usize, sign: f64) -> Vec3 {
    let mut a = [0.; 3];
    a[i] = sign;
    vec(a)
}
fn unit_from(p: Vec3) -> Result<Vec3> {
    let (i, s) = cardinal(p)?;
    Ok(unit(i, s))
}
fn unit_axis(p: Vec3) -> Result<usize> {
    let (i, _) = cardinal(p)?;
    if xyz(p)[i].abs() != 1. {
        return Err(refusal("requires a unit cardinal support axis"));
    }
    Ok(i)
}
fn exact_sub(a: Vec3, b: Vec3) -> Result<Vec3> {
    let mut q = [0.; 3];
    for (i, (a, b)) in xyz(a).into_iter().zip(xyz(b)).enumerate() {
        q[i] = Dyadic::from_f64(a)?.sub(Dyadic::from_f64(b)?)?.to_f64()?;
    }
    Ok(vec(q))
}

/// A signed coordinate permutation and positive world diagonal scale,
/// expressed between two explicit anchors rather than rounded translation.
#[derive(Clone, Copy)]
struct Affine {
    from: Vec3,
    to: Vec3,
    perm: [usize; 3],
    sign: [f64; 3],
    scale: [f64; 3],
}
impl Affine {
    fn identity(from: Vec3, to: Vec3) -> Result<Self> {
        if !finite(from) || !finite(to) {
            return Err(refusal("nonfinite transform anchor"));
        }
        Ok(Self {
            from,
            to,
            perm: [0, 1, 2],
            sign: [1.; 3],
            scale: [1.; 3],
        })
    }
    fn point(self, p: Vec3) -> Result<Vec3> {
        let (p, a, b) = (xyz(p), xyz(self.from), xyz(self.to));
        let mut out = [0.; 3];
        for j in 0..3 {
            let k = self.perm[j];
            let d = Dyadic::from_f64(p[k])?.sub(Dyadic::from_f64(a[k])?)?;
            out[j] = Dyadic::from_f64(b[j])?
                .add(
                    d.mul(Dyadic::from_f64(self.sign[j])?)?
                        .mul(Dyadic::from_f64(self.scale[j])?)?,
                )?
                .to_f64()?;
        }
        Ok(vec(out))
    }
    /// Unit direction through rigid signed permutation only.
    fn direction(self, p: Vec3) -> Vec3 {
        let p = xyz(p);
        vec(std::array::from_fn(|j| p[self.perm[j]] * self.sign[j]))
    }
    fn determinant_sign(self) -> f64 {
        let p = self.perm;
        let inversions =
            usize::from(p[0] > p[1]) + usize::from(p[0] > p[2]) + usize::from(p[1] > p[2]);
        (if inversions % 2 == 0 { 1. } else { -1. }) * self.sign.into_iter().product::<f64>()
    }
    fn from_columns(from: Vec3, to: Vec3, cols: [Vec3; 3]) -> Result<Self> {
        let mut a = Self::identity(from, to)?;
        let mut seen = [false; 3];
        for (i, col) in cols.into_iter().enumerate() {
            let j = unit_axis(col)?;
            if seen[j] {
                return Err(refusal("basis is not a signed permutation"));
            }
            seen[j] = true;
            a.perm[j] = i;
            a.sign[j] = xyz(col)[j];
        }
        Ok(a)
    }
    fn rotate(pivot: Vec3, axis: Vec3, turns: i32) -> Result<Self> {
        let (i, s) = cardinal(axis)?;
        let q = |mut v: Vec3| {
            for _ in 0..(turns.rem_euclid(4) * (s as i32)).rem_euclid(4) {
                v = match i {
                    0 => Vec3::new(v.x, -v.z, v.y),
                    1 => Vec3::new(v.z, v.y, -v.x),
                    _ => Vec3::new(-v.y, v.x, v.z),
                };
            }
            v
        };
        Self::from_columns(
            pivot,
            pivot,
            [q(Vec3::unit_x()), q(Vec3::unit_y()), q(Vec3::unit_z())],
        )
    }
    fn scale(pivot: Vec3, factors: Vec3) -> Result<Self> {
        let mut a = Self::identity(pivot, pivot)?;
        a.scale = xyz(factors);
        if !a.scale.iter().all(|v| v.is_finite() && *v > 0.) {
            return Err(refusal("scale requires positive finite factors"));
        }
        Ok(a)
    }
    fn mirror(axis: KernelTransformAxisV2, coordinate: f64) -> Result<Self> {
        let i = axis_index(axis);
        let p = unit(i, coordinate);
        let mut a = Self::identity(p, p)?;
        a.sign[i] = -1.;
        Ok(a)
    }
    fn orient(a: Plane, b: Plane) -> Result<Self> {
        // Signed cardinal bases guarantee just one nonzero component per
        // row of the source-to-target orientation.
        let map = |v: Vec3| {
            b.x_axis * v.dot(a.x_axis) + b.y_axis * v.dot(a.y_axis) + b.normal * v.dot(a.normal)
        };
        Self::from_columns(
            a.origin,
            b.origin,
            [
                map(Vec3::unit_x()),
                map(Vec3::unit_y()),
                map(Vec3::unit_z()),
            ],
        )
    }
    fn circle(self, frame: Plane, radius: f64) -> Result<(Plane, f64)> {
        let f = if self.scale[0] == self.scale[1] && self.scale[1] == self.scale[2] {
            self.scale[0]
        } else {
            // For unequal world scale only a canonical cardinal chart can
            // prove identical scale on its tangent axes. No ellipse route.
            let x = unit_axis(self.direction(frame.x_axis))?;
            let y = unit_axis(self.direction(frame.y_axis))?;
            let _ = unit_axis(self.direction(frame.normal))?;
            if self.scale[x] != self.scale[y] {
                return Err(refusal(
                    "unequal in-plane scaling would require a standalone ellipse",
                ));
            }
            self.scale[x]
        };
        let out = Plane {
            origin: self.point(frame.origin)?,
            x_axis: self.direction(frame.x_axis),
            y_axis: self.direction(frame.y_axis),
            // An improper map flips the normal of the oriented parametric
            // frame. Keeping x/y mapped keeps every authored arc angle and
            // sweep exactly on the reflected geometric support.
            normal: self.direction(frame.normal) * self.determinant_sign(),
        };
        let r = Dyadic::from_f64(radius)?
            .mul(Dyadic::from_f64(f)?)?
            .to_f64()?;
        Ok((out, r))
    }
    fn curve(self, curve: &Curve3D) -> Result<Curve3D> {
        Ok(match curve {
            Curve3D::Line { start, end } => Curve3D::Line {
                start: self.point(*start)?,
                end: self.point(*end)?,
            },
            Curve3D::NurbsCurve { curve } => {
                let mut c = curve.clone();
                for p in &mut c.control_points {
                    p.pos = self.point(p.pos)?;
                }
                Curve3D::NurbsCurve { curve: c }
            }
            Curve3D::Circle { frame, radius } => {
                let (frame, radius) = self.circle(*frame, *radius)?;
                Curve3D::Circle { frame, radius }
            }
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let (frame, radius) = self.circle(*frame, *radius)?;
                Curve3D::Arc {
                    frame,
                    radius,
                    angles: *angles,
                }
            }
            _ => return Err(refusal("unsupported standalone curve kind")),
        })
    }
}

fn frame2(p: [Vec3; 2], normal: Vec3) -> Result<Plane> {
    unit_axis(normal)?;
    let x = unit_from(exact_sub(p[1], p[0])?)?;
    if x.dot(normal) != 0. {
        return Err(refusal("reference axis must lie in construction plane"));
    }
    Ok(Plane {
        origin: p[0],
        x_axis: x,
        y_axis: normal.cross(x),
        normal,
    })
}
fn frame3(p: [Vec3; 3]) -> Result<Plane> {
    let x = unit_from(exact_sub(p[1], p[0])?)?;
    let t = exact_sub(p[2], p[0])?;
    let y = unit_from(exact_sub(t, x * t.dot(x))?)?;
    Ok(Plane {
        origin: p[0],
        x_axis: x,
        y_axis: y,
        normal: x.cross(y),
    })
}

fn exact_mid(a: f64, b: f64) -> Result<f64> {
    Ok(Dyadic::from_f64(a)?
        .add(Dyadic::from_f64(b)?)?
        .mul(Dyadic::from_f64(0.5)?)?
        .to_f64()?)
}
fn align_value(curve: &Curve3D, i: usize, anchor: BatchAlignAnchorV2) -> Result<f64> {
    let (lo, hi) = match curve {
        Curve3D::Line { start, end } => {
            let (a, b) = (xyz(*start)[i], xyz(*end)[i]);
            (a.min(b), a.max(b))
        }
        Curve3D::Circle { frame, radius } => {
            let c = xyz(frame.origin)[i];
            // The center of a complete circle's projected extrema is
            // always its origin. Other anchors require certified support.
            if anchor == BatchAlignAnchorV2::Center {
                return Ok(c);
            }
            let x = unit_axis(frame.x_axis)?;
            let y = unit_axis(frame.y_axis)?;
            unit_axis(frame.normal)?;
            let r = if i == x || i == y { *radius } else { 0. };
            (
                Dyadic::from_f64(c)?.sub(Dyadic::from_f64(r)?)?.to_f64()?,
                Dyadic::from_f64(c)?.add(Dyadic::from_f64(r)?)?.to_f64()?,
            )
        }
        _ => {
            return Err(refusal(
                "Align requires certified actual curve bounds (line or cardinal full circle)",
            ))
        }
    };
    Ok(match anchor {
        BatchAlignAnchorV2::Min => lo,
        BatchAlignAnchorV2::Max => hi,
        BatchAlignAnchorV2::Center => exact_mid(lo, hi)?,
    })
}
#[derive(Clone, Copy)]
pub(super) struct SetPtProjection {
    axes: [bool; 3],
    world: Vec3,
    basis: [Vec3; 3],
}
impl SetPtProjection {
    pub(super) fn new(axes: [bool; 3], world: Vec3, frame: Plane) -> Result<Self> {
        if !axes.into_iter().any(|a| a) || !finite(world) {
            return Err(refusal("SetPt requires selected axes and finite point"));
        }
        RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
        Ok(Self { axes, world, basis: [frame.x_axis, frame.y_axis, frame.normal] })
    }
    pub(super) fn world_axes(self) -> Option<[bool; 3]> {
        let mut out = [false; 3];
        for (take, axis) in self.axes.into_iter().zip(self.basis) {
            if take { out[unit_axis(axis).ok()?] = true; }
        }
        Some(out)
    }
    pub(super) fn point(self, p: Vec3) -> Vec3 {
        if self.axes == [true; 3] { return self.world; }
        if let Some(axes) = self.world_axes() {
            let (p, world) = (xyz(p), xyz(self.world));
            return vec(std::array::from_fn(|i| if axes[i] { world[i] } else { p[i] }));
        }
        // The projection uses point differences, so even a far-away CPlane
        // origin cancels without first rounding both local coordinates.
        let delta = self.world - p;
        self.axes.into_iter().zip(self.basis).filter(|(take, _)| *take)
            .fold(p, |out, (_, axis)| out + axis * delta.dot(axis))
    }
    pub(super) fn leaves_plane_dimension(self) -> bool {
        self.axes.into_iter().filter(|take| *take).count() == 1
    }
    pub(super) fn vector(self, v: Vec3) -> Vec3 {
        if let Some(axes) = self.world_axes() {
            let values = xyz(v);
            return vec(std::array::from_fn(|i| if axes[i] { 0. } else { values[i] }));
        }
        self.axes.into_iter().zip(self.basis).filter(|(take, _)| *take)
            .fold(v, |out, (_, axis)| out - axis * v.dot(axis))
    }
    pub(super) fn coordinates_match(self, before: Vec3, after: Vec3, tolerance: f64) -> bool {
        self.axes.into_iter().zip(self.basis).all(|(take, axis)| {
            let reference = if take { self.world } else { before };
            (after - reference).dot(axis).abs() <= tolerance
        })
    }
    fn preserves_support(self, frame: Plane) -> bool {
        self.axes.into_iter().zip(self.basis)
            .all(|(take, axis)| !take || (axis.dot(frame.x_axis) == 0. && axis.dot(frame.y_axis) == 0.))
    }
    fn curve(self, curve: &Curve3D) -> Result<Curve3D> {
        let mut out = curve.clone();
        match &mut out {
            Curve3D::Line { start, end } => {
                *start = self.point(*start);
                *end = self.point(*end);
            }
            Curve3D::Circle { frame, .. } | Curve3D::Arc { frame, .. } if self.preserves_support(*frame) => {
                frame.origin = self.point(frame.origin);
            }
            Curve3D::NurbsCurve { curve } => {
                for p in &mut curve.control_points { p.pos = self.point(p.pos); }
            }
            Curve3D::Circle { .. } | Curve3D::Arc { .. } => {
                // An affine projection acts directly on rational poles. Do
                // not refit samples or reject an analytic curve which can
                // legitimately become an ellipse or traverse a line.
                let mut spline = match curve {
                    Curve3D::Circle { frame, radius } => crate::NurbsCurve::circle_on_plane(*frame, *radius),
                    Curve3D::Arc { frame, radius, angles } => crate::NurbsCurve::arc_on_plane(
                        *frame, *radius, angles.min.to_degrees(), angles.max.to_degrees()),
                    _ => unreachable!(),
                }.map_err(|e| refusal(&e.to_string()))?;
                for p in &mut spline.control_points { p.pos = self.point(p.pos); }
                out = Curve3D::NurbsCurve { curve: spline };
            }
            _ => return Err(refusal("unsupported standalone curve kind")),
        }
        Ok(out)
    }
}

fn batch_affine(op: &BatchTransformV2) -> Result<Affine> {
    use BatchTransformV2::*;
    match op {
        Move { world_displacement } => Affine::identity(Vec3::zero(), *world_displacement),
        Rotate {
            world_pivot,
            world_axis,
            quarter_turns,
        } => Affine::rotate(*world_pivot, *world_axis, *quarter_turns),
        Scale {
            world_pivot,
            factors,
        } => Affine::scale(*world_pivot, *factors),
        ScaleReference {
            world_pivot,
            axes,
            reference_length,
            target_length,
        } => {
            if !axes.iter().any(|v| *v) {
                return Err(refusal("reference scale needs selected axes"));
            }
            let f =
                transform::orient_exact::reference_scale_factor(*reference_length, *target_length)?;
            Affine::scale(*world_pivot, vec(axes.map(|v| if v { f } else { 1. })))
        }
        Mirror {
            world_axis,
            world_coordinate,
        } => Affine::mirror(*world_axis, *world_coordinate),
        Orient2Pt {
            source,
            target,
            normal,
        } => Affine::orient(frame2(*source, *normal)?, frame2(*target, *normal)?),
        Orient3Pt { source, target } => Affine::orient(frame3(*source)?, frame3(*target)?),
        RotateAngle { .. } | MirrorPlane { .. } | ScaleAxis { .. } | ScalePlane { .. } => {
            Err(refusal("handled by general float affine path"))
        }
        Align { .. } | AlignAlong { .. } | SetPt { .. } | SetPtInFrame { .. } => Err(refusal("requires geometry-specific anchors")),
    }
}

#[derive(Clone, Copy)]
struct GeneralAffine {
    pivot: Vec3,
    linear: [[f64; 3]; 3],
    rigid: bool,
    det_sign: f64,
}

impl GeneralAffine {
    fn from_scale_op(op: &BatchTransformV2) -> Result<Option<Self>> {
        use BatchTransformV2::*;
        match op {
            Scale {
                world_pivot,
                factors,
            } => {
                if !finite(*world_pivot)
                    || !xyz(*factors).into_iter().all(|v| v.is_finite() && v > 0.)
                {
                    return Err(refusal("scale requires positive finite factors"));
                }
                let f = xyz(*factors);
                Ok(Some(Self {
                    pivot: *world_pivot,
                    linear: [[f[0], 0., 0.], [0., f[1], 0.], [0., 0., f[2]]],
                    rigid: false,
                    det_sign: 1.0,
                }))
            }
            ScaleReference {
                world_pivot,
                axes,
                reference_length,
                target_length,
            } => {
                if !finite(*world_pivot) || !axes.iter().any(|v| *v) {
                    return Err(refusal("reference scale needs finite pivot and selected axes"));
                }
                if !reference_length.is_finite()
                    || !target_length.is_finite()
                    || *reference_length <= 0.
                    || *target_length <= 0.
                {
                    return Err(refusal(
                        "reference scale lengths must be positive finite",
                    ));
                }
                let f = *target_length / *reference_length;
                if !f.is_finite() || f <= 0. {
                    return Err(refusal("invalid scale reference ratio"));
                }
                let s = axes.map(|v| if v { f } else { 1. });
                Ok(Some(Self {
                    pivot: *world_pivot,
                    linear: [[s[0], 0., 0.], [0., s[1], 0.], [0., 0., s[2]]],
                    rigid: false,
                    det_sign: 1.0,
                }))
            }
            Rotate {
                world_pivot,
                world_axis,
                quarter_turns,
            } => {
                let (axis, sign) = cardinal(*world_axis)?;
                if !finite(*world_pivot) {
                    return Err(refusal("nonfinite rotation parameter"));
                }
                let turns = (quarter_turns.rem_euclid(4) * (sign as i32)).rem_euclid(4);
                let q = |mut v: Vec3| {
                    for _ in 0..turns {
                        v = match axis {
                            0 => Vec3::new(v.x, -v.z, v.y),
                            1 => Vec3::new(v.z, v.y, -v.x),
                            _ => Vec3::new(-v.y, v.x, v.z),
                        };
                    }
                    v
                };
                let cols = [q(Vec3::unit_x()), q(Vec3::unit_y()), q(Vec3::unit_z())];
                let mut pivot = *world_pivot;
                match axis {
                    0 => pivot.x = 0.,
                    1 => pivot.y = 0.,
                    _ => pivot.z = 0.,
                }
                Ok(Some(Self {
                    pivot,
                    linear: [
                        [cols[0].x, cols[1].x, cols[2].x],
                        [cols[0].y, cols[1].y, cols[2].y],
                        [cols[0].z, cols[1].z, cols[2].z],
                    ],
                    rigid: true,
                    det_sign: 1.0,
                }))
            }
            Mirror {
                world_axis,
                world_coordinate,
            } => {
                if !world_coordinate.is_finite() {
                    return Err(refusal("nonfinite mirror coordinate"));
                }
                let i = axis_index(*world_axis);
                let mut linear = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
                linear[i][i] = -1.;
                Ok(Some(Self {
                    pivot: unit(i, *world_coordinate),
                    linear,
                    rigid: true,
                    det_sign: -1.0,
                }))
            }
            _ => Ok(None),
        }
    }
    fn from_op(op: &BatchTransformV2) -> Result<Option<Self>> {
        use BatchTransformV2::*;
        Ok(Some(match op {
            RotateAngle {
                world_pivot,
                world_axis,
                radians,
            } => {
                if !finite(*world_pivot) || !finite(*world_axis) || !radians.is_finite() {
                    return Err(refusal("nonfinite rotation parameter"));
                }
                let len = world_axis.length();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("zero rotation axis"));
                }
                let [x, y, z] = xyz(*world_axis * (1.0 / len));
                let (s, c, t) = crate::brep::v2::transform::rotation_coefficients(*radians)?;
                Self {
                    pivot: *world_pivot,
                    linear: [
                        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
                        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
                        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
                    ],
                    rigid: true,
                    det_sign: 1.0,
                }
            }
            MirrorPlane {
                world_origin,
                world_normal,
            } => {
                if !finite(*world_origin) || !finite(*world_normal) {
                    return Err(refusal("nonfinite mirror parameter"));
                }
                let len = world_normal.length();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("zero mirror normal"));
                }
                let n = xyz(*world_normal * (1.0 / len));
                Self {
                    pivot: *world_origin,
                    linear: std::array::from_fn(|i| {
                        std::array::from_fn(|j| (if i == j { 1.0 } else { 0.0 }) - 2.0 * n[i] * n[j])
                    }),
                    rigid: true,
                    det_sign: -1.0,
                }
            }
            ScaleAxis {
                world_pivot,
                world_axis,
                factor,
            } => {
                if !finite(*world_pivot) || !finite(*world_axis) || !factor.is_finite() || *factor <= 0. {
                    return Err(refusal("invalid scale axis parameter"));
                }
                let len = world_axis.length();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("zero scale axis"));
                }
                let u = xyz(*world_axis * (1.0 / len));
                let s = *factor - 1.0;
                Self {
                    pivot: *world_pivot,
                    linear: std::array::from_fn(|i| {
                        std::array::from_fn(|j| (if i == j { 1.0 } else { 0.0 }) + s * u[i] * u[j])
                    }),
                    rigid: false,
                    det_sign: 1.0,
                }
            }
            ScalePlane {
                world_pivot,
                world_normal,
                factor,
            } => {
                if !finite(*world_pivot) || !finite(*world_normal) || !factor.is_finite() || *factor <= 0. {
                    return Err(refusal("invalid scale plane parameter"));
                }
                let len = world_normal.length();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("zero scale plane normal"));
                }
                let n = xyz(*world_normal * (1.0 / len));
                let s = 1.0 - *factor;
                Self {
                    pivot: *world_pivot,
                    linear: std::array::from_fn(|i| {
                        std::array::from_fn(|j| (if i == j { *factor } else { 0.0 }) + s * n[i] * n[j])
                    }),
                    rigid: false,
                    det_sign: 1.0,
                }
            }
            _ => return Ok(None),
        }))
    }
    fn dir(self, v: Vec3) -> Vec3 {
        let m = self.linear;
        Vec3::new(
            m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
            m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
            m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
        )
    }
    fn point(self, p: Vec3) -> Result<Vec3> {
        let out = self.pivot + self.dir(p - self.pivot);
        if !finite(out) {
            return Err(refusal("nonfinite transformed coordinate"));
        }
        Ok(out)
    }
    fn curve(self, curve: &Curve3D) -> Result<Curve3D> {
        Ok(match curve {
            Curve3D::Line { start, end } => Curve3D::Line {
                start: self.point(*start)?,
                end: self.point(*end)?,
            },
            Curve3D::NurbsCurve { curve } => {
                let mut c = curve.clone();
                for p in &mut c.control_points {
                    p.pos = self.point(p.pos)?;
                }
                Curve3D::NurbsCurve { curve: c }
            }
            Curve3D::Circle { frame, radius } if self.rigid => {
                let x = self.dir(frame.x_axis).normalize();
                let y_raw = self.dir(frame.y_axis);
                let y = (y_raw - x * y_raw.dot(x)).normalize();
                let n = x.cross(y).normalize() * self.det_sign;
                Curve3D::Circle {
                    frame: Plane {
                        origin: self.point(frame.origin)?,
                        x_axis: x,
                        y_axis: y,
                        normal: n,
                    },
                    radius: *radius,
                }
            }
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } if self.rigid => {
                let x = self.dir(frame.x_axis).normalize();
                let y_raw = self.dir(frame.y_axis);
                let y = (y_raw - x * y_raw.dot(x)).normalize();
                let n = x.cross(y).normalize() * self.det_sign;
                Curve3D::Arc {
                    frame: Plane {
                        origin: self.point(frame.origin)?,
                        x_axis: x,
                        y_axis: y,
                        normal: n,
                    },
                    radius: *radius,
                    angles: *angles,
                }
            }
            Curve3D::Circle { frame, radius } => {
                let lx = self.dir(frame.x_axis);
                let ly = self.dir(frame.y_axis);
                let sx = lx.length();
                let sy = ly.length();
                if sx.is_finite()
                    && sy.is_finite()
                    && sx > 1e-12
                    && sy > 1e-12
                    && lx.dot(ly).abs() <= 1e-9 * sx * sy
                    && (sx - sy).abs() <= 1e-9 * sx.max(sy)
                {
                    let sr = 0.5 * (sx + sy);
                    let x = lx * (1.0 / sx);
                    let y_raw = ly - x * ly.dot(x);
                    let y = y_raw.normalize();
                    let n = x.cross(y).normalize() * self.det_sign;
                    let r = *radius * sr;
                    if r.is_finite() && r > 0. {
                        return Ok(Curve3D::Circle {
                            frame: Plane {
                                origin: self.point(frame.origin)?,
                                x_axis: x,
                                y_axis: y,
                                normal: n,
                            },
                            radius: r,
                        });
                    }
                }
                let mut c = crate::NurbsCurve::circle(*frame, *radius);
                for p in &mut c.control_points {
                    p.pos = self.point(p.pos)?;
                }
                Curve3D::NurbsCurve { curve: c }
            }
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let lx = self.dir(frame.x_axis);
                let ly = self.dir(frame.y_axis);
                let sx = lx.length();
                let sy = ly.length();
                if sx.is_finite()
                    && sy.is_finite()
                    && sx > 1e-12
                    && sy > 1e-12
                    && lx.dot(ly).abs() <= 1e-9 * sx * sy
                    && (sx - sy).abs() <= 1e-9 * sx.max(sy)
                {
                    let sr = 0.5 * (sx + sy);
                    let x = lx * (1.0 / sx);
                    let y_raw = ly - x * ly.dot(x);
                    let y = y_raw.normalize();
                    let n = x.cross(y).normalize() * self.det_sign;
                    let r = *radius * sr;
                    if r.is_finite() && r > 0. {
                        return Ok(Curve3D::Arc {
                            frame: Plane {
                                origin: self.point(frame.origin)?,
                                x_axis: x,
                                y_axis: y,
                                normal: n,
                            },
                            radius: r,
                            angles: *angles,
                        });
                    }
                }
                let mut c = crate::NurbsCurve::arc(
                    *frame,
                    *radius,
                    angles.min.to_degrees(),
                    angles.max.to_degrees(),
                );
                for p in &mut c.control_points {
                    p.pos = self.point(p.pos)?;
                }
                Curve3D::NurbsCurve { curve: c }
            }
            Curve3D::Ellipse {
                frame,
                radius_x,
                radius_y,
            } => {
                let mut c = crate::NurbsCurve::circle(Plane::xy(), 1.0);
                for p in &mut c.control_points {
                    let local = frame.origin
                        + frame.x_axis * (p.pos.x * *radius_x)
                        + frame.y_axis * (p.pos.y * *radius_y);
                    p.pos = self.point(local)?;
                }
                Curve3D::NurbsCurve { curve: c }
            }
        })
    }
}

fn checked_move_curve(curve: &Curve3D, delta: Vec3) -> Result<Curve3D> {
    map_move_curve(curve, |p| {
        super::session_batch_body::checked_move_vec3(p, delta)
            .ok_or_else(|| refusal("translation exceeds binary64 precision"))
    })
}

pub(super) fn map_move_curve(curve: &Curve3D, mut shift: impl FnMut(Vec3) -> Result<Vec3>) -> Result<Curve3D> {
    Ok(match curve {
        Curve3D::Line { start, end } => Curve3D::Line {
            start: shift(*start)?,
            end: shift(*end)?,
        },
        Curve3D::Circle { frame, radius } => Curve3D::Circle {
            frame: Plane {
                origin: shift(frame.origin)?,
                ..*frame
            },
            radius: *radius,
        },
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => Curve3D::Arc {
            frame: Plane {
                origin: shift(frame.origin)?,
                ..*frame
            },
            radius: *radius,
            angles: *angles,
        },
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => Curve3D::Ellipse {
            frame: Plane {
                origin: shift(frame.origin)?,
                ..*frame
            },
            radius_x: *radius_x,
            radius_y: *radius_y,
        },
        Curve3D::NurbsCurve { curve } => {
            let mut moved = curve.clone();
            for cp in &mut moved.control_points {
                cp.pos = shift(cp.pos)?;
            }
            Curve3D::NurbsCurve { curve: moved }
        }
    })
}

pub(super) fn transform_batch_point(point: Vec3, op: &BatchTransformV2) -> Result<Vec3> {
    checked_point(point)?;
    let out = match op {
        BatchTransformV2::Move { world_displacement } => {
            match batch_affine(op).and_then(|a| a.point(point)) {
                Ok(p) => p,
                Err(_) => super::session_batch_body::checked_move_vec3(point, *world_displacement)
                    .ok_or_else(|| refusal("translation exceeds binary64 precision"))?,
            }
        }
        BatchTransformV2::AlignAlong {world_direction,world_reference,..}=>super::session_batch_body::align_direction::Direction::new(*world_direction,*world_reference)?.point(point)?,
        BatchTransformV2::Align {
            world_axis,
            world_coordinate,
            ..
        } => {
            let mut p = xyz(point);
            p[axis_index(*world_axis)] = *world_coordinate;
            vec(p)
        }
        BatchTransformV2::SetPt { axes, world_point } =>
            SetPtProjection::new(*axes, *world_point, Plane::xy())?.point(point),
        BatchTransformV2::SetPtInFrame { axes, world_point, frame } =>
            SetPtProjection::new(*axes, *world_point, *frame)?.point(point),
        _ => {
            if let Some(g) = GeneralAffine::from_scale_op(op)? {
                match batch_affine(op).and_then(|a| a.point(point)) {
                    Ok(p) => p,
                    Err(_) => g.point(point)?,
                }
            } else if let Some(g) = GeneralAffine::from_op(op)? {
                g.point(point)?
            } else {
                batch_affine(op)?.point(point)?
            }
        }
    };
    checked_point(out)?;
    Ok(out)
}

/// Transform authoritative native support; validated result retains source
/// parameterization. Caller stages all selected entities before committing.
pub(super) fn transform_batch_curve(curve: &Curve3D, op: &BatchTransformV2) -> Result<Curve3D> {
    checked_import_curve(curve)?;
    use BatchTransformV2::*;
    let out = match op {
        Move { world_displacement } => match batch_affine(op).and_then(|a| a.curve(curve)) {
            Ok(c) => c,
            Err(_) => checked_move_curve(curve, *world_displacement)?,
        },
        SetPt { axes, world_point } => SetPtProjection::new(*axes, *world_point, Plane::xy())?.curve(curve)?,
        SetPtInFrame { axes, world_point, frame } => SetPtProjection::new(*axes, *world_point, *frame)?.curve(curve)?,
        AlignAlong {world_direction,world_reference,anchor}=>super::session_batch_body::align_direction::Direction::new(*world_direction,*world_reference)?.curve(curve,*anchor)?,
        Align {
            world_axis,
            anchor,
            world_coordinate,
        } => {
            let i = axis_index(*world_axis);
            align_value(curve, i, *anchor)
                .and_then(|a| Affine::identity(unit(i, a), unit(i, *world_coordinate))?.curve(curve))
                .or_else(|_| {
                    super::session_batch_body::align_direction::align_cardinal_curve_checked(
                        curve, *world_axis, *anchor, *world_coordinate,
                    )
                })?
        }
        _ => {
            if let Some(g) = GeneralAffine::from_scale_op(op)? {
                match batch_affine(op).and_then(|a| a.curve(curve)) {
                    Ok(c) => c,
                    Err(_) => g.curve(curve)?,
                }
            } else if let Some(g) = GeneralAffine::from_op(op)? {
                g.curve(curve)?
            } else {
                batch_affine(op)?.curve(curve)?
            }
        }
    };
    checked_import_curve(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::ParameterRange;
    use crate::{ControlPoint, NurbsCurve};
    fn p(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }
    fn line() -> Curve3D {
        Curve3D::Line {
            start: p(1., 2., 3.),
            end: p(5., 4., 3.),
        }
    }
    fn arc() -> Curve3D {
        let mut frame = Plane::xy();
        frame.origin = p(2., 3., 4.);
        Curve3D::Arc {
            frame,
            radius: 2.,
            angles: ParameterRange {
                min: 0.25,
                max: 2.25,
            },
        }
    }
    fn nurbs() -> Curve3D {
        Curve3D::NurbsCurve {
            curve: NurbsCurve::new(
                2,
                vec![0., 0., 0., 1., 1., 1.],
                vec![
                    ControlPoint::new(p(0., 0., 1.), 1.),
                    ControlPoint::new(p(2., 4., 2.), 0.5),
                    ControlPoint::new(p(4., 0., 3.), 1.),
                ],
                false,
            )
            .unwrap(),
        }
    }

    #[test]
    fn batch_curve_exact_world_move_rotate_orient_and_inverse() {
        let c = line();
        let moved = transform_batch_curve(
            &c,
            &BatchTransformV2::Move {
                world_displacement: p(4., -2., 1.),
            },
        )
        .unwrap();
        assert_eq!(
            moved,
            Curve3D::Line {
                start: p(5., 0., 4.),
                end: p(9., 2., 4.)
            }
        );
        let rot = BatchTransformV2::Rotate {
            world_pivot: p(1., 2., 3.),
            world_axis: p(0., 0., -4.),
            quarter_turns: 1,
        };
        let r = transform_batch_curve(&c, &rot).unwrap();
        assert_eq!(
            r,
            Curve3D::Line {
                start: p(1., 2., 3.),
                end: p(3., -2., 3.)
            }
        );
        let back = BatchTransformV2::Rotate {
            world_pivot: p(1., 2., 3.),
            world_axis: p(0., 0., -4.),
            quarter_turns: -1,
        };
        assert_eq!(transform_batch_curve(&r, &back).unwrap(), c);
        let a = [p(1., 2., 3.), p(3., 2., 3.), p(2., 4., 3.)];
        let b = [p(10., 20., 30.), p(10., 24., 30.), p(10., 21., 36.)];
        let r = transform_batch_curve(
            &c,
            &BatchTransformV2::Orient3Pt {
                source: a,
                target: b,
            },
        )
        .unwrap();
        assert_eq!(
            r,
            Curve3D::Line {
                start: p(10., 20., 30.),
                end: p(10., 24., 32.)
            }
        );
        assert_eq!(
            transform_batch_curve(
                &r,
                &BatchTransformV2::Orient3Pt {
                    source: b,
                    target: a
                }
            )
            .unwrap(),
            c
        );
        let q = transform_batch_curve(
            &c,
            &BatchTransformV2::Orient2Pt {
                source: [p(1., 2., 3.), p(2., 2., 3.)],
                target: [p(0., 0., 0.), p(0., 3., 0.)],
                normal: Vec3::unit_z(),
            },
        )
        .unwrap();
        assert_eq!(
            q,
            Curve3D::Line {
                start: p(0., 0., 0.),
                end: p(-2., 4., 0.)
            }
        );
        assert!(transform_batch_curve(
            &c,
            &BatchTransformV2::Move {
                world_displacement: p(2_f64.powi(55), 0., 0.)
            }
        )
        .is_err());
        assert!(transform_batch_curve(
            &c,
            &BatchTransformV2::Rotate {
                world_pivot: Vec3::zero(),
                world_axis: p(1., 1., 0.),
                quarter_turns: 1
            }
        )
        .is_err());
    }

    #[test]
    fn batch_curve_mirror_arc_preserves_parameter_and_reverses_normal() {
        let c = arc();
        let m = BatchTransformV2::Mirror {
            world_axis: KernelTransformAxisV2::X,
            world_coordinate: 5.,
        };
        let r = transform_batch_curve(&c, &m).unwrap();
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = r
        else {
            panic!("analytic arc")
        };
        assert_eq!(frame.origin, p(8., 3., 4.));
        assert_eq!(frame.x_axis, -Vec3::unit_x());
        assert_eq!(frame.y_axis, Vec3::unit_y());
        assert_eq!(frame.normal, -Vec3::unit_z());
        assert_eq!(frame.x_axis.cross(frame.y_axis), frame.normal);
        assert_eq!(radius, 2.);
        assert_eq!(
            angles,
            ParameterRange {
                min: 0.25,
                max: 2.25
            }
        );
        let r = Curve3D::Arc {
            frame,
            radius,
            angles,
        };
        assert_eq!(transform_batch_curve(&r, &m).unwrap(), c);
        let s = transform_batch_curve(
            &c,
            &BatchTransformV2::Scale {
                world_pivot: Vec3::zero(),
                factors: p(2., 2., 3.),
            },
        )
        .unwrap();
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = s
        else {
            panic!("analytic arc")
        };
        assert_eq!(frame.origin, p(4., 6., 12.));
        assert_eq!(radius, 4.);
        assert_eq!(
            angles,
            ParameterRange {
                min: 0.25,
                max: 2.25
            }
        );
        let ellipse = transform_batch_curve(
            &c,
            &BatchTransformV2::Scale {
                world_pivot: Vec3::zero(),
                factors: p(2., 3., 1.),
            },
        )
        .unwrap();
        assert!(matches!(ellipse, Curve3D::NurbsCurve { .. }));
        let non_dyadic_circle = transform_batch_curve(
            &Curve3D::Circle {
                frame: Plane::xy(),
                radius: 2.,
            },
            &BatchTransformV2::Scale {
                world_pivot: Vec3::zero(),
                factors: p(1.79, 1., 1.),
            },
        )
        .unwrap();
        assert!(matches!(non_dyadic_circle, Curve3D::NurbsCurve { .. }));
        let ellipse_op = BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: p(1.79, 1., 1.),
        };
        let scaled_ellipse = GeneralAffine::from_scale_op(&ellipse_op)
            .unwrap()
            .unwrap()
            .curve(&Curve3D::Ellipse {
                frame: Plane::xy(),
                radius_x: 3.,
                radius_y: 2.,
            })
            .unwrap();
        assert!(matches!(scaled_ellipse, Curve3D::NurbsCurve { .. }));
    }

    #[test]
    fn batch_curve_nurbs_weights_knots_and_exact_setpt() {
        let c = nurbs();
        let Curve3D::NurbsCurve { curve: old } = &c else {
            unreachable!()
        };
        let r = transform_batch_curve(
            &c,
            &BatchTransformV2::Scale {
                world_pivot: p(1., 0., 0.),
                factors: p(2., 0.5, 3.),
            },
        )
        .unwrap();
        let Curve3D::NurbsCurve { curve: new } = r else {
            panic!("exact NURBS")
        };
        assert_eq!(new.degree, old.degree);
        assert_eq!(new.knots, old.knots);
        assert_eq!(new.closed, old.closed);
        assert_eq!(
            new.control_points
                .iter()
                .map(|q| q.weight)
                .collect::<Vec<_>>(),
            vec![1., 0.5, 1.]
        );
        assert_eq!(
            new.control_points.iter().map(|q| q.pos).collect::<Vec<_>>(),
            vec![p(-1., 0., 3.), p(3., 2., 6.), p(7., 0., 9.)]
        );
        let r = transform_batch_curve(
            &c,
            &BatchTransformV2::SetPt {
                axes: [false, false, true],
                world_point: p(5., 6., 7.),
            },
        )
        .unwrap();
        let Curve3D::NurbsCurve { curve: new } = r else {
            panic!("exact NURBS")
        };
        assert_eq!(new.knots, old.knots);
        assert_eq!(
            new.control_points.iter().map(|q| q.pos).collect::<Vec<_>>(),
            vec![p(0., 0., 7.), p(2., 4., 7.), p(4., 0., 7.)]
        );
        assert!(transform_batch_curve(
            &c,
            &BatchTransformV2::SetPt {
                axes: [true, true, true],
                world_point: p(1., 1., 1.)
            }
        )
        .is_err());
        let a = arc();
        let r = transform_batch_curve(
            &a,
            &BatchTransformV2::SetPt {
                axes: [false, false, true],
                world_point: p(0., 0., 8.),
            },
        )
        .unwrap();
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = r
        else {
            panic!("analytic arc")
        };
        assert_eq!(frame.origin, p(2., 3., 8.));
        assert_eq!(radius, 2.);
        assert_eq!(
            angles,
            ParameterRange {
                min: 0.25,
                max: 2.25
            }
        );
        let Curve3D::NurbsCurve { curve: flattened } = transform_batch_curve(
            &a,
            &BatchTransformV2::SetPt { axes: [true, false, false], world_point: Vec3::zero() },
        ).unwrap() else { panic!("exact projected arc") };
        assert!(flattened.control_points.iter().all(|p| p.pos.x == 0.));
        assert!(flattened.control_points.iter().any(|p| p.weight < 1.));
    }

    #[test]
    fn batch_curve_align_exact_bound_and_reference_scale() {
        let c = line();
        let a = transform_batch_curve(
            &c,
            &BatchTransformV2::Align {
                world_axis: KernelTransformAxisV2::X,
                anchor: BatchAlignAnchorV2::Center,
                world_coordinate: 10.,
            },
        )
        .unwrap();
        assert_eq!(
            a,
            Curve3D::Line {
                start: p(8., 2., 3.),
                end: p(12., 4., 3.)
            }
        );
        let c = Curve3D::Circle {
            frame: Plane::xy(),
            radius: 2.,
        };
        let a = transform_batch_curve(
            &c,
            &BatchTransformV2::Align {
                world_axis: KernelTransformAxisV2::Y,
                anchor: BatchAlignAnchorV2::Max,
                world_coordinate: 10.,
            },
        )
        .unwrap();
        let Curve3D::Circle { frame, radius } = a else {
            panic!("circle")
        };
        assert_eq!(frame.origin, p(0., 8., 0.));
        assert_eq!(radius, 2.);
        let aligned_arc = transform_batch_curve(
            &arc(),
            &BatchTransformV2::Align {
                world_axis: KernelTransformAxisV2::X,
                anchor: BatchAlignAnchorV2::Min,
                world_coordinate: 0.,
            },
        )
        .unwrap();
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = aligned_arc
        else {
            panic!("analytic arc")
        };
        assert_eq!(radius, 2.);
        assert_eq!(
            angles,
            ParameterRange {
                min: 0.25,
                max: 2.25
            }
        );
        assert_eq!(frame.origin.y, 3.);
        assert_eq!(frame.origin.z, 4.);
        assert!((frame.origin.x + 2. * 2.25_f64.cos()).abs() <= 1e-9);
        let scaled = transform_batch_curve(
            &line(),
            &BatchTransformV2::ScaleReference {
                world_pivot: Vec3::zero(),
                axes: [true, false, false],
                reference_length: 2.,
                target_length: 4.,
            },
        )
        .unwrap();
        assert_eq!(
            scaled,
            Curve3D::Line {
                start: p(2., 2., 3.),
                end: p(10., 4., 3.)
            }
        );
        let third = transform_batch_curve(
            &line(),
            &BatchTransformV2::ScaleReference {
                world_pivot: Vec3::zero(),
                axes: [true, false, false],
                reference_length: 3.,
                target_length: 1.,
            },
        )
        .unwrap();
        let Curve3D::Line { start, end } = third else {
            panic!("line")
        };
        assert!((start.x - 1. / 3.).abs() < 1e-12);
        assert!((end.x - 5. / 3.).abs() < 1e-12);
        assert!(transform_batch_curve(
            &line(),
            &BatchTransformV2::ScaleReference {
                world_pivot: Vec3::zero(),
                axes: [true, false, false],
                reference_length: 3.,
                target_length: 0.,
            }
        )
        .is_err());
        assert!(transform_batch_curve(
            &line(),
            &BatchTransformV2::ScaleReference {
                world_pivot: Vec3::zero(),
                axes: [true, false, false],
                reference_length: 3.,
                target_length: f64::NAN,
            }
        )
        .is_err());
    }

    #[test]
    fn batch_move_allows_fractional_rounding_for_curves_and_points() {
        let delta = p(0.6, 0.3, -0.1);
        let op = BatchTransformV2::Move {
            world_displacement: delta,
        };
        let moved_line = transform_batch_curve(
            &Curve3D::Line {
                start: p(0.15, 0.2, 0.0),
                end: p(1.15, 0.2, 0.0),
            },
            &op,
        )
        .unwrap();
        let Curve3D::Line { start, end } = moved_line else {
            panic!("line")
        };
        assert_eq!(start, p(0.15_f64 + 0.6_f64, 0.2_f64 + 0.3_f64, -0.1));
        assert_eq!(end, p(1.15_f64 + 0.6_f64, 0.2_f64 + 0.3_f64, -0.1));

        let moved_arc = transform_batch_curve(
            &Curve3D::Arc {
                frame: Plane {
                    origin: p(0.15, 0.2, 0.0),
                    ..Plane::xy()
                },
                radius: 2.,
                angles: ParameterRange { min: 0., max: 1.5 },
            },
            &op,
        )
        .unwrap();
        let Curve3D::Arc { frame, .. } = moved_arc else {
            panic!("arc")
        };
        assert_eq!(frame.origin, p(0.15_f64 + 0.6_f64, 0.2_f64 + 0.3_f64, -0.1));

        let moved_pt = transform_batch_point(p(0.15, 0.2, 0.0), &op).unwrap();
        assert_eq!(moved_pt, p(0.15_f64 + 0.6_f64, 0.2_f64 + 0.3_f64, -0.1));

        assert!(transform_batch_point(
            p(1., 0., 0.),
            &BatchTransformV2::Move {
                world_displacement: p(2_f64.powi(55), 0., 0.),
            },
        )
        .is_err());
        assert!(transform_batch_point(
            p(1., 0., 0.),
            &BatchTransformV2::Move {
                world_displacement: p(2_f64.powi(-54), 0., 0.),
            },
        )
        .is_err());
    }
}

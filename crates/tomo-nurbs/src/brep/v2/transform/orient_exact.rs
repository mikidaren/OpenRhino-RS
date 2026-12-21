//! Strict exact cardinal point-reference transforms; no implicit normalization.
use super::*;
fn sub(a: Vec3, b: Vec3, op: &'static str) -> EditResult<Vec3> {
    exact_vector_sum(a, -b).ok_or_else(|| precision(op))
}
fn cardinal(v: Vec3, op: &'static str) -> EditResult<(Vec3, f64)> {
    let (axis, sign) =
        axis_of(v).ok_or_else(|| unsupported(op, "nonzero cardinal reference required"))?;
    let k = axis.index();
    let mut a = [0.; 3];
    a[k] = sign as f64;
    Ok((vec(a), xyz(v)[k].abs()))
}
fn is_axis(v: Vec3) -> bool {
    cardinal(v, "orient").is_ok_and(|(_, l)| l == 1.)
}
fn cardinal_frame(points: [Vec3; 3], op: &'static str) -> EditResult<(Plane, f64)> {
    let [p, q, r] = points;
    let (x, len) = cardinal(sub(q, p, op)?, op)?;
    let t = sub(r, p, op)?;
    let y0 = sub(t, x * t.dot(x), op)?;
    let (y, _) = cardinal(y0, op)?;
    let n = x.cross(y);
    if !is_axis(n) {
        return Err(unsupported(op, "collinear or noncardinal reference frame"));
    }
    Ok((
        Plane {
            origin: p,
            x_axis: x,
            y_axis: y,
            normal: n,
        },
        len,
    ))
}
fn map(v: Vec3, a: Plane, b: Plane) -> Vec3 {
    b.x_axis * v.dot(a.x_axis) + b.y_axis * v.dot(a.y_axis) + b.normal * v.dot(a.normal)
}
fn rigid_orient(
    body: &BrepBodyV2,
    a: Plane,
    b: Plane,
    tol: f64,
    op: &'static str,
) -> EditResult<TransformResult> {
    super::super::validate::validate(body, tol)?;
    let f = body.placement.frame();
    let origin = exact_vector_sum(b.origin, map(sub(f.origin, a.origin, op)?, a, b))
        .ok_or_else(|| precision(op))?;
    let mut out = body.clone();
    out.placement = RigidPlacement::try_from(Plane {
        origin,
        x_axis: map(f.x_axis, a, b),
        y_axis: map(f.y_axis, a, b),
        normal: map(f.normal, a, b),
    })?;
    check_result(&out, tol, op)?;
    Ok(outcome(body, out))
}
/// Exact rigid Orient3Pt. Third point defines plane orientation only, not scaling.
pub fn orient_3pt_cardinal(
    body: &BrepBodyV2,
    source: [Vec3; 3],
    target: [Vec3; 3],
    tol: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "orient3pt";
    let (a, _) = cardinal_frame(source, OP)?;
    let (b, _) = cardinal_frame(target, OP)?;
    rigid_orient(body, a, b, tol, OP)
}
/// Exact rigid two-point Orient in an explicit cardinal construction plane normal.
pub fn orient_2pt_cardinal(
    body: &BrepBodyV2,
    source: [Vec3; 2],
    target: [Vec3; 2],
    normal: Vec3,
    tol: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "orient";
    if !is_axis(normal) {
        return Err(unsupported(
            OP,
            "explicit unit cardinal construction normal required",
        ));
    }
    let frame = |p: [Vec3; 2]| -> EditResult<Plane> {
        let (x, _) = cardinal(sub(p[1], p[0], OP)?, OP)?;
        if normal.dot(x) != 0. {
            return Err(unsupported(
                OP,
                "reference axis must lie in construction plane",
            ));
        }
        Ok(Plane {
            origin: p[0],
            x_axis: x,
            y_axis: normal.cross(x),
            normal,
        })
    };
    rigid_orient(body, frame(source)?, frame(target)?, tol, OP)
}
/// Exact positive ratio; no rounded target dimensions, flattening or negative reflection.
pub fn reference_scale_factor(reference_length: f64, target_length: f64) -> EditResult<f64> {
    const OP: &str = "scale_reference";
    if !reference_length.is_finite()
        || !target_length.is_finite()
        || reference_length <= 0.
        || target_length <= 0.
    {
        return Err(invalid(
            "reference_length",
            "finite positive reference and target lengths required",
        ));
    }
    let f = target_length / reference_length;
    if f <= 0. || exact_mul(reference_length, f) != Some(target_length) {
        return Err(precision(OP));
    }
    Ok(f)
}
/// Local cardinal axis with explicit reference lengths.
pub fn scale_1d_reference(
    body: &BrepBodyV2,
    pivot: Vec3,
    axis: TransformAxis,
    reference: f64,
    target: f64,
    tol: f64,
) -> EditResult<TransformResult> {
    scale_1d(
        body,
        pivot,
        axis,
        reference_scale_factor(reference, target)?,
        tol,
    )
}
/// Uniform scaling in two distinct local cardinal construction-plane axes.
pub fn scale_2d_reference(
    body: &BrepBodyV2,
    pivot: Vec3,
    axes: [TransformAxis; 2],
    reference: f64,
    target: f64,
    tol: f64,
) -> EditResult<TransformResult> {
    let f = reference_scale_factor(reference, target)?;
    scale_2d(body, pivot, axes, [f, f], tol)
}
/// Explicit body-local three-point mirror plane, cardinal only.
pub fn mirror_3pt_cardinal(
    body: &BrepBodyV2,
    plane: [Vec3; 3],
    tol: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "mirror";
    let (f, _) = cardinal_frame(plane, OP)?;
    let (axis, _) = axis_of(f.normal).ok_or_else(|| unsupported(OP, "noncardinal mirror plane"))?;
    mirror_body(body, axis, xyz(f.origin)[axis.index()], tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        measure::volume_centroid, migrate::decode_v2_json, primitives::create_box,
    };
    const T: f64 = 1e-9;
    fn body() -> BrepBodyV2 {
        create_box(
            BodyId("orient".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.,
            3.,
            4.,
        )
        .unwrap()
    }
    fn check(b: &BrepBodyV2, r: &TransformResult, volume: f64) {
        assert_eq!(topology(b), topology(&r.body));
        assert!(r.evolution.preserved.iter().all(|p| p.from == p.to));
        assert_eq!(r.evolution.preserved.len(), topology(b).len());
        assert_eq!(
            decode_v2_json(&serde_json::to_string(&r.body).unwrap()).unwrap(),
            r.body
        );
        assert!((volume_centroid(&r.body, T).unwrap().volume - volume).abs() < T);
    }
    #[test]
    fn orient_cardinal_point_refs_roundtrip() {
        let b = body();
        let a = [
            Vec3::new(1., 2., 3.),
            Vec3::new(3., 2., 3.),
            Vec3::new(2., 4., 3.),
        ];
        let c = [
            Vec3::new(10., 20., 30.),
            Vec3::new(10., 24., 30.),
            Vec3::new(10., 21., 36.),
        ];
        let r = orient_3pt_cardinal(&b, a, c, T).unwrap();
        check(&b, &r, 24.);
        assert_eq!(r.body.placement.frame().origin, Vec3::new(7., 19., 28.));
        assert_eq!(r.body.placement.frame().x_axis, Vec3::unit_y());
        assert_eq!(r.body.placement.frame().y_axis, Vec3::unit_z());
        assert_eq!(r.body.placement.frame().normal, Vec3::unit_x());
        assert_eq!(r.body.placement.world_point(a[0]).unwrap(), c[0]);
        assert_eq!(orient_3pt_cardinal(&r.body, c, a, T).unwrap().body, b);
        assert!(orient_3pt_cardinal(&b, a, [c[0], c[1], c[1]], T).is_err());
        let r2 = orient_2pt_cardinal(
            &b,
            [Vec3::zero(), Vec3::unit_x()],
            [Vec3::new(8., 9., 0.), Vec3::new(8., 13., 0.)],
            Vec3::unit_z(),
            T,
        )
        .unwrap();
        check(&b, &r2, 24.);
        assert_eq!(r2.body.placement.frame().origin, Vec3::new(8., 9., 0.));
    }
    #[test]
    fn reference_scale_and_mirror_volume() {
        let b = body();
        let p = Vec3::new(1., 0., 0.);
        let r = scale_1d_reference(&b, p, TransformAxis::X, 2., 4., T).unwrap();
        check(&b, &r, 48.);
        let r = scale_2d_reference(&b, p, [TransformAxis::X, TransformAxis::Y], 2., 4., T).unwrap();
        check(&b, &r, 96.);
        assert!(reference_scale_factor(3., 1.).is_err());
        assert!(reference_scale_factor(1., 0.).is_err());
        assert!(
            scale_2d_reference(&b, p, [TransformAxis::X, TransformAxis::X], 1., 2., T).is_err()
        );
        let pp = [
            Vec3::new(1., 0., 0.),
            Vec3::new(1., 1., 0.),
            Vec3::new(1., 0., 1.),
        ];
        let r = mirror_3pt_cardinal(&b, pp, T).unwrap();
        check(&b, &r, 24.);
        for v in &b.vertices {
            let q = r
                .body
                .vertices
                .iter()
                .find(|q| q.id == v.id)
                .unwrap()
                .position;
            assert_eq!(q, Vec3::new(2. - v.position.x, v.position.y, v.position.z));
        }
    }
}

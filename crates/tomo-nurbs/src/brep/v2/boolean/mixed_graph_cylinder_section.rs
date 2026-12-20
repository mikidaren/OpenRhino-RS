//! Exact algebraic full circle lifts on genuine bilinear graph supports.
//! This is a source-owned SSI receipt, NOT a Boolean, closed shell, or
//! cylinder angular pcurve. The rational quarter master uses t=tan(theta/2)
//! in each cardinal quarter; the cylinder's native angular chart cannot
//! generally encode that parameter as an exact finite rational PCurve2D.
use super::*;
use crate::brep::v2::{
    boolean::classify::CertifiedSolid, validate::validate, BrepBodyV2, FaceId, Orientation,
    ShellKind, TopologyId, TopologyRef,
};

#[derive(Debug, Clone, PartialEq)]
pub struct LiftedCircleQuarter {
    /// The full exact spatial degree-four rational master in graph-local SI.
    pub master: Curve3D,
    /// The exact rational degree-two chart curve on the owned affine-XY roof.
    pub graph_pcurve: PCurve2D,
    /// Increasing cardinal quarter 0..3 on the +Z cylinder. This is a
    /// support membership label, never an angular-parameter pcurve.
    pub cardinal_quarter: u8,
}
#[derive(Debug, Clone, PartialEq)]
pub struct LiftedGraphCylinderSection {
    pub graph_owner: TopologyRef,
    pub cylinder_owner: TopologyRef,
    pub placement: RigidPlacement,
    /// Actual closed directed section loop, in graph-local placement.
    pub quarters: [LiftedCircleQuarter; 4],
}

const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
type Q2 = [Dy; 3];
type Q4 = [Dy; 5];
const W: Q2 = [Dy(1, 0), Dy(1, 0), Dy(1, 1)];
fn number(x: i128) -> Dy {
    Dy::new(x, 0)
}

fn add2(a: Q2, b: Q2) -> Result<Q2> {
    Ok([a[0].add(b[0])?, a[1].add(b[1])?, a[2].add(b[2])?])
}
fn sub2(a: Q2, b: Q2) -> Result<Q2> {
    Ok([a[0].sub(b[0])?, a[1].sub(b[1])?, a[2].sub(b[2])?])
}
fn scale2(a: Q2, k: Dy) -> Result<Q2> {
    Ok([a[0].mul(k)?, a[1].mul(k)?, a[2].mul(k)?])
}
fn div2(a: Q2, k: Dy) -> Result<Q2> {
    Ok([a[0].div(k)?, a[1].div(k)?, a[2].div(k)?])
}
fn add4(a: Q4, b: Q4) -> Result<Q4> {
    let mut r = [Dy::ZERO; 5];
    for i in 0..5 {
        r[i] = a[i].add(b[i])?;
    }
    Ok(r)
}
fn scale4(a: Q4, k: Dy) -> Result<Q4> {
    let mut r = [Dy::ZERO; 5];
    for i in 0..5 {
        r[i] = a[i].mul(k)?;
    }
    Ok(r)
}
/// Product of native quadratic Bernstein polynomials, represented in
/// degree four with the same global positive factor 12. This clears the
/// integer Bernstein product denominators (1,4,6,4,1) without rounding.
fn product(a: Q2, b: Q2) -> Result<Q4> {
    let c = [1, 2, 1];
    let d = [1, 4, 6, 4, 1];
    let mut r = [Dy::ZERO; 5];
    for i in 0..3 {
        for j in 0..3 {
            let k = i + j;
            let x = a[i].mul(b[j])?.mul(number(c[i] * c[j] * (12 / d[k])))?;
            r[k] = r[k].add(x)?;
        }
    }
    Ok(r)
}
fn signed_cardinal(v: Vec3) -> bool {
    let a = xyz(v);
    a.iter().filter(|&&x| x == 0.).count() == 2 && a.iter().any(|x| x.abs() == 1.)
}
fn common_translation(graph: &BrepBodyV2, cutter: &BrepBodyV2) -> Result<[Dy; 3]> {
    let a = graph.placement.frame();
    let b = cutter.placement.frame();
    if [a.x_axis, a.y_axis, a.normal] != [b.x_axis, b.y_axis, b.normal]
        || ![a.x_axis, a.y_axis, a.normal]
            .into_iter()
            .all(signed_cardinal)
        || a.x_axis.cross(a.y_axis) != a.normal
    {
        return Err(unsupported(
            "circle lift requires a shared exact cardinal orientation",
        ));
    }
    let aa = dyvec(a.origin)?;
    let bb = dyvec(b.origin)?;
    let delta = [bb[0].sub(aa[0])?, bb[1].sub(aa[1])?, bb[2].sub(aa[2])?];
    Ok([
        dot(delta, dyvec(a.x_axis)?)?,
        dot(delta, dyvec(a.y_axis)?)?,
        dot(delta, dyvec(a.normal)?)?,
    ])
}

#[derive(Clone, Copy)]
struct Chart {
    origin: [Dy; 2],
    width: [Dy; 2],
    uv: [ParameterRange; 2],
    heights: [Dy; 4],
}
impl Chart {
    fn uv_normalized(self, x: Q2, y: Q2) -> Result<[Q2; 2]> {
        Ok([
            div2(sub2(x, scale2(W, self.origin[0])?)?, self.width[0])?,
            div2(sub2(y, scale2(W, self.origin[1])?)?, self.width[1])?,
        ])
    }
    fn uv_authored(self, u: Q2, axis: usize) -> Result<Q2> {
        let lo = Dy::read(self.uv[axis].min)?;
        let hi = Dy::read(self.uv[axis].max)?;
        add2(scale2(W, lo)?, scale2(u, hi.sub(lo)?)?)
    }
}
fn polar_axis(a: i128, b: i128) -> Q2 {
    [number(a), number(a + b), number(2 * b)]
}
fn quarter(chart: Chart, center: [Dy; 2], r: Dy, q: usize) -> Result<LiftedCircleQuarter> {
    // On each cardinal quarter: X=A*(1−t²)+B*(2t), W=1+t².
    // X²+Y²=W² identically by polynomial expansion. W>0 on [0,1].
    let axes = [[1, 0], [0, 1], [-1, 0], [0, -1]];
    let a = axes[q];
    let b = axes[(q + 1) % 4];
    let x = add2(scale2(W, center[0])?, scale2(polar_axis(a[0], b[0]), r)?)?;
    let y = add2(scale2(W, center[1])?, scale2(polar_axis(a[1], b[1]), r)?)?;
    let dx = sub2(x, scale2(W, center[0])?)?;
    let dy = sub2(y, scale2(W, center[1])?)?;
    if add4(product(dx, dx)?, product(dy, dy)?)? != scale4(product(W, W)?, r.mul(r)?)? {
        return Err(precision());
    }
    let [u, v] = chart.uv_normalized(x, y)?;
    for i in 0..3 {
        if u[i].sign() != 1
            || v[i].sign() != 1
            || W[i].sub(u[i])?.sign() != 1
            || W[i].sub(v[i])?.sign() != 1
        {
            return Err(unsupported(
                "complete rational circle chart hull does not lie strictly inside graph support",
            ));
        }
    }
    let (nu, nv) = (sub2(W, u)?, sub2(W, v)?);
    let [z00, z01, z10, z11] = chart.heights;
    let z = add4(
        add4(
            scale4(product(nu, nv)?, z00)?,
            scale4(product(nu, v)?, z01)?,
        )?,
        add4(scale4(product(u, nv)?, z10)?, scale4(product(u, v)?, z11)?)?,
    )?;
    let h = [product(x, W)?, product(y, W)?, z, product(W, W)?];
    let mut poles = Vec::new();
    for i in 0..5 {
        let w = h[3][i];
        if w.sign() != 1 {
            return Err(precision());
        }
        let p = Vec3::new(
            h[0][i].div(w)?.binary64()?,
            h[1][i].div(w)?.binary64()?,
            h[2][i].div(w)?.binary64()?,
        );
        let weight = w.binary64()?;
        // Every returned Euclidean point and weight exactly recreates the
        // proved homogeneous coefficient. Nonbinary quotients fail closed.
        let actual = dyvec(p)?;
        for k in 0..3 {
            if actual[k].mul(Dy::read(weight)?)? != h[k][i] {
                return Err(precision());
            }
        }
        poles.push(ControlPoint::new(p, weight));
    }
    let master = NurbsCurve::new(4, bezier_knots(4, UNIT), poles, false)?;
    let (u, v) = (chart.uv_authored(u, 0)?, chart.uv_authored(v, 1)?);
    let mut uv = Vec::new();
    for i in 0..3 {
        uv.push(WeightedUv {
            position: [u[i].div(W[i])?.binary64()?, v[i].div(W[i])?.binary64()?],
            weight: W[i].binary64()?,
        });
    }
    Ok(LiftedCircleQuarter {
        master: Curve3D::NurbsCurve { curve: master },
        graph_pcurve: PCurve2D::NurbsCurve {
            degree: 2,
            knots: bezier_knots(2, UNIT),
            control_points: uv,
            domain: UNIT,
        },
        cardinal_quarter: q as u8,
    })
}

/// Produce the true complete lifted circular intersection of one owned
/// closed bilinear heightgraph roof and one strictly through-going finite
/// analytic cylinder. The footprint is wholly and strictly inside the
/// rectangle, vertical bounds straddle floor and every roof control height,
/// and all Euclidean master controls/weights must be exact binary64.
/// Thus each vertical cylinder generator meets the graph exactly once,
/// with no tangency or extra branch; the four rational quarter masters
/// compose the actual full 3D SSI curve. No topology or angular cylinder
/// pcurve is created; the latter is transcendental in this master parameter.
pub fn intersect_bilinear_heightgraph_vertical_cylinder(
    graph: &BrepBodyV2,
    roof: &FaceId,
    cylinder: &BrepBodyV2,
    tolerance: f64,
) -> Result<LiftedGraphCylinderSection> {
    if graph.id == cylinder.id {
        return Err(unsupported(
            "circle lift operands require distinct owner IDs",
        ));
    }
    validate(graph, tolerance)?;
    CertifiedSolid::from_body(cylinder, tolerance)?;
    if !matches!(graph.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        || graph.faces.len() != 6
        || graph
            .faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count()
            != 1
    {
        return Err(unsupported(
            "circle lift requires a certified closed bilinear graph shell",
        ));
    }
    let face = graph
        .faces
        .iter()
        .find(|f| &f.id == roof)
        .ok_or_else(|| unsupported("missing graph face owner"))?;
    let Surface3D::NurbsSurface { surface: s } = &face.surface else {
        return Err(unsupported("expected graph owner surface"));
    };
    let [p, q] = [s.degree_u, s.degree_v];
    if !(1..=2).contains(&p)
        || !(1..=2).contains(&q)
        || s.num_u != p + 1
        || s.num_v != q + 1
        || s.control_points.len() != (p + 1) * (q + 1)
        || s.control_points.iter().any(|p| p.weight != 1.)
        || !face.inner_loops.is_empty()
        || face.orientation != Orientation::Forward
    {
        return Err(unsupported("circle lift requires a genuine unit-weight bilinear graph, or exact bounded degree elevation"));
    }
    let uv = [clamped_knots(p, &s.knots_u)?, clamped_knots(q, &s.knots_v)?];
    if uv != [face.domain.u, face.domain.v] {
        return Err(unsupported("graph face does not own full natural chart"));
    }
    let points = s
        .control_points
        .iter()
        .map(|p| dyvec(p.pos))
        .collect::<Result<Vec<_>>>()?;
    let [a, b, c, d] = [
        points[0],
        points[q],
        points[p * (q + 1)],
        points[(p + 1) * (q + 1) - 1],
    ];
    // Exact bilinear degree elevation identity on all actual homogeneous
    // unit controls. Preserve the source graph, with no validator relaxation.
    let scale = number((p * q) as i128);
    for i in 0..=p {
        for j in 0..=q {
            let weights =
                [(p - i) * (q - j), (p - i) * j, i * (q - j), i * j].map(|w| number(w as i128));
            let actual = points[i * (q + 1) + j];
            for k in 0..3 {
                let expected = a[k]
                    .mul(weights[0])?
                    .add(b[k].mul(weights[1])?)?
                    .add(c[k].mul(weights[2])?)?
                    .add(d[k].mul(weights[3])?)?;
                if actual[k].mul(scale)? != expected {
                    return Err(unsupported(
                        "source graph controls are not exact bilinear degree elevation",
                    ));
                }
            }
        }
    }
    if a[0] != b[0] || a[1] != c[1] || d[0] != c[0] || d[1] != b[1] {
        return Err(unsupported(
            "circle lift requires an exact axis-aligned affine XY grid",
        ));
    }
    let width = [c[0].sub(a[0])?, b[1].sub(a[1])?];
    if width.iter().any(|x| x.sign() != 1) {
        return Err(unsupported("circle lift needs positive graph chart widths"));
    }
    if d[2].sub(c[2])?.sub(b[2])?.add(a[2])? == Dy::ZERO {
        return Err(unsupported(
            "planar graph is not a genuine bilinear freeform crossing",
        ));
    }
    let floors = graph
        .faces
        .iter()
        .filter_map(|f| match f.surface {
            Surface3D::Plane { frame }
                if frame.normal == -Vec3::unit_z() && f.orientation == Orientation::Forward =>
            {
                Some(frame.origin.z)
            }
            Surface3D::Plane { frame }
                if frame.normal == Vec3::unit_z() && f.orientation == Orientation::Reversed =>
            {
                Some(frame.origin.z)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let [floor] = floors.as_slice() else {
        return Err(unsupported("missing unique graph floor support"));
    };
    let floor = Dy::read(*floor)?;
    let wall = cylinder
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .ok_or_else(|| unsupported("expected one actual cylinder wall"))?;
    let Surface3D::Cylinder { frame, radius } = wall.surface else {
        unreachable!()
    };
    if frame.x_axis != Vec3::unit_x()
        || frame.y_axis != Vec3::unit_y()
        || frame.normal != Vec3::unit_z()
    {
        return Err(unsupported(
            "circle lift requires the actual vertical native cylinder chart",
        ));
    }
    let d0 = common_translation(graph, cylinder)?;
    let local = dyvec(frame.origin)?;
    let center = [local[0].add(d0[0])?, local[1].add(d0[1])?];
    let z0 = local[2].add(d0[2])?;
    let lower = z0.add(Dy::read(wall.domain.v.min)?)?;
    let upper = z0.add(Dy::read(wall.domain.v.max)?)?;
    let r = Dy::read(radius)?;
    let heights = [a[2], b[2], c[2], d[2]];
    let t = Dy::read(tolerance)?;
    if r.sign() != 1 || lower.sub(floor)?.add(t)?.sign() >= 0 {
        return Err(unsupported(
            "finite cylinder does not strictly cross the graph floor",
        ));
    }
    for z in heights {
        if upper.sub(z)?.sub(t)?.sign() != 1 {
            return Err(unsupported(
                "finite cylinder does not strictly cross the whole roof control hull",
            ));
        }
    }
    for i in 0..2 {
        if center[i].sub(r)?.sub(a[i])?.sub(t)?.sign() != 1
            || a[i].add(width[i])?.sub(center[i].add(r)?)?.sub(t)?.sign() != 1
        {
            return Err(unsupported(
                "cylinder footprint is not strictly inside the graph rectangle",
            ));
        }
    }
    let chart = Chart {
        origin: [a[0], a[1]],
        width,
        uv,
        heights,
    };
    let quarters = [
        quarter(chart, center, r, 0)?,
        quarter(chart, center, r, 1)?,
        quarter(chart, center, r, 2)?,
        quarter(chart, center, r, 3)?,
    ];
    for q in 0..4 {
        let Curve3D::NurbsCurve { curve: a } = &quarters[q].master else {
            unreachable!()
        };
        let Curve3D::NurbsCurve { curve: b } = &quarters[(q + 1) % 4].master else {
            unreachable!()
        };
        if a.end_point() != b.start_point() {
            return Err(precision());
        }
    }
    Ok(LiftedGraphCylinderSection {
        graph_owner: TopologyRef {
            body: graph.id.clone(),
            entity: TopologyId::Face(face.id.clone()),
        },
        cylinder_owner: TopologyRef {
            body: cylinder.id.clone(),
            entity: TopologyId::Face(wall.id.clone()),
        },
        placement: graph.placement,
        quarters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        primitives::create_cylinder, sweep_extrude::create_heightfield_solid, BodyId,
    };
    const T: f64 = 1e-9;
    fn roof(id: &str, planar: bool) -> (BrepBodyV2, FaceId) {
        let mut cp = Vec::new();
        for i in 0..3 {
            for j in 0..3 {
                let u = i as f64 * 0.5;
                let v = j as f64 * 0.5;
                cp.push(ControlPoint::new(
                    Vec3::new(8. * u, 4. * v, 3. + if !planar { u * v } else { 0. }),
                    1.,
                ));
            }
        }
        let surface = NurbsSurface::new(
            2,
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![0., 0., 0., 1., 1., 1.],
            3,
            3,
            cp,
        )
        .unwrap();
        let body =
            create_heightfield_solid(BodyId(id.into()), Plane::xy(), 8., 4., &surface, T).unwrap();
        let f = body
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .unwrap()
            .id
            .clone();
        (body, f)
    }
    fn cylinder(cx: f64, height: f64) -> BrepBodyV2 {
        create_cylinder(
            BodyId("finite cylinder".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(cx, 2., -1.),
                ..Plane::xy()
            })
            .unwrap(),
            1.,
            height,
        )
        .unwrap()
    }
    #[test]
    fn actual_bilinear_roof_and_finite_cylinder_lift_the_full_source_owned_seam() {
        let (b, face) = roof("genuine saddle", false);
        let c = cylinder(4., 6.);
        let result = intersect_bilinear_heightgraph_vertical_cylinder(&b, &face, &c, T).unwrap();
        assert_eq!(
            result.graph_owner,
            TopologyRef {
                body: b.id.clone(),
                entity: TopologyId::Face(face)
            }
        );
        let wall = c
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
            .unwrap();
        assert_eq!(
            result.cylinder_owner,
            TopologyRef {
                body: c.id,
                entity: TopologyId::Face(wall.id.clone())
            }
        );
        assert_eq!(result.placement, b.placement);
        let Curve3D::NurbsCurve { curve: first } = &result.quarters[0].master else {
            panic!()
        };
        assert_eq!(first.degree, 4);
        assert_eq!(
            first
                .control_points
                .iter()
                .map(|p| p.weight)
                .collect::<Vec<_>>(),
            [12., 12., 16., 24., 48.]
        );
        assert_eq!(
            first
                .control_points
                .iter()
                .map(|p| p.pos.z)
                .collect::<Vec<_>>(),
            [53. / 16., 217. / 64., 437. / 128., 219. / 64., 27. / 8.]
        );
        let graph = b
            .faces
            .iter()
            .find_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface } => Some(surface),
                _ => None,
            })
            .unwrap();
        for (q, arc) in result.quarters.iter().enumerate() {
            assert_eq!(arc.cardinal_quarter, q as u8);
            let Curve3D::NurbsCurve { curve } = &arc.master else {
                panic!()
            };
            let PCurve2D::NurbsCurve {
                degree,
                knots,
                control_points,
                domain,
            } = &arc.graph_pcurve
            else {
                panic!()
            };
            assert_eq!((*degree, *domain), (2, UNIT));
            let uv = NurbsCurve::new(
                *degree,
                knots.clone(),
                control_points
                    .iter()
                    .map(|p| {
                        ControlPoint::new(Vec3::new(p.position[0], p.position[1], 0.), p.weight)
                    })
                    .collect(),
                false,
            )
            .unwrap();
            let Curve3D::NurbsCurve { curve: next } = &result.quarters[(q + 1) % 4].master else {
                panic!()
            };
            assert_eq!(curve.end_point(), next.start_point());
            for i in 0..=16 {
                let t = i as f64 / 16.;
                // Independent ordinary numeric witness of the whole exact
                // coefficient construction, not the admission predicate.
                let w = 1. + t * t;
                let (x, y) = ((1. - t * t) / w, 2. * t / w);
                let (x, y) = match q {
                    0 => (x, y),
                    1 => (-y, x),
                    2 => (-x, -y),
                    _ => (y, -x),
                };
                let p = curve.evaluate(t);
                assert!((p.x - (4. + x)).abs() < 2e-13);
                assert!((p.y - (2. + y)).abs() < 2e-13);
                assert!(((p.x - 4.).powi(2) + (p.y - 2.).powi(2) - 1.).abs() < 2e-13);
                let pp = uv.evaluate(t);
                assert!(graph.evaluate(pp.x, pp.y).distance(p) < 2e-13);
            }
        }
    }
    #[test]
    fn circle_lift_refuses_touch_short_tool_and_planar_or_biquadratic_graph() {
        let (b, face) = roof("genuine saddle", false);
        assert!(
            intersect_bilinear_heightgraph_vertical_cylinder(&b, &face, &cylinder(1., 6.), T)
                .is_err()
        );
        assert!(
            intersect_bilinear_heightgraph_vertical_cylinder(&b, &face, &cylinder(4., 3.), T)
                .is_err()
        );
        let (p, face) = roof("planar", true);
        assert!(
            intersect_bilinear_heightgraph_vertical_cylinder(&p, &face, &cylinder(4., 6.), T)
                .is_err()
        );
        let mut cp = Vec::new();
        for i in 0..3 {
            for j in 0..3 {
                cp.push(ControlPoint::new(
                    Vec3::new(
                        4. * i as f64,
                        2. * j as f64,
                        if i == 1 && j == 1 { 6. } else { 2. },
                    ),
                    1.,
                ));
            }
        }
        let s = NurbsSurface::new(
            2,
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![0., 0., 0., 1., 1., 1.],
            3,
            3,
            cp,
        )
        .unwrap();
        let b =
            create_heightfield_solid(BodyId("quartic graph".into()), Plane::xy(), 8., 4., &s, T)
                .unwrap();
        let f = &b
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .unwrap()
            .id;
        assert!(
            intersect_bilinear_heightgraph_vertical_cylinder(&b, f, &cylinder(4., 6.), T).is_err()
        );
    }
}

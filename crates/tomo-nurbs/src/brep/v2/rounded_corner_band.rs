//! Exact thin quarter-annulus member with a common positive section scale.
//! The local origin is the homothety center; the circle center may be offset.
use super::{
    rounded_rectangle_loft::generate_sections,
    section_sweep::{equivalent_shell, exact_div, exact_mul, exact_sum},
    *,
};
use crate::ControlPoint;
use tomo_geom::Vec3;
type R<T> = Result<T, BrepV2Error>;
const OP: &str = "rounded_corner_band_loft";
fn err(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn exact(x: Option<f64>) -> R<f64> {
    x.ok_or_else(|| err("section controls or scale are not exactly representable"))
}
fn rotate(p: [f64; 2], q: u8) -> [f64; 2] {
    match q {
        0 => p,
        1 => [-p[1], p[0]],
        2 => [-p[0], -p[1]],
        _ => [p[1], -p[0]],
    }
}
#[derive(Clone, Copy, Debug)]
struct Profile {
    center: [f64; 2],
    outer: f64,
    inner: f64,
    height: f64,
    scale: f64,
    quadrant: u8,
}
impl Profile {
    fn sections(self, t: f64) -> R<[Vec<Vec<ControlPoint>>; 2]> {
        let Self {
            center: c,
            outer: r,
            inner: i,
            height: h,
            scale: s,
            quadrant: q,
        } = self;
        if [r, i, h, s, t].iter().any(|v| !v.is_finite() || *v <= 0.)
            || c.iter().any(|v| !v.is_finite())
            || q > 3
            || r <= i
            || h <= t
            || i * s.min(1.) <= t
            || exact(exact_sum(r, -i))? * s.min(1.) <= t
            || c[0].abs().max(c[1].abs()).max(r).max(h) * s.max(1.) * 128. * f64::EPSILON >= t
        {
            return Err(err(
                "requires finite noncollapsed positive quarter-annulus and scale",
            ));
        }
        let cp = |p: [f64; 2], w: f64| -> R<[ControlPoint; 2]> {
            let p = rotate(p, q);
            let xy = [exact(exact_sum(c[0], p[0]))?, exact(exact_sum(c[1], p[1]))?];
            let top = [exact(exact_mul(xy[0], s))?, exact(exact_mul(xy[1], s))?];
            for v in [xy[0], xy[1], top[0], top[1], h] {
                exact(exact_mul(v, w))?;
            }
            Ok([
                ControlPoint::new(Vec3::new(xy[0], xy[1], 0.), w),
                ControlPoint::new(Vec3::new(top[0], top[1], h), w),
            ])
        };
        let edges = [
            vec![([r, 0.], 1.), ([r, r], 1.), ([0., r], 2.)],
            vec![([0., r], 1.), ([0., i], 1.)],
            vec![([0., i], 2.), ([i, i], 1.), ([i, 0.], 1.)],
            vec![([i, 0.], 1.), ([r, 0.], 1.)],
        ];
        let (mut lo, mut hi) = (Vec::new(), Vec::new());
        for row in edges {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            for (p, w) in row {
                let [x, y] = cp(p, w)?;
                a.push(x);
                b.push(y);
            }
            lo.push(a);
            hi.push(b);
        }
        Ok([lo, hi])
    }
    fn generate(self, id: BodyId, placement: RigidPlacement, t: f64) -> R<BrepBodyV2> {
        generate_sections(id, placement, self.sections(t)?, self.height)
    }
}
/// Create a closed exact quarter-annular loft. Quadrant 0 spans +X to +Y,
/// then rotates counterclockwise in 90-degree steps. Top XY equals bottom XY
/// times top_scale about the local origin. No faceting or hidden center shift.
pub fn create_rounded_corner_band_loft(
    id: BodyId,
    placement: RigidPlacement,
    center: [f64; 2],
    outer_radius: f64,
    inner_radius: f64,
    height: f64,
    top_scale: f64,
    quadrant: u8,
    t: f64,
) -> R<BrepBodyV2> {
    let b = Profile {
        center,
        outer: outer_radius,
        inner: inner_radius,
        height,
        scale: top_scale,
        quadrant,
    }
    .generate(id, placement, t)?;
    super::validate::validate(&b, t)?;
    Ok(b)
}
pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)&&b.faces.len()==6&&b.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if(s.degree_u,s.num_u,s.degree_v,s.num_v)==(2,3,1,2))).count()==2&&b.coedges.iter().any(|c|matches!(c.pcurve,PCurve2D::NurbsCurve{..}))
}
#[derive(Debug)]
pub(super) struct Proof(Profile);
fn arc_parameters(c: &crate::NurbsCurve) -> R<([f64; 2], f64, u8)> {
    let [a, m, z] = c.control_points.as_slice() else {
        return Err(err("missing exact arc controls"));
    };
    let (a, m, z) = (a.pos, m.pos, z.pos);
    let center = if a.x == m.x && z.y == m.y {
        [z.x, a.y]
    } else if a.y == m.y && z.x == m.x {
        [a.x, z.y]
    } else {
        return Err(err("noncardinal arc endpoints"));
    };
    let offset = [
        exact(exact_sum(a.x, -center[0]))?,
        exact(exact_sum(a.y, -center[1]))?,
    ];
    let r = offset[0].abs().max(offset[1].abs());
    let q = if offset == [r, 0.] {
        0
    } else if offset == [0., r] {
        1
    } else if offset == [-r, 0.] {
        2
    } else if offset == [0., -r] {
        3
    } else {
        return Err(err("invalid arc radius"));
    };
    if r <= 0. {
        return Err(err("collapsed arc"));
    }
    Ok((center, r, q))
}
pub(super) fn certificate(b: &BrepBodyV2, t: f64) -> R<Proof> {
    if (
        b.vertices.len(),
        b.edges.len(),
        b.faces.len(),
        b.loops.len(),
        b.coedges.len(),
    ) != (8, 12, 6, 6, 24)
    {
        return Err(err("invalid band topology counts"));
    }
    let h = b.vertices.iter().map(|v| v.position.z).fold(0., f64::max);
    let arcs = |z: f64| -> R<Vec<([f64; 2], f64, u8)>> {
        let mut a = Vec::new();
        for e in &b.edges {
            if let Curve3D::NurbsCurve { curve } = &e.curve {
                if curve.control_points.iter().all(|p| p.pos.z == z) {
                    a.push(arc_parameters(curve)?);
                }
            }
        }
        if a.len() != 2 {
            return Err(err("requires two circular arcs per station"));
        }
        a.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(a)
    };
    let lo = arcs(0.)?;
    let hi = arcs(h)?;
    let p = Profile {
        center: lo[0].0,
        outer: lo[0].1,
        inner: lo[1].1,
        height: h,
        scale: exact(exact_div(hi[0].1, lo[0].1))?,
        quadrant: lo[0].2,
    };
    let expected = p.generate(b.id.clone(), b.placement, t)?;
    equivalent_shell(&expected, b, OP)?;
    // Every horizontal slice is an identical positive uniform scale of a
    // non-self-intersecting quarter annular band. Z increases strictly.
    Ok(Proof(p))
}
impl Proof {
    pub(super) fn display_segments(&self, t: f64) -> R<usize> {
        let p = self.0;
        let n = (p.outer * p.scale.max(1.) / t).sqrt().ceil().max(1.);
        if !t.is_finite() || t <= 0. || !n.is_finite() || n > 262144. {
            return Err(err("corner band display chord budget exceeded"));
        }
        Ok(n as usize)
    }
    pub(super) fn moments(&self, b: &BrepBodyV2) -> R<measure::SolidMoments> {
        let p = self.0;
        let (r, i, h, s) = (p.outer, p.inner, p.height, p.scale);
        let area = std::f64::consts::PI * (r - i) * (r + i) / 4.;
        let denom = 1. + s + s * s;
        let volume = area * h * denom / 3.;
        let z = h * (1. + 2. * s + 3. * s * s) / (4. * denom);
        let d = (4. / (3. * std::f64::consts::PI)) * (r * r + r * i + i * i) / (r + i);
        let xy = rotate([d, d], p.quadrant);
        let f = 3. * (1. + s + s * s + s * s * s) / (4. * denom);
        let local = Vec3::new((p.center[0] + xy[0]) * f, (p.center[1] + xy[1]) * f, z);
        if !volume.is_finite()
            || volume <= 0.
            || ![local.x, local.y, local.z].iter().all(|x| x.is_finite())
        {
            return Err(err("unrepresentable corner band moments"));
        }
        let centroid = measure::placed(
            b.placement.frame().origin,
            b.placement.world_vector(local)?,
            ((r - i) * s.min(1.) * 1e-6).min(1e-6),
        )?;
        Ok(measure::SolidMoments { volume, centroid })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    use tomo_geom::Plane;
    #[test]
    fn exact_native_corner_band_is_hollow_and_closed() {
        let mut native = KernelSessionV2::new("corner-band").unwrap();
        let wire = serde_json::json!({"type":"rounded_corner_band_loft","id":"band","placement":{"origin":{"x":0,"y":0,"z":0},"x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}},"center":[3,2],"outer_radius":2,"inner_radius":1.5,"height":6,"top_scale":0.5,"quadrant":0});
        native
            .execute(serde_json::from_value::<KernelCommandV2>(wire).unwrap())
            .unwrap();
        let b = native
            .entity(&EntityIdV2("band".into()))
            .unwrap()
            .body()
            .unwrap();
        assert_eq!(
            (
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.coedges.len()
            ),
            (8, 12, 6, 24)
        );
        assert!(b.coedges.iter().all(|c| c.twin.is_some()));
        let radii = [2., 1.5];
        let mut found = 0;
        for f in &b.faces {
            if let Surface3D::NurbsSurface { surface: s } = &f.surface {
                if s.degree_u == 2 {
                    let r = radii[found];
                    found += 1;
                    for u in [0., 0.25, 0.5, 0.75, 1.] {
                        for v in [0., 0.25, 0.5, 1.] {
                            let p = s.evaluate(u, v);
                            let scale = 1. - 0.5 * v;
                            assert!((p.z - 6. * v).abs() < 1e-12);
                            assert!(
                                ((p.x - 3. * scale).hypot(p.y - 2. * scale) - r * scale).abs()
                                    < 1e-12
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(found, 2);
        let m = measure::volume_centroid(b, 1e-9).unwrap();
        assert!((m.volume - 49. * std::f64::consts::PI / 32.).abs() < 1e-10);
        let display = super::super::tessellate::tessellate(b, 0.01).unwrap();
        let key = |p: [f32; 3]| p.map(|v| if v == 0. { 0 } else { v.to_bits() });
        let mut incidence = std::collections::BTreeMap::new();
        for t in display.mesh.indices.chunks_exact(3) {
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let a = key(display.mesh.positions[t[i] as usize]);
                let z = key(display.mesh.positions[t[j] as usize]);
                let (edge, sign) = if a < z { ([a, z], 1) } else { ([z, a], -1) };
                assert_ne!(a, z);
                let n = incidence.entry(edge).or_insert((0, 0));
                n.0 += 1;
                n.1 += sign;
            }
        }
        assert!(incidence.values().all(|v| *v == (2, 0)));
        let bound = super::super::tessellate::rounded_loft_display_bounds(b, 0.01)
            .unwrap()
            .unwrap();
        assert!(display.mesh.triangle_count() <= bound[0]);
        assert!(display.mesh.positions.len() <= bound[1]);
        assert!(display.edge_segment_ids.len() <= bound[2]);
        let cp = native.export_checkpoint_json().unwrap();
        let reopened = KernelSessionV2::import_checkpoint_json("band-cold", &cp).unwrap();
        assert_eq!(reopened.export_checkpoint_json().unwrap(), cp);
        for q in 1..=3 {
            let body = create_rounded_corner_band_loft(
                BodyId(format!("quadrant-{q}")),
                RigidPlacement::try_from(Plane::xy()).unwrap(),
                [3., 2.],
                2.,
                1.5,
                6.,
                0.5,
                q,
                1e-9,
            )
            .unwrap();
            assert!(
                (measure::volume_centroid(&body, 1e-9).unwrap().volume - m.volume).abs() < 1e-10
            );
        }
        assert!(create_rounded_corner_band_loft(
            BodyId("collapsed".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            [3., 2.],
            2.,
            2.,
            6.,
            0.5,
            0,
            1e-9
        )
        .is_err());
    }
}

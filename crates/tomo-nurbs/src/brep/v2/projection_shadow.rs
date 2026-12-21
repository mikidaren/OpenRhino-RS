//! Exact bounded convex-solid directional shadow onto a horizontal receiver.
//! A supplied ray direction is NOT a sun position or an astronomical model.
//! No tessellation, sampled visibility, merged polygon/area or curved support.
use super::super::boolean::classify::{CertifiedSolid, PointLocation};
use super::*;
use std::cmp::Ordering;

/// Convex hull vertex, with all original model vertices that map to it.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowVertex {
    pub xy: [f64; 2],
    pub sources: Vec<VertexId>,
}

/// Certified closed planar set in world XY meters at an explicit receiver Z.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectionalShadowFootprint {
    body: BodyId,
    receiver_z: f64,
    ray_direction: Vec3,
    ring: Vec<ShadowVertex>,
}
impl DirectionalShadowFootprint {
    pub fn body(&self) -> &BodyId {
        &self.body
    }
    pub fn receiver_z(&self) -> f64 {
        self.receiver_z
    }
    pub fn ray_direction(&self) -> Vec3 {
        self.ray_direction
    }
    /// Strictly convex CCW boundary, without a duplicate closing vertex.
    pub fn ring(&self) -> &[ShadowVertex] {
        &self.ring
    }
    /// Exact closed-set membership of the world XY coordinate, with no band
    /// or point sampling. Boundaries are explicitly distinguished.
    pub fn classify_xy(&self, xy: [f64; 2]) -> Result<PointLocation> {
        if !xy.into_iter().all(f64::is_finite) {
            return Err(invalid("shadow_query", "nonfinite receiver coordinates"));
        }
        let mut boundary = false;
        for i in 0..self.ring.len() {
            match turn(self.ring[i].xy, self.ring[(i + 1) % self.ring.len()].xy, xy)? {
                Ordering::Less => return Ok(PointLocation::Outside),
                Ordering::Equal => boundary = true,
                Ordering::Greater => {}
            }
        }
        Ok(if boundary {
            PointLocation::Boundary
        } else {
            PointLocation::Inside
        })
    }
}

fn exact_ratio(a: Dyadic, b: Dyadic) -> Result<Dyadic> {
    // Canonical nonzero dyadics have odd significands. A rational quotient
    // is dyadic iff the denominator divides the numerator exactly.
    let q = a
        .significand
        .checked_div(b.significand)
        .ok_or_else(arithmetic_limit)?;
    if a.significand
        .checked_rem(b.significand)
        .ok_or_else(arithmetic_limit)?
        != 0
    {
        return Err(unsupported("ray slope is not an exact dyadic ratio"));
    }
    Ok(Dyadic::new(q, a.exponent - b.exponent))
}
fn turn(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Result<Ordering> {
    let [ax, ay] = [Dyadic::from_f64(a[0])?, Dyadic::from_f64(a[1])?];
    let [bx, by] = [Dyadic::from_f64(b[0])?, Dyadic::from_f64(b[1])?];
    let [cx, cy] = [Dyadic::from_f64(c[0])?, Dyadic::from_f64(c[1])?];
    let determinant = bx
        .sub(ax)?
        .mul(cy.sub(ay)?)?
        .sub(by.sub(ay)?.mul(cx.sub(ax)?)?)?;
    Ok(determinant.significand.cmp(&0))
}
fn chain<'a>(points: impl IntoIterator<Item = &'a ShadowVertex>) -> Result<Vec<ShadowVertex>> {
    let mut stack: Vec<ShadowVertex> = vec![];
    for p in points {
        while stack.len() >= 2
            && turn(stack[stack.len() - 2].xy, stack[stack.len() - 1].xy, p.xy)?
                != Ordering::Greater
        {
            stack.pop();
        }
        stack.push(p.clone());
    }
    Ok(stack)
}

/// Cast one proven convex line/plane solid along parallel forward rays onto
/// the specified world-horizontal receiver. Entire source must be on or
/// above the receiver. Ray ratios and every emitted coefficient must be
/// exactly representable within the existing bounded dyadic budget.
/// Projection of the convex material domain equals convex hull of its
/// projected vertices; no approximation from sampled boundary is used.
pub fn directional_shadow_on_horizontal_plane(
    body: &BrepBodyV2,
    receiver_z: f64,
    ray_direction: Vec3,
    tolerance: f64,
) -> Result<DirectionalShadowFootprint> {
    if !receiver_z.is_finite() || !finite(ray_direction) || ray_direction.z >= 0. {
        return Err(invalid(
            "shadow_direction",
            "requires finite downward ray and receiver height",
        ));
    }
    // Source proof imposes hard topology limits before walking the solid.
    CertifiedSolid::from_body(body, tolerance)?;
    if body
        .faces
        .iter()
        .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || body
            .edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(unsupported(
            "requires a closed strict convex line/plane solid",
        ));
    }
    let id_bytes = body
        .vertices
        .iter()
        .try_fold(body.id.0.len(), |n, v| n.checked_add(v.id.0.len()))
        .ok_or_else(arithmetic_limit)?;
    if id_bytes > MAX_OUTPUT_ID_BYTES {
        return Err(unsupported("shadow output source IDs exceed budget"));
    }
    let d = dyadic(ray_direction)?;
    let sx = exact_ratio(d[0], d[2].negate()?)?;
    let sy = exact_ratio(d[1], d[2].negate()?)?;
    // Explicit rate contract: no rounded rational slopes.
    sx.to_f64()?;
    sy.to_f64()?;
    let receiver = Dyadic::from_f64(receiver_z)?;
    let view = ProjectionFrame::new(ProjectionView::Top)?;
    let mut points = Vec::with_capacity(body.vertices.len());
    for v in &body.vertices {
        let world = view.project_local_point(&body.placement, v.position)?;
        let [x, y, z] = [
            Dyadic::from_f64(world[0])?,
            Dyadic::from_f64(world[1])?,
            Dyadic::from_f64(world[2])?,
        ];
        let dz = z.sub(receiver)?;
        if dz.significand < 0 {
            return Err(unsupported("source material extends below receiver plane"));
        }
        points.push(ShadowVertex {
            xy: [x.add(sx.mul(dz)?)?.to_f64()?, y.add(sy.mul(dz)?)?.to_f64()?],
            sources: vec![v.id.clone()],
        });
    }
    points.sort_by(|a, b| {
        a.xy[0]
            .total_cmp(&b.xy[0])
            .then(a.xy[1].total_cmp(&b.xy[1]))
            .then(a.sources.cmp(&b.sources))
    });
    let mut unique: Vec<ShadowVertex> = Vec::new();
    for p in points {
        if let Some(last) = unique.last_mut().filter(|last| last.xy == p.xy) {
            last.sources.extend(p.sources);
        } else {
            unique.push(p);
        }
    }
    let mut lower = chain(&unique)?;
    let mut upper = chain(unique.iter().rev())?;
    lower.pop();
    upper.pop();
    lower.extend(upper);
    if lower.len() < 3 {
        return Err(unsupported("degenerate projected material boundary"));
    }
    Ok(DirectionalShadowFootprint {
        body: body.id.clone(),
        receiver_z,
        ray_direction,
        ring: lower,
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        primitives,
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    };
    use super::*;
    fn box_at(id: &str, p: Vec3) -> BrepBodyV2 {
        primitives::create_box(
            BodyId(id.into()),
            RigidPlacement::try_from(Plane {
                origin: p,
                ..Plane::xy()
            })
            .unwrap(),
            4.,
            2.,
            2.,
        )
        .unwrap()
    }
    #[test]
    fn directional_convex_shadow_is_exact_world_xy_closed_set() {
        let box_body = box_at("caster", Vec3::new(10., 20., 1.));
        let h = directional_shadow_on_horizontal_plane(&box_body, 1., Vec3::new(1., 1., -2.), 1e-9)
            .unwrap();
        let expected = [
            [10., 20.],
            [14., 20.],
            [15., 21.],
            [15., 23.],
            [11., 23.],
            [10., 22.],
        ];
        assert_eq!(h.ring().iter().map(|p| p.xy).collect::<Vec<_>>(), expected);
        assert_eq!(h.body(), &box_body.id);
        assert!(h.ring().iter().all(|p| p
            .sources
            .iter()
            .all(|id| box_body.vertices.iter().any(|v| &v.id == id))));
        for (p, want) in [
            ([12., 21.], PointLocation::Inside),
            ([14.5, 20.5], PointLocation::Boundary),
            ([14.5, 20.25], PointLocation::Outside),
            ([10.5, 22.25], PointLocation::Inside),
            ([9., 20.], PointLocation::Outside),
        ] {
            assert_eq!(h.classify_xy(p).unwrap(), want);
        }
        let v = directional_shadow_on_horizontal_plane(&box_body, 0., Vec3::new(0., 0., -1.), 1e-9)
            .unwrap();
        assert_eq!(v.ring().len(), 4);
        assert!(v.ring().iter().all(|p| p.sources.len() == 2));
    }
    #[test]
    fn directional_shadow_refuses_nonrepresentable_and_nonconvex_cases() {
        let box_body = box_at("caster", Vec3::zero());
        for (base, dir) in [
            (0., Vec3::new(1., 0., -3.)),
            (0., Vec3::unit_x()),
            (0., Vec3::unit_z()),
            (0.25, Vec3::new(0., 0., -1.)),
            (0., Vec3::new(f64::NAN, 0., -1.)),
        ] {
            assert!(directional_shadow_on_horizontal_plane(&box_body, base, dir, 1e-9).is_err());
        }
        let cyl = primitives::create_cylinder(BodyId("curved".into()), box_body.placement, 1., 2.)
            .unwrap();
        assert!(
            directional_shadow_on_horizontal_plane(&cyl, 0., Vec3::new(0., 0., -1.), 1e-9).is_err()
        );
        let pts = [[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 4.], [0., 4.]];
        let concave = create_extrude_profile(
            BodyId("concave".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: (0..pts.len())
                    .map(|i| ProfileSegment::Line {
                        start: pts[i],
                        end: pts[(i + 1) % pts.len()],
                    })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 2.),
            1e-9,
        )
        .unwrap();
        assert!(
            directional_shadow_on_horizontal_plane(&concave, 0., Vec3::new(0., 0., -1.), 1e-9)
                .is_err()
        );
        let mut excessive = box_body.clone();
        excessive
            .vertices
            .resize(129, excessive.vertices[0].clone());
        assert!(directional_shadow_on_horizontal_plane(
            &excessive,
            0.,
            Vec3::new(0., 0., -1.),
            1e-9
        )
        .is_err());
    }
}

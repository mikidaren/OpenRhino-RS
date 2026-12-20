//! Depth classification for complete analytic spheres, on their actual
//! natural face or the two authored hemisphere faces. No silhouette IDs are
//! invented. The source master is an affine line with its original domain.
use super::super::{ShellKind, SurfaceDomain};
use super::*;

#[derive(Clone, Copy)]
enum Part {
    // One boundaryless face owns both intersections of a ray.
    Full,
    // Camera depth increases toward the viewer.
    Near,
    Far,
    // Axis of the polar half-plane in screen space, signed toward its pole.
    Side { axis: usize, positive: bool },
}

pub(super) struct SphereMask {
    origin: P3,
    radius_sq: D,
    part: Part,
}

fn signed_frame(f: Plane) -> bool {
    let axis = |p: Vec3| {
        let q = [p.x, p.y, p.z];
        q.iter().filter(|&&x| x == 0.).count() == 2 && q.iter().any(|x| x.abs() == 1.)
    };
    axis(f.x_axis) && axis(f.y_axis) && axis(f.normal) && f.x_axis.cross(f.y_axis) == f.normal
}

fn make_mask(body: &BrepBodyV2, face: &FaceId, origin: P3, radius: D, part: Part) -> R<Mask> {
    let mut bounds = [xy(origin); 2];
    for axis in 0..2 {
        bounds[0][axis] = origin[axis].sub(radius)?;
        bounds[1][axis] = origin[axis].add(radius)?;
    }
    Ok(Mask {
        owner: FaceOccluder {
            body: body.id.clone(),
            face: face.clone(),
        },
        bounds,
        kind: MaskKind::Sphere(SphereMask {
            origin,
            radius_sq: radius.mul(radius)?,
            part,
        }),
    })
}

const FULL: ParameterRange = ParameterRange { min: 0., max: TAU };
const UPPER: ParameterRange = ParameterRange { min: 0., max: Q };
const LOWER: ParameterRange = ParameterRange { min: -Q, max: 0. };
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

/// This is an admission check beyond tolerance-based solid validation.
/// The sphere's parameter frames, centre, radius, hemisphere seam and
/// source ownership must all agree exactly before any depth query.
pub(super) fn masks(body: &BrepBodyV2, view: &ProjectionFrame) -> R<Vec<Mask>> {
    if view.axis_length_squared() != [1., 1., 1.] || !signed_frame(body.placement.frame()) {
        return Err(unsupported(
            "spherical depth requires exact unit cardinal placement and view",
        ));
    }
    let [shell] = body.shells.as_slice() else {
        return Err(unsupported("spherical depth requires one full outer shell"));
    };
    if shell.kind != ShellKind::Outer {
        return Err(unsupported("spherical depth requires an outer sphere"));
    }
    if let [face] = body.faces.as_slice() {
        let (_, fr, geometry) = super::super::measure::natural(body, OP)?;
        let super::super::measure::Natural::Sphere(radius) = geometry else {
            return Err(unsupported(
                "spherical depth does not admit other natural supports",
            ));
        };
        if !signed_frame(fr) {
            return Err(unsupported(
                "spherical depth requires an exact cardinal surface frame",
            ));
        }
        let origin = p3(view.project_local_point(&body.placement, fr.origin)?)?;
        return Ok(vec![make_mask(
            body,
            &face.id,
            origin,
            D::f(radius)?,
            Part::Full,
        )?]);
    }
    let [a, b] = body.faces.as_slice() else {
        return Err(unsupported(
            "spherical depth requires two complete hemisphere faces",
        ));
    };
    let (upper, lower) = if a.domain.v == UPPER && b.domain.v == LOWER {
        (a, b)
    } else if b.domain.v == UPPER && a.domain.v == LOWER {
        (b, a)
    } else {
        return Err(unsupported(
            "spherical depth requires the complete opposite latitude bands",
        ));
    };
    let Surface3D::Sphere { frame, radius } = upper.surface else {
        return Err(unsupported("spherical depth requires two sphere supports"));
    };
    if !signed_frame(frame)
        || lower.surface != (Surface3D::Sphere { frame, radius })
        || radius <= 0.
        || !radius.is_finite()
        || upper.domain != (SurfaceDomain { u: FULL, v: UPPER })
        || lower.domain != (SurfaceDomain { u: FULL, v: LOWER })
        || upper.orientation != Orientation::Forward
        || lower.orientation != Orientation::Forward
        || !upper.inner_loops.is_empty()
        || !lower.inner_loops.is_empty()
    {
        return Err(unresolved(
            "hemisphere supports do not coincide exactly on a complete sphere",
        ));
    }
    let ([vertex], [edge], [_, _], [_, _]) = (
        body.vertices.as_slice(),
        body.edges.as_slice(),
        body.loops.as_slice(),
        body.coedges.as_slice(),
    ) else {
        return Err(unsupported(
            "spherical depth requires one shared authored equator",
        ));
    };
    if edge.curve != (Curve3D::Circle { frame, radius })
        || edge.domain != FULL
        || edge.start != vertex.id
        || edge.end != vertex.id
    {
        return Err(unresolved(
            "hemisphere master is not the exact shared equator",
        ));
    }
    let (o, x, v) = (
        vec(frame.origin)?,
        vec(frame.x_axis)?,
        vec(vertex.position)?,
    );
    for k in 0..3 {
        if o[k].add(x[k].mul(D::f(radius)?)?)? != v[k] {
            return Err(unresolved(
                "hemisphere seam anchor does not exactly coincide",
            ));
        }
    }
    for (face, sense, start, end) in [
        (upper, Orientation::Forward, [0., 0.], [TAU, 0.]),
        (lower, Orientation::Reversed, [TAU, 0.], [0., 0.]),
    ] {
        let ring = body
            .loops
            .iter()
            .find(|l| Some(&l.id) == face.outer_loop.as_ref())
            .ok_or_else(|| unresolved("hemisphere has no authored equatorial ring"))?;
        let [id] = ring.coedges.as_slice() else {
            return Err(unresolved(
                "hemisphere equator is not one complete master use",
            ));
        };
        let use_ = body
            .coedges
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| unresolved("hemisphere equatorial coedge missing"))?;
        if use_.edge != edge.id
            || use_.orientation != sense
            || use_.pcurve
                != (PCurve2D::Line {
                    start,
                    end,
                    domain: UNIT,
                })
        {
            return Err(unresolved(
                "hemisphere closing chart differs from the exact equator",
            ));
        }
    }

    // A cardinal polar axis either points along the camera depth or along
    // a screen axis. The side view's two intersections belong to the same
    // hemisphere according to the sign of its projected polar coordinate.
    let pole = body
        .placement
        .world_vector(frame.normal)
        .map_err(|_| unresolved("sphere polar axis is not representable"))?;
    let rows = [view.right(), view.up(), view.toward_viewer()];
    let mut component = [0i8; 3];
    for (i, r) in rows.into_iter().enumerate() {
        component[i] = match dot(vec(pole)?, vec(r)?)? {
            D::ZERO => 0,
            D::ONE => 1,
            D(-1, 0) => -1,
            _ => {
                return Err(unsupported(
                    "hemisphere pole is not cardinal in the drawing chart",
                ))
            }
        };
    }
    let Some((axis, sign)) = component.iter().copied().enumerate().find(|(_, x)| *x != 0) else {
        return Err(unresolved(
            "sphere polar axis collapsed in the drawing chart",
        ));
    };
    if component.iter().filter(|&&x| x != 0).count() != 1 {
        return Err(unsupported(
            "hemisphere pole is not aligned with a drawing axis",
        ));
    }
    let (up, down) = if axis == 2 {
        if sign > 0 {
            (Part::Near, Part::Far)
        } else {
            (Part::Far, Part::Near)
        }
    } else {
        (
            Part::Side {
                axis,
                positive: sign > 0,
            },
            Part::Side {
                axis,
                positive: sign < 0,
            },
        )
    };
    let origin = p3(view.project_local_point(&body.placement, frame.origin)?)?;
    let radius = D::f(radius)?;
    Ok(vec![
        make_mask(body, &upper.id, origin, radius, up)?,
        make_mask(body, &lower.id, origin, radius, down)?,
    ])
}

#[derive(Clone, Copy)]
enum Relation {
    ClosedInside,
    StrictInside,
    StrictOutside,
    ClosedOutside,
}
impl Relation {
    fn holds(self, sign: Ordering) -> bool {
        match self {
            Self::ClosedInside => sign != Greater,
            Self::StrictInside => sign == Less,
            Self::StrictOutside => sign == Greater,
            Self::ClosedOutside => sign != Less,
        }
    }
    /// Determine whether a *positive-length* angular interval can satisfy
    /// the predicate using extrema on the entire certified quadrant. A
    /// nonconstant harmonic that only touches zero contributes no interval.
    fn possible(self, f: F, q: usize) -> R<bool> {
        let (a, b, extrema) = f.extrema(q)?;
        let negative = [Some(a), Some(b), extrema].contains(&Some(Less));
        let positive = [Some(a), Some(b), extrema].contains(&Some(Greater));
        let identically_zero = f.a == D::ZERO && f.b == D::ZERO && f.c == D::ZERO;
        Ok(match self {
            Self::ClosedInside => negative || identically_zero,
            Self::ClosedOutside => positive || identically_zero,
            Self::StrictInside => negative,
            Self::StrictOutside => positive,
        })
    }
}
impl SphereMask {
    fn plane(&self, c: CameraCurve) -> R<[D; 3]> {
        disk_quadratic(c, self.origin, self.radius_sq)
    }
    fn full(&self, c: CameraCurve) -> R<[D; 3]> {
        let [a, b, c0] = self.plane(c)?;
        let dz = c.p[2].sub(self.origin[2])?;
        let vz = c.a[2];
        Ok([
            a.add(vz.mul(vz)?)?,
            b.add(dz.mul(vz)?)?,
            c0.add(dz.mul(dz)?)?,
        ])
    }
    fn side_allowed(&self, c: CameraCurve, w: Witness) -> R<bool> {
        if let Part::Side { axis, positive } = self.part {
            let sign = c.axis(axis, self.origin[axis])?.sign(w)?;
            Ok(if positive {
                sign != Less
            } else {
                sign != Greater
            })
        } else {
            Ok(true)
        }
    }
    /// For a constant-depth projected circle, squared distance to the
    /// sphere axis is exactly a first harmonic:
    /// |C-O|² + |A|² + 2(C-O)·A cos(t) + 2(C-O)·B sin(t).
    /// Orthogonality and equal radii are proven in dyadic arithmetic, so
    /// no ellipse approximation or endpoint sampling enters the proof.
    fn circular_radial_harmonic(&self, c: CameraCurve) -> R<F> {
        let d = [
            c.p[0].sub(self.origin[0])?,
            c.p[1].sub(self.origin[1])?,
            D::ZERO,
        ];
        let a = [c.a[0], c.a[1], D::ZERO];
        let b = [c.b[0], c.b[1], D::ZERO];
        let radius_sq = dot(a, a)?;
        if radius_sq.sign() != Greater || dot(a, b)? != D::ZERO || dot(b, b)? != radius_sq {
            return Err(unsupported(
                "spherical conic visibility requires an exact projected circle",
            ));
        }
        Ok(F {
            a: dot(d, d)?.add(radius_sq)?.sub(self.radius_sq)?,
            b: dot(d, a)?.mul(D(1, 1))?,
            c: dot(d, b)?.mul(D(1, 1))?,
        })
    }

    /// Certify each coverage predicate over the complete cardinal quadrant.
    /// Only exact cardinal boundaries can change the emitted visibility
    /// interval: a relevant noncardinal root fails closed.
    pub(super) fn prepare_conic_quadrant(&self, c: CameraCurve, q: usize) -> R<bool> {
        if c.a[2] != D::ZERO || c.b[2] != D::ZERO {
            return Err(unsupported(
                "spherical conic visibility requires constant camera depth",
            ));
        }
        let dz = c.p[2].sub(self.origin[2])?;
        if matches!(self.part, Part::Far) && dz.sign() != Less {
            return Ok(false);
        }
        if dz.sign() != Less && dz.mul(dz)?.cmp(self.radius_sq)? != Less {
            // Even the nearest sphere pole is not strictly in front.
            return Ok(false);
        }
        let xy = self.circular_radial_harmonic(c)?;
        let xyz = F {
            a: xy.a.add(dz.mul(dz)?)?,
            b: xy.b,
            c: xy.c,
        };
        let mut predicates = Vec::with_capacity(3);
        if matches!(self.part, Part::Far) {
            predicates.push((xy, Relation::ClosedInside));
            predicates.push((xyz, Relation::StrictOutside));
        } else if dz.sign() == Less {
            predicates.push((xy, Relation::ClosedInside));
        } else {
            predicates.push((xyz, Relation::StrictInside));
        }
        if let Part::Side { axis, positive } = self.part {
            predicates.push((
                c.axis(axis, self.origin[axis])?,
                if positive {
                    Relation::ClosedOutside
                } else {
                    Relation::ClosedInside
                },
            ));
        }
        // If a conjunction is impossible on the entire quadrant, a root
        // of another predicate is irrelevant and must not force refusal.
        for &(f, relation) in &predicates {
            if !relation.possible(f, q)? {
                return Ok(false);
            }
        }
        for &(f, _) in &predicates {
            if f.noncardinal_zero(q)? {
                return Err(unresolved("spherical conic visibility has a noncardinal depth, footprint or polar boundary"));
            }
        }
        let w = Witness::Quadrant(q);
        for &(f, relation) in &predicates {
            if !relation.holds(f.sign(w)?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn covering(&self, c: CameraCurve, w: Witness) -> R<bool> {
        let t = match w {
            Witness::Line(t) => t,
            Witness::Quadrant(q) => return self.prepare_conic_quadrant(c, q),
        };
        if !self.side_allowed(c, w)? {
            return Ok(false);
        }
        let dz = c.axis(2, self.origin[2])?.sign(w)?;
        if matches!(self.part, Part::Far) {
            // The farther intersection is zc-sqrt(r²-rho²), so only a
            // strictly farther line point outside the ball can be covered.
            return Ok(dz == Less
                && disk_sign(self.plane(c)?, t)? != Greater
                && disk_sign(self.full(c)?, t)? == Greater);
        }
        // Near/full/side masks: for negative dz the entire projected disk
        // is strictly nearer. Otherwise the line must lie strictly inside
        // the ball. This avoids both square roots and rounding at equators.
        if dz == Less {
            Ok(disk_sign(self.plane(c)?, t)? != Greater)
        } else {
            Ok(disk_sign(self.full(c)?, t)? == Less)
        }
    }

    pub(super) fn line_events(
        &self,
        events: &mut Vec<Ratio>,
        c: CameraCurve,
        lo: Ratio,
        hi: Ratio,
    ) -> R<()> {
        let mut domains = vec![lo, hi];
        let add_branch = |domains: &mut Vec<Ratio>, axis| -> R<()> {
            if let Some(t) = c.axis(axis, self.origin[axis])?.line_root()? {
                if interior(t, lo, hi)? {
                    insert(domains, t)?;
                }
            }
            Ok(())
        };
        add_branch(&mut domains, 2)?;
        if let Part::Side { axis, .. } = self.part {
            add_branch(&mut domains, axis)?;
        }
        for t in domains
            .iter()
            .copied()
            .skip(1)
            .take(domains.len().saturating_sub(2))
        {
            insert(events, t)?;
        }
        for pair in domains.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let w = Witness::Line(a.midpoint(b)?);
            if !self.side_allowed(c, w)? {
                continue;
            }
            let dz = c.axis(2, self.origin[2])?.sign(w)?;
            if matches!(self.part, Part::Far) {
                if dz != Less {
                    continue;
                }
                // Both predicates can change independently on this branch.
                // Every positive-length coverage interval is partitioned.
                disk_line_events(events, self.plane(c)?, a, b)?;
                disk_line_events(events, self.full(c)?, a, b)?;
            } else if dz == Less {
                disk_line_events(events, self.plane(c)?, a, b)?;
            } else {
                disk_line_events(events, self.full(c)?, a, b)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "projection_sphere_hlr_tests.rs"]
mod tests;

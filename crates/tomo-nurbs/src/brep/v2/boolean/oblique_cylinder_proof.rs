//! Certificate for a disk bounded by two affine height graphs. Each of the
//! four tensor walls shares an exact rational circular XY chart, obtained
//! from (cos u,sin u)=((1-t²)/(1+t²),2t/(1+t²)). The axial interpolation
//! carries two affine restrictions of this disk. Neither the certificate
//! nor measurement relies on a sampled/marched curve or a face ID label.
use super::{template, Graph};
use crate::brep::v2::{
    BrepBodyV2, BrepV2Error, Curve3D, EdgeId, FaceId, Orientation, PCurve2D, RigidPlacement,
    ShellKind, Surface3D, VertexId,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::PI,
};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "boolean.oblique_cylinder";

fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}

pub(in crate::brep::v2) fn candidate(body: &BrepBodyV2) -> bool {
    if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || (
            body.faces.len(),
            body.vertices.len(),
            body.edges.len(),
            body.loops.len(),
            body.coedges.len(),
        ) != (6, 8, 12, 6, 24)
    {
        return false;
    }
    let r = radius(body);
    if !r.is_finite() || r <= 0. {
        return false;
    }
    let orbit = [[r, 0.], [0., r], [-r, 0.], [0., -r]];
    let mut quarters = 0_u8;
    let mut horizontal = 0;
    let mut tilted = 0;
    for f in &body.faces {
        match &f.surface {
            Surface3D::Plane { frame } if frame.normal.z != 0. => {
                if frame.normal.x == 0. && frame.normal.y == 0. {
                    horizontal += 1;
                } else {
                    tilted += 1;
                }
            }
            Surface3D::NurbsSurface { surface }
                if (
                    surface.degree_u,
                    surface.num_u,
                    surface.degree_v,
                    surface.num_v,
                ) == (2, 3, 1, 2)
                    && surface
                        .control_points
                        .iter()
                        .map(|p| p.weight)
                        .eq([1., 1., 1., 1., 2., 2.]) =>
            {
                let xy = surface.control_points.iter().map(|p| [p.pos.x, p.pos.y]);
                let Some(i) = (0..4).find(|&i| {
                    let [x, y] = orbit[i];
                    let [u, v] = orbit[(i + 1) % 4];
                    xy.clone().eq([
                        [x, y],
                        [x, y],
                        [x + u, y + v],
                        [x + u, y + v],
                        [u, v],
                        [u, v],
                    ])
                }) else {
                    return false;
                };
                quarters |= 1 << i;
            }
            _ => return false,
        }
    }
    (quarters, horizontal, tilted) == (0b1111, 1, 1)
}

#[derive(Debug)]
pub(in crate::brep::v2) struct Proof {
    pub radius: f64,
    pub graphs: [[f64; 3]; 2],
    pub planes: [Plane; 2],
    pub walls: [FaceId; 4],
    pub caps: [FaceId; 2],
    pub rims: [[EdgeId; 4]; 2],
    pub posts: [EdgeId; 4],
}

fn one<T>(values: &[T], mut check: impl FnMut(&T) -> bool) -> R<&T> {
    let mut iter = values.iter().filter(|v| check(v));
    let item = iter
        .next()
        .ok_or_else(|| invalid("missing certified conic owner"))?;
    if iter.next().is_some() {
        Err(invalid("ambiguous certified conic owner"))
    } else {
        Ok(item)
    }
}

fn radius(body: &BrepBodyV2) -> f64 {
    body.vertices
        .iter()
        .map(|v| v.position.x.abs().max(v.position.y.abs()))
        .fold(0_f64, f64::max)
}

fn quadrant(p: Vec3, radius: f64) -> R<usize> {
    [(radius, 0.), (0., radius), (-radius, 0.), (0., -radius)]
        .iter()
        .position(|&p2| p2 == (p.x, p.y))
        .ok_or_else(|| invalid("invalid exact cardinal section anchor"))
}

fn array<const N: usize, T>(values: Vec<T>) -> R<[T; N]> {
    values
        .try_into()
        .map_err(|_| invalid("incomplete conic section"))
}

fn verify_cap_lift(body: &BrepBodyV2, id: &FaceId, plane: Plane, tolerance: f64) -> R<()> {
    let face = one(&body.faces, |f| &f.id == id)?;
    let ring = one(&body.loops, |l| face.outer_loop.as_ref() == Some(&l.id))?;
    for id in &ring.coedges {
        let co = one(&body.coedges, |c| &c.id == id)?;
        let edge = one(&body.edges, |e| e.id == co.edge)?;
        let (
            PCurve2D::NurbsCurve {
                control_points: uv, ..
            },
            Curve3D::NurbsCurve { curve },
        ) = (&co.pcurve, &edge.curve)
        else {
            return Err(invalid("conic cap requires explicit rational trims"));
        };
        if uv.len() != curve.control_points.len() {
            return Err(invalid("conic cap lift has a different basis"));
        }
        let ctrl = &curve.control_points;
        for (i, pc) in uv.iter().enumerate() {
            let cp = ctrl[if co.orientation == Orientation::Forward {
                i
            } else {
                ctrl.len() - 1 - i
            }];
            let lifted = plane.point_at(pc.position[0], pc.position[1]);
            // The affine lift and positive rational quotient share the
            // weights, so the maximum control residual bounds the whole
            // curve. Admit only the smaller of model and arithmetic error;
            // this cannot legitimize a nearby fitted ellipse.
            let scale = [
                cp.pos.x,
                cp.pos.y,
                cp.pos.z,
                plane.origin.x,
                plane.origin.y,
                plane.origin.z,
                pc.position[0],
                pc.position[1],
            ]
            .iter()
            .fold(1_f64, |m, x| m.max(x.abs()));
            if pc.weight != cp.weight
                || !(lifted.distance(cp.pos) <= tolerance.min(128. * f64::EPSILON * scale))
            {
                return Err(invalid("bounded lift lost a real conic section control"));
            }
        }
    }
    Ok(())
}

pub(in crate::brep::v2) fn proof(body: &BrepBodyV2, tolerance: f64) -> R<Proof> {
    if !candidate(body) || !tolerance.is_finite() || tolerance <= 0. {
        return Err(invalid(
            "expected a complete two-cap rational cylinder shell",
        ));
    }
    let radius = radius(body);
    let mut caps = body
        .faces
        .iter()
        .filter_map(|f| match f.surface {
            Surface3D::Plane { frame } => Some(frame),
            _ => None,
        })
        .map(|frame| {
            RigidPlacement::try_from(frame)?;
            Ok((
                frame,
                Graph::from_plane(frame)
                    .ok_or_else(|| invalid("cap is not an axial height graph"))?,
            ))
        })
        .collect::<R<Vec<_>>>()?;
    caps.sort_by(|(_, a), (_, b)| a.z.total_cmp(&b.z));
    let [(lo, low), (hi, high)] = array(caps)?;
    let h = (high.z - low.z).next_down();
    let dx = (high.dx - low.dx).abs().next_up();
    let dy = (high.dy - low.dy).abs().next_up();
    let sway = (radius * dx.hypot(dy).next_up()).next_up();
    if !sway.is_finite() || !(h > (sway + tolerance).next_up()) {
        return Err(invalid(
            "affine caps do not bound positive thickness over the entire disk",
        ));
    }
    let expected = template(body.id.clone(), body.placement, radius, low, high, [lo, hi])?;
    // Match positions/control nets, and then prove directed rings and twin
    // ownership over those matches. This accepts shuffled records or fresh
    // persistent IDs, but never merely a same-count body with forged trim.
    let mut vertices = BTreeMap::<&VertexId, &VertexId>::new();
    for v in &expected.vertices {
        vertices.insert(
            &v.id,
            &one(&body.vertices, |q| q.position == v.position)?.id,
        );
    }
    let mut edges = BTreeMap::new();
    for e in &expected.edges {
        let from = vertices
            .get(&e.start)
            .ok_or_else(|| invalid("missing section start vertex"))?;
        let to = vertices
            .get(&e.end)
            .ok_or_else(|| invalid("missing section end vertex"))?;
        let found = one(&body.edges, |a| {
            &a.start == *from && &a.end == *to && a.curve == e.curve && a.domain == e.domain
        })?;
        edges.insert(&e.id, &found.id);
    }
    let mut faces = Vec::with_capacity(6);
    let mut coedges = BTreeMap::new();
    for f in &expected.faces {
        let found = one(&body.faces, |a| {
            a.surface == f.surface
                && a.domain == f.domain
                && a.orientation == f.orientation
                && a.inner_loops.is_empty()
        })?;
        let our = one(&expected.loops, |r| f.outer_loop.as_ref() == Some(&r.id))?;
        let actual = one(&body.loops, |r| found.outer_loop.as_ref() == Some(&r.id))?;
        if our.coedges.len() != 4 || actual.coedges.len() != 4 {
            return Err(invalid("finite conic side must own one four-edge ring"));
        }
        let own = our
            .coedges
            .iter()
            .map(|id| one(&expected.coedges, |x| &x.id == id))
            .collect::<R<Vec<_>>>()?;
        let got = actual
            .coedges
            .iter()
            .map(|id| one(&body.coedges, |x| &x.id == id))
            .collect::<R<Vec<_>>>()?;
        let roll = (0..4)
            .find(|&j| {
                (0..4).all(|i| {
                    let (a, b) = (own[i], got[(i + j) % 4]);
                    edges.get(&a.edge).copied() == Some(&b.edge)
                        && a.orientation == b.orientation
                        && a.pcurve == b.pcurve
                })
            })
            .ok_or_else(|| invalid("conic shell lost or reversed an owned trim"))?;
        for i in 0..4 {
            coedges.insert(&own[i].id, got[(i + roll) % 4]);
        }
        faces.push(found.id.clone());
    }
    let expected_faces = faces.iter().collect::<BTreeSet<_>>();
    if expected_faces.len() != 6
        || body.shells[0].faces.len() != 6
        || body.shells[0].faces.iter().collect::<BTreeSet<_>>() != expected_faces
        || coedges.len() != 24
        || coedges
            .values()
            .map(|c| &c.id)
            .collect::<BTreeSet<_>>()
            .len()
            != 24
        || edges.values().copied().collect::<BTreeSet<_>>().len() != 12
        || vertices.values().copied().collect::<BTreeSet<_>>().len() != 8
    {
        return Err(invalid(
            "conic shell does not cover all unique physical owners",
        ));
    }
    for c in &expected.coedges {
        let actual = coedges
            .get(&c.id)
            .ok_or_else(|| invalid("missing actual conic coedge"))?;
        let twin = c
            .twin
            .as_ref()
            .and_then(|id| coedges.get(id))
            .map(|c| &c.id);
        if twin.is_none() || actual.twin.as_ref() != twin {
            return Err(invalid(
                "conic shell loses reciprocal directed twin ownership",
            ));
        }
    }
    let [w0, w1, w2, w3, low_id, high_id] = array(faces)?;
    let cap_ids = [low_id, high_id];
    let planes = [lo, hi];
    // Match each cap's model-space quarter master by its exact start, not
    // its author/order. Builder's canonical wall slots follow this orbit.
    let on_cap = |id: &FaceId| -> R<[EdgeId; 4]> {
        let f = one(&body.faces, |f| &f.id == id)?;
        let ring = one(&body.loops, |r| f.outer_loop.as_ref() == Some(&r.id))?;
        let mut quarter = [None, None, None, None];
        for cid in &ring.coedges {
            let c = one(&body.coedges, |c| &c.id == cid)?;
            let e = one(&body.edges, |e| e.id == c.edge)?;
            let v = one(&body.vertices, |v| v.id == e.start)?;
            let i = quadrant(v.position, radius)?;
            if quarter[i].replace(e.id.clone()).is_some() {
                return Err(invalid("duplicate cap quadrant"));
            }
        }
        let [Some(a), Some(b), Some(c), Some(d)] = quarter else {
            return Err(invalid("missing cap quadrant"));
        };
        Ok([a, b, c, d])
    };
    let rims = [on_cap(&cap_ids[0])?, on_cap(&cap_ids[1])?];
    let mut posts = [None, None, None, None];
    for e in &body.edges {
        if let Curve3D::Line { start, .. } = e.curve {
            let i = quadrant(start, radius)?;
            if posts[i].replace(e.id.clone()).is_some() {
                return Err(invalid("duplicate cylinder meridian"));
            }
        }
    }
    let [Some(a), Some(b), Some(c), Some(d)] = posts else {
        return Err(invalid("missing cylinder meridian"));
    };
    for i in 0..2 {
        verify_cap_lift(body, &cap_ids[i], planes[i], tolerance)?;
    }
    Ok(Proof {
        radius,
        graphs: [[low.z, low.dx, low.dy], [high.z, high.dx, high.dy]],
        planes,
        walls: [w0, w1, w2, w3],
        caps: cap_ids,
        rims,
        posts: [a, b, c, d],
    })
}

impl Proof {
    pub(in crate::brep::v2) fn relative_mass(
        &self,
        body: &BrepBodyV2,
    ) -> R<crate::brep::v2::measure::MassProperties> {
        let [[a, bx, by], [z, tx, ty]] = self.graphs;
        let h = z - a;
        let r = self.radius;
        let disk = PI * r * r;
        let moment = r * r / (4. * h);
        // Integrate the actual certified height graphs over a circular
        // disk. The odd first moments vanish and int(x²)=int(y²)=πr⁴/4.
        // A vertical generator gives area r*h(theta) dtheta, irrespective
        // of the pitch of the two planar ellipse caps.
        let center = Vec3::new(
            moment * (tx - bx),
            moment * (ty - by),
            0.5 * (a + z) + moment * 0.5 * ((tx - bx) * (tx + bx) + (ty - by) * (ty + by)),
        );
        let area = 2. * PI * r * h + disk * (1_f64.hypot(bx.hypot(by)) + 1_f64.hypot(tx.hypot(ty)));
        let place = body.placement.frame();
        let x = [place.x_axis.x, place.x_axis.y, place.x_axis.z];
        let y = [place.y_axis.x, place.y_axis.y, place.y_axis.z];
        let w = [place.normal.x, place.normal.y, place.normal.z];
        let wrap = |j: usize, cap: [f64; 3]| {
            let over = w[j] * cap[0];
            let radius = r * (x[j] + w[j] * cap[1]).hypot(y[j] + w[j] * cap[2]);
            (over - radius, over + radius)
        };
        let coord = |upper: bool| {
            let v: [f64; 3] = std::array::from_fn(|i| {
                let a = wrap(i, self.graphs[0]);
                let b = wrap(i, self.graphs[1]);
                if upper {
                    a.1.max(b.1)
                } else {
                    a.0.min(b.0)
                }
            });
            Vec3::new(v[0], v[1], v[2])
        };
        crate::brep::v2::measure::checked(
            area,
            disk * h,
            body.placement.world_vector(center)?,
            coord(false),
            coord(true),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{validate::validate, BodyId};

    fn model(z: f64, rotate_cap_chart: bool) -> BrepBodyV2 {
        let (s, c) = 0.237_f64.sin_cos();
        let x = Vec3::new(c, 0., s);
        let y = Vec3::unit_y();
        let (u, v) = if rotate_cap_chart { (y, -x) } else { (x, y) };
        let plane = Plane {
            origin: Vec3::new(-0.3, 0.17, z),
            x_axis: u,
            y_axis: v,
            normal: u.cross(v),
        };
        let xy = Plane::xy();
        template(
            BodyId("proof-decimal".into()),
            RigidPlacement::try_from(xy).unwrap(),
            1.7,
            Graph::from_plane(xy).unwrap(),
            Graph::from_plane(plane).unwrap(),
            [xy, plane],
        )
        .unwrap()
    }

    #[test]
    fn legitimate_chart_or_record_permutation_is_not_an_ownership_refusal() {
        let t = 1e-9;
        let mut b = model(1.43, true);
        b.faces.reverse();
        b.loops.reverse();
        b.vertices.reverse();
        b.edges.reverse();
        b.coedges.reverse();
        b.shells[0].faces.reverse();
        for l in &mut b.loops {
            l.coedges.rotate_left(1);
        }
        let p = proof(&b, t).unwrap();
        assert_eq!(p.radius, 1.7);
        validate(&b, t).unwrap();
        let actual = crate::brep::v2::measure::measure(&b).unwrap();
        let ordinary = crate::brep::v2::measure::measure(&model(1.43, false)).unwrap();
        assert!((actual.volume - ordinary.volume).abs() < 1e-12);
        assert!((actual.area - ordinary.area).abs() < 1e-12);
        assert!(actual.centroid.distance(ordinary.centroid) < 1e-12);
    }

    #[test]
    fn wrong_trim_owner_weight_and_crossing_graphs_are_not_certified() {
        let t = 1e-9;
        let baseline = model(1.43, false);
        proof(&baseline, t).unwrap();
        let mut trim = baseline.clone();
        let chart = trim
            .coedges
            .iter_mut()
            .find_map(|c| {
                if let PCurve2D::NurbsCurve { control_points, .. } = &mut c.pcurve {
                    Some(control_points)
                } else {
                    None
                }
            })
            .unwrap();
        chart[1].position[1] += 0.001;
        let mut owner = baseline.clone();
        owner.coedges[0].twin = None;
        let mut weight = baseline;
        let Surface3D::NurbsSurface { surface } = &mut weight.faces[0].surface else {
            panic!("first wall is a rational quadrant")
        };
        surface.control_points[4].weight += 0.001;
        let crossing = model(0.17, false);
        for b in [trim, owner, weight, crossing] {
            assert!(proof(&b, t).is_err());
            assert!(validate(&b, t).is_err());
        }
    }
}

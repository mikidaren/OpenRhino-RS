//! Closed rational rim on a natively planar open face.
//! Retains the caller's four finite original NURBS masters without
//! elevating/recomposing the basis or substituting an analytic circle.
use super::*;
use tomo_geom::Plane;

const PREFIX: &str = "periodic-section/";

pub(super) struct Rectangle<'a> {
    pub body: &'a BrepBodyV2,
    pub frame: Plane,
}

pub(crate) struct PlanarRim {
    pub(crate) frame: Plane,
    pub(crate) radius: f64,
    pub(crate) middle_weight: f64,
    pub(crate) curves: Vec<crate::NurbsCurve>,
    /// True: this closed rational ring cuts a hole in an untouched rectangle.
    pub(crate) hole: bool,
}

fn face(b: &BrepBodyV2) -> R<(&Face, Plane)> {
    let ([f], [s]) = (b.faces.as_slice(), b.shells.as_slice()) else {
        return Err(unsupported("expected one open planar section face"));
    };
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported(
            "retain the actual finite plane as the cutter support",
        ));
    };
    let xy = Plane::xy();
    if s.kind != ShellKind::Open
        || s.faces.as_slice() != [f.id.clone()]
        || f.orientation != Orientation::Forward
        || frame.x_axis != xy.x_axis
        || frame.y_axis != xy.y_axis
        || frame.normal != xy.normal
    {
        return Err(unsupported(
            "this exact planar rim needs the source +Z chart",
        ));
    }
    Ok((f, frame))
}

fn uv(frame: Plane, p: Vec3) -> R<[f64; 2]> {
    if p.z != frame.origin.z {
        return Err(unsupported(
            "rational master contains a pole off the actual source plane",
        ));
    }
    Ok([
        exact_sub(p.x, frame.origin.x)?,
        exact_sub(p.y, frame.origin.y)?,
    ])
}

fn rectangle_loop(b: &BrepBodyV2, face: &Face, frame: Plane, lid: &LoopId) -> R<()> {
    let r = record(&b.loops, |l| &l.id == lid)?;
    let d = face.domain;
    let uv0 = [
        [d.u.min, d.v.min],
        [d.u.max, d.v.min],
        [d.u.max, d.v.max],
        [d.u.min, d.v.max],
    ];
    let mut ownership = BTreeSet::new();
    let mut directed_vertices = Vec::with_capacity(4);
    if r.coedges.len() != uv0.len() || d.u.max <= d.u.min || d.v.max <= d.v.min {
        return Err(unsupported("expected the true finite rectangle boundary"));
    }
    for id in &r.coedges {
        let c = record(&b.coedges, |c| &c.id == id)?;
        let e = record(&b.edges, |e| e.id == c.edge)?;
        let (
            Curve3D::Line { start, end },
            PCurve2D::Line {
                start: p,
                end: q,
                domain,
            },
        ) = (&e.curve, &c.pcurve)
        else {
            return Err(unsupported("rectangle lost its original straight owners"));
        };
        let start_vertex = record(&b.vertices, |v| v.id == e.start)?;
        let end_vertex = record(&b.vertices, |v| v.id == e.end)?;
        if start_vertex.position != *start || end_vertex.position != *end {
            return Err(unsupported(
                "stored rectangle vertex differs from its original line endpoint",
            ));
        }
        let (a, z) = if c.orientation == Orientation::Forward {
            directed_vertices.push((&e.start, &e.end));
            (start, end)
        } else {
            directed_vertices.push((&e.end, &e.start));
            (end, start)
        };
        let i = (0..4)
            .find(|&i| (*p, *q) == (uv0[i], uv0[(i + 1) % 4]))
            .ok_or_else(|| unsupported("rectangle chart edges do not enclose its domain"))?;
        if c.twin.is_some()
            || e.domain != UNIT
            || *domain != UNIT
            || (uv(frame, *a)?, uv(frame, *z)?) != (*p, *q)
            || !ownership.insert(i)
        {
            return Err(unsupported("invalid directed finite rectangle ownership"));
        }
    }
    if !(0..4).all(|i| directed_vertices[i].1 == directed_vertices[(i + 1) % 4].0) {
        return Err(unsupported(
            "the original rectangle trims do not share their actual directed vertices",
        ));
    }
    Ok(())
}

impl<'a> Rectangle<'a> {
    pub(super) fn read(body: &'a BrepBodyV2, face_id: &FaceId, t: f64) -> R<Self> {
        validate::validate(body, t)?;
        let (f, frame) = face(body)?;
        if &f.id != face_id || !f.inner_loops.is_empty() {
            return Err(unsupported("select the actual rectangular cutter face"));
        }
        rectangle_loop(
            body,
            f,
            frame,
            f.outer_loop
                .as_ref()
                .ok_or_else(|| unsupported("cutter rectangle lost its real boundary"))?,
        )?;
        Ok(Self { body, frame })
    }

    pub(super) fn products(
        &self,
        output: [BodyId; 2],
        masters: &[crate::NurbsCurve],
        t: f64,
    ) -> R<[BrepBodyV2; 2]> {
        let info = Quadrants::read(masters, t)?;
        let [disk, surround] = output;
        let disk = self.product(disk, masters, &info, false, t)?;
        let surround = self.product(surround, masters, &info, true, t)?;
        Ok([disk, surround])
    }

    fn product(
        &self,
        id: BodyId,
        masters: &[crate::NurbsCurve],
        q: &Quadrants,
        hole: bool,
        t: f64,
    ) -> R<BrepBodyV2> {
        let mut b = self.body.clone();
        b.id = id;
        if !hole {
            b.vertices.clear();
            b.edges.clear();
            b.coedges.clear();
            b.loops.clear();
        }
        q.enclosed(self.frame, b.faces[0].domain, t)?;
        let prefix = (0..)
            .map(|i| format!("{PREFIX}{i}/"))
            .find(|p| !contains_prefix(&b, p))
            .ok_or_else(|| unsupported("no fresh rational rim topology namespace"))?;
        let ring = LoopId(format!("{prefix}rim"));
        let mut ids = Vec::new();
        for (i, curve) in masters.iter().enumerate() {
            let vertex = VertexId(format!("{prefix}v{i}"));
            let next = VertexId(format!("{prefix}v{}", (i + 1) % 4));
            let edge = EdgeId(format!("{prefix}e{i}"));
            let use_ = CoedgeId(format!("{prefix}c{i}"));
            let (min, max) = curve.domain();
            let domain = ParameterRange { min, max };
            b.vertices.push(Vertex {
                id: vertex.clone(),
                position: curve.control_points[0].pos,
            });
            b.edges.push(Edge {
                id: edge.clone(),
                start: vertex,
                end: next,
                domain,
                curve: Curve3D::NurbsCurve {
                    curve: curve.clone(),
                },
            });
            b.coedges.push(Coedge {
                id: use_.clone(),
                edge,
                twin: None,
                orientation: if hole {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                },
                pcurve: chart(self.frame, curve, hole)?,
            });
            ids.push(use_);
        }
        if hole {
            ids.reverse();
            b.faces[0].inner_loops.push(ring.clone());
        } else {
            b.faces[0].outer_loop = Some(ring.clone());
            // The completed disk has only the rational rim, not the
            // cutter rectangle. Use its attained UV envelope so STEP
            // can reconstruct the domain directly from the real trims.
            b.faces[0].domain = q.uv_domain(self.frame)?;
        }
        b.loops.push(Loop {
            id: ring,
            coedges: ids,
        });
        verify_planar_product(&b, t)?;
        Ok(b)
    }
}

fn contains_prefix(b: &BrepBodyV2, p: &str) -> bool {
    macro_rules! any {
        ($f:ident) => {
            b.$f.iter().any(|x| x.id.0.starts_with(p))
        };
    }
    any!(vertices) || any!(edges) || any!(coedges) || any!(loops)
}

fn chart(frame: Plane, curve: &crate::NurbsCurve, reverse: bool) -> R<PCurve2D> {
    let (min, max) = curve.domain();
    let mut control_points = curve
        .control_points
        .iter()
        .map(|p| {
            Ok(WeightedUv {
                position: uv(frame, p.pos)?,
                weight: p.weight,
            })
        })
        .collect::<R<Vec<_>>>()?;
    // Quadrants::read has proved one entire clamped quadratic span, so
    // reversing needs no arithmetic on the original knot words.
    if reverse {
        control_points.reverse();
    }
    Ok(PCurve2D::NurbsCurve {
        degree: curve.degree,
        knots: curve.knots.clone(),
        control_points,
        domain: ParameterRange { min, max },
    })
}

/// Four literal positive-weight quadrants, one known planar Jordan family.
/// Within each open quadrant, at least one coordinate is strictly monotone
/// on the positive rational Bézier; the four hull interiors are disjoint.
/// This checks all controls and knot spans, not samples or name tags.
struct Quadrants {
    center: Vec3,
    radius: f64,
    weight: f64,
}
impl Quadrants {
    fn read(curves: &[crate::NurbsCurve], t: f64) -> R<Self> {
        let [east, north, west, south] = curves else {
            return Err(unsupported(
                "expected four complete original rational spans",
            ));
        };
        for c in curves {
            c.validate()?;
            let (lo, hi) = c.domain();
            if c.closed
                || c.degree != 2
                || c.control_points.len() != 3
                || c.knots != [lo, lo, lo, hi, hi, hi]
                || c.control_points[0].weight != 1.
                || c.control_points[2].weight != 1.
            {
                return Err(unsupported(
                    "rational rim must retain every full original quadratic span",
                ));
            }
        }
        let x = exact_add(east.control_points[0].pos.x, west.control_points[0].pos.x)? * 0.5;
        let y = exact_add(north.control_points[0].pos.y, south.control_points[0].pos.y)? * 0.5;
        let z = east.control_points[0].pos.z;
        let r = exact_sub(east.control_points[0].pos.x, x)?;
        let w = east.control_points[1].weight;
        if !(r.is_finite() && r > t && w.is_finite() && w > 0.) {
            return Err(unsupported("degenerate authored rational quadrants"));
        }
        let p = |u, v| Ok::<_, BrepV2Error>(Vec3::new(exact_add(x, u)?, exact_add(y, v)?, z));
        let points = [p(r, 0.)?, p(0., r)?, p(-r, 0.)?, p(0., -r)?];
        let corners = [p(r, r)?, p(-r, r)?, p(-r, -r)?, p(r, -r)?];
        for (i, c) in curves.iter().enumerate() {
            if [
                c.control_points[0].pos,
                c.control_points[1].pos,
                c.control_points[2].pos,
            ] != [points[i], corners[i], points[(i + 1) % 4]]
                || c.control_points[1].weight.to_bits() != w.to_bits()
            {
                return Err(unsupported(
                    "rational master does not own the expected strict quadrant",
                ));
            }
        }
        Ok(Self {
            center: Vec3::new(x, y, z),
            radius: r,
            weight: w,
        })
    }

    fn uv_domain(&self, frame: Plane) -> R<SurfaceDomain> {
        let [x, y] = uv(frame, self.center)?;
        let a = self.radius;
        let range = |center| Ok::<_, BrepV2Error>(ParameterRange {
            min: exact_sub(center, a)?,
            max: exact_add(center, a)?,
        });
        Ok(SurfaceDomain { u: range(x)?, v: range(y)? })
    }

    fn enclosed(&self, frame: Plane, domain: SurfaceDomain, t: f64) -> R<()> {
        let rim = self.uv_domain(frame)?;
        let gaps = [
            exact_sub(rim.u.min, domain.u.min)?,
            exact_sub(domain.u.max, rim.u.max)?,
            exact_sub(rim.v.min, domain.v.min)?,
            exact_sub(domain.v.max, rim.v.max)?,
        ];
        if gaps.into_iter().all(|q| q > t) {
            return Ok(());
        }
        Err(unsupported(
            "the whole positive-weight section hull must be inside the finite cutter",
        ))
    }
}

pub(super) fn quadrant_dimensions(curves: &[crate::NurbsCurve], t: f64) -> R<(f64, f64)> {
    let q = Quadrants::read(curves, t)?;
    Ok((q.radius, q.weight))
}

pub(crate) fn is_planar_product(b: &BrepBodyV2) -> bool {
    matches!(b.faces.as_slice(), [f] if matches!(f.surface, Surface3D::Plane { .. })
        && f.outer_loop.iter().chain(&f.inner_loops).any(|id| id.0.starts_with(PREFIX)))
}

pub(crate) fn verify_planar_product(b: &BrepBodyV2, t: f64) -> R<PlanarRim> {
    let (f, frame) = face(b)?;
    let outer = f
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported("rational plane lost its trim"))?;
    let (marker, hole) = match f.inner_loops.as_slice() {
        [] if outer.0.starts_with(PREFIX) => (outer, false),
        [inner] if inner.0.starts_with(PREFIX) && !outer.0.starts_with(PREFIX) => {
            rectangle_loop(b, f, frame, outer)?;
            (inner, true)
        }
        _ => {
            return Err(unsupported(
                "expected one true rational rim and its cutter rectangle",
            ))
        }
    };
    let r = record(&b.loops, |l| &l.id == marker)?;
    let expected = if hole { 8 } else { 4 };
    if r.coedges.len() != 4
        || b.edges.len() != expected
        || b.vertices.len() != expected
        || b.coedges.len() != expected
        || b.loops.len() != if hole { 2 } else { 1 }
    {
        return Err(unsupported(
            "rational planar rim does not own its finite record set",
        ));
    }
    let mut curves = Vec::new();
    let mut vertices = Vec::new();
    for id in &r.coedges {
        let c = record(&b.coedges, |c| &c.id == id)?;
        let e = record(&b.edges, |e| e.id == c.edge)?;
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            return Err(unsupported(
                "a planar rim edge lost its literal rational master",
            ));
        };
        let (min, max) = curve.domain();
        let reverse = c.orientation == Orientation::Reversed;
        if c.twin.is_some()
            || reverse != hole
            || e.domain != (ParameterRange { min, max })
            || c.pcurve != chart(frame, curve, reverse)?
        {
            return Err(unsupported(
                "directed planar pcurve does not retain its entire rational master",
            ));
        }
        let p = record(&b.vertices, |v| v.id == e.start)?;
        let z = record(&b.vertices, |v| v.id == e.end)?;
        if curve.control_points.first().map(|q| q.pos) != Some(p.position)
            || curve.control_points.last().map(|q| q.pos) != Some(z.position)
        {
            return Err(unsupported(
                "rational rim endpoint differs from its actual vertex",
            ));
        }
        curves.push(curve.clone());
        vertices.push((e.start.clone(), e.end.clone()));
    }
    if hole {
        curves.reverse();
        vertices.reverse();
    }
    if !(0..4).all(|i| vertices[i].1 == vertices[(i + 1) % 4].0) {
        return Err(unsupported(
            "native rational rim does not close by its vertex owners",
        ));
    }
    let q = Quadrants::read(&curves, t)?;
    // A hole still needs clearance inside its inherited rectangle.
    // A standalone disk may instead use the tight, attained rim bounds.
    // Older checkpoints with the strictly enclosing cutter domain still
    // validate; they are not silently normalized during STEP exchange.
    if hole || f.domain != q.uv_domain(frame)? {
        q.enclosed(frame, f.domain, t)?;
    }
    Ok(PlanarRim {
        frame,
        radius: q.radius,
        middle_weight: q.weight,
        curves,
        hole,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment};

    #[test]
    fn original_rectangle_vertex_is_part_of_the_product_certificate() {
        let frame = Plane {
            origin: Vec3::new(-0.5, 0., 0.75),
            ..Plane::xy()
        };
        let points = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
        let cutter = create_planar_srf(
            BodyId("cutter".into()),
            &PlanarProfile {
                frame,
                outer: (0..4)
                    .map(|i| ProfileSegment::Line {
                        start: points[i],
                        end: points[(i + 1) % 4],
                    })
                    .collect(),
                holes: vec![],
            },
            1e-9,
        )
        .unwrap();
        let expected = [
            Vec3::new(0., 0., 0.75),
            Vec3::new(-0.5, 0.5, 0.75),
            Vec3::new(-1., 0., 0.75),
            Vec3::new(-0.5, -0.5, 0.75),
        ];
        let corners = [
            Vec3::new(0., 0.5, 0.75),
            Vec3::new(-1., 0.5, 0.75),
            Vec3::new(-1., -0.5, 0.75),
            Vec3::new(0., -0.5, 0.75),
        ];
        let masters = (0..4)
            .map(|i| {
                let a = i as f64 * 0.25;
                let z = a + 0.25;
                crate::NurbsCurve::new(
                    2,
                    vec![a, a, a, z, z, z],
                    vec![
                        crate::ControlPoint::new(expected[i], 1.),
                        crate::ControlPoint::new(corners[i], 0.7071067811865476),
                        crate::ControlPoint::new(expected[(i + 1) % 4], 1.),
                    ],
                    false,
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        let plane = Rectangle::read(&cutter, &cutter.faces[0].id, 1e-9).unwrap();
        let [disk, mut surround] = plane
            .products(
                [BodyId("disk".into()), BodyId("remainder".into())],
                &masters,
                1e-9,
            )
            .unwrap();
        assert_eq!(verify_planar_product(&disk, 1e-9).unwrap().curves, masters);
        assert_eq!(
            verify_planar_product(&surround, 1e-9).unwrap().curves,
            masters
        );

        // Keep all analytical line masters, UV trims, domains, units, IDs
        // and connectivity unchanged; move solely one inherited vertex.
        // A topology-only checker cannot see the geometric inconsistency.
        let inherited = &cutter.edges[0].start;
        surround
            .vertices
            .iter_mut()
            .find(|v| &v.id == inherited)
            .unwrap()
            .position
            .x += 0.0625;
        let result = verify_planar_product(&surround, 1e-9);
        assert!(matches!(result, Err(e) if e.to_string().contains("original line endpoint")));
    }
}

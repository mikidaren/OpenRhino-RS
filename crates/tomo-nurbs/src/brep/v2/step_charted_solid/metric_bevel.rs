//! Narrow STEP witness for a genuinely skew, equal-setback chamfered
//! translated planar prism. Its standard line masters, vertices and owner
//! pcurves are independent authored records; no point is replaced by a chord.
use super::*;

const TOL: f64 = 1e-9;

pub(super) fn hint(b: &BrepBodyV2) -> bool {
    let shape = matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        && (
            b.faces.len(),
            b.loops.len(),
            b.vertices.len(),
            b.edges.len(),
            b.coedges.len(),
        ) == (7, 7, 10, 15, 30)
        && b.faces.iter().all(|f| {
            matches!(f.surface, Surface3D::Plane { .. })
                && f.outer_loop.is_some()
                && f.inner_loops.is_empty()
        })
        && b.edges
            .iter()
            .all(|e| e.domain == UNIT && matches!(e.curve, Curve3D::Line { .. }))
        && b.coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { domain, .. } if domain == UNIT));
    if !shape {
        return false;
    }
    let ends: Vec<_> = b
        .faces
        .iter()
        .filter_map(|f| {
            if b.loops
                .iter()
                .any(|l| Some(&l.id) == f.outer_loop.as_ref() && l.coedges.len() == 5)
            {
                let Surface3D::Plane { frame } = f.surface else {
                    unreachable!()
                };
                Some(frame)
            } else {
                None
            }
        })
        .collect();
    matches!(ends.as_slice(), [a,z] if a.normal == z.normal
        && (z.origin - a.origin).cross(a.normal).length() > TOL)
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

// These are roundoff upper bounds for the short affine evaluations, not
// extra model tolerances. Account for the baked datum in the bound without
// ever loosening the same native length limit.
fn gap(a: Vec3, b: Vec3) -> f64 {
    let d = a - b;
    (d.x.abs() + d.y.abs() + d.z.abs() + 8. * f64::EPSILON * (d.x.abs() + d.y.abs() + d.z.abs()))
        .next_up()
}

fn translation_fits(p: Vec3, q: Vec3, a: Vec3, z: Vec3) -> bool {
    let magnitude: f64 = [p, q, a, z].into_iter().flat_map(xyz).map(f64::abs).sum();
    (gap(q - p, z - a) + 8. * f64::EPSILON * magnitude).next_up() <= TOL
}

fn plane(p: Vec3, frame: Plane) -> (f64, f64) {
    let dist = (p - frame.origin).dot(frame.normal);
    let magnitude: f64 = xyz(p)
        .into_iter()
        .zip(xyz(frame.origin))
        .zip(xyz(frame.normal))
        .map(|((p, o), n)| (p.abs() + o.abs()) * n.abs())
        .sum();
    (dist, (32. * f64::EPSILON * magnitude).next_up())
}

fn lies_on(p: Vec3, frame: Plane) -> bool {
    let (d, e) = plane(p, frame);
    (d.abs() + e).next_up() <= TOL
}

fn lift_fits(p: Vec3, uv: [f64; 2], frame: Plane) -> bool {
    let [u, v] = uv;
    let magnitude: f64 = xyz(frame.origin)
        .into_iter()
        .zip(xyz(frame.x_axis))
        .zip(xyz(frame.y_axis))
        .map(|((o, x), y)| o.abs() + (u * x).abs() + (v * y).abs())
        .sum();
    (gap(frame.point_at(u, v), p) + 24. * f64::EPSILON * magnitude).next_up() <= TOL
}

struct FaceRing<'a> {
    face: &'a Face,
    frame: Plane,
    ring: Vec<VertexId>,
    edges: BTreeSet<EdgeId>,
}

fn vertex_sides(face: &FaceRing<'_>, p: Vec3) -> (f64, f64) {
    let (s, e) = plane(p, face.frame);
    match face.face.orientation {
        Orientation::Forward => (s, e),
        Orientation::Reversed => (-s, e),
    }
}

fn witnessed_bevel(
    end: &FaceRing<'_>,
    sides: &[&FaceRing<'_>],
    positions: &BTreeMap<VertexId, Vec3>,
    d: Vec3,
) -> bool {
    let unit = d.normalize();
    let perimeter = &end.ring;
    let n = perimeter.len();
    (0..n).any(|i| {
        let id0 = &perimeter[i];
        let id1 = &perimeter[(i + 1) % n];
        let p = positions[id0];
        let q = positions[id1];
        let a = p - positions[&perimeter[(i + n - 1) % n]];
        let z = positions[&perimeter[(i + 2) % n]] - q;
        let w = q - p;
        let normal = end.frame.normal;
        let det = a.cross(z).dot(normal);
        if !det.is_finite() || det.abs() <= TOL * (a.length() + z.length()) {
            return false;
        }
        let u = w.cross(z).dot(normal) / det;
        let v = a.cross(w).dot(normal) / det;
        if !(u > 0. && v > 0.) {
            return false;
        }
        let first_setback = (a * u).cross(unit).length();
        let second_setback = (z * v).cross(unit).length();
        let corner = p + a * u;
        if first_setback <= TOL
            || second_setback <= TOL
            || (first_setback - second_setback).abs() > TOL
            || gap(corner, q - z * v) > TOL
        {
            return false;
        }
        // The two adjacent true side planes extend to a common original
        // corner; exactly this candidate support removes it.
        sides.iter().all(|s| {
            let (d, error) = vertex_sides(s, corner);
            if s.ring.contains(id0) && s.ring.contains(id1) {
                d - error > TOL
            } else {
                d + error <= TOL
            }
        })
    })
}

pub(super) fn certify(b: &BrepBodyV2) -> R<()> {
    check(hint(b), "not one bounded slanted planar bevel shell")?;
    validate::validate_planar_outer_records(b, TOL)?;

    let vertices: BTreeMap<_, _> = b
        .vertices
        .iter()
        .map(|v| (v.id.clone(), v.position))
        .collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let mut faces = Vec::new();
    for f in &b.faces {
        let Surface3D::Plane { frame } = f.surface else {
            unreachable!()
        };
        RigidPlacement::try_from(frame)?;
        let mut ring = FaceRing {
            face: f,
            frame,
            ring: Vec::new(),
            edges: BTreeSet::new(),
        };
        for id in &loops[f.outer_loop.as_ref().unwrap()].coedges {
            let c = coedges[id];
            let e = edges[&c.edge];
            let Curve3D::Line { start, end } = e.curve else {
                unreachable!()
            };
            let PCurve2D::Line {
                start: uv0,
                end: uv1,
                ..
            } = c.pcurve
            else {
                unreachable!()
            };
            let (v0, v1, p, q) = if c.orientation == Orientation::Forward {
                (&e.start, &e.end, start, end)
            } else {
                (&e.end, &e.start, end, start)
            };
            // Both affine owner traces and both authored vertex records
            // must certify on the unchanged 3D line at its actual ends.
            check(
                gap(vertices[v0], p) <= TOL
                    && gap(vertices[v1], q) <= TOL
                    && lies_on(p, frame)
                    && lies_on(q, frame)
                    && lift_fits(p, uv0, frame)
                    && lift_fits(q, uv1, frame)
                    && lift_fits(vertices[v0], uv0, frame)
                    && lift_fits(vertices[v1], uv1, frame),
                "metric bevel master, vertex or directed owner trim disagrees",
            )?;
            ring.ring.push(v0.clone());
            check(
                ring.edges.insert(e.id.clone()),
                "reused metric bevel face edge",
            )?;
        }

        for (v, &p) in &vertices {
            if ring.ring.contains(v) {
                check(
                    lies_on(p, frame),
                    "metric bevel owner vertex is off its plane",
                )?;
            } else {
                let (d, e) = vertex_sides(&ring, p);
                check(
                    d + e < -TOL,
                    "metric bevel does not own a strict convex support",
                )?;
            }
        }
        faces.push(ring);
    }

    let ends: Vec<_> = faces.iter().filter(|f| f.ring.len() == 5).collect();
    let [a, z] = ends.as_slice() else {
        return Err(err("metric bevel does not have two pentagonal end trims"));
    };
    let sides: Vec<_> = faces.iter().filter(|f| f.ring.len() == 4).collect();
    check(
        sides.len() == 5
            && a.frame.x_axis == z.frame.x_axis
            && a.frame.y_axis == z.frame.y_axis
            && a.frame.normal == z.frame.normal
            && a.face.orientation != z.face.orientation,
        "metric bevel end charts are not two translated planar caps",
    )?;
    let d = z.frame.origin - a.frame.origin;
    check(
        d.dot(a.frame.normal).abs() > TOL && d.cross(a.frame.normal).length() > TOL,
        "metric bevel requires actual slanted translation",
    )?;
    let a_vertices: BTreeSet<_> = a.ring.iter().cloned().collect();
    let z_vertices: BTreeSet<_> = z.ring.iter().cloned().collect();
    check(
        a_vertices.is_disjoint(&z_vertices)
            && a_vertices.len() + z_vertices.len() == vertices.len(),
        "metric bevel cap vertices do not partition the source shell",
    )?;
    let mut rails = BTreeMap::<VertexId, VertexId>::new();
    let mut opposite = BTreeSet::new();
    for e in &b.edges {
        if a.edges.contains(&e.id) || z.edges.contains(&e.id) {
            continue;
        }
        let (p, q) = if a_vertices.contains(&e.start) {
            (&e.start, &e.end)
        } else {
            (&e.end, &e.start)
        };
        check(
            a_vertices.contains(p)
                && z_vertices.contains(q)
                && translation_fits(vertices[p], vertices[q], a.frame.origin, z.frame.origin)
                && rails.insert(p.clone(), q.clone()).is_none()
                && opposite.insert(q.clone()),
            "metric bevel rail is not the authored cap translation",
        )?;
    }
    check(
        rails.len() == 5,
        "metric bevel is missing a translated rail",
    )?;
    for side in &sides {
        let [ea] = side.edges.intersection(&a.edges).collect::<Vec<_>>()[..] else {
            return Err(err(
                "metric bevel side does not own one actual edge on the first cap",
            ));
        };
        let [ez] = side.edges.intersection(&z.edges).collect::<Vec<_>>()[..] else {
            return Err(err(
                "metric bevel side does not own one actual edge on the second cap",
            ));
        };
        let [ea, ez] = [edges[ea], edges[ez]];
        let (p, q) = (&rails[&ea.start], &rails[&ea.end]);
        check(
            (p == &ez.start && q == &ez.end) || (q == &ez.start && p == &ez.end),
            "metric bevel side does not join corresponding cap edges",
        )?;
    }
    check(
        witnessed_bevel(a, &sides, &vertices, d),
        "no equal-setback plane at the owned translated prism corner",
    )
}

#[cfg(test)]
#[path = "metric_bevel_tests.rs"]
mod tests;

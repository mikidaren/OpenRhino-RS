//! Nested translated line prisms. The finite cap contours, not
//! the infinite side support halfspaces, certify a concave material cavity.
//! This is a verification path: no topology or chart is repaired.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
type P = [f64; 2];
type R<T> = Result<T, BrepV2Error>;

#[path = "nested_line_prism_rails.rs"]
mod rails;

fn refused(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "nested_line_prism",
        reason: reason.into(),
    }
}
fn xy(v: Vec3) -> P {
    [v.x, v.y]
}
fn cross(a: P, b: P, c: P) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn segments(r: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    r.iter().copied().zip(r.iter().copied().cycle().skip(1))
}
fn inside(p: P, r: &[P]) -> bool {
    segments(r)
        .filter(|&(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && (cross(a, b, p) > 0.) == (b[1] > a[1]))
        .count()
        % 2
        == 1
}
fn apart(a: P, b: P, c: P, d: P, t: f64) -> bool {
    if (0..2).any(|i| a[i].max(b[i]) + t < c[i].min(d[i]) || c[i].max(d[i]) + t < a[i].min(b[i])) {
        return true;
    }
    let side = |a, b, c, d| {
        let m = cross(a, b, c);
        let n = cross(a, b, d);
        let k = dist(a, b) * t;
        m.min(n) > k || m.max(n) < -k
    };
    side(a, b, c, d) || side(c, d, a, b)
}
fn near_segment(p: P, a: P, b: P, t: f64) -> bool {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let x = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0., 1.);
    dist(p, [a[0] + x * d[0], a[1] + x * d[1]]) <= t
}
fn lin(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

struct Profile {
    ring: Vec<P>,
    holes: Vec<Vec<P>>,
    walls: Vec<FaceId>,
    base: FaceId,
    top: FaceId,
    lo: f64,
    hi: f64,
}
fn profile(body: &BrepBodyV2, t: f64) -> R<Profile> {
    if !matches!(body.shells.as_slice(),[shell] if shell.kind==ShellKind::Outer)
        || body.faces.iter().any(|f| !f.inner_loops.is_empty())
        || body
            .edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(refused("requires one closed line prism with simple caps"));
    }
    super::validate(body, t)?;
    let vertices: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let uses: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let mut caps = Vec::new();
    let mut sides = Vec::new();
    let scale = vertices
        .values()
        .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
        .fold(0., f64::max);
    if !scale.is_finite() || 256. * f64::EPSILON * scale > t {
        return Err(refused(
            "local coordinate precision exceeds prism tolerance",
        ));
    }
    for f in &body.faces {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(refused("expected planar supports"));
        };
        let n = frame.normal
            * if f.orientation == Orientation::Forward {
                1.
            } else {
                -1.
            };
        let r = f
            .outer_loop
            .as_ref()
            .and_then(|id| loops.get(id))
            .ok_or_else(|| refused("missing face boundary"))?;
        let points = r
            .coedges
            .iter()
            .map(|id| {
                let c = uses[id];
                let e = edges[&c.edge];
                vertices[if c.orientation == Orientation::Forward {
                    &e.start
                } else {
                    &e.end
                }]
            })
            .collect::<Vec<_>>();
        if (n.z.abs() - 1.).abs() < 1e-12 && n.x.abs() + n.y.abs() < 1e-12 {
            let z = points[0].z;
            if points.iter().any(|p| (p.z - z).abs() > t) {
                return Err(refused("cap is not perpendicular to extrusion direction"));
            }
            caps.push((
                f.id.clone(),
                z,
                n.z,
                points.iter().copied().map(xy).collect::<Vec<_>>(),
            ));
        } else if n.z.abs() < 1e-12 && points.len() == 4 {
            sides.push((f.id.clone(), n, points));
        } else {
            return Err(refused("requires matching planar side quads"));
        }
    }
    caps.sort_by(|a, b| a.1.total_cmp(&b.1));
    let [(base, lo, down, low), (top, hi, up, high)] = caps.as_slice() else {
        return Err(refused("requires exactly two cap planes"));
    };
    if *down >= 0.
        || *up <= 0.
        || hi - lo <= t
        || low.len() != high.len()
        || sides.len() != low.len()
    {
        return Err(refused("prism caps are not opposing equal rings"));
    }
    let mut ring = low.clone();
    if segments(&ring)
        .map(|(a, b)| cross(ring[0], a, b))
        .sum::<f64>()
        < 0.
    {
        ring.reverse();
    }
    if !((0..ring.len())
        .any(|k| (0..ring.len()).all(|i| dist(ring[i], high[(k + i) % ring.len()]) <= t))
        || (0..ring.len()).any(|k| {
            (0..ring.len()).all(|i| dist(ring[i], high[(k + ring.len() - i) % ring.len()]) <= t)
        }))
    {
        return Err(refused("cap rings are not one perpendicular translation"));
    }
    let mut walls = Vec::new();
    let mut owned = BTreeSet::new();
    for (p, q) in segments(&ring) {
        let d = dist(p, q);
        if d <= t {
            return Err(refused("collapsed prism side"));
        }
        let n = Vec3::new((q[1] - p[1]) / d, (p[0] - q[0]) / d, 0.);
        let corners = [
            Vec3::new(p[0], p[1], *lo),
            Vec3::new(q[0], q[1], *lo),
            Vec3::new(p[0], p[1], *hi),
            Vec3::new(q[0], q[1], *hi),
        ];
        let (id, _, _) = sides
            .iter()
            .find(|(_, normal, points)| {
                normal.dot(n) > 1. - 1e-10
                    && corners
                        .iter()
                        .all(|v| points.iter().any(|w| v.distance(*w) <= t))
            })
            .ok_or_else(|| refused("cap edge lacks a real matching side"))?;
        if !owned.insert(id) {
            return Err(refused("side owns multiple cap edges"));
        }
        walls.push(id.clone());
    }
    Ok(Profile {
        ring,
        holes: Vec::new(),
        walls,
        base: base.clone(),
        top: top.clone(),
        lo: *lo,
        hi: *hi,
    })
}

/// Preserve the previously authored aperture in material space. With
/// disjoint boundaries, the two point-in-ring queries distinguish the
/// three possible relative positions (strictly inside, outside, enclosing).
fn aperture_clearance(host: &Profile, cavity: &Profile, margin: f64, t: f64) -> R<()> {
    use crate::brep::v2::sweep_extrude::{validate_profile_rings, PlanarProfile, ProfileSegment};
    let apart_rings = |a: &[P], b: &[P]| {
        segments(a).all(|(p, q)| segments(b).all(|(u, v)| apart(p, q, u, v, margin)))
    };
    let lines = |r: &[P]| {
        segments(r)
            .map(|(start, end)| ProfileSegment::Line { start, end })
            .collect()
    };
    for hole in &host.holes {
        if !apart_rings(&cavity.ring, hole) || inside(cavity.ring[0], hole) {
            return Err(refused("cavity contour enters an existing aperture"));
        }
        if inside(hole[0], &cavity.ring)
            && !cavity.holes.iter().any(|expanded| {
                apart_rings(expanded, hole)
                    && validate_profile_rings(
                        &PlanarProfile {
                            frame: tomo_geom::Plane::xy(),
                            outer: lines(expanded),
                            holes: vec![lines(hole)],
                        },
                        t,
                    )
                    .is_ok()
            })
        {
            return Err(refused("cavity material crosses an existing aperture"));
        }
    }
    Ok(())
}

/// Containment of two actual translated cap polygons. Every finite retained
/// outer rail must clear every inner rail. Selected stationary side rails
/// may meet the inner cap only along the true finite face; splitting inner
/// segments at their support lines certifies that no interval exits material.
pub(in crate::brep::v2) fn clearance(
    outer: &BrepBodyV2,
    inner: &BrepBodyV2,
    selected: &BTreeSet<FaceId>,
    t: f64,
) -> R<()> {
    if outer.placement != inner.placement {
        return Err(refused("cavity and host must share the same local frame"));
    }
    let (a, b) = match (profile(outer, t), profile(inner, t)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => rails::profiles(outer, inner, t).ok_or(e)?,
    };
    let margin = (8. * t).next_up();
    let gap = |q: f64, p: f64, id: &FaceId| {
        if selected.contains(id) {
            (q - p).abs() <= t
        } else {
            (q - p).next_down() > margin
        }
    };
    if !gap(b.lo, a.lo, &a.base) || !gap(a.hi, b.hi, &a.top) {
        return Err(refused("cavity cap crosses or touches a retained exterior"));
    }
    let sides = segments(&a.ring).zip(&a.walls).collect::<Vec<_>>();
    for ((p, q), id) in &sides {
        if selected.contains(*id) {
            let i = b
                .walls
                .iter()
                .position(|x| x == *id)
                .ok_or_else(|| refused("stationary side lost its ownership"))?;
            if ![b.ring[i], b.ring[(i + 1) % b.ring.len()]]
                .into_iter()
                .all(|v| near_segment(v, *p, *q, t))
            {
                return Err(refused("cavity opening is not within its finite side"));
            }
        } else if segments(&b.ring).any(|(v, w)| !apart(*p, *q, v, w, margin)) {
            return Err(refused(
                "cavity contour crosses or touches a retained exterior",
            ));
        }
    }
    let contained = |v: P| {
        inside(v, &a.ring)
            || sides
                .iter()
                .any(|((p, q), id)| selected.contains(*id) && near_segment(v, *p, *q, t))
    };
    for (p, q) in segments(&b.ring) {
        let mut stops = vec![0., 1.];
        for ((u, v), id) in &sides {
            if !selected.contains(*id) {
                continue;
            }
            let x = cross(*u, *v, p);
            let y = cross(*u, *v, q);
            if x.is_finite() && y.is_finite() && x.signum() != y.signum() && x != 0. && y != 0. {
                let at = x / (x - y);
                if at > 0. && at < 1. {
                    stops.push(at);
                }
            }
        }
        stops.sort_by(f64::total_cmp);
        if !stops.iter().all(|&s| contained(lin(p, q, s)))
            || !stops
                .windows(2)
                .all(|w| contained(lin(p, q, (w[0] + w[1]) * 0.5)))
        {
            return Err(refused(
                "cavity contour exits the concave material footprint",
            ));
        }
    }
    aperture_clearance(&a, &b, margin, t)
}

pub(super) fn candidate(body: &BrepBodyV2) -> bool {
    body.shells.len() == 2
        && body
            .shells
            .iter()
            .any(|s| s.kind == ShellKind::Outer && s.faces.len() >= 8)
        && body
            .shells
            .iter()
            .any(|s| s.kind == ShellKind::Void && s.faces.len() >= 8)
        && body
            .faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
}

fn component(body: &BrepBodyV2, index: usize) -> R<BrepBodyV2> {
    let mut c = body.clone();
    c.shells = vec![body.shells[index].clone()];
    let ids: BTreeSet<_> = c.shells[0].faces.iter().cloned().collect();
    c.faces.retain(|f| ids.contains(&f.id));
    let ids: BTreeSet<_> = c
        .faces
        .iter()
        .flat_map(|f| f.outer_loop.iter().chain(&f.inner_loops))
        .cloned()
        .collect();
    c.loops.retain(|l| ids.contains(&l.id));
    let ids: BTreeSet<_> = c
        .loops
        .iter()
        .flat_map(|l| l.coedges.iter())
        .cloned()
        .collect();
    c.coedges.retain(|u| ids.contains(&u.id));
    let ids: BTreeSet<_> = c.coedges.iter().map(|u| u.edge.clone()).collect();
    c.edges.retain(|e| ids.contains(&e.id));
    let ids: BTreeSet<_> = c
        .edges
        .iter()
        .flat_map(|e| [e.start.clone(), e.end.clone()])
        .collect();
    c.vertices.retain(|v| ids.contains(&v.id));
    if c.shells[0].kind == ShellKind::Void {
        let invert = |o| {
            if o == Orientation::Forward {
                Orientation::Reversed
            } else {
                Orientation::Forward
            }
        };
        c.shells[0].kind = ShellKind::Outer;
        for f in &mut c.faces {
            f.orientation = invert(f.orientation);
        }
        for l in &mut c.loops {
            l.coedges.reverse();
        }
        for u in &mut c.coedges {
            u.orientation = invert(u.orientation);
            let PCurve2D::Line { start, end, .. } = &mut u.pcurve else {
                return Err(refused("nonlinear void trim"));
            };
            std::mem::swap(start, end);
        }
    }
    Ok(c)
}

pub(super) fn certify(body: &BrepBodyV2, t: f64) -> R<()> {
    if !candidate(body) {
        return Err(refused("requires two bounded nested line prisms"));
    }
    let outer = body
        .shells
        .iter()
        .position(|s| s.kind == ShellKind::Outer)
        .unwrap();
    clearance(
        &component(body, outer)?,
        &component(body, 1 - outer)?,
        &BTreeSet::new(),
        t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        fillet::shell_offset::shell_solid,
        measure::measure,
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    };
    use tomo_geom::Plane;

    #[test]
    fn sealed_perforated_shell_keeps_two_real_genus_one_boundaries() {
        let t = 1e-9;
        let rectangle = |x, y, width, depth| {
            segments(&[
                [x, y],
                [x + width, y],
                [x + width, y + depth],
                [x, y + depth],
            ])
            .map(|(start, end)| ProfileSegment::Line { start, end })
            .collect::<Vec<_>>()
        };
        let make = |name: &str, z, h, outer, holes| {
            create_extrude_profile(
                BodyId(name.into()),
                &PlanarProfile {
                    frame: Plane {
                        origin: Vec3::new(0., 0., z),
                        ..Plane::xy()
                    },
                    outer,
                    holes,
                },
                Vec3::new(0., 0., h),
                t,
            )
            .unwrap()
        };
        let host = make(
            "annular-stock",
            0.,
            0.33,
            rectangle(0., 0., 6.7, 3.4),
            vec![rectangle(1.2, 0.71, 0.91, 1.43)],
        );
        let out = shell_solid(&host, ShellId("annular-cavity".into()), 0.023, t)
            .unwrap()
            .body;
        certify(&out, t).unwrap();
        assert_eq!(out.shells[0], host.shells[0]);
        assert_eq!(out.shells[1].kind, ShellKind::Void);
        for i in 0..2 {
            let shell = component(&out, i).unwrap();
            let chi = shell.vertices.len() as isize - shell.edges.len() as isize
                + shell
                    .faces
                    .iter()
                    .map(|f| 1 - f.inner_loops.len() as isize)
                    .sum::<isize>();
            assert_eq!(chi, 0);
        }
        let m = measure(&out).unwrap();
        // Independent annular-prism subtraction; OCCT yields the same two
        // closed shells, signed volume, surface area and center of mass.
        assert!((m.volume - 1.15053636).abs() < 1e-9);
        assert!((m.area - 100.04664).abs() < 1e-9);
        assert!(
            m.centroid
                .distance(Vec3::new(3.3922655201613967, 1.7068572377842974, 0.165))
                < 1e-9
        );

        // The body itself is valid and its outer contour is strictly inside
        // the stock. Its missing aperture would still invade a real void.
        let wrong = make(
            "filled-aperture",
            0.023,
            0.284,
            rectangle(0.023, 0.023, 6.654, 3.354),
            vec![],
        );
        assert!(
            matches!(clearance(&host,&wrong,&BTreeSet::new(),t),Err(BrepV2Error::UnsupportedGeometry{reason,..})
            if reason=="cavity material crosses an existing aperture")
        );
    }

    #[test]
    fn sealed_concave_void_never_certifies_notch_crossing_or_wrong_orientation() {
        let xy = [[0., 0.], [6., 0.], [6., 2.], [2., 2.], [2., 5.], [0., 5.]];
        let stock = create_extrude_profile(
            BodyId("clearance-stock".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: xy
                    .iter()
                    .zip(xy.iter().cycle().skip(1))
                    .map(|(&start, &end)| ProfileSegment::Line { start, end })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 3.),
            1e-9,
        )
        .unwrap();
        let result = shell_solid(&stock, ShellId("actual-cavity".into()), 0.25, 1e-9)
            .unwrap()
            .body;
        certify(&result, 1e-9).unwrap();
        // All corners stay strictly inside the outer AABB, but the
        // extended lower bar crosses the reentrant notch. A bounding-box
        // containment shortcut would wrongly accept this real line prism.
        let bad_ring = [
            [0.25, 0.25],
            [5.75, 0.25],
            [5.75, 2.5],
            [1.75, 2.5],
            [1.75, 4.75],
            [0.25, 4.75],
        ];
        let separate = create_extrude_profile(
            BodyId("notch-crossing-cavity".into()),
            &PlanarProfile {
                frame: Plane {
                    origin: Vec3::new(0., 0., 0.25),
                    ..Plane::xy()
                },
                outer: bad_ring
                    .iter()
                    .zip(bad_ring.iter().cycle().skip(1))
                    .map(|(&start, &end)| ProfileSegment::Line { start, end })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 2.5),
            1e-9,
        )
        .unwrap();
        assert_eq!(separate.placement, stock.placement);
        assert!(separate
            .vertices
            .iter()
            .all(|v| v.position.z > 0. && v.position.z < 3.));
        super::super::validate(&separate, 1e-9).unwrap();
        assert!(clearance(&stock, &separate, &BTreeSet::new(), 1e-9).is_err());
        assert!(crate::brep::v2::boolean::ops::void_difference(&stock, &separate, 1e-9).is_err());
        let mut invalid = result.clone();
        let inner = component(&result, 1).unwrap();
        let face_ids: BTreeSet<_> = inner.faces.iter().map(|f| f.id.clone()).collect();
        let edge_ids: BTreeSet<_> = inner.edges.iter().map(|e| e.id.clone()).collect();
        let vertex_ids: BTreeSet<_> = inner.vertices.iter().map(|v| v.id.clone()).collect();
        // Translate the complete cavity (all actual masters/planes, UV
        // parameters unchanged). It is still individually valid but enters
        // the missing upper-right volume of the L.
        let step = Vec3::new(1.25, 0.5, 0.);
        for f in &mut invalid.faces {
            if face_ids.contains(&f.id) {
                if let Surface3D::Plane { frame } = &mut f.surface {
                    frame.origin = frame.origin + step;
                }
            }
        }
        for e in &mut invalid.edges {
            if edge_ids.contains(&e.id) {
                if let Curve3D::Line { start, end } = &mut e.curve {
                    *start = *start + step;
                    *end = *end + step;
                }
            }
        }
        for v in &mut invalid.vertices {
            if vertex_ids.contains(&v.id) {
                v.position = v.position + step;
            }
        }
        assert!(super::super::validate(&component(&invalid, 1).unwrap(), 1e-9).is_ok());
        assert!(certify(&invalid, 1e-9).is_err());
        assert!(super::super::validate(&invalid, 1e-9).is_err());
        assert!(measure(&invalid).is_err());
    }
    #[test]
    fn concave_cavity_mass_is_stable_under_tangential_uv_reparameterization() {
        let ring = [[0., 0.], [6., 0.], [6., 2.], [2., 2.], [2., 5.], [0., 5.]];
        let host = create_extrude_profile(
            BodyId("tangent-chart-stock".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: ring
                    .iter()
                    .zip(ring.iter().cycle().skip(1))
                    .map(|(&start, &end)| ProfileSegment::Line { start, end })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 3.),
            1e-9,
        )
        .unwrap();
        let shell = shell_solid(&host, ShellId("cavity".into()), 0.25, 1e-9)
            .unwrap()
            .body;
        let expected = measure(&shell).unwrap();
        let mut same = shell.clone();
        let face = same.faces.iter_mut().find(|f| f.id.0 == "top").unwrap();
        let Surface3D::Plane { frame } = &mut face.surface else {
            panic!("expected planar cap")
        };
        // This changes only the UV origin, not the actual face, its line
        // masters or vertices. Binary quarter-metre coordinates stay exact.
        let shift = 1e12;
        frame.origin = frame.origin + frame.x_axis * shift;
        face.domain.u.min -= shift;
        face.domain.u.max -= shift;
        let lp = same
            .loops
            .iter()
            .find(|l| Some(&l.id) == face.outer_loop.as_ref())
            .unwrap();
        for co in &mut same.coedges {
            if lp.coedges.contains(&co.id) {
                let PCurve2D::Line { start, end, .. } = &mut co.pcurve else {
                    panic!("expected line trim")
                };
                start[0] -= shift;
                end[0] -= shift;
            }
        }
        assert_eq!(same.vertices, shell.vertices);
        assert_eq!(same.edges, shell.edges);
        super::super::validate(&same, 1e-9).unwrap();
        let actual = measure(&same).unwrap();
        assert!((actual.volume - expected.volume).abs() < 1e-10);
        assert!((actual.area - expected.area).abs() < 1e-10);
        assert!(actual.centroid.distance(expected.centroid) < 1e-10);
    }
}

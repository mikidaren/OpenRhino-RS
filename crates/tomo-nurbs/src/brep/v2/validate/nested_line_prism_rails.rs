//! A translated prism's finite section comes from real cap/side incidence,
//! not a preferred coordinate axis. Projection perpendicular to its rails
//! preserves distances to the side supports; cap height is tested separately.
use super::{segments, Profile, P};
use crate::brep::v2::{
    validate, BrepBodyV2, Curve3D, EdgeId, FaceId, Orientation, ShellKind, Surface3D, VertexId,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

struct Ring<'a> {
    edges: Vec<&'a EdgeId>,
    vertices: Vec<&'a VertexId>,
}

struct FaceRings<'a> {
    id: &'a FaceId,
    normal: Vec3,
    rings: Vec<Ring<'a>>,
}

type Owner = (usize, usize, usize); // face, ring, edge

struct Cell<'a> {
    faces: Vec<FaceRings<'a>>,
    points: BTreeMap<&'a VertexId, Vec3>,
    owners: BTreeMap<&'a EdgeId, Vec<Owner>>,
}

struct RailRing<'a> {
    low: Vec<Vec3>,
    high: Vec<Vec3>,
    walls: Vec<&'a FaceId>,
}

struct RailPair<'a> {
    base: &'a FaceId,
    top: &'a FaceId,
    rings: Vec<RailRing<'a>>,
    cap_normal: Vec3,
    displacement: Vec3,
}

impl<'a> Cell<'a> {
    fn new(body: &'a BrepBodyV2, t: f64) -> Option<Self> {
        if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
            || body
                .edges
                .iter()
                .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
        {
            return None;
        }
        validate::validate(body, t).ok()?;
        let points = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
        let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
        let uses: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
        let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
        let mut faces = Vec::new();
        let mut owners = BTreeMap::<_, Vec<_>>::new();
        for f in &body.faces {
            let Surface3D::Plane { frame } = f.surface else {
                return None;
            };
            let normal = if f.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            };
            let mut rings = Vec::new();
            for lid in std::iter::once(f.outer_loop.as_ref()?).chain(&f.inner_loops) {
                let mut ring = Ring {
                    edges: Vec::new(),
                    vertices: Vec::new(),
                };
                for (i, id) in loops.get(lid)?.coedges.iter().enumerate() {
                    let c = uses.get(id)?;
                    let e = edges.get(&c.edge)?;
                    ring.vertices
                        .push(if c.orientation == Orientation::Forward {
                            &e.start
                        } else {
                            &e.end
                        });
                    ring.edges.push(&e.id);
                    owners
                        .entry(&e.id)
                        .or_default()
                        .push((faces.len(), rings.len(), i));
                }
                rings.push(ring);
            }
            faces.push(FaceRings {
                id: &f.id,
                normal,
                rings,
            });
        }
        Some(Self {
            faces,
            points,
            owners,
        })
    }

    fn peer(&self, edge: &EdgeId, face: usize) -> Option<Owner> {
        match self.owners.get(edge)?.as_slice() {
            [a, b] if a.0 == face && b.0 != face => Some(*b),
            [a, b] if b.0 == face && a.0 != face => Some(*a),
            _ => None,
        }
    }

    fn pair(&self, cap: usize, t: f64) -> Option<RailPair<'a>> {
        let base = &self.faces[cap];
        let count = base.rings.iter().map(|r| r.vertices.len()).sum::<usize>();
        if count + 2 != self.faces.len() {
            return None;
        }
        let mut other = None;
        let mut occupied = BTreeSet::new();
        let mut matched_rings = BTreeSet::new();
        let mut rings = Vec::new();
        for (i, lo) in base.rings.iter().enumerate() {
            let n = lo.vertices.len();
            if n < 3 {
                return None;
            }
            let mut opposite_ring = None;
            let mut pairs = BTreeMap::new();
            let mut walls = Vec::with_capacity(n);
            for j in 0..n {
                let a = lo.vertices[j];
                let b = lo.vertices[(j + 1) % n];
                let (side, _, k) = self.peer(lo.edges[j], cap)?;
                let wall = &self.faces[side];
                let [quad] = wall.rings.as_slice() else {
                    return None;
                };
                if quad.vertices.len() != 4 || !occupied.insert(side) {
                    return None;
                }
                let (opposite, l, _) = self.peer(quad.edges[(k + 2) % 4], side)?;
                if opposite == cap
                    || other.replace(opposite).is_some_and(|old| old != opposite)
                    || opposite_ring.replace(l).is_some_and(|old| old != l)
                {
                    return None;
                }
                let q = |z| quad.vertices[(k + z) % 4];
                let (c, d) = if q(0) == a && q(1) == b {
                    (q(3), q(2))
                } else if q(0) == b && q(1) == a {
                    (q(2), q(3))
                } else {
                    return None;
                };
                for (from, to) in [(a, c), (b, d)] {
                    if pairs.insert(from, to).is_some_and(|old| old != to) {
                        return None;
                    }
                }
                walls.push(wall.id);
            }
            let l = opposite_ring?;
            let hi = &self.faces[other?].rings[l];
            // A through aperture stays a through aperture; match the actual
            // opposed cap ring owned by its side quads, not vector order.
            if (i == 0) != (l == 0)
                || !matched_rings.insert(l)
                || hi.vertices.len() != n
                || BTreeSet::from_iter(hi.vertices.iter().copied())
                    != BTreeSet::from_iter(pairs.values().copied())
            {
                return None;
            }
            let low = lo
                .vertices
                .iter()
                .map(|v| self.points.get(v).copied())
                .collect::<Option<Vec<_>>>()?;
            let high = lo
                .vertices
                .iter()
                .map(|v| self.points.get(pairs.get(v)?).copied())
                .collect::<Option<Vec<_>>>()?;
            rings.push(RailRing { low, high, walls });
        }
        let other = other?;
        let top = &self.faces[other];
        if occupied.contains(&other) || top.rings.len() != rings.len() {
            return None;
        }
        let displacement = rings[0].high[0] - rings[0].low[0];
        let length = displacement.length();
        let cap_normal = -base.normal;
        if !length.is_finite()
            || length <= t
            || cap_normal.dot(displacement) <= t
            || top.normal.dot(cap_normal) <= 0.
            || rings
                .iter()
                .flat_map(|r| r.low.iter().zip(&r.high))
                .any(|(&a, &b)| {
                    let d = b - a;
                    !bounded((d - displacement).length(), d.length() + length, t)
                })
        {
            return None;
        }
        Some(RailPair {
            base: base.id,
            top: top.id,
            rings,
            cap_normal,
            displacement,
        })
    }
}

// A guard on the actual local arithmetic residual, not on survey origin or
// exact dyadic quotients. Existing model tolerance is not widened.
fn bounded(residual: f64, scale: f64, t: f64) -> bool {
    let upper = residual.next_up() + (64. * f64::EPSILON * scale).next_up();
    upper.is_finite() && upper <= t
}

impl RailPair<'_> {
    fn profile(&self, chart: Plane, up: Vec3, t: f64) -> Option<Profile> {
        let project = |q: Vec3| [q.dot(chart.x_axis), q.dot(chart.y_axis)];
        let lo = (self.rings[0].low[0] - chart.origin).dot(up);
        let hi = (self.rings[0].high[0] - chart.origin).dot(up);
        if hi - lo <= t || up.dot(self.cap_normal) <= 0. {
            return None;
        }
        let mut projected = Vec::new();
        for original in &self.rings {
            let mut ring = Vec::with_capacity(original.low.len());
            for (&a, &b) in original.low.iter().zip(&original.high) {
                let a = a - chart.origin;
                let b = b - chart.origin;
                let length = a.length() + b.length();
                let [x, y] = project(a);
                let [u, v] = project(b);
                if !bounded((x - u).hypot(y - v), length, t)
                    || !bounded((a.dot(up) - lo).abs(), length, t)
                    || !bounded((b.dot(up) - hi).abs(), length, t)
                {
                    return None;
                }
                ring.push([x, y]);
            }
            let area = segments(&ring)
                .map(|(a, b)| super::cross(ring[0], a, b))
                .sum::<f64>();
            if !area.is_finite()
                || area == 0.
                || segments(&ring).any(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) <= t)
            {
                return None;
            }
            projected.push((ring, area < 0.));
        }
        let holes = projected
            .drain(1..)
            .map(|(r, _)| r)
            .collect::<Vec<Vec<P>>>();
        let (mut ring, reverse) = projected.pop()?;
        let mut walls = self.rings[0]
            .walls
            .iter()
            .map(|&id| id.clone())
            .collect::<Vec<_>>();
        if reverse {
            ring.reverse();
            walls.reverse();
            walls.rotate_left(1);
        }
        Some(Profile {
            ring,
            holes,
            walls,
            base: self.base.clone(),
            top: self.top.clone(),
            lo,
            hi,
        })
    }
}

pub(super) fn profiles(
    outer: &BrepBodyV2,
    inner: &BrepBodyV2,
    t: f64,
) -> Option<(Profile, Profile)> {
    let host = Cell::new(outer, t)?;
    let cavity = Cell::new(inner, t)?;
    for cap in 0..host.faces.len() {
        let Some(a) = host.pair(cap, t) else { continue };
        let chart = Plane::from_origin_normal(a.rings[0].low[0], a.displacement);
        let up = a.cap_normal;
        let Some(a) = a.profile(chart, up, t) else {
            continue;
        };
        for end in 0..cavity.faces.len() {
            if let Some(b) = cavity.pair(end, t).and_then(|b| b.profile(chart, up, t)) {
                return Some((a, b));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, ShellBoundaryV2, ShellSolidMemberV2},
        measure::measure,
        session::{session_document::AuthoredProfileV2, KernelSessionV2},
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
        BodyId, RigidPlacement,
    };

    const T: f64 = 1e-9;
    const L: [P; 6] = [
        [0., 0.],
        [6.23, 0.],
        [6.23, 1.58],
        [2.37, 1.58],
        [2.37, 4.25],
        [0., 4.25],
    ];

    fn lines(p: &[P]) -> Vec<ProfileSegment> {
        segments(p)
            .map(|(start, end)| ProfileSegment::Line { start, end })
            .collect()
    }

    #[test]
    fn oblique_l_aperture_uses_native_cap_and_rails_in_an_arbitrary_body_chart() {
        let id = BodyId("inclined-l".into());
        let mut s = KernelSessionV2::new("inclined-l-native").unwrap();
        let profile =
            Plane::from_origin_normal(Vec3::new(0.3, -1.7, 3.14159), Vec3::new(0.37, -0.46, 1.17));
        let displacement = profile.x_axis * 0.37 - profile.y_axis * 0.44 + profile.normal * 3.14159;
        s.execute(Cmd::ExtrudeProfile {
            id: id.clone(),
            profile: AuthoredProfileV2 {
                frame: RigidPlacement::try_from(profile).unwrap(),
                outer: lines(&L),
                holes: vec![],
            },
            displacement,
        })
        .unwrap();
        s.execute(Cmd::ShellSolids {
            members: vec![ShellSolidMemberV2 {
                body: id.clone(),
                inward_thickness: 0.173,
                boundary: ShellBoundaryV2::Open {
                    opening_faces: vec![FaceId("top".into())],
                },
            }],
        })
        .unwrap();
        let b = s.body(&EntityIdV2::from(&id)).unwrap();
        validate::validate(b, T).unwrap();
        assert!(matches!(b.shells.as_slice(),[shell] if shell.kind==ShellKind::Outer));
        assert!(b.coedges.iter().all(|c| c.twin.is_some()));
        let m = measure(b).unwrap();
        // Independent swept-section integration, also checked by OCCT on
        // the equivalent rigidly placed L section (no product tessellation).
        assert!((m.volume - 13.293270515948084).abs() < 1e-8);
        assert!((m.area - 157.33671043679502).abs() < 1e-8);
    }

    #[test]
    fn independently_valid_rails_cannot_certify_an_escaping_cavity() {
        let make = |name: &str, ring: &[P], origin: Vec3, d: Vec3| {
            create_extrude_profile(
                BodyId(name.into()),
                &PlanarProfile {
                    frame: Plane {
                        origin,
                        ..Plane::xy()
                    },
                    outer: lines(ring),
                    holes: vec![],
                },
                d,
                T,
            )
            .unwrap()
        };
        let outer = make("host", &L, Vec3::zero(), Vec3::new(0.37, -0.44, 3.14159));
        let cavity = make(
            "cavity",
            &[[4.7, 0.4], [5., 0.4], [5., 0.85], [4.7, 0.85]],
            Vec3::new(0., 0., 0.173),
            Vec3::new(3.7, 0., 2.7),
        );
        validate::validate(&outer, T).unwrap();
        validate::validate(&cavity, T).unwrap();
        assert!(super::super::clearance(&outer, &cavity, &BTreeSet::new(), T).is_err());
    }
}

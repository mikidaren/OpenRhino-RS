//! A translated prism's finite section comes from real cap/side incidence,
//! not a preferred coordinate axis. Projection perpendicular to its rails
//! preserves distances to the side supports; cap height is tested separately.
use super::{segments, Profile};
use crate::brep::v2::{
    validate, BrepBodyV2, Curve3D, EdgeId, FaceId, Orientation, ShellKind, Surface3D, VertexId,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

struct Ring<'a> {
    id: &'a FaceId,
    normal: Vec3,
    edges: Vec<&'a EdgeId>,
    vertices: Vec<&'a VertexId>,
}

struct Cell<'a> {
    rings: Vec<Ring<'a>>,
    points: BTreeMap<&'a VertexId, Vec3>,
    owners: BTreeMap<&'a EdgeId, Vec<(usize, usize)>>,
}

struct RailPair<'a> {
    base: &'a FaceId,
    top: &'a FaceId,
    low: Vec<Vec3>,
    high: Vec<Vec3>,
    walls: Vec<&'a FaceId>,
    cap_normal: Vec3,
    displacement: Vec3,
}

impl<'a> Cell<'a> {
    fn new(body: &'a BrepBodyV2, t: f64) -> Option<Self> {
        if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
            || body.faces.iter().any(|f| !f.inner_loops.is_empty())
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
        let mut rings = Vec::new();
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
            let outer = loops.get(f.outer_loop.as_ref()?)?;
            let mut ring = Ring {
                id: &f.id,
                normal,
                edges: Vec::new(),
                vertices: Vec::new(),
            };
            for (i, id) in outer.coedges.iter().enumerate() {
                let c = uses.get(id)?;
                let e = edges.get(&c.edge)?;
                ring.vertices
                    .push(if c.orientation == Orientation::Forward {
                        &e.start
                    } else {
                        &e.end
                    });
                ring.edges.push(&e.id);
                owners.entry(&e.id).or_default().push((rings.len(), i));
            }
            rings.push(ring);
        }
        Some(Self {
            rings,
            points,
            owners,
        })
    }

    fn peer(&self, edge: &EdgeId, face: usize) -> Option<(usize, usize)> {
        match self.owners.get(edge)?.as_slice() {
            [a, b] if a.0 == face && b.0 != face => Some(*b),
            [a, b] if b.0 == face && a.0 != face => Some(*a),
            _ => None,
        }
    }

    fn pair(&self, cap: usize, t: f64) -> Option<RailPair<'a>> {
        let base = &self.rings[cap];
        let n = base.vertices.len();
        if n < 3 || n + 2 != self.rings.len() {
            return None;
        }
        let mut other = None;
        let mut pairs = BTreeMap::new();
        let mut walls = Vec::with_capacity(n);
        let mut occupied = BTreeSet::new();
        for i in 0..n {
            let a = base.vertices[i];
            let b = base.vertices[(i + 1) % n];
            let (side, j) = self.peer(base.edges[i], cap)?;
            let wall = &self.rings[side];
            if wall.vertices.len() != 4 || !occupied.insert(side) {
                return None;
            }
            let (opposite, _) = self.peer(wall.edges[(j + 2) % 4], side)?;
            if opposite == cap || other.replace(opposite).is_some_and(|old| old != opposite) {
                return None;
            }
            let q = |k| wall.vertices[(j + k) % 4];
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
        let other = other?;
        let top = &self.rings[other];
        let top_vertices = BTreeSet::from_iter(top.vertices.iter().copied());
        if occupied.contains(&other)
            || top.vertices.len() != n
            || top_vertices.len() != n
            || BTreeSet::from_iter(pairs.values().copied()) != top_vertices
        {
            return None;
        }
        let low = base
            .vertices
            .iter()
            .map(|v| self.points.get(v).copied())
            .collect::<Option<Vec<_>>>()?;
        let high = base
            .vertices
            .iter()
            .map(|v| self.points.get(pairs.get(v)?).copied())
            .collect::<Option<Vec<_>>>()?;
        let displacement = high[0] - low[0];
        let length = displacement.length();
        let cap_normal = -base.normal;
        if !length.is_finite()
            || length <= t
            || cap_normal.dot(displacement) <= t
            || top.normal.dot(cap_normal) <= 0.
            || low.iter().zip(&high).any(|(&a, &b)| {
                let d = b - a;
                !bounded((d - displacement).length(), d.length() + length, t)
            })
        {
            return None;
        }
        Some(RailPair {
            base: base.id,
            top: top.id,
            low,
            high,
            walls,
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
        let mut ring = Vec::with_capacity(self.low.len());
        let lo = (self.low[0] - chart.origin).dot(up);
        let hi = (self.high[0] - chart.origin).dot(up);
        if hi - lo <= t || up.dot(self.cap_normal) <= 0. {
            return None;
        }
        for (&a, &b) in self.low.iter().zip(&self.high) {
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
        if segments(&ring).any(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) <= t) {
            return None;
        }
        let area = segments(&ring)
            .map(|(a, b)| super::cross(ring[0], a, b))
            .sum::<f64>();
        if !area.is_finite() || area == 0. {
            return None;
        }
        let mut walls = self.walls.iter().map(|&id| id.clone()).collect::<Vec<_>>();
        if area < 0. {
            ring.reverse();
            walls.reverse();
            walls.rotate_left(1);
        }
        Some(Profile {
            ring,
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
    for cap in 0..host.rings.len() {
        let Some(a) = host.pair(cap, t) else { continue };
        let chart = Plane::from_origin_normal(a.low[0], a.displacement);
        let up = a.cap_normal;
        let Some(a) = a.profile(chart, up, t) else {
            continue;
        };
        for end in 0..cavity.rings.len() {
            if let Some(b) = cavity.pair(end, t).and_then(|b| b.profile(chart, up, t)) {
                return Some((a, b));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::P;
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

use super::*;
pub(super) struct PlanarMask {
    pub loops: Vec<Vec<P>>,
    pub bbox: Bounds,
    pub origin: Vec3,
    pub normal: Vec3,
}
impl PlanarMask {
    pub fn new(
        rings: &[Vec<Vec3>],
        origin: Vec3,
        normal: Vec3,
        cam: DrawingCamera,
        cut: Option<Plane>,
    ) -> Self {
        let loops = rings
            .iter()
            .map(|r| {
                let q = if let Some(s) = cut {
                    clip_ring(r, |p| (s.origin - p).dot(s.normal))
                } else {
                    r.clone()
                };
                let q = if cam.eye().is_some() {
                    clip_ring(&q, |p| cam.near_margin(p))
                } else {
                    q
                };
                q.into_iter().map(|p| cam.project(p)).collect::<Vec<_>>()
            })
            .filter(|r| r.len() >= 3)
            .collect::<Vec<_>>();
        Self {
            bbox: Bounds::from(loops.iter().flatten().copied()),
            loops,
            origin,
            normal,
        }
    }
    pub fn hides(&self, q: P, p: Vec3, cam: DrawingCamera) -> bool {
        if !self.bbox.has(q) {
            return false;
        }
        let (ray, limit) = if let Some(eye) = cam.eye() {
            let d = eye - p;
            let len = d.length();
            if len == 0. {
                return false;
            }
            (d * (1. / len), len)
        } else {
            (cam.toward_viewer, f64::INFINITY)
        };
        let denom = ray.dot(self.normal);
        if denom.abs() < 1e-14 {
            return false;
        }
        let t = (self.origin - p).dot(self.normal) / denom;
        t > EPS && t < limit && contains(&self.loops, q)
    }
    pub fn events(
        &self,
        a: Vec3,
        b: Vec3,
        qa: P,
        qb: P,
        cam: DrawingCamera,
        events: &mut Vec<f64>,
    ) {
        for r in &self.loops {
            for (c, d) in r.iter().zip(r.iter().cycle().skip(1)).take(r.len()) {
                line_crossings(qa, qb, *c, *d, events);
            }
        }
        let da = (a - self.origin).dot(self.normal);
        let db = (b - self.origin).dot(self.normal);
        if (da < 0. && db > 0.) || (da > 0. && db < 0.) {
            let t = da / (da - db);
            events.push(cam.screen_fraction(a, b, t));
        }
    }
}
// Section a trimmed planar face using the ordered intersection events of its
// original exterior and interior rings. The midpoint test is in the face
// plane, independent of the projection direction and of the cut-plane basis.
pub(super) fn section_lines(
    rings: &[Vec<Vec3>],
    origin: Vec3,
    normal: Vec3,
    s: Plane,
) -> Vec<Vec<Vec3>> {
    let cross3 = normal.cross(s.normal);
    if cross3.length() < 1e-12 {
        if (origin - s.origin).dot(s.normal).abs() > EPS {
            return vec![];
        }
        return rings
            .iter()
            .flat_map(|r| {
                r.iter()
                    .zip(r.iter().cycle().skip(1))
                    .take(r.len())
                    .map(|(a, b)| vec![*a, *b])
            })
            .collect();
    }
    let axis = cross3.normalize();
    let up = normal.cross(axis).normalize();
    let plane = |p: Vec3| {
        let d = p - origin;
        [d.dot(axis), d.dot(up)]
    };
    let mask = rings
        .iter()
        .map(|r| r.iter().copied().map(plane).collect())
        .collect::<Vec<Vec<_>>>();
    let mut hits = vec![];
    for r in rings {
        for (a, b) in r.iter().zip(r.iter().cycle().skip(1)).take(r.len()) {
            let (u, v) = ((*a - s.origin).dot(s.normal), (*b - s.origin).dot(s.normal));
            if u.abs() <= EPS {
                hits.push(*a)
            }
            if (u > EPS && v < -EPS) || (u < -EPS && v > EPS) {
                hits.push(a.lerp(*b, u / (u - v)));
            }
        }
    }
    hits.sort_by(|a, b| (*a - origin).dot(axis).total_cmp(&(*b - origin).dot(axis)));
    hits.dedup_by(|a, b| a.distance(*b) <= EPS);
    hits.windows(2)
        .filter(|w| contains(&mask, plane(w[0].lerp(w[1], 0.5))))
        .map(|w| w.to_vec())
        .collect()
}

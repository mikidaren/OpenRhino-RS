//! World light-space BVH over the *actual* native display triangles. Camera
//! clipping never changes the casters. Depth is evaluated at each receiver
//! ray, not at a neighbouring raster sample; no shadow-map silhouette alias.
use super::{bad, determinant, reserve, Display};
use crate::scene::CliResult;
use tomo_geom::Vec3;

#[derive(Clone, Copy)]
struct Bounds {
    lo: [f64; 2],
    hi: [f64; 2],
    max_z: f64,
}
impl Bounds {
    fn triangle(p: [[f64; 3]; 3]) -> Self {
        Self {
            lo: [0, 1].map(|i| p[0][i].min(p[1][i]).min(p[2][i])),
            hi: [0, 1].map(|i| p[0][i].max(p[1][i]).max(p[2][i])),
            max_z: p[0][2].max(p[1][2]).max(p[2][2]),
        }
    }
    fn union(self, b: Self) -> Self {
        Self {
            lo: [0, 1].map(|i| self.lo[i].min(b.lo[i])),
            hi: [0, 1].map(|i| self.hi[i].max(b.hi[i])),
            max_z: self.max_z.max(b.max_z),
        }
    }
    fn can_hit(self, [x, y, z]: [f64; 3]) -> bool {
        x >= self.lo[0] && x <= self.hi[0] && y >= self.lo[1] && y <= self.hi[1] && self.max_z > z
    }
}
struct Triangle {
    p: [[f64; 3]; 3],
    bounds: Bounds,
    inverse_area: f64,
    body: usize,
    opacity: f64,
    order: usize,
}
impl Triangle {
    fn hit(&self, q: [f64; 3]) -> Option<f64> {
        if !self.bounds.can_hit(q) {
            return None;
        }
        let [a, b, c] = self.p;
        let u = determinant(b, c, q[0], q[1]) * self.inverse_area;
        let v = determinant(c, a, q[0], q[1]) * self.inverse_area;
        let w = 1. - u - v;
        if u < -1e-9 || v < -1e-9 || w < -1e-9 {
            return None;
        }
        let z = u * a[2] + v * b[2] + w * c[2];
        (z > q[2]).then_some(z)
    }
}
struct Node {
    bounds: Bounds,
    kind: NodeKind,
    transparent: bool,
}
enum NodeKind {
    Branch(usize, usize),
    Leaf(std::ops::Range<usize>),
}
pub(super) struct ShadowIndex {
    direction: Vec3,
    right: Vec3,
    up: Vec3,
    bias: f64,
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
    root: Option<usize>,
    transparent: usize,
}
impl ShadowIndex {
    pub(super) fn new(direction: Vec3, bias: f64) -> Self {
        let reference = if direction.z.abs() < 0.9 {
            Vec3::unit_z()
        } else {
            Vec3::unit_y()
        };
        let right = reference.cross(direction).normalize();
        Self {
            direction,
            right,
            up: direction.cross(right),
            bias,
            triangles: Vec::new(),
            nodes: Vec::new(),
            root: None,
            transparent: 0,
        }
    }
    fn project(&self, p: Vec3) -> [f64; 3] {
        [p.dot(self.right), p.dot(self.up), p.dot(self.direction)]
    }
    pub(super) fn add(&mut self, d: &Display) -> CliResult<()> {
        let mut projected = reserve(d.points.len())?;
        for v in &d.points {
            let q = self.project(v.p);
            if q.iter().any(|x| !x.is_finite()) {
                return Err(bad("nonfinite light projection"));
            }
            projected.push(q);
        }
        self.triangles
            .try_reserve(d.triangles.len())
            .map_err(|_| bad("shadow triangle allocation"))?;
        for &tri in &d.triangles {
            let v = d.points[tri[0]];
            let opacity = v.color.map_or(1., |m| m.opacity);
            if opacity == 0. {
                continue;
            }
            let p = tri.map(|i| projected[i]);
            let area = determinant(p[0], p[1], p[2][0], p[2][1]);
            // Exactly light-parallel triangles have no projected area.
            if area == 0. {
                continue;
            }
            let inverse_area = 1. / area;
            if !inverse_area.is_finite() {
                return Err(bad("nonfinite shadow triangle projection"));
            }
            self.transparent += usize::from(opacity < 1.);
            self.triangles.push(Triangle {
                p,
                bounds: Bounds::triangle(p),
                inverse_area,
                body: v.body,
                opacity,
                order: self.triangles.len(),
            });
        }
        Ok(())
    }
    pub(super) fn finish(&mut self) -> CliResult<()> {
        if !self.triangles.is_empty() {
            self.root = Some(self.build(0, self.triangles.len())?);
        }
        Ok(())
    }
    fn build(&mut self, start: usize, end: usize) -> CliResult<usize> {
        let tr = &mut self.triangles[start..end];
        let bounds = tr
            .iter()
            .skip(1)
            .fold(tr[0].bounds, |b, t| b.union(t.bounds));
        let transparent = tr.iter().any(|t| t.opacity < 1.);
        let kind = if end - start <= 8 {
            NodeKind::Leaf(start..end)
        } else {
            let axis = usize::from(bounds.hi[1] - bounds.lo[1] > bounds.hi[0] - bounds.lo[0]);
            let mid = (end - start) / 2;
            tr.select_nth_unstable_by(mid, |a, b| {
                let center = |t: &Triangle| {
                    t.bounds.lo[axis] + 0.5 * (t.bounds.hi[axis] - t.bounds.lo[axis])
                };
                center(a).total_cmp(&center(b)).then(a.order.cmp(&b.order))
            });
            let left = self.build(start, start + mid)?;
            let right = self.build(start + mid, end)?;
            NodeKind::Branch(left, right)
        };
        self.nodes
            .try_reserve(1)
            .map_err(|_| bad("shadow BVH allocation"))?;
        let i = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            kind,
            transparent,
        });
        Ok(i)
    }
    fn opaque(&self, id: usize, q: [f64; 3]) -> bool {
        let node = &self.nodes[id];
        if !node.bounds.can_hit(q) {
            return false;
        }
        match &node.kind {
            NodeKind::Branch(a, b) => self.opaque(*a, q) || self.opaque(*b, q),
            NodeKind::Leaf(r) => self.triangles[r.clone()]
                .iter()
                .any(|t| t.opacity == 1. && t.hit(q).is_some()),
        }
    }
    fn transmitting(
        &self,
        id: usize,
        q: [f64; 3],
        hits: &mut Vec<(usize, f64, f64)>,
    ) -> CliResult<()> {
        let node = &self.nodes[id];
        if !node.transparent || !node.bounds.can_hit(q) {
            return Ok(());
        }
        match &node.kind {
            NodeKind::Branch(a, b) => {
                self.transmitting(*a, q, hits)?;
                self.transmitting(*b, q, hits)?;
            }
            NodeKind::Leaf(r) => {
                for t in &self.triangles[r.clone()] {
                    if t.opacity == 1. {
                        continue;
                    }
                    if let Some(z) = t.hit(q) {
                        hits.try_reserve(1)
                            .map_err(|_| bad("shadow transmission allocation"))?;
                        hits.push((t.body, z, t.opacity));
                    }
                }
            }
        }
        Ok(())
    }
    pub(super) fn visibility(&self, p: Vec3) -> CliResult<f64> {
        let Some(root) = self.root else {
            return Ok(1.);
        };
        let mut q = self.project(p);
        q[2] += self.bias;
        if self.opaque(root, q) {
            return Ok(0.);
        }
        if self.transparent == 0 {
            return Ok(1.);
        }
        // Only allocate if an actual transparent surface crosses the ray.
        let mut hits = Vec::new();
        self.transmitting(root, q, &mut hits)?;
        hits.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        // Shared edges of one physical layer contribute once. Distinct
        // entry/exit surfaces contribute neutral transmission separately.
        hits.dedup_by(|a, b| {
            a.0 == b.0 && (a.1 - b.1).abs() <= 16. * f64::EPSILON * a.1.abs().max(b.1.abs()).max(1.)
        });
        Ok(hits.iter().fold(1., |t, h| t * (1. - h.2)))
    }
    pub(super) fn receipt(&self) -> serde_json::Value {
        let extent = self.root.map(|i| {
            let b = self.nodes[i].bounds;
            [b.hi[0] - b.lo[0], b.hi[1] - b.lo[1]]
        });
        serde_json::json!({
            "method":"native_display_directional_triangle_bvh",
            "indexed_triangles":self.triangles.len(),
            "translucent_triangles":self.transparent,
            "nodes":self.nodes.len(),
            "world_extent_m":extent,
            "depth_bias_m":self.bias,
            "sun_direction":[self.direction.x,self.direction.y,self.direction.z],
            "receiver_sampling":"exact_projected_coverage",
            "transmission":"per_surface_neutral_alpha"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{admitted, display_planned_rows, Diffuse, DisplayBody};
    use super::*;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{primitives::create_box, BodyId, BrepBodyV2, RigidPlacement};
    fn box_at(id: &str, origin: Vec3, dims: [f64; 3]) -> BrepBodyV2 {
        create_box(
            BodyId(id.into()),
            RigidPlacement::try_from(Plane {
                origin,
                ..Plane::xy()
            })
            .unwrap(),
            dims[0],
            dims[1],
            dims[2],
        )
        .unwrap()
    }
    fn index(opacity: f64, split: bool, direction: Vec3) -> ShadowIndex {
        let ground = box_at("ground", Vec3::new(-4., -2., -0.2), [8., 4., 0.2]);
        let caster = box_at("caster", Vec3::zero(), [0.5, 0.5, 2.]);
        let rows = [
            DisplayBody {
                body: &ground,
                translation: Vec3::zero(),
                transform: None,
                color: None,
            },
            DisplayBody {
                body: &caster,
                translation: Vec3::zero(),
                transform: None,
                color: Some(Diffuse {
                    rgb: [20, 100, 220],
                    opacity,
                }),
            },
        ];
        let plans = rows.each_ref().map(|r| admitted(r.body, 0.001).unwrap());
        let mut map = ShadowIndex::new(direction.normalize(), 0.001);
        if split {
            for i in 0..rows.len() {
                let d =
                    display_planned_rows(&rows[i..i + 1], &plans[i..i + 1], 0.001, Vec3::zero(), i)
                        .unwrap();
                map.add(&d).unwrap();
            }
        } else {
            map.add(&display_planned_rows(&rows, &plans, 0.001, Vec3::zero(), 0).unwrap())
                .unwrap();
        }
        map.finish().unwrap();
        map
    }
    #[test]
    fn native_two_metre_caster_exact_silhouette_and_contact() {
        let dir = Vec3::new(1., 0., 1.);
        let map = index(1., false, dir);
        let split = index(1., true, dir);
        assert_eq!(map.receipt(), split.receipt());
        for (x, y, expected) in [
            (-2.2, 0.25, 1.),
            (-1.8, 0.25, 0.),
            (-1., 0.25, 0.),
            (-0.1, 0.25, 0.),
            (0.8, 0.25, 1.),
            (-1., -0.001, 1.),
            (-1., 0.001, 0.),
            (-0.001, -0.001, 1.),
            (-0.001, 0.001, 0.),
        ] {
            let p = Vec3::new(x, y, 0.);
            assert_eq!(map.visibility(p).unwrap(), expected, "{x},{y}");
            assert_eq!(split.visibility(p).unwrap(), expected);
        }
        let reverse = index(1., false, Vec3::new(-1., 0., 1.));
        assert_eq!(reverse.visibility(Vec3::new(-1., 0.25, 0.)).unwrap(), 1.);
        assert_eq!(reverse.visibility(Vec3::new(1.5, 0.25, 0.)).unwrap(), 0.);
    }
    #[test]
    fn actual_native_translucent_crossings_keep_entry_exit() {
        let dir = Vec3::new(1., 0., 1.);
        let p = Vec3::new(-1., 0.25, 0.);
        let map = index(0.5, false, dir);
        let split = index(0.5, true, dir);
        assert_eq!(map.visibility(p).unwrap(), 0.25);
        assert_eq!(split.visibility(p).unwrap(), 0.25);
    }
}

//! Architectural occurrence profile. Source affine maps are composed before
//! placement; outward-rounded bounds cover every multiply/add in the chain.
//! Only analytic, certified planar bodies with line edges/trims are admitted.
use super::*;
use tomo_nurbs::brep::v2::{Curve3D, Orientation, PCurve2D, ParameterRange, Surface3D};

const TOL: f64 = 1e-9;
type R<T> = Result<T, String>;

#[derive(Clone, Copy)]
struct Bound {
    lo: f64,
    x: f64,
    hi: f64,
}
impl Bound {
    fn new(x: f64) -> Self {
        Self { lo: x, x, hi: x }
    }
    fn is(self, x: f64) -> bool {
        self.lo == x && self.hi == x
    }
    fn finite(self) -> bool {
        self.lo.is_finite() && self.hi.is_finite() && self.x >= self.lo && self.x <= self.hi
    }
    fn neg(self) -> Self {
        Self {
            lo: -self.hi,
            x: -self.x,
            hi: -self.lo,
        }
    }
    fn add(self, b: Self) -> Self {
        if self.is(0.) {
            return b;
        }
        if b.is(0.) {
            return self;
        }
        let x = self.x + b.x;
        Self {
            lo: (self.lo + b.lo).next_down(),
            x,
            hi: (self.hi + b.hi).next_up(),
        }
    }
    fn mul(self, b: Self) -> Self {
        if self.is(0.) || b.is(0.) {
            return Self::new(0.);
        }
        if self.is(1.) {
            return b;
        }
        if b.is(1.) {
            return self;
        }
        if self.is(-1.) {
            return b.neg();
        }
        if b.is(-1.) {
            return self.neg();
        }
        let p = [
            self.lo * b.lo,
            self.lo * b.hi,
            self.hi * b.lo,
            self.hi * b.hi,
        ];
        Self {
            lo: p.into_iter().fold(f64::INFINITY, f64::min).next_down(),
            x: self.x * b.x,
            hi: p.into_iter().fold(f64::NEG_INFINITY, f64::max).next_up(),
        }
    }
    fn contains_within(self, actual: f64) -> bool {
        self.finite()
            && actual.is_finite()
            && (actual - self.lo).abs().max((actual - self.hi).abs()) <= TOL / 4.
    }
}

#[derive(Clone, Copy)]
pub(super) struct Affine([[Bound; 4]; 3]);
impl Affine {
    pub(super) fn from_plane(p: Plane) -> Self {
        let [a, b, c, t] = [p.x_axis, p.y_axis, p.normal, p.origin];
        Self(
            [
                [a.x, b.x, c.x, t.x],
                [a.y, b.y, c.y, t.y],
                [a.z, b.z, c.z, t.z],
            ]
            .map(|r| r.map(Bound::new)),
        )
    }
    pub(super) fn from_instance(inst: &SkpExactInstance) -> R<Self> {
        let Some(m) = inst.matrix_z_up_in else {
            if inst.matrix_z_up_m.is_some() {
                return Err("missing authored occurrence matrix".into());
            }
            return Ok(Self::from_plane(Plane::xy()));
        };
        if !m.iter().all(|v| v.is_finite()) || m[12] == 0. {
            return Err("nonfinite or zero homogeneous occurrence scale".into());
        }
        // OpenSKP stores s*(A p+t); fold s into both the basis and the translation.
        let s = Bound::new(m[12]);
        let a = Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                if j < 3 {
                    Bound::new(m[3 * i + j]).mul(s)
                } else {
                    Bound::new(m[9 + i]).mul(Bound::new(METRES_PER_INCH)).mul(s)
                }
            })
        }));
        a.sign()?;
        Ok(a)
    }
    pub(super) fn compose(self, b: Self) -> R<Self> {
        let c = Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let d = (0..3).fold(Bound::new(0.), |d, k| d.add(self.0[i][k].mul(b.0[k][j])));
                if j == 3 { d.add(self.0[i][3]) } else { d }
            })
        }));
        c.sign()?;
        Ok(c)
    }
    fn sign(self) -> R<f64> {
        if !self.0.iter().flatten().all(|q| q.finite()) {
            return Err("nonfinite composed occurrence matrix".into());
        }
        let a = self.0;
        let minor = |i: usize, j: usize| a[1][i].mul(a[2][j]).add(a[1][j].mul(a[2][i]).neg());
        let d = a[0][0]
            .mul(minor(1usize, 2usize))
            .add(a[0][1].mul(minor(2, 0)))
            .add(a[0][2].mul(minor(0, 1)));
        let scale = a
            .iter()
            .flat_map(|r| &r[..3])
            .fold(0_f64, |s, q| s.max(q.lo.abs()).max(q.hi.abs()));
        // A determinant this small relative to the largest coefficient cannot
        // certify a well-conditioned three-dimensional map. Reject, never repair.
        let floor = 1e-10 * scale.powi(3);
        if d.finite() && floor.is_normal() {
            if d.lo > floor {
                return Ok(1.);
            }
            if d.hi < -floor {
                return Ok(-1.);
            }
        }
        Err("singular, ill-conditioned or unresolved occurrence transform".into())
    }
    fn image(self, p: Vec3, translate: bool) -> [Bound; 3] {
        self.image_bounds([p.x, p.y, p.z].map(Bound::new), translate)
    }
    fn image_bounds(self, p: [Bound; 3], translate: bool) -> [Bound; 3] {
        self.0.map(|r| {
            let d = p
                .into_iter()
                .enumerate()
                .fold(Bound::new(0.), |d, (j, v)| d.add(r[j].mul(v)));
            if translate { d.add(r[3]) } else { d }
        })
    }
    fn vector(self, p: Vec3) -> R<Vec3> {
        let q = self.image(p, false);
        if q.iter().all(|v| v.finite()) {
            Ok(Vec3::new(q[0].x, q[1].x, q[2].x))
        } else {
            Err("nonfinite placed coordinate".into())
        }
    }
    // Verify the actual world-space result through the source handle, from
    // original authoring inches (including unit-conversion roundoff), not
    // just the locally promoted metric vertex or a transformed bounding box.
    pub(super) fn certify_sources(
        self,
        body: &BrepBodyV2,
        def: &SkpExactDefinition,
        ids: &BTreeMap<SkpSourceId, VertexId>,
    ) -> R<()> {
        let points: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
        for (native, id) in ids {
            let raw = def
                .vertices_in
                .get(native)
                .ok_or("missing authored source position")?;
            let local = *points.get(id).ok_or("missing placed source vertex")?;
            let world = body
                .placement
                .world_point(local)
                .map_err(|e| e.to_string())?;
            let p = raw.map(|x| Bound::new(x).mul(Bound::new(METRES_PER_INCH)));
            if !self
                .image_bounds(p, true)
                .into_iter()
                .zip([world.x, world.y, world.z])
                .all(|(bound, actual)| bound.contains_within(actual))
            {
                return Err(format!(
                    "affine source vertex {native} outside SI precision budget"
                ));
            }
        }
        Ok(())
    }
    pub(super) fn place(self, body: &mut BrepBodyV2) -> R<()> {
        let map = self.compose(Self::from_plane(body.placement.frame()))?;
        let sign = map.sign()?;
        let r = map.0;
        let origin = Vec3::new(r[0][3].x, r[1][3].x, r[2][3].x);
        // Translation stays in the placement, not baked into nearby corners.
        body.placement = RigidPlacement::try_from(Plane {
            origin,
            ..Plane::xy()
        })
        .map_err(|e| e.to_string())?;
        let mut positions = BTreeMap::new();
        for v in &mut body.vertices {
            let local = v.position;
            let placed = map.vector(local)?;
            let world = origin + placed;
            if !map
                .image(local, true)
                .into_iter()
                .zip([world.x, world.y, world.z])
                .all(|(bound, p)| bound.contains_within(p))
            {
                return Err(format!("occurrence precision limit at vertex {}", v.id.0));
            }
            v.position = placed;
            positions.insert(v.id.clone(), placed);
        }
        let mut endpoints = BTreeMap::new();
        for e in &mut body.edges {
            let Curve3D::Line { start, end } = &mut e.curve else {
                return Err("non-linear affine edge".into());
            };
            *start = *positions.get(&e.start).ok_or("unowned edge start")?;
            *end = *positions.get(&e.end).ok_or("unowned edge end")?;
            endpoints.insert(e.id.clone(), [*start, *end]);
        }
        let rings: BTreeMap<_, _> = body
            .loops
            .iter_mut()
            .map(|l| {
                if sign < 0. {
                    l.coedges.reverse()
                }
                (l.id.clone(), &l.coedges)
            })
            .collect();
        let mut uses: BTreeMap<_, _> = body.coedges.iter_mut().map(|c| (c.id.clone(), c)).collect();
        for face in &mut body.faces {
            let Surface3D::Plane { frame } = &mut face.surface else {
                return Err("nonplanar affine support".into());
            };
            // (A x) x (A y) = det(A) A^-T n; multiply by sign(det) for
            // the outward transformed support, not the reflected triangle normal.
            let n = map
                .vector(frame.x_axis)?
                .cross(map.vector(frame.y_axis)?)
                .normalize()
                * sign;
            if n.length() < 0.99 {
                return Err("degenerate transformed planar support".into());
            }
            *frame = Plane::from_origin_normal(map.vector(frame.origin)?, n);
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            let outer = face
                .outer_loop
                .as_ref()
                .ok_or("missing planar face outer ring")?;
            for lid in std::iter::once(outer).chain(&face.inner_loops) {
                for cid in *rings.get(lid).ok_or("unowned face ring")? {
                    let c = uses.get_mut(cid).ok_or("unowned ring coedge")?;
                    if sign < 0. {
                        c.orientation = match c.orientation {
                            Orientation::Forward => Orientation::Reversed,
                            Orientation::Reversed => Orientation::Forward,
                        }
                    }
                    let mut pts = *endpoints.get(&c.edge).ok_or("unowned coedge edge")?;
                    if c.orientation == Orientation::Reversed {
                        pts.swap(0, 1)
                    }
                    let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                        return Err("nonlinear planar trim".into());
                    };
                    for (out, p) in [start, end].into_iter().zip(pts) {
                        let d = p - frame.origin;
                        *out = [d.dot(frame.x_axis), d.dot(frame.y_axis)];
                        let err = frame.point_at(out[0], out[1]).distance(p);
                        if !err.is_finite() || err > TOL / 4. {
                            return Err(format!("affine trim does not lift at face {}", face.id.0));
                        }
                        for i in 0..2 {
                            lo[i] = lo[i].min(out[i]);
                            hi[i] = hi[i].max(out[i]);
                        }
                    }
                }
            }
            face.domain.u = ParameterRange {
                min: lo[0],
                max: hi[0],
            };
            face.domain.v = ParameterRange {
                min: lo[1],
                max: hi[1],
            };
        }
        Ok(())
    }
}

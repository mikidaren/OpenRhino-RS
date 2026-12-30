//! Display derivation for the certified finite spherical seam. Geometry,
//! trim ownership and picking remain tied to the original B-Rep masters.
use super::{
    count, deg, display_mesh, face_coedges, packed, packed_key, BodyDisplay, BrepBodyV2,
    BrepV2Error, Coedge, Curve3D, Face, Orientation, PCurve2D, Plane, PolarDisplay, PolarSample,
    Surface3D, Vec3, FRAC_PI_2 as Q, MAX_TRIANGLES,
};
use std::collections::BTreeMap;
type R<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];
type Grid = (usize, usize);

// A single analytic angle lattice is shared by all five circular boundaries.
// Evaluate on [0, pi/2] only: the degree-24/25 Taylor tails are < 6e-20.
// Twelve recurrence steps plus affine vector reconstruction fit in the
// separately reserved 1024-epsilon coordinate budget. Exact cardinal ends
// avoid numerical sin(pi/2) remnants and an extra pseudo-pole.
fn quarter(i: usize, n: usize) -> (f64, f64) {
    if i == 0 {
        return (0., 1.);
    }
    if i == n {
        return (1., 0.);
    }
    let a = Q * (i as f64 / n as f64);
    let y = -(a * a);
    let (mut s, mut c) = (a, 1.);
    let (mut ds, mut dc) = (a, 1.);
    for j in 1..=12 {
        let j = (2 * j) as f64;
        ds *= y / (j * (j + 1.));
        dc *= y / (j * (j - 1.));
        s += ds;
        c += dc;
    }
    (s, c)
}
fn radial(a: Vec3, b: Vec3, i: usize, n: usize) -> Vec3 {
    let (s, c) = quarter(i, n);
    a * c + b * s
}
fn axis(f: Plane, a: f64) -> R<Vec3> {
    let i = (-8_i32..=8)
        .find(|&i| f64::from(i) * Q == a)
        .ok_or_else(|| deg("fundamental angular edge does not end on a certified chart axis"))?;
    Ok([f.x_axis, f.y_axis, -f.x_axis, -f.y_axis][i.rem_euclid(4) as usize])
}

struct View {
    out: PolarDisplay,
    points: BTreeMap<[u32; 3], usize>,
    draw: BTreeMap<(usize, [u32; 3]), u32>,
    tol: f64,
}
impl View {
    fn new(b: &BrepBodyV2, tol: f64) -> Self {
        Self {
            out: PolarDisplay {
                mesh: display_mesh(&b.id),
                faces: Vec::new(),
                keys: Vec::new(),
            },
            points: BTreeMap::new(),
            draw: BTreeMap::new(),
            tol,
        }
    }
    fn unique(&mut self, p: Vec3) -> R<PolarSample> {
        let xyz = packed(p, self.tol)?;
        let key = self.points.len();
        if self.points.insert(packed_key(xyz), key).is_some() {
            return Err(deg(
                "distinct spherical-seam samples alias after f32 packing",
            ));
        }
        Ok(PolarSample { xyz, key })
    }
    fn draw(&mut self, p: PolarSample, n: Vec3) -> u32 {
        // Preserve creases by duplicating normals, not physical coordinates.
        // At the two G1 seams and the sphere's pole, one normal key uses one
        // mesh index even though two finite faces may own that sample.
        let k = (p.key, packed_key(n.to_f32()));
        if let Some(&i) = self.draw.get(&k) {
            return i;
        }
        let i = self.out.push(p, n);
        self.draw.insert(k, i);
        i
    }
    fn tri(&mut self, f: &Face, a: u32, b: u32, c: u32) -> R<()> {
        self.out.triangle([a, b, c], f, false)
    }
}

fn edge_bank(view: &mut View, body: &BrepBodyV2, n: usize) -> R<Vec<Vec<PolarSample>>> {
    let mut vs = BTreeMap::new();
    for v in &body.vertices {
        vs.insert(&v.id, view.unique(v.position)?);
    }
    let mut rows = Vec::with_capacity(body.edges.len());
    for e in &body.edges {
        let mut row = Vec::new();
        row.push(
            *vs.get(&e.start)
                .ok_or_else(|| deg("missing start display sample"))?,
        );
        match e.curve {
            Curve3D::Line { .. } => {}
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let (a, b) = (axis(frame, angles.min)?, axis(frame, angles.max)?);
                for i in 1..n {
                    row.push(view.unique(frame.origin + radial(a, b, i, n) * radius)?);
                }
            }
            _ => return Err(deg("unsupported master in the certified spherical seam")),
        }
        row.push(
            *vs.get(&e.end)
                .ok_or_else(|| deg("missing end display sample"))?,
        );
        rows.push(row);
    }
    Ok(rows)
}
fn ordered(row: &[PolarSample], c: &Coedge, i: usize) -> PolarSample {
    if c.orientation == Orientation::Forward {
        row[i]
    } else {
        row[row.len() - 1 - i]
    }
}

fn plane(view: &mut View, f: &Face, fr: Plane, edges: &[(&Coedge, &[PolarSample])]) -> R<()> {
    if edges.len() < 3 {
        return Err(deg("plane display ring is incomplete"));
    }
    let origin = Vec3::from_f32(ordered(edges[0].1, edges[0].0, 0).xyz);
    let mut d = Vec3::zero();
    let mut boundary = Vec::new();
    let normal = if f.orientation == Orientation::Forward {
        fr.normal
    } else {
        -fr.normal
    };
    // Certified faces are convex; the average of the actual persisted
    // corners lies in their interior, even when an arc has many view samples.
    for &(c, row) in edges {
        d = d + (Vec3::from_f32(ordered(row, c, 0).xyz) - origin);
        for i in 0..row.len() - 1 {
            boundary.push(view.draw(ordered(row, c, i), normal));
        }
    }
    let center = view.unique(origin + d * (1. / edges.len() as f64))?;
    let idx = view.draw(center, normal);
    for (i, &a) in boundary.iter().enumerate() {
        view.tri(f, idx, a, boundary[(i + 1) % boundary.len()])?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Patch {
    Sphere(Plane, f64),
    Cylinder(Plane, f64, [Vec3; 2]),
}
impl Patch {
    fn sphere(self) -> bool {
        matches!(self, Self::Sphere(..))
    }
    fn eval(self, i: usize, j: usize, n: usize) -> (Vec3, Vec3) {
        match self {
            Self::Sphere(f, r) => {
                let e = radial(f.x_axis, f.y_axis, i, n);
                let (s, c) = quarter(j, n);
                let outward = e * c + f.normal * s;
                (f.origin + outward * r, outward)
            }
            Self::Cylinder(f, r, centers) => {
                let outward = radial(f.x_axis, f.y_axis, i, n);
                (centers[j] + outward * r, outward)
            }
        }
    }
}

fn grid_corner(f: &Face, a: Uv, n: usize, m: usize) -> R<Grid> {
    let end = |x, l, h, count| {
        if x == l {
            Ok(0)
        } else if x == h {
            Ok(count)
        } else {
            Err(deg(
                "display trim starts away from a certified chart corner",
            ))
        }
    };
    Ok((
        end(a[0], f.domain.u.min, f.domain.u.max, n)?,
        end(a[1], f.domain.v.min, f.domain.v.max, m)?,
    ))
}
fn grid_key(i: usize, j: usize, m: usize, sphere: bool) -> Grid {
    (if sphere && j == m { 0 } else { i }, j)
}
fn bind_grid(
    f: &Face,
    edges: &[(&Coedge, &[PolarSample])],
    n: usize,
    m: usize,
    sphere: bool,
) -> R<BTreeMap<Grid, PolarSample>> {
    let mut slots = BTreeMap::new();
    for &(c, row) in edges {
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return Err(deg(
                "curved display chart requires linear parameter-side trims",
            ));
        };
        let (a, b) = grid_corner(f, start, n, m)?;
        let (c0, d) = grid_corner(f, end, n, m)?;
        let span = a.abs_diff(c0) + b.abs_diff(d);
        if span + 1 != row.len() || (a != c0 && b != d) || span == 0 {
            return Err(deg("authored edge lattice and trim lattice disagree"));
        }
        for i in 0..=span {
            let u = if a < c0 {
                a + i
            } else if a > c0 {
                a - i
            } else {
                a
            };
            let v = if b < d {
                b + i
            } else if b > d {
                b - i
            } else {
                b
            };
            let p = ordered(row, c, i);
            let k = grid_key(u, v, m, sphere);
            if slots
                .insert(k, p)
                .is_some_and(|prior: PolarSample| prior.key != p.key)
            {
                return Err(deg(
                    "trim sides disagree at a physical chart corner or pole",
                ));
            }
        }
    }
    Ok(slots)
}

fn skin(
    view: &mut View,
    f: &Face,
    patch: Patch,
    edges: &[(&Coedge, &[PolarSample])],
    n: usize,
) -> R<()> {
    let sphere = patch.sphere();
    let m = if sphere { n } else { 1 };
    let slots = bind_grid(f, edges, n, m, sphere)?;
    let mut grid = Vec::with_capacity((m + 1) * (n + 1));
    for j in 0..=m {
        for i in 0..=n {
            let (p, normal) = patch.eval(i, j, n);
            let k = grid_key(i, j, m, sphere);
            let candidate = if i == 0 || i == n || j == 0 || j == m {
                let p0 = *slots
                    .get(&k)
                    .ok_or_else(|| deg("finite curved skin lost a physical boundary sample"))?;
                if (Vec3::from_f32(p0.xyz) - p).length() > view.tol * 0.375 {
                    return Err(deg(
                        "analytic skin and packed boundary exceed shared fit budget",
                    ));
                }
                p0
            } else {
                view.unique(p)?
            };
            grid.push(view.draw(candidate, normal));
        }
    }
    let at = |i, j| grid[j * (n + 1) + i];
    for j in 0..m {
        for i in 0..n {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            view.tri(f, a, b, c)?;
            // The omitted triangle's image is the same meridian-to-pole
            // segment of its paired triangle, not a second physical pole side.
            if !(sphere && j + 1 == m) {
                view.tri(f, a, c, d)?;
            } else if c != d {
                return Err(deg("curved skin did not share one unique pole index"));
            }
        }
    }
    Ok(())
}

pub(super) fn display(body: &BrepBodyV2, tol: f64) -> R<BodyDisplay> {
    // The caller has already run the independent, whole-solid analytic
    // validator. Chord budgeting applies to this admitted family only.
    let r = body
        .faces
        .iter()
        .find_map(|f| match f.surface {
            Surface3D::Sphere { radius, .. } => Some(radius),
            _ => None,
        })
        .ok_or_else(|| deg("missing finite spherical support"))?;
    let scale = body.vertices.iter().fold(r, |s, v| {
        s.max(v.position.x.abs())
            .max(v.position.y.abs())
            .max(v.position.z.abs())
    });
    if scale * (1024. * f64::EPSILON) > tol / 16. {
        return Err(deg("spherical seam arithmetic exceeds view error budget"));
    }
    // Sphere directional second derivative <= R (|du| + |dv|)^2.
    // Thus linear triangles differ from the analytic patch by <= 2 R h².
    // Cylinder angular chord <= R h²/8, straight panels/axial directions
    // are affine; convex planar sectors differ from their inscribed chord
    // by at most the same circular sagitta. Reserve separate f32 budget.
    let n = count(Q, (tol / (8. * r)).sqrt().min(Q), 1)?;
    if n.checked_mul(n)
        .and_then(|n2| n2.checked_mul(2))
        .and_then(|v| v.checked_add(40 * n + 32))
        .is_none_or(|budget| budget > MAX_TRIANGLES)
    {
        return Err(deg("spherical seam exceeds tessellation triangle budget"));
    }
    let mut view = View::new(body, tol);
    let rows = edge_bank(&mut view, body, n)?;
    let by_edge = body
        .edges
        .iter()
        .zip(&rows)
        .map(|(e, row)| (&e.id, row.as_slice()))
        .collect::<BTreeMap<_, _>>();
    for f in &body.faces {
        let uses = face_coedges(body, f)?
            .iter()
            .map(|&c| {
                by_edge
                    .get(&c.edge)
                    .copied()
                    .map(|row| (c, row))
                    .ok_or_else(|| deg("display owner lost its analytic edge"))
            })
            .collect::<R<Vec<_>>>()?;
        match f.surface {
            Surface3D::Plane { frame } => plane(&mut view, f, frame, &uses)?,
            Surface3D::Sphere { frame, radius } => {
                skin(&mut view, f, Patch::Sphere(frame, radius), &uses, n)?
            }
            Surface3D::Cylinder { frame, radius } => skin(
                &mut view,
                f,
                Patch::Cylinder(
                    frame,
                    radius,
                    [f.domain.v.min, f.domain.v.max].map(|v| frame.origin + frame.normal * v),
                ),
                &uses,
                n,
            )?,
            Surface3D::ExtrudedSurface {
                profile: Curve3D::Arc { frame, radius, .. },
                displacement,
            } => skin(
                &mut view,
                f,
                Patch::Cylinder(frame, radius, [frame.origin, frame.origin + displacement]),
                &uses,
                n,
            )?,
            _ => return Err(deg("unsupported carrier in the certified spherical seam")),
        }
    }
    view.out.finish(body, &rows).map(|(body, _)| body)
}

#[cfg(test)]
#[path = "tessellate_spherical_seam_tests.rs"]
mod tests;

//! True B-Rep topology built from exact rational NURBS faces.
//!
//! A [`BrepSolid`] is an ordered collection of [`BrepFace`]s.  Each face
//! carries a [`NurbsSurface`] (already oriented outwards for the solid
//! constructors below), one outer [`TrimLoop`] made of [`BrepEdge`]s
//! following the surface boundaries, and a `reversed` flag for faces
//! supplied by callers.  Degenerate boundary curves (surface poles and
//! seams collapsed to a point) are omitted from loops.

use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use openrhino_geom::{BoundingBox, Plane, TriMesh, Vec3};

/// One directed edge of a face loop, wrapping a NURBS curve.
#[derive(Debug, Clone)]
pub struct BrepEdge {
    pub curve: NurbsCurve,
    pub reversed: bool,
}

impl BrepEdge {
    pub fn new(curve: NurbsCurve, reversed: bool) -> Self {
        Self { curve, reversed }
    }

    pub fn start(&self) -> Vec3 {
        let (a, b) = self.curve.domain();
        if self.reversed {
            self.curve.evaluate(b)
        } else {
            self.curve.evaluate(a)
        }
    }

    pub fn end(&self) -> Vec3 {
        let (a, b) = self.curve.domain();
        if self.reversed {
            self.curve.evaluate(a)
        } else {
            self.curve.evaluate(b)
        }
    }
}

/// A closed loop of directed edges bounding a face.
#[derive(Debug, Clone)]
pub struct TrimLoop {
    pub edges: Vec<BrepEdge>,
    pub closed: bool,
}

impl TrimLoop {
    pub fn new(edges: Vec<BrepEdge>) -> Self {
        Self {
            edges,
            closed: true,
        }
    }

    /// Builds a loop from a polyline of points (closed if the last
    /// point does not repeat the first; a repeated closing point is
    /// dropped before closing the loop).
    pub fn from_points(points: Vec<Vec3>) -> Self {
        let mut pts = points;
        if pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        let mut edges = Vec::new();
        let count = pts.len();
        for i in 0..count {
            let a = pts[i];
            let b = pts[(i + 1) % count.max(1)];
            if count > 0 {
                edges.push(BrepEdge {
                    curve: line_curve(a, b),
                    reversed: false,
                });
            }
        }
        Self {
            edges,
            closed: count > 1,
        }
    }

    /// Sampled loop points (16 samples per edge, joint duplicates
    /// removed between consecutive edges).
    pub fn points(&self) -> Vec<Vec3> {
        let mut out: Vec<Vec3> = Vec::new();
        for (index, edge) in self.edges.iter().enumerate() {
            let (a, b) = edge.curve.domain();
            for s in 0..16usize {
                if index > 0 && s == 0 {
                    continue;
                }
                let t = s as f64 / 15.0;
                let parameter = if edge.reversed {
                    b + (a - b) * t
                } else {
                    a + (b - a) * t
                };
                out.push(edge.curve.evaluate(parameter));
            }
        }
        out
    }
}

/// A face of a B-Rep solid.
#[derive(Debug, Clone)]
pub struct BrepFace {
    pub surface: NurbsSurface,
    pub loops: Vec<TrimLoop>,
    pub reversed: bool,
}

impl BrepFace {
    pub fn new(surface: NurbsSurface) -> Self {
        make_face(surface, false)
    }
}

/// A B-Rep solid: named faces plus whether they form a closed shell.
#[derive(Debug, Clone)]
pub struct BrepSolid {
    pub name: String,
    pub faces: Vec<BrepFace>,
    pub closed: bool,
}

fn cp(pos: Vec3, weight: f64) -> ControlPoint {
    ControlPoint { pos, weight }
}

fn line_curve(a: Vec3, b: Vec3) -> NurbsCurve {
    NurbsCurve {
        degree: 1,
        knots: vec![0.0, 0.0, 1.0, 1.0],
        control_points: vec![cp(a, 1.0), cp(b, 1.0)],
        closed: false,
    }
}

/// Exact rational circle (9 control points, degree 2, 90-degree
/// segments) in the plane spanned by `e1`/`e2` around `centre`.
fn circle_curve(centre: Vec3, radius: f64, e1: Vec3, e2: Vec3) -> NurbsCurve {
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let mut control_points = Vec::with_capacity(9);
    for segment in 0..4 {
        let theta0 = segment as f64 * std::f64::consts::FRAC_PI_2;
        let mid = theta0 + std::f64::consts::FRAC_PI_4;
        let point = |theta: f64, scale: f64| {
            centre
                .add(e1.scale(radius * scale * theta.cos()))
                .add(e2.scale(radius * scale * theta.sin()))
        };
        control_points.push(cp(point(theta0, 1.0), 1.0));
        control_points.push(cp(point(mid, 1.0 / cos45), cos45));
    }
    control_points.push(cp(
        centre.add(e1.scale(radius)),
        1.0,
    ));
    NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0],
        control_points,
        closed: true,
    }
}

/// Semicircle profile from the south pole to the north pole in the XZ
/// plane (degree 2, two exact 90-degree rational segments).
fn semicircle_profile(centre: Vec3, radius: f64) -> NurbsCurve {
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let at = |x: f64, z: f64| centre.add(Vec3::new(x, 0.0, z));
    NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        control_points: vec![
            cp(at(0.0, -radius), 1.0),
            cp(at(radius, -radius), cos45),
            cp(at(radius, 0.0), 1.0),
            cp(at(radius, radius), cos45),
            cp(at(0.0, radius), 1.0),
        ],
        closed: false,
    }
}

/// Planar fan cap from `centre` to a (planar, closed) profile curve:
/// the `v = 0` row collapses to the centre, the `v = 1` row is the
/// profile itself.  Homogeneous blending keeps every point on the
/// straight segment centre-to-profile, so a planar profile yields an
/// exactly planar cap regardless of the profile weights.
fn cap_fan(profile: &NurbsCurve, centre: Vec3) -> NurbsSurface {
    let mut control_points = Vec::with_capacity(profile.control_points.len() * 2);
    for point in &profile.control_points {
        control_points.push(cp(centre, 1.0));
        control_points.push(*point);
    }
    NurbsSurface {
        degree_u: profile.degree,
        degree_v: 1,
        knots_u: profile.knots.clone(),
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
        num_u: profile.control_points.len(),
        num_v: 2,
        control_points,
    }
}

fn curve_is_degenerate(curve: &NurbsCurve) -> bool {
    match curve.control_points.first() {
        None => true,
        Some(first) => curve
            .control_points
            .iter()
            .all(|point| point.pos.distance(first.pos) < 1e-9),
    }
}

fn surface_u_curve(surface: &NurbsSurface, iv: usize) -> NurbsCurve {
    NurbsCurve {
        degree: surface.degree_u,
        knots: surface.knots_u.clone(),
        control_points: (0..surface.num_u)
            .map(|iu| surface.control_points[iu * surface.num_v + iv])
            .collect(),
        closed: false,
    }
}

fn surface_v_curve(surface: &NurbsSurface, iu: usize) -> NurbsCurve {
    NurbsCurve {
        degree: surface.degree_v,
        knots: surface.knots_v.clone(),
        control_points: (0..surface.num_v)
            .map(|iv| surface.control_points[iu * surface.num_v + iv])
            .collect(),
        closed: false,
    }
}

fn boundary_edge(curve: NurbsCurve, reversed: bool) -> Option<BrepEdge> {
    if curve_is_degenerate(&curve) {
        None
    } else {
        Some(BrepEdge { curve, reversed })
    }
}

fn make_face(surface: NurbsSurface, reversed: bool) -> BrepFace {
    let mut edges: Vec<BrepEdge> = Vec::new();
    if surface.num_u > 0 && surface.num_v > 0 {
        let last_u = surface.num_u - 1;
        let last_v = surface.num_v - 1;
        let candidates = [
            (surface_u_curve(&surface, 0), false),
            (surface_v_curve(&surface, last_u), false),
            (surface_u_curve(&surface, last_v), true),
            (surface_v_curve(&surface, 0), true),
        ];
        for (curve, rev) in candidates {
            if let Some(edge) = boundary_edge(curve, rev) {
                edges.push(edge);
            }
        }
    }
    BrepFace {
        surface,
        loops: vec![TrimLoop {
            closed: true,
            edges,
        }],
        reversed,
    }
}

fn face_surface(face: &BrepFace) -> NurbsSurface {
    if face.reversed {
        face.surface.flip_normal()
    } else {
        face.surface.clone()
    }
}

fn centroid(curve: &NurbsCurve) -> Vec3 {
    if curve.control_points.is_empty() {
        return Vec3::zero();
    }
    let mut sum = Vec3::zero();
    for point in &curve.control_points {
        sum = sum.add(point.pos);
    }
    sum.scale(1.0 / curve.control_points.len() as f64)
}

fn orient_outward(surface: NurbsSurface, outward_reference: Vec3, at: Vec3) -> NurbsSurface {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let du = surface.derivatives((u0 + u1) * 0.5, (v0 + v1) * 0.5);
    let _ = at;
    if du.1.cross(du.2).dot(outward_reference) < 0.0 {
        surface.flip_normal()
    } else {
        surface
    }
}

impl BrepSolid {
    /// Axis-aligned box with six planar NURBS faces, outward oriented.
    pub fn box_solid(center: Vec3, width: f64, depth: f64, height: f64) -> Self {
        let hz = height * 0.5;
        let hy = depth * 0.5;
        let hx = width * 0.5;
        let face = |normal: Vec3, offset: Vec3, u_size: f64, v_size: f64| {
            let plane = Plane::from_origin_normal(center.add(offset), normal);
            make_face(NurbsSurface::plane(plane, u_size, v_size), false)
        };
        let faces = vec![
            face(Vec3::unit_z(), Vec3::new(0.0, 0.0, hz), width, depth),
            face(
                Vec3::new(0.0, 0.0, -1.0),
                Vec3::new(0.0, 0.0, -hz),
                width,
                depth,
            ),
            face(Vec3::unit_y(), Vec3::new(0.0, hy, 0.0), height, width),
            face(
                Vec3::new(0.0, -1.0, 0.0),
                Vec3::new(0.0, -hy, 0.0),
                height,
                width,
            ),
            face(Vec3::unit_x(), Vec3::new(hx, 0.0, 0.0), height, depth),
            face(
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(-hx, 0.0, 0.0),
                height,
                depth,
            ),
        ];
        Self {
            name: "Box".to_string(),
            faces,
            closed: true,
        }
    }

    /// Right circular cylinder along +Z from the centre of its bottom
    /// cap at `base`.
    pub fn cylinder(base: Vec3, radius: f64, height: f64) -> Self {
        let top = base.add(Vec3::new(0.0, 0.0, height));
        let profile = line_curve(
            base.add(Vec3::new(radius, 0.0, 0.0)),
            top.add(Vec3::new(radius, 0.0, 0.0)),
        );
        let lateral = NurbsSurface::revolve(&profile, base, Vec3::unit_z(), 360.0)
            .flip_normal();
        let bottom_cap = cap_fan(
            &circle_curve(base, radius, Vec3::unit_x(), Vec3::unit_y()),
            base,
        );
        let top_cap = cap_fan(
            &circle_curve(top, radius, Vec3::unit_x(), Vec3::unit_y()),
            top,
        )
        .flip_normal();
        Self {
            name: "Cylinder".to_string(),
            faces: vec![
                make_face(lateral, false),
                make_face(bottom_cap, false),
                make_face(top_cap, false),
            ],
            closed: true,
        }
    }

    /// Exact rational sphere (revolved semicircle profile).
    pub fn sphere(center: Vec3, radius: f64) -> Self {
        let profile = semicircle_profile(center, radius);
        let surface = NurbsSurface::revolve(&profile, center, Vec3::unit_z(), 360.0)
            .flip_normal();
        Self {
            name: "Sphere".to_string(),
            faces: vec![make_face(surface, false)],
            closed: true,
        }
    }

    /// Right circular cone along +Z from the centre of its base cap at
    /// `base` to an apex at `base + (0, 0, height)`.
    pub fn cone(base: Vec3, radius: f64, height: f64) -> Self {
        let apex = base.add(Vec3::new(0.0, 0.0, height));
        let profile = line_curve(base.add(Vec3::new(radius, 0.0, 0.0)), apex);
        let lateral = NurbsSurface::revolve(&profile, base, Vec3::unit_z(), 360.0)
            .flip_normal();
        let bottom_cap = cap_fan(
            &circle_curve(base, radius, Vec3::unit_x(), Vec3::unit_y()),
            base,
        );
        Self {
            name: "Cone".to_string(),
            faces: vec![make_face(lateral, false), make_face(bottom_cap, false)],
            closed: true,
        }
    }

    /// Torus around the Z axis through `center` (exact rational
    /// revolution of the minor circle).
    pub fn torus(center: Vec3, major: f64, minor: f64) -> Self {
        let minor_centre = center.add(Vec3::new(major, 0.0, 0.0));
        let profile = circle_curve(
            minor_centre,
            minor,
            Vec3::unit_x(),
            Vec3::unit_z(),
        );
        let surface = NurbsSurface::revolve(&profile, center, Vec3::unit_z(), 360.0)
            .flip_normal();
        Self {
            name: "Torus".to_string(),
            faces: vec![make_face(surface, false)],
            closed: true,
        }
    }

    /// Prism obtained by extruding a planar profile curve along `dir`,
    /// capped by planar fan faces at both ends.  Lateral and cap
    /// orientations are checked against the extrusion direction and
    /// the profile centroid so the shell winds outwards for the usual
    /// counter-clockwise profile in its plane.
    pub fn extrude_capped(curve: &NurbsCurve, dir: Vec3) -> Self {
        let centre = centroid(curve);
        let mut lateral = NurbsSurface::extrude(curve, dir);
        if curve.control_points.len() > 1 {
            let (u0, u1) = lateral.domain_u();
            let (v0, v1) = lateral.domain_v();
            let umid = (u0 + u1) * 0.5;
            let vmid = (v0 + v1) * 0.5;
            let point = lateral.evaluate(umid, vmid);
            let outward = point.sub(centre.add(dir.scale(0.5)));
            if outward.length() > 1e-12 {
                lateral = orient_outward(lateral, outward, point);
            }
        }
        let mut bottom = cap_fan(curve, centre);
        bottom = orient_outward(bottom, dir.scale(-1.0), centre);
        let mut top = cap_fan(curve, centre.add(dir));
        top = orient_outward(top, dir, centre.add(dir));
        Self {
            name: "Extrude".to_string(),
            faces: vec![
                make_face(lateral, false),
                make_face(bottom, false),
                make_face(top, false),
            ],
            closed: true,
        }
    }

    /// Wraps a single surface as an open solid.
    pub fn from_surface(surface: NurbsSurface, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            faces: vec![make_face(surface, false)],
            closed: false,
        }
    }

    /// Joins existing faces into a named solid.  Four or more faces
    /// are treated as a closed shell.
    pub fn join(faces: Vec<BrepFace>, name: impl Into<String>) -> Self {
        let closed = faces.len() >= 4;
        Self {
            name: name.into(),
            faces,
            closed,
        }
    }

    /// The face surfaces (honouring each face's `reversed` flag).
    pub fn explode(&self) -> Vec<NurbsSurface> {
        self.faces.iter().map(face_surface).collect()
    }

    pub fn tessellate(&self, u_steps: usize, v_steps: usize) -> TriMesh {
        let mut mesh = TriMesh::new(self.name.clone());
        for face in &self.faces {
            let part = face_surface(face).tessellate(u_steps, v_steps, &self.name);
            mesh.merge(&part);
        }
        mesh
    }

    /// UV structure lines of every face.
    pub fn isocurves(&self, density: usize) -> Vec<openrhino_geom::Curve> {
        let lines = density.max(1);
        let samples = (density.saturating_mul(8)).max(16);
        let mut curves = Vec::new();
        for face in &self.faces {
            curves.extend(face_surface(face).isocurves(lines, lines, samples));
        }
        curves
    }

    fn map_faces(&self, transform: impl Fn(&NurbsSurface) -> NurbsSurface) -> Self {
        Self {
            name: self.name.clone(),
            faces: self
                .faces
                .iter()
                .map(|face| make_face(transform(&face.surface), face.reversed))
                .collect(),
            closed: self.closed,
        }
    }

    pub fn translate(&self, offset: Vec3) -> Self {
        self.map_faces(|surface| surface.translate(offset))
    }

    pub fn rotate_axis(&self, origin: Vec3, axis: Vec3, angle_deg: f64) -> Self {
        self.map_faces(|surface| surface.rotate_axis(origin, axis, angle_deg))
    }

    pub fn scale(&self, factor: Vec3, center: Vec3) -> Self {
        self.map_faces(|surface| surface.scale(factor, center))
    }

    /// Signed enclosed volume of a tessellation (positive when the
    /// faces wind outwards).  Convenience helper beyond the frozen
    /// method list.
    pub fn volume(&self) -> f64 {
        let mesh = self.tessellate(24, 24);
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    /// Bounding box sampled densely from the exact face surfaces
    /// (33x33 samples per face, hitting segment boundaries and poles).
    pub fn bounding_box(&self) -> BoundingBox {
        let mut bbox = BoundingBox::empty();
        let steps = 32usize;
        for face in &self.faces {
            let surface = face_surface(face);
            let (u0, u1) = surface.domain_u();
            let (v0, v1) = surface.domain_v();
            for i in 0..=steps {
                let u = u0 + (u1 - u0) * i as f64 / steps as f64;
                for j in 0..=steps {
                    let v = v0 + (v1 - v0) * j as f64 / steps as f64;
                    bbox.expand(surface.evaluate(u, v));
                }
            }
        }
        bbox
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_vec_close(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            (actual.x - expected.x).abs() < tol
                && (actual.y - expected.y).abs() < tol
                && (actual.z - expected.z).abs() < tol,
            "expected {expected:?}, got {actual:?}"
        );
    }

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    #[test]
    fn box_solid_has_six_faces_and_correct_volume() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 6);
        assert_eq!(solid.explode().len(), 6);
        for face in &solid.faces {
            assert_eq!(face.loops.len(), 1);
            assert_eq!(face.loops[0].edges.len(), 4);
            assert!(face.loops[0].points().len() >= 4);
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.5, -2.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.5, 2.0), 1e-9);
        let volume = mesh_volume(&solid.tessellate(2, 2));
        assert!((volume - 24.0).abs() < 1e-3, "volume {volume}");
        assert!(volume > 0.0);
    }

    #[test]
    fn cylinder_radius_is_exact_and_volume_matches() {
        let base = Vec3::new(1.0, 2.0, 3.0);
        let solid = BrepSolid::cylinder(base, 2.0, 5.0);
        assert_eq!(solid.faces.len(), 3);
        let lateral = &solid.faces[0].surface;
        for i in 0..=8 {
            for j in 0..=24 {
                let p = lateral.evaluate(i as f64 / 8.0, j as f64 / 24.0);
                let radius = ((p.x - 1.0).powi(2) + (p.y - 2.0).powi(2)).sqrt();
                assert!((radius - 2.0).abs() < 1e-9, "radius {radius} at {p:?}");
                assert!(p.z >= 3.0 - 1e-9 && p.z <= 8.0 + 1e-9);
            }
        }
        let expected = std::f64::consts::PI * 4.0 * 5.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, 0.0, 3.0), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(3.0, 4.0, 8.0), 1e-6);
    }

    #[test]
    fn sphere_radius_is_exact_everywhere() {
        let centre = Vec3::new(1.0, -2.0, 0.5);
        let solid = BrepSolid::sphere(centre, 3.0);
        assert_eq!(solid.faces.len(), 1);
        assert!(solid.closed);
        let surface = &solid.faces[0].surface;
        for i in 0..=16 {
            for j in 0..=24 {
                let p = surface.evaluate(i as f64 / 16.0, j as f64 / 24.0);
                let distance = p.sub(centre).length();
                assert!(
                    (distance - 3.0).abs() < 1e-9,
                    "distance {distance} at {p:?}"
                );
            }
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-2.0, -5.0, -2.5), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(4.0, 1.0, 3.5), 1e-6);
        let expected = 4.0 / 3.0 * std::f64::consts::PI * 27.0;
        let volume = mesh_volume(&solid.tessellate(36, 36));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn cone_apex_and_base_and_volume() {
        let solid = BrepSolid::cone(Vec3::zero(), 2.0, 6.0);
        assert_eq!(solid.faces.len(), 2);
        let lateral = &solid.faces[0].surface;
        for v in [0.0, 0.3, 0.75, 1.0] {
            assert_vec_close(
                lateral.evaluate(1.0, v),
                Vec3::new(0.0, 0.0, 6.0),
                1e-12,
            );
            let base_point = lateral.evaluate(0.0, v);
            let radius = (base_point.x.powi(2) + base_point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 1e-9);
        }
        let expected = std::f64::consts::PI * 4.0 * 6.0 / 3.0;
        let volume = mesh_volume(&solid.tessellate(6, 48));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
    }

    #[test]
    fn torus_tube_radius_is_exact() {
        let centre = Vec3::new(0.0, 0.0, 1.0);
        let solid = BrepSolid::torus(centre, 3.0, 1.0);
        assert_eq!(solid.faces.len(), 1);
        let surface = &solid.faces[0].surface;
        for i in 0..=16 {
            for j in 0..=24 {
                let p = surface.evaluate(i as f64 / 16.0, j as f64 / 24.0);
                let radial = ((p.x - centre.x).powi(2) + (p.y - centre.y).powi(2)).sqrt();
                let tube = ((radial - 3.0).powi(2) + (p.z - centre.z).powi(2)).sqrt();
                assert!((tube - 1.0).abs() < 1e-9, "tube radius {tube} at {p:?}");
            }
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-4.0, -4.0, 0.0), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(4.0, 4.0, 2.0), 1e-6);
        let expected = 2.0 * std::f64::consts::PI.powi(2) * 3.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn extrude_capped_rectangle_prism() {
        let rectangle = NurbsCurve {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0],
            control_points: circle_curve(
                Vec3::zero(),
                1.0,
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(0.0, 3.0, 0.0),
            )
            .control_points,
            closed: true,
        };
        let solid = BrepSolid::extrude_capped(&rectangle, Vec3::new(0.0, 0.0, 4.0));
        assert_eq!(solid.faces.len(), 3);
        assert_eq!(solid.explode().len(), 3);
        // Ellipse area pi*2*3 extruded by 4.
        let expected = std::f64::consts::PI * 2.0 * 3.0 * 4.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn from_surface_and_join() {
        let surface = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let single = BrepSolid::from_surface(surface, "Sheet");
        assert_eq!(single.name, "Sheet");
        assert_eq!(single.faces.len(), 1);
        assert!(!single.closed);
        assert_eq!(single.explode().len(), 1);

        let boxed = BrepSolid::box_solid(Vec3::zero(), 1.0, 1.0, 1.0);
        let joined = BrepSolid::join(boxed.faces.clone(), "Joined");
        assert_eq!(joined.faces.len(), 6);
        assert!(joined.closed);
        assert_eq!(joined.name, "Joined");
    }

    #[test]
    fn brep_transforms_and_isocurves() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 4.0, 2.0);
        let moved = solid.translate(Vec3::new(10.0, 0.0, 0.0));
        let bbox = moved.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(9.0, -2.0, -1.0), 1e-9);

        let rotated = solid.rotate_axis(Vec3::zero(), Vec3::unit_z(), 90.0);
        let bbox = rotated.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-2.0, -1.0, -1.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(2.0, 1.0, 1.0), 1e-9);

        let scaled = solid.scale(Vec3::new(2.0, 1.0, 1.0), Vec3::zero());
        let bbox = scaled.bounding_box();
        assert!((bbox.min.x + 2.0).abs() < 1e-9);
        assert!((bbox.max.x - 2.0).abs() < 1e-9);

        let curves = solid.isocurves(3);
        assert!(!curves.is_empty());
        assert!(curves.iter().all(|curve| curve.points.len() >= 2));
        // Original is untouched by the transforming constructors.
        let original = solid.bounding_box();
        assert_vec_close(original.min, Vec3::new(-1.0, -2.0, -1.0), 1e-9);
    }

    #[test]
    fn trim_loop_points_follow_edges() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let top = &solid.faces[0];
        let points = top.loops[0].points();
        assert!(!points.is_empty());
        for point in &points {
            assert!((point.z - 1.0).abs() < 1e-12, "top loop point {point:?}");
        }
        let first_edge = &top.loops[0].edges[0];
        assert!(first_edge.start().distance(*points.first().unwrap()) < 1e-9);
    }
}

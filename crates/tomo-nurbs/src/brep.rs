//! True B-Rep topology built from exact rational NURBS faces.
//!
//! A [`BrepSolid`] is an ordered collection of [`BrepFace`]s.  Each face
//! carries a [`NurbsSurface`] (already oriented outwards for the solid
//! constructors below), one outer [`TrimLoop`] made of [`BrepEdge`]s
//! following the surface boundaries, and a `reversed` flag for faces
//! supplied by callers.  Degenerate boundary curves (surface poles and
//! seams collapsed to a point) are omitted from loops.

use crate::curve::NurbsCurve;
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use tomo_geom::{BoundingBox, Plane, TriMesh, Vec3};
use serde::{Deserialize, Serialize};
mod legacy_profile;
mod legacy_trim_display;
mod legacy_offset;
use legacy_profile::{sample_curve_points, loop_from_trim_curve, best_fit_plane, circle_curve, semicircle_profile, cap_fan, centroid, orient_outward};
pub use legacy_profile::project_curve_to_surface_uv;
use legacy_trim_display::{mirrored_uv_loops, tessellate_trimmed};
use legacy_offset::{offset_surface, directed_curve, offset_curve_onto, ruled_wall, orient_loop};
mod shell;
mod prism;
mod prism_command;
mod display;
pub mod body;
pub use body::body_command_json;
pub mod placement;
pub mod v2;
pub mod profile;
pub use prism_command::{prism_archive_read_json, prism_command_json};
pub use prism::{Prism, PrismError, PrismFace, PrismTopology};
pub use shell::ShellCheck;

/// One directed edge of a face loop, wrapping a NURBS curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
                    curve: NurbsCurve::line(a, b),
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
///
/// `loops[0]` is the outer boundary and `loops[1..]` are inner holes.
/// `uv_loops` stores the matching parameter-space polygons (same order
/// and sample count per loop as `loops`) so trimmed faces can be
/// tessellated and panelized exactly inside their trim curves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrepFace {
    pub surface: NurbsSurface,
    pub loops: Vec<TrimLoop>,
    pub reversed: bool,
    /// Exact UV trim polygons, parallel to `loops`.  Empty for
    /// untrimmed faces (full parameter domain).
    #[serde(default)]
    pub uv_loops: Vec<Vec<[f64; 2]>>,
}

impl BrepFace {
    pub fn new(surface: NurbsSurface) -> Self {
        make_face(surface, false)
    }

    /// Builds a trimmed face from a surface plus exact UV trim loops.
    /// `uv_loops[0]` is the outer boundary, `uv_loops[1..]` are holes.
    /// The 3D loops are rebuilt from the UV polygons so both
    /// representations stay consistent.
    pub fn from_uv_loops(
        surface: NurbsSurface,
        uv_loops: Vec<Vec<[f64; 2]>>,
        reversed: bool,
    ) -> NurbsResult<Self> {
        if uv_loops.is_empty() || uv_loops[0].len() < 3 {
            return Err(NurbsError::Invalid(
                "a trimmed face needs an outer UV loop with at least 3 points".to_string(),
            ));
        }
        let mut loops = Vec::with_capacity(uv_loops.len());
        for (index, uv) in uv_loops.iter().enumerate() {
            if uv.len() < 3 {
                return Err(NurbsError::Invalid(format!(
                    "trim loop {index} needs at least 3 UV points"
                )));
            }
            let points: Vec<Vec3> = uv
                .iter()
                .map(|&[u, v]| surface.evaluate(u, v))
                .collect();
            loops.push(TrimLoop::from_points(points));
        }
        Ok(Self {
            surface,
            loops,
            reversed,
            uv_loops,
        })
    }

    /// Builds a trimmed face by pulling 3D trim curves onto `surface`.
    ///
    /// `outer_3d` bounds the face; `None` keeps the natural surface
    /// boundary (the outer UV polygon becomes the full parameter
    /// rectangle so `uv_loops` stays parallel to `loops`).  Every
    /// curve in `holes_3d` adds an inner loop.  Closed curves split
    /// at their parameter midpoint into two [`BrepEdge`]s for clean
    /// STEP import; `uv_loops` holds the matching parameter polygons.
    pub fn trimmed(
        surface: NurbsSurface,
        outer_3d: Option<&NurbsCurve>,
        holes_3d: &[NurbsCurve],
        samples: usize,
    ) -> NurbsResult<Self> {
        let samples = samples.max(3);
        let mut loops = Vec::new();
        let mut uv_loops = Vec::new();
        match outer_3d {
            Some(outer) => {
                let (uv, pulled) = project_curve_to_surface_uv(&surface, outer, samples);
                loops.push(loop_from_trim_curve(pulled, outer.closed)?);
                uv_loops.push(uv);
            }
            None => {
                let natural = make_face(surface.clone(), false);
                loops.extend(natural.loops);
                let (u0, u1) = surface.domain_u();
                let (v0, v1) = surface.domain_v();
                uv_loops.push(vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]]);
            }
        }
        for hole in holes_3d {
            let (uv, pulled) = project_curve_to_surface_uv(&surface, hole, samples);
            loops.push(loop_from_trim_curve(pulled, hole.closed)?);
            uv_loops.push(uv);
        }
        Ok(Self {
            surface,
            loops,
            reversed: false,
            uv_loops,
        })
    }

    /// Trimmed face on the best-fit plane of `outer_3d`: an exact
    /// degree-1 planar patch spanning the outer bounding box plus a
    /// 2% margin, trimmed by `outer_3d` and every curve in
    /// `holes_3d`.
    pub fn planar_trimmed(
        outer_3d: &NurbsCurve,
        holes_3d: &[NurbsCurve],
        samples: usize,
    ) -> NurbsResult<Self> {
        let frame = best_fit_plane(outer_3d)?;
        let points = sample_curve_points(outer_3d, 64);
        let mut s_min = f64::INFINITY;
        let mut s_max = f64::NEG_INFINITY;
        let mut t_min = f64::INFINITY;
        let mut t_max = f64::NEG_INFINITY;
        for point in &points {
            let d = point.sub(frame.origin);
            let s = d.dot(frame.x_axis);
            let t = d.dot(frame.y_axis);
            s_min = s_min.min(s);
            s_max = s_max.max(s);
            t_min = t_min.min(t);
            t_max = t_max.max(t);
        }
        let span_s = s_max - s_min;
        let span_t = t_max - t_min;
        let span = span_s.max(span_t);
        if !span.is_finite() || span < 1e-12 {
            return Err(NurbsError::Invalid(
                "outer curve has no planar extent to trim".to_string(),
            ));
        }
        let margin = 0.02 * span;
        let centre = frame.point_at((s_min + s_max) * 0.5, (t_min + t_max) * 0.5);
        // `from_origin_normal` derives the in-plane axes purely from
        // the normal, so re-centring keeps the axes the extent was
        // measured in.
        let plane = Plane::from_origin_normal(centre, frame.normal);
        let surface =
            NurbsSurface::plane(plane, span_s + 2.0 * margin, span_t + 2.0 * margin);
        Self::trimmed(surface, Some(outer_3d), holes_3d, samples)
    }

    /// The exact 3D boundary polylines, one per trim loop.
    pub fn loop_points(&self) -> Vec<Vec<Vec3>> {
        self.loops.iter().map(TrimLoop::points).collect()
    }

    /// Tessellation honouring the UV trim loops.
    ///
    /// Faces without `uv_loops` fall back to the plain surface grid.
    /// Trimmed faces are triangulated in parameter space over the
    /// `u_steps x v_steps` grid spanning the outer loop's UV bounding
    /// box: the outer loop (counter-clockwise) and every hole
    /// (clockwise, bridged into the outer ring) are ear-clipped, and
    /// each resulting triangle is clipped against the grid cells it
    /// touches, so curved faces keep their resolution while the trim
    /// boundary stays exact.  Positions and smooth normals come from
    /// `surface.evaluate` / `surface.normal`.
    pub fn tessellate(&self, u_steps: usize, v_steps: usize, name: &str) -> TriMesh {
        if self.uv_loops.is_empty() || self.uv_loops[0].len() < 3 {
            return face_surface(self).tessellate(u_steps, v_steps, name);
        }
        let surface = face_surface(self);
        let loops = if self.reversed {
            mirrored_uv_loops(&self.uv_loops, self.surface.domain_v())
        } else {
            self.uv_loops.clone()
        };
        tessellate_trimmed(&surface, &loops, u_steps, v_steps, name)
    }
}

/// A B-Rep solid: named faces plus whether they form a closed shell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrepSolid {
    pub name: String,
    pub faces: Vec<BrepFace>,
    pub closed: bool,
}

pub(crate) fn curve_is_degenerate(curve: &NurbsCurve) -> bool {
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

/// Natural boundary loop of a surface (degenerate poles and seams
/// omitted), wound counter-clockwise in parameter space.
pub(crate) fn boundary_edges(surface: &NurbsSurface) -> Vec<BrepEdge> {
    let mut edges: Vec<BrepEdge> = Vec::new();
    if surface.num_u > 0 && surface.num_v > 0 {
        let last_u = surface.num_u - 1;
        let last_v = surface.num_v - 1;
        let candidates = [
            (surface_u_curve(surface, 0), false),
            (surface_v_curve(surface, last_u), false),
            (surface_u_curve(surface, last_v), true),
            (surface_v_curve(surface, 0), true),
        ];
        for (curve, rev) in candidates {
            if let Some(edge) = boundary_edge(curve, rev) {
                edges.push(edge);
            }
        }
    }
    edges
}

fn make_face(surface: NurbsSurface, reversed: bool) -> BrepFace {
    let edges = boundary_edges(&surface);
    BrepFace {
        surface,
        loops: vec![TrimLoop {
            closed: true,
            edges,
        }],
        reversed,
        uv_loops: Vec::new(),
    }
}

fn face_surface(face: &BrepFace) -> NurbsSurface {
    if face.reversed {
        face.surface.flip_normal()
    } else {
        face.surface.clone()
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
        let profile = NurbsCurve::line(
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
        let profile = NurbsCurve::line(base.add(Vec3::new(radius, 0.0, 0.0)), apex);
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
        let cap = cap_fan(curve, centre);
        // Translate the whole cap, including its rational rim, to the side's end.
        let top = orient_outward(cap.translate(dir), dir, centre.add(dir));
        let bottom = orient_outward(cap, dir.scale(-1.0), centre);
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

    /// Only set closed when the boundary is certified; see check_shell for diagnostics.
    pub fn join(faces: Vec<BrepFace>, name: impl Into<String>) -> Self {
        let closed = matches!(shell::check(&faces, 1e-9), ShellCheck::Valid { .. });
        Self {
            name: name.into(),
            faces,
            closed,
        }
    }

    /// Closed shell of a trimmed face offset by `thickness`.
    ///
    /// The shell is exact NURBS throughout: the original trimmed face
    /// becomes the outer skin, the same surface offset by `thickness`
    /// against its normal (control net, degrees, knots and weights
    /// preserved, so the UV trim polygons stay valid) becomes the
    /// reversed inner skin, and every outer and inner trim loop gets an
    /// exact ruled [`NurbsSurface`] side wall that shares the trim
    /// curve with both skins.  Loop orientation (outer loops
    /// counter-clockwise, holes clockwise in UV) makes every wall
    /// normal point out of the shell.
    pub fn offset_trimmed_shell(
        face: &BrepFace,
        thickness: f64,
        name: impl Into<String>,
    ) -> NurbsResult<Self> {
        if !thickness.is_finite() || thickness.abs() < 1e-12 {
            return Err(NurbsError::Invalid(
                "offset thickness must be finite and non-zero".to_string(),
            ));
        }
        if face.uv_loops.is_empty() || face.loops.is_empty() {
            return Err(NurbsError::Invalid(
                "offset_trimmed_shell needs a trimmed face with UV trim loops".to_string(),
            ));
        }
        let outer_surface = face_surface(face);
        let uv_loops = if face.reversed {
            mirrored_uv_loops(&face.uv_loops, face.surface.domain_v())
        } else {
            face.uv_loops.clone()
        };
        // The inner skin sits against the outer normal, so the shell
        // grows downwards when `thickness` is positive.
        let inner_surface = offset_surface(&outer_surface, -thickness);

        let mut outer_loops: Vec<TrimLoop> = Vec::with_capacity(face.loops.len());
        let mut inner_loops: Vec<TrimLoop> = Vec::with_capacity(face.loops.len());
        let mut walls: Vec<BrepFace> = Vec::new();
        for (index, trim) in face.loops.iter().enumerate() {
            let edges = orient_loop(trim, &outer_surface, index == 0);
            let mut outer_edges: Vec<BrepEdge> = Vec::with_capacity(edges.len());
            let mut inner_edges: Vec<BrepEdge> = Vec::with_capacity(edges.len());
            for edge in &edges {
                if curve_is_degenerate(&edge.curve) {
                    continue;
                }
                let top = directed_curve(&edge.curve, edge.reversed);
                let bottom = offset_curve_onto(&top, &outer_surface, &inner_surface);
                let wall = ruled_wall(&top, &bottom)?;
                let top_start = top.start_point();
                let top_end = top.end_point();
                let bottom_start = bottom.start_point();
                let bottom_end = bottom.end_point();
                // Wall loop follows the wall's own (u, v) orientation:
                // v = 0 is the inner curve, v = 1 the outer one.
                walls.push(BrepFace {
                    surface: wall,
                    loops: vec![TrimLoop {
                        edges: vec![
                            BrepEdge {
                                curve: bottom.clone(),
                                reversed: false,
                            },
                            BrepEdge {
                                curve: NurbsCurve::line(bottom_end, top_end),
                                reversed: false,
                            },
                            BrepEdge {
                                curve: top.clone(),
                                reversed: true,
                            },
                            BrepEdge {
                                curve: NurbsCurve::line(top_start, bottom_start),
                                reversed: false,
                            },
                        ],
                        closed: true,
                    }],
                    reversed: false,
                    uv_loops: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
                });
                outer_edges.push(BrepEdge {
                    curve: top,
                    reversed: false,
                });
                inner_edges.push(BrepEdge {
                    curve: bottom,
                    reversed: false,
                });
            }
            outer_loops.push(TrimLoop {
                edges: outer_edges,
                closed: true,
            });
            // The inner skin is reversed, so its loop runs backwards.
            inner_edges.reverse();
            for edge in &mut inner_edges {
                edge.reversed = !edge.reversed;
            }
            inner_loops.push(TrimLoop {
                edges: inner_edges,
                closed: true,
            });
        }

        let mut faces = vec![
            BrepFace {
                surface: outer_surface,
                loops: outer_loops,
                reversed: false,
                uv_loops: uv_loops.clone(),
            },
            BrepFace {
                surface: inner_surface,
                loops: inner_loops,
                reversed: true,
                uv_loops,
            },
        ];
        faces.extend(walls);

        Ok(Self {
            name: name.into(),
            faces,
            closed: true,
        })
    }
    /// The face surfaces (honouring each face's `reversed` flag).
    pub fn explode(&self) -> Vec<NurbsSurface> {
        self.faces.iter().map(face_surface).collect()
    }

    pub fn tessellate(&self, u_steps: usize, v_steps: usize) -> TriMesh {
        let mut mesh = TriMesh::new(self.name.clone());
        for face in &self.faces {
            let part = face.tessellate(u_steps, v_steps, &self.name);
            mesh.merge(&part);
        }
        mesh
    }

    /// UV structure lines of every face.
    pub fn isocurves(&self, density: usize) -> Vec<tomo_geom::Curve> {
        let lines = density.max(1);
        let samples = (density.saturating_mul(8)).max(16);
        let mut curves = Vec::new();
        for face in &self.faces {
            curves.extend(face_surface(face).isocurves(lines, lines, samples));
        }
        curves
    }

    /// Maps a surface transform and the matching curve transform over
    /// every face: surfaces and every `BrepEdge` curve inside the
    /// trim loops move together, and parameter-space `uv_loops` are
    /// carried over untouched (a rigid or scaling transform does not
    /// change surface parameters).
    fn map_faces(
        &self,
        transform: impl Fn(&NurbsSurface) -> NurbsSurface,
        transform_curve: impl Fn(&NurbsCurve) -> NurbsCurve,
    ) -> Self {
        Self {
            name: self.name.clone(),
            faces: self
                .faces
                .iter()
                .map(|face| BrepFace {
                    surface: transform(&face.surface),
                    loops: face
                        .loops
                        .iter()
                        .map(|l| TrimLoop {
                            closed: l.closed,
                            edges: l
                                .edges
                                .iter()
                                .map(|edge| BrepEdge {
                                    curve: transform_curve(&edge.curve),
                                    reversed: edge.reversed,
                                })
                                .collect(),
                        })
                        .collect(),
                    reversed: face.reversed,
                    uv_loops: face.uv_loops.clone(),
                })
                .collect(),
            closed: self.closed,
        }
    }

    pub fn translate(&self, offset: Vec3) -> Self {
        self.map_faces(
            |surface| surface.translate(offset),
            |curve| curve.translate(offset),
        )
    }

    pub fn rotate_axis(&self, origin: Vec3, axis: Vec3, angle_deg: f64) -> Self {
        self.map_faces(
            |surface| surface.rotate_axis(origin, axis, angle_deg),
            |curve| curve.rotate_axis(origin, axis, angle_deg),
        )
    }

    pub fn scale(&self, factor: Vec3, center: Vec3) -> Self {
        self.map_faces(
            |surface| surface.scale(factor, center),
            |curve| curve.scale(factor, center),
        )
    }

    /// Signed volume; NaN for open joins and proven invalid shells.
    /// Legacy analytic constructors can still return a tessellation
    /// estimate. For quantities, require `check_shell` to return Valid.
    pub fn volume(&self) -> f64 {
        if !self.closed {
            return f64::NAN;
        }
        match self.check_shell(1e-9) {
            ShellCheck::Valid { volume } => return volume,
            ShellCheck::Invalid { .. } => return f64::NAN,
            ShellCheck::Unknown { .. } => {}
        }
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
#[path="brep/legacy_tests.rs"]
mod tests;

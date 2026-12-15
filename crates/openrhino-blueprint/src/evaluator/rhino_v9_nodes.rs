//! Rhino V9 / V8 pure node evaluators: conic & catenary curves, Elmo
//! rebuild, curve inflate/stretch/fillet/sub/offset/GCon, developable
//! loft, drape, paraboloid, truncated pyramid, ribbon, tween and
//! variable-offset surfaces, SubD multipipe/loft/sweeps/radiate/quad
//! remesh, shrink-wrap, Make2D, section/contour curves, maelstrom and
//! soft-move mesh edits, clash detection and hydrostatics.
//!
//! Every node calls the real kernel function in `openrhino-nurbs`,
//! `openrhino-subd` or `openrhino-geom`, coercing sampled blueprint
//! curves/meshes to exact NURBS/SubD types with the shared evaluator
//! helpers, and tessellates NURBS/SubD results back to blueprint
//! `Geometry`/`Curve`/`CurveList` pins. Empty curve/mesh inputs fall
//! back to a small canonical sample so a default-wired node still
//! evaluates to visible geometry; kernel failures warn and emit the
//! pin's empty default.

use openrhino_geom::{
    attractor_field_weights, clash_detect_meshes, code_stair_run_mesh,
    compute_adaptive_shading_solar, compute_auditorium_raytrace, compute_axial_analysis,
    compute_daylight_depth, compute_egress_dijkstra, compute_embodied_carbon_lca,
    compute_fruin_los_audit, compute_isochrone_walkshed, compute_land_use_entropy,
    compute_robotic_timber_toolpath, compute_sabine_eyring_rt60, compute_social_force_crowd,
    compute_solar_position,
    compute_solar_radiation_grid, compute_thrust_network_vault, compute_truss_fea_3d,
    compute_utci_comfort,
    compute_vga_analysis, compute_wind_canyon, contour_meshes, convex_hull_3d,
    cross_section_properties_2d, cull_by_pattern, curve_boolean_2d, curve_offset_2d_miter,
    daylight_sky_view_factor, delaunay_triangulation_2d, diagrid_frame_mesh,
    dispatch_by_pattern, generate_acoustic_canopy_array, generate_commercial_cluster,
    generate_commercial_floorplan, generate_concert_hall_shell,
    generate_core_floorplan, generate_funicular_vault_shell, generate_kinetic_origami_facade,
    generate_parking_layout, generate_robotic_timber_pavilion, generate_solar_courtyard,
    generate_stadium_vomitory_bowl, generate_timber_gridshell, generate_tod_district_masterplan,
    generate_topo_opt_cantilever, generate_transit_concourse_hub, generate_transit_corridor_blocks,
    generate_wind_streamlines,
    geodesic_dome_mesh, hex_grid_curves,
    hydrostatics_report, jitter_list,
    kinetic_louvre_facade_mesh, maelstrom_mesh, make_2d_projection, make_box,
    marching_squares_isolines, medial_axis_skeleton_2d, mesh_voxel_remesh,
    parse_bool_pattern, section_meshes, shadow_cast_polygons, shift_list,
    shortest_path_on_mesh, shrink_wrap_meshes, simulate_space_syntax_agents, soft_move_mesh,
    solar_incidence_analysis, space_frame_truss_mesh, spiral_stair_mesh, sub_list,
    tensile_membrane_relax, tpms_minimal_surface_mesh, tregenza_sky_dome,
    una_betweenness_within_radius,
    una_closeness_and_straightness, una_gravity_all, una_huff_expected_visits, una_reach_all,
    vector_field_streamlines_2d, viewshed_isovist_2d, voronoi_cells_2d,
    waffle_ribs_from_mesh, weave_lists, Curve, CurveBool2DOp, CurveKind, Make2DView, Plane,
    TpmsKind, TriMesh, UnaNetwork, Vec3,
};
use openrhino_nurbs::{
    elmo_rebuild_curve, inflate_curve_2d, nurbs_catenary, nurbs_dev_loft, nurbs_drape_surface,
    nurbs_extract_isocurve, nurbs_extrude_srf, nurbs_fillet_corners, nurbs_gcon, nurbs_hyperbola,
    nurbs_offset_normal, nurbs_parabola, nurbs_paraboloid, nurbs_project_curve_to_surface,
    nurbs_contour_surface, nurbs_pull_curve_to_surface, nurbs_ribbon_offset, nurbs_sub_crv,
    nurbs_surface_surface_intersect, nurbs_truncated_pyramid, nurbs_tween_surfaces,
    nurbs_variable_offset_srf, stretch_curve, FilletCorners, NurbsCurve, NurbsSurface,
    OffsetNormal, SubCrv, TweenSurfaces, VariableOffsetSrf,
};
use openrhino_nurbs::ssi_unroll::nurbs_unroll_developable as nurbs_unroll_developable_ssi;
use openrhino_subd::{
    quad_remesh_trimesh, subd_loft, subd_multipipe, subd_radiate, subd_sweep1, subd_sweep2,
    SubDMesh,
};

use super::{
    brep_tessellation, clamp_usize, empty_curve, finite_or, merge_two, nurbs_curve_to_curve,
    pin_as_nurbs_curve, positive_or, Evaluator,
};
use crate::graph::NodeInstance;
use crate::types::PinValue;

fn out(name: &str, value: PinValue) -> (String, PinValue) {
    (name.to_string(), value)
}

fn empty_curve_value() -> PinValue {
    PinValue::Curve(empty_curve())
}

fn empty_geometry_value() -> PinValue {
    PinValue::Geometry(TriMesh::new(""))
}

fn curve_geometry(curve: &NurbsCurve, samples: usize) -> PinValue {
    PinValue::Curve(nurbs_curve_to_curve(curve, samples))
}

fn surface_geometry(surface: &NurbsSurface) -> TriMesh {
    let mut mesh = surface.tessellate(16, 16, "");
    mesh.compute_smooth_normals();
    mesh
}

fn fallback_curve() -> Curve {
    Curve {
        points: vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 2.0),
            Vec3::new(10.0, 0.0, 0.0),
        ],
        closed: false,
        kind: CurveKind::Polyline,
    }
}

fn fallback_profile() -> Curve {
    Curve {
        points: vec![
            Vec3::new(0.0, 1.0, 1.0),
            Vec3::new(0.0, -1.0, 1.0),
            Vec3::new(0.0, -1.0, -1.0),
            Vec3::new(0.0, 1.0, -1.0),
        ],
        closed: true,
        kind: CurveKind::Polyline,
    }
}

fn fallback_box() -> TriMesh {
    make_box(2.0, 2.0, 2.0, Vec3::zero())
}

fn rect_curve(x0: f64, y0: f64, x1: f64, y1: f64) -> Curve {
    Curve {
        points: vec![
            Vec3::new(x0, y0, 0.0),
            Vec3::new(x1, y0, 0.0),
            Vec3::new(x1, y1, 0.0),
            Vec3::new(x0, y1, 0.0),
        ],
        closed: true,
        kind: CurveKind::Polyline,
    }
}

fn vec3_list_value(value: PinValue) -> Vec<Vec3> {
    match value {
        PinValue::Vec3List(values) => values,
        PinValue::Vec3(value) => vec![value],
        _ => Vec::new(),
    }
}

/// Parse a weave pattern such as `"0,1"` into `0`/`1` entries
/// (comma/semicolon/whitespace separated, any non-zero as `1`).
/// Empty or all-invalid patterns default to alternating `[0, 1]`.
fn parse_usize_pattern(pattern: &str) -> Vec<usize> {
    let mut values = Vec::new();
    for token in pattern.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        if let Ok(v) = token.parse::<f64>() {
            if v.is_finite() {
                values.push(if v == 0.0 { 0 } else { 1 });
            }
        }
    }
    if values.is_empty() {
        vec![0, 1]
    } else {
        values
    }
}

fn float_list_value(value: PinValue) -> Vec<f64> {
    match value {
        PinValue::FloatList(values) => values,
        PinValue::Float(value) => vec![value],
        PinValue::Int(value) => vec![value as f64],
        _ => Vec::new(),
    }
}

fn seg2d_intersect(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> bool {
    fn cross(o: Vec3, p: Vec3, q: Vec3) -> f64 {
        (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x)
    }
    fn on_segment(o: Vec3, p: Vec3, q: Vec3) -> bool {
        p.x >= o.x.min(q.x) - 1e-9
            && p.x <= o.x.max(q.x) + 1e-9
            && p.y >= o.y.min(q.y) - 1e-9
            && p.y <= o.y.max(q.y) + 1e-9
    }
    let d1 = cross(c, d, a);
    let d2 = cross(c, d, b);
    let d3 = cross(a, b, c);
    let d4 = cross(a, b, d);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    (d1.abs() <= 1e-9 && on_segment(c, a, d))
        || (d2.abs() <= 1e-9 && on_segment(c, b, d))
        || (d3.abs() <= 1e-9 && on_segment(a, c, b))
        || (d4.abs() <= 1e-9 && on_segment(a, d, b))
}

/// Normalized axial "choice" (through-movement): for every pair of
/// lines, one canonical shortest path on the intersection graph
/// credits each intermediate line, then values are scaled to peak 1.
/// The geom kernel reports connectivity/integration but no choice, so
/// the blueprint layer derives it here.
fn axial_choice(lines: &[Curve]) -> Vec<f64> {
    use std::collections::VecDeque;
    let n = lines.len();
    if n == 0 {
        return Vec::new();
    }
    let mut segments: Vec<Vec<(Vec3, Vec3)>> = Vec::with_capacity(n);
    for line in lines {
        let mut segs = Vec::new();
        if line.points.len() >= 2 {
            for pair in line.points.windows(2) {
                segs.push((pair[0], pair[1]));
            }
            if line.closed {
                segs.push((*line.points.last().unwrap(), line.points[0]));
            }
        }
        segments.push(segs);
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        for j in (i + 1)..n {
            let hit = segments[i]
                .iter()
                .any(|(a, b)| segments[j].iter().any(|(c, d)| seg2d_intersect(*a, *b, *c, *d)));
            if hit {
                adj[i].push(j);
                adj[j].push(i);
            }
        }
    }
    let mut choice = vec![0.0f64; n];
    for src in 0..n {
        let mut dist = vec![usize::MAX; n];
        let mut queue = VecDeque::from([src]);
        dist[src] = 0;
        while let Some(v) = queue.pop_front() {
            for &w in &adj[v] {
                if dist[w] == usize::MAX {
                    dist[w] = dist[v] + 1;
                    queue.push_back(w);
                }
            }
        }
        for target in (src + 1)..n {
            if dist[target] == usize::MAX || dist[target] < 2 {
                continue;
            }
            let mut cur = target;
            while cur != src {
                let step = dist[cur];
                let Some(prev) = adj[cur]
                    .iter()
                    .copied()
                    .filter(|&p| dist[p] + 1 == step)
                    .min()
                else {
                    break;
                };
                if prev != src {
                    choice[prev] += 1.0;
                }
                cur = prev;
            }
        }
    }
    let peak = choice.iter().copied().fold(0.0f64, f64::max);
    if peak > 0.0 && peak.is_finite() {
        choice.iter().map(|v| finite_or(v / peak, 0.0)).collect()
    } else {
        vec![0.0; n]
    }
}

fn fallback_sites() -> Vec<Vec3> {
    vec![
        Vec3::new(2.0, 2.0, 0.0),
        Vec3::new(8.0, 2.0, 0.0),
        Vec3::new(8.0, 8.0, 0.0),
        Vec3::new(2.0, 8.0, 0.0),
        Vec3::new(5.0, 5.0, 0.0),
    ]
}

fn fallback_grid_points() -> Vec<Vec3> {
    let mut pts = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            pts.push(Vec3::new(
                -4.5 + i as f64 * 3.0,
                -4.5 + j as f64 * 3.0,
                ((i + j) % 3) as f64 * 0.5,
            ));
        }
    }
    pts
}

fn fallback_cube_points() -> Vec<Vec3> {
    let mut pts = Vec::new();
    for x in [-2.0, 2.0] {
        for y in [-2.0, 2.0] {
            for z in [-2.0, 2.0] {
                pts.push(Vec3::new(x, y, z));
            }
        }
    }
    pts
}

fn fallback_nurbs() -> NurbsCurve {
    pin_as_nurbs_curve(&PinValue::Curve(fallback_curve()))
        .expect("fallback curve must lift to a NURBS curve")
}

fn surface_from_value(value: &PinValue) -> Option<NurbsSurface> {
    match value {
        PinValue::NurbsSurface(surface) => Some(surface.clone()),
        PinValue::Brep(brep) => brep.faces.first().map(|face| {
            if face.reversed {
                face.surface.flip_normal()
            } else {
                face.surface.clone()
            }
        }),
        PinValue::BrepList(list) => list.first().and_then(|brep| brep.faces.first()).map(
            |face| {
                if face.reversed {
                    face.surface.flip_normal()
                } else {
                    face.surface.clone()
                }
            },
        ),
        PinValue::NurbsCurve(curve) => Some(NurbsSurface::extrude(curve, Vec3::unit_z())),
        PinValue::Curve(curve) => pin_as_nurbs_curve(&PinValue::Curve(curve.clone()))
            .map(|nurbs| NurbsSurface::extrude(&nurbs, Vec3::unit_z())),
        PinValue::CurveList(curves) if curves.len() >= 2 => {
            let lifted: Option<Vec<NurbsCurve>> = curves
                .iter()
                .map(|c| pin_as_nurbs_curve(&PinValue::Curve(c.clone())))
                .collect();
            lifted.map(|sections| NurbsSurface::loft(&sections))
        }
        _ => None,
    }
}

/// Dominant plane through a display mesh: the bounding-box axis with the
/// smallest extent becomes the plane normal and the other two extents
/// size the plane. Keeps `Geometry` inputs (planes, boxes) usable by the
/// surface-only kernels.
fn surface_from_mesh(mesh: &TriMesh) -> Option<NurbsSurface> {
    if mesh.positions.is_empty() {
        return None;
    }
    let bounds = mesh.bounding_box();
    if !(bounds.max.x >= bounds.min.x && bounds.max.y >= bounds.min.y && bounds.max.z >= bounds.min.z)
    {
        return None;
    }
    let size = bounds.max - bounds.min;
    let center = (bounds.max + bounds.min).scale(0.5);
    let (normal, width, height) = if size.z <= size.x && size.z <= size.y {
        (Vec3::unit_z(), size.x, size.y)
    } else if size.y <= size.x {
        (Vec3::unit_y(), size.x, size.z)
    } else {
        (Vec3::unit_x(), size.y, size.z)
    };
    Some(NurbsSurface::plane(
        Plane::from_origin_normal(center, normal),
        width.max(1e-6),
        height.max(1e-6),
    ))
}

impl<'a> Evaluator<'a> {
    fn warn_v9(&mut self, node: &NodeInstance, message: &str) {
        self.diagnose(
            Some(&node.id),
            "warning",
            format!("{}: {message}", node.kind),
        );
    }

    fn in_nurbs(&mut self, node: &NodeInstance, pin_id: &str) -> NurbsCurve {
        let value = self.resolve_input(node, pin_id);
        pin_as_nurbs_curve(&value).unwrap_or_else(fallback_nurbs)
    }

    fn in_surface(&mut self, node: &NodeInstance, pin_id: &str) -> NurbsSurface {
        let value = self.resolve_input(node, pin_id);
        surface_from_value(&value)
            .unwrap_or_else(|| NurbsSurface::extrude(&fallback_nurbs(), Vec3::unit_z()))
    }

    fn in_geometry_or(&mut self, node: &NodeInstance, pin_id: &str, fallback: TriMesh) -> TriMesh {
        let mesh = self.in_geometry(node, pin_id);
        if mesh.triangle_count() == 0 {
            fallback
        } else {
            mesh
        }
    }

    /// Surface for the `geometry` pin of the project/pull/isocurve
    /// nodes: exact NURBS surfaces and B-Rep faces pass through,
    /// display meshes use their dominant plane, and an empty input
    /// falls back to a canonical extruded strip.
    fn in_surface_from_geometry(&mut self, node: &NodeInstance, pin_id: &str) -> NurbsSurface {
        let value = self.resolve_input(node, pin_id);
        if let PinValue::Geometry(mesh) = &value {
            if let Some(surface) = surface_from_mesh(mesh) {
                return surface;
            }
        }
        surface_from_value(&value)
            .unwrap_or_else(|| NurbsSurface::extrude(&fallback_nurbs(), Vec3::unit_z()))
    }

    fn in_vec3_list_v9(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<Vec3> {
        vec3_list_value(self.resolve_input(node, pin_id))
    }

    fn in_float_list_v9(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<f64> {
        float_list_value(self.resolve_input(node, pin_id))
    }

    fn in_geometry_list_v9(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<TriMesh> {
        match self.resolve_input(node, pin_id) {
            PinValue::GeometryList(list) => list,
            PinValue::Geometry(mesh) => {
                if mesh.positions.is_empty() {
                    Vec::new()
                } else {
                    vec![mesh]
                }
            }
            PinValue::Brep(brep) => vec![brep_tessellation(&brep)],
            PinValue::BrepList(list) => list.iter().map(brep_tessellation).collect(),
            PinValue::NurbsSurface(surface) => vec![surface_geometry(&surface)],
            _ => Vec::new(),
        }
    }

    fn dir_or_z(&mut self, node: &NodeInstance, pin_id: &str) -> Vec3 {
        let dir = self.in_vec3(node, pin_id);
        if dir.length() < 1e-12 {
            Vec3::unit_z()
        } else {
            dir
        }
    }

    pub(super) fn compute_rhino_v9_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Curve --------------------------------------------------
            "curve.catenary" => {
                let start = self.in_vec3(node, "origin");
                let end = self.in_vec3(node, "end");
                let length = positive_or(self.in_f64(node, "length"), 12.0);
                let count = clamp_usize(self.in_i64(node, "count"), 2, 256);
                match nurbs_catenary(start, end, length, count) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "catenary kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.parabola" => {
                let vertex = self.in_vec3(node, "origin");
                let focus = self.in_vec3(node, "center");
                let extent = positive_or(self.in_f64(node, "length"), 5.0);
                let count = clamp_usize(self.in_i64(node, "count"), 2, 256);
                match nurbs_parabola(vertex, focus, extent, count) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "parabola kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.hyperbola" => {
                let center = self.in_vec3(node, "center");
                let a = positive_or(self.in_f64(node, "radius"), 3.0);
                let b = positive_or(self.in_f64(node, "height"), 2.0);
                let extent = positive_or(self.in_f64(node, "length"), 1.0);
                let count = clamp_usize(self.in_i64(node, "count"), 2, 256);
                match nurbs_hyperbola(center, a, b, extent, count) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "hyperbola kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.elmo_rebuild" => {
                let curve = self.in_nurbs(node, "curve");
                let target = clamp_usize(self.in_i64(node, "count"), 2, 256);
                let degree = clamp_usize(self.in_i64(node, "degree"), 1, 7);
                let smooth = finite_or(self.in_f64(node, "smooth"), 0.1).max(0.0);
                match elmo_rebuild_curve(&curve, target, degree, smooth) {
                    Ok(rebuilt) => vec![out("curve", curve_geometry(&rebuilt, 48))],
                    Err(_) => {
                        self.warn_v9(node, "Elmo rebuild kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.inflate" => {
                let curve = self.in_nurbs(node, "curve");
                let amount = finite_or(self.in_f64(node, "distance"), 0.5);
                match inflate_curve_2d(&curve, amount) {
                    Ok(inflated) => vec![out("curve", curve_geometry(&inflated, 48))],
                    Err(_) => {
                        self.warn_v9(node, "inflate kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.stretch" => {
                let curve = self.in_nurbs(node, "curve");
                let target = positive_or(self.in_f64(node, "length"), 12.0);
                let from_end = self.in_bool(node, "from_end");
                match stretch_curve(&curve, from_end, target) {
                    Ok(stretched) => vec![out("curve", curve_geometry(&stretched, 48))],
                    Err(_) => {
                        self.warn_v9(node, "stretch kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.fillet_corners" => {
                let curve = self.in_nurbs(node, "curve");
                let radius = positive_or(self.in_f64(node, "radius"), 0.5);
                match nurbs_fillet_corners(&curve, &FilletCorners::new(radius)) {
                    Ok(filleted) => vec![out("curve", curve_geometry(&filleted, 48))],
                    Err(_) => {
                        self.warn_v9(node, "fillet-corners kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.sub_curve" => {
                let curve = self.in_nurbs(node, "curve");
                let t0 = finite_or(self.in_f64(node, "t0"), 0.25).clamp(0.0, 0.9);
                let t1 = finite_or(self.in_f64(node, "t1"), 0.75).clamp(t0 + 0.01, 1.0);
                match nurbs_sub_crv(&curve, &SubCrv::new(t0, t1)) {
                    Ok(sub) => vec![out("curve", curve_geometry(&sub, 48))],
                    Err(_) => {
                        self.warn_v9(node, "sub-curve kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.offset_normal" => {
                let curve = self.in_nurbs(node, "curve");
                let distance = finite_or(self.in_f64(node, "distance"), 0.5);
                match nurbs_offset_normal(&curve, &OffsetNormal::new(distance)) {
                    Ok(offset) => vec![out("curve", curve_geometry(&offset, 48))],
                    Err(_) => {
                        self.warn_v9(node, "offset-normal kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.gcon" => {
                let a = self.in_nurbs(node, "curve_a");
                let b = self.in_nurbs(node, "curve_b");
                let (gap, angle, curvature) = nurbs_gcon(&a, &b);
                vec![
                    out("result", PinValue::Float(angle)),
                    out("gap", PinValue::Float(gap)),
                    out("curvature", PinValue::Float(curvature)),
                ]
            }
            "curve.project_to_srf" => {
                let curve = self.in_nurbs(node, "curve");
                let surface = self.in_surface_from_geometry(node, "geometry");
                let mut direction = self.in_vec3(node, "direction");
                if direction.length() < 1e-12 {
                    direction = Vec3::new(0.0, 0.0, -1.0);
                }
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 4096);
                match nurbs_project_curve_to_surface(&curve, &surface, direction, samples) {
                    Ok(projected) => vec![out(
                        "curves",
                        PinValue::CurveList(
                            projected
                                .iter()
                                .map(|curve| nurbs_curve_to_curve(curve, 48))
                                .collect(),
                        ),
                    )],
                    Err(_) => {
                        self.warn_v9(node, "project kernel rejected its inputs");
                        vec![out("curves", PinValue::CurveList(Vec::new()))]
                    }
                }
            }
            "curve.pull_to_srf" => {
                let curve = self.in_nurbs(node, "curve");
                let surface = self.in_surface_from_geometry(node, "geometry");
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 4096);
                match nurbs_pull_curve_to_surface(&curve, &surface, samples) {
                    Ok(pulled) => vec![out("curve", curve_geometry(&pulled, 48))],
                    Err(_) => {
                        self.warn_v9(node, "pull kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.extract_isocurve" => {
                let surface = self.in_surface_from_geometry(node, "geometry");
                let is_u = self.in_bool(node, "is_u");
                let param = finite_or(self.in_f64(node, "param"), 0.5);
                match nurbs_extract_isocurve(&surface, is_u, param) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "isocurve kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
            }
            "curve.srf_srf_intersect" => {
                let surface_a = self.in_surface_from_geometry(node, "geometry_a");
                let surface_b = self.in_surface_from_geometry(node, "geometry_b");
                let tolerance = positive_or(self.in_f64(node, "tolerance"), 0.01);
                match nurbs_surface_surface_intersect(&surface_a, &surface_b, tolerance) {
                    Ok(curves) => vec![out(
                        "curves",
                        PinValue::CurveList(
                            curves
                                .iter()
                                .map(|curve| nurbs_curve_to_curve(curve, 48))
                                .collect(),
                        ),
                    )],
                    Err(_) => {
                        self.warn_v9(node, "surface-surface intersect kernel rejected its inputs");
                        vec![out("curves", PinValue::CurveList(Vec::new()))]
                    }
                }
            }
            "curve.nurbs_contour" => {
                let surface = self.in_surface_from_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let normal = self.dir_or_z(node, "normal");
                let spacing = positive_or(self.in_f64(node, "spacing"), 1.0);
                match nurbs_contour_surface(&surface, origin, normal, spacing) {
                    Ok(curves) => vec![out(
                        "curves",
                        PinValue::CurveList(
                            curves
                                .iter()
                                .map(|curve| nurbs_curve_to_curve(curve, 48))
                                .collect(),
                        ),
                    )],
                    Err(_) => {
                        self.warn_v9(node, "contour kernel rejected its inputs");
                        vec![out("curves", PinValue::CurveList(Vec::new()))]
                    }
                }
            }
            "solid.unroll_srf" => {
                let surface = self.in_surface_from_geometry(node, "geometry");
                let samples_u = clamp_usize(self.in_i64(node, "samples_u"), 1, 512);
                let samples_v = clamp_usize(self.in_i64(node, "samples_v"), 1, 512);
                match nurbs_unroll_developable_ssi(&surface, samples_u, samples_v) {
                    Ok((flat, distortion)) => vec![
                        out("geometry", PinValue::Geometry(surface_geometry(&flat))),
                        out("distortion", PinValue::Float(distortion)),
                    ],
                    Err(_) => {
                        self.warn_v9(node, "unroll kernel rejected its inputs");
                        vec![
                            out("geometry", empty_geometry_value()),
                            out("distortion", PinValue::Float(0.0)),
                        ]
                    }
                }
            }
            // ---- Solid / surface ---------------------------------------
            "solid.dev_loft" => {
                let a = self.in_nurbs(node, "curve_a");
                let b = self.in_nurbs(node, "curve_b");
                let samples = clamp_usize(self.in_i64(node, "count"), 2, 128);
                match nurbs_dev_loft(&a, &b, samples) {
                    Ok(surface) => vec![out("geometry", PinValue::Geometry(surface_geometry(&surface)))],
                    Err(_) => {
                        self.warn_v9(node, "developable loft kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "solid.drape" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let n = clamp_usize(self.in_i64(node, "count"), 2, 64);
                let z_top = finite_or(self.in_f64(node, "height"), 10.0);
                match nurbs_drape_surface(&mesh, n, n, z_top) {
                    Ok(surface) => vec![out("geometry", PinValue::Geometry(surface_geometry(&surface)))],
                    Err(_) => {
                        self.warn_v9(node, "drape kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "solid.paraboloid" => {
                let origin = self.in_vec3(node, "origin");
                let radius = positive_or(self.in_f64(node, "radius"), 3.0);
                let height = positive_or(self.in_f64(node, "height"), 4.0);
                match nurbs_paraboloid(origin, radius, height) {
                    Ok(brep) => vec![out("geometry", PinValue::Geometry(brep_tessellation(&brep)))],
                    Err(_) => {
                        self.warn_v9(node, "paraboloid kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "solid.truncated_pyramid" => {
                let origin = self.in_vec3(node, "origin");
                let sides = clamp_usize(self.in_i64(node, "count"), 3, 64);
                let r_bottom = positive_or(self.in_f64(node, "radius"), 3.0);
                let r_top = finite_or(self.in_f64(node, "distance"), 1.5).max(0.0);
                let height = positive_or(self.in_f64(node, "height"), 4.0);
                match nurbs_truncated_pyramid(origin, sides, r_bottom, r_top, height) {
                    Ok(brep) => vec![out("geometry", PinValue::Geometry(brep_tessellation(&brep)))],
                    Err(_) => {
                        self.warn_v9(node, "truncated pyramid kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "solid.ribbon" => {
                let curve = self.in_nurbs(node, "curve");
                let width = positive_or(self.in_f64(node, "distance"), 1.5);
                let mut normal = self.in_vec3(node, "origin");
                if normal.length() < 1e-12 {
                    normal = Vec3::new(0.0, 1.0, 0.0);
                }
                match nurbs_ribbon_offset(&curve, width, normal) {
                    Ok(surface) => vec![out("geometry", PinValue::Geometry(surface_geometry(&surface)))],
                    Err(_) => {
                        self.warn_v9(node, "ribbon kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "solid.tween_surfaces" => {
                let s1 = self.in_surface(node, "curve_a");
                let s2 = self.in_surface(node, "curve_b");
                let count = clamp_usize(self.in_i64(node, "count"), 1, 16);
                match nurbs_tween_surfaces(&s1, &s2, &TweenSurfaces::new(count)) {
                    Ok(surfaces) if !surfaces.is_empty() => {
                        let mesh = surfaces
                            .iter()
                            .map(surface_geometry)
                            .fold(TriMesh::new(""), merge_two);
                        vec![out("geometry", PinValue::Geometry(mesh))]
                    }
                    _ => {
                        self.warn_v9(node, "tween surfaces kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "solid.variable_offset_srf" => {
                let surface = self.in_surface(node, "curve");
                let d0 = finite_or(self.in_f64(node, "distance"), 0.2);
                let d1 = finite_or(self.in_f64(node, "height"), 0.6);
                match nurbs_variable_offset_srf(&surface, &VariableOffsetSrf::new(vec![d0, d1])) {
                    Ok(offset) => vec![out("geometry", PinValue::Geometry(surface_geometry(&offset)))],
                    Err(_) => {
                        self.warn_v9(node, "variable offset kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "solid.extrude_srf" => {
                let surface = self.in_surface(node, "curve");
                let mut dir = self.in_vec3(node, "direction");
                if dir.length() < 1e-12 {
                    dir = Vec3::new(0.0, 0.0, 3.0);
                }
                match nurbs_extrude_srf(&surface, dir) {
                    Ok(brep) => vec![out("geometry", PinValue::Geometry(brep_tessellation(&brep)))],
                    Err(_) => {
                        self.warn_v9(node, "extrude surface kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            // ---- SubD ---------------------------------------------------
            "subd.multipipe" => {
                let mut polylines: Vec<Vec<Vec3>> = self
                    .in_curve_list(node, "curves")
                    .into_iter()
                    .map(|c| c.points)
                    .filter(|p| p.len() >= 2)
                    .collect();
                if polylines.is_empty() {
                    polylines = vec![
                        vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
                        vec![Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, -5.0, 0.0)],
                    ];
                }
                let radius = positive_or(self.in_f64(node, "radius"), 0.3);
                let struts = clamp_usize(self.in_i64(node, "count"), 3, 32);
                match subd_multipipe(&polylines, radius, struts) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "multipipe kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "subd.loft" => {
                let mut profiles: Vec<Vec<Vec3>> = self
                    .in_curve_list(node, "curves")
                    .into_iter()
                    .map(|c| c.points)
                    .filter(|p| p.len() >= 2)
                    .collect();
                if profiles.len() < 2 {
                    profiles = vec![
                        vec![Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 0.0), Vec3::new(-2.0, 2.0, 0.0)],
                        vec![Vec3::new(-1.0, -1.0, 5.0), Vec3::new(1.0, -1.0, 5.0), Vec3::new(1.0, 1.0, 5.0), Vec3::new(-1.0, 1.0, 5.0)],
                    ];
                }
                let closed = self.in_bool(node, "closed");
                match subd_loft(&profiles, closed) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "SubD loft kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "subd.sweep1" => {
                let rail_curve = self.in_curve(node, "curve");
                let rail = if rail_curve.points.len() >= 2 {
                    rail_curve.points.clone()
                } else {
                    fallback_curve().points
                };
                let profile_curve = self.in_curve(node, "profile");
                let profile = if profile_curve.points.len() >= 3 {
                    profile_curve.points.clone()
                } else {
                    fallback_profile().points
                };
                match subd_sweep1(&rail, &profile) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "SubD sweep1 kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "subd.sweep2" => {
                let rail_curve = self.in_curve(node, "curve");
                let rail = if rail_curve.points.len() >= 2 {
                    rail_curve.points.clone()
                } else {
                    fallback_curve().points
                };
                let guide_curve = self.in_curve(node, "curve_a");
                let guide = if guide_curve.points.len() >= 2 {
                    guide_curve.points.clone()
                } else {
                    rail.iter().map(|p| Vec3::new(p.x, p.y + 2.0, p.z)).collect()
                };
                let profile_curve = self.in_curve(node, "profile");
                let profile = if profile_curve.points.len() >= 3 {
                    profile_curve.points.clone()
                } else {
                    fallback_profile().points
                };
                match subd_sweep2(&rail, &guide, &profile) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "SubD sweep2 kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "subd.radiate" => {
                let center = self.in_vec3(node, "center");
                let axis = self.dir_or_z(node, "direction");
                let copies = clamp_usize(self.in_i64(node, "count"), 1, 64);
                let angle_rad = finite_or(self.in_f64(node, "angle"), 360.0).to_radians();
                let offset_box = || {
                    SubDMesh::subd_box(
                        center + Vec3::new(3.0, 0.0, 0.0),
                        1.0,
                        1.0,
                        1.0,
                        1,
                        1,
                        1,
                    )
                };
                let raw = self.in_geometry(node, "geometry");
                let base = if raw.triangle_count() > 0 {
                    quad_remesh_trimesh(&raw, 24, 1).unwrap_or_else(|_| offset_box())
                } else {
                    offset_box()
                };
                match subd_radiate(&base, center, axis, copies, angle_rad) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "radiate kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            "subd.quad_remesh" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let target = clamp_usize(self.in_i64(node, "count"), 4, 512);
                let smooth = clamp_usize(self.in_i64(node, "level"), 0, 8);
                match quad_remesh_trimesh(&mesh, target, smooth) {
                    Ok(cage) => vec![out("geometry", PinValue::Geometry(cage.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "quad remesh kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
            }
            // ---- Mesh / V8 / drafting / analysis -----------------------
            "solid.shrink_wrap" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let edge = positive_or(self.in_f64(node, "distance"), 0.5);
                let offset = finite_or(self.in_f64(node, "radius"), 0.05);
                let smooth = clamp_usize(self.in_i64(node, "count"), 0, 16);
                match shrink_wrap_meshes(&[mesh.clone()], edge, offset, smooth) {
                    Ok(wrapped) => vec![out("geometry", PinValue::Geometry(wrapped))],
                    Err(_) => {
                        self.warn_v9(node, "shrink-wrap kernel rejected its inputs");
                        vec![out("geometry", PinValue::Geometry(mesh))]
                    }
                }
            }
            "curve.make2d" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let curves = self.in_curve_list(node, "curves");
                let view = match self.in_string(node, "view").to_ascii_lowercase().as_str() {
                    "front" => Make2DView::Front,
                    "right" => Make2DView::Right,
                    "perspective" => Make2DView::Perspective,
                    "four" | "fourview" => Make2DView::FourView,
                    _ => Make2DView::Top,
                };
                let hidden = self.in_bool(node, "closed");
                let result = make_2d_projection(&[mesh], &curves, view, hidden);
                let projected: Vec<Curve> = result
                    .segments
                    .iter()
                    .map(|seg| Curve {
                        points: vec![
                            Vec3::new(seg.start[0], seg.start[1], 0.0),
                            Vec3::new(seg.end[0], seg.end[1], 0.0),
                        ],
                        closed: false,
                        kind: CurveKind::Polyline,
                    })
                    .collect();
                vec![out("curves", PinValue::CurveList(projected))]
            }
            "curve.section" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let origin = self.in_vec3(node, "origin");
                let dir = self.dir_or_z(node, "direction");
                let plane = Plane::from_origin_normal(origin, dir);
                let curves = section_meshes(&[mesh], &plane);
                vec![out("curves", PinValue::CurveList(curves))]
            }
            "curve.contour" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let origin = self.in_vec3(node, "origin");
                let dir = self.dir_or_z(node, "direction");
                let spacing = positive_or(self.in_f64(node, "distance"), 0.5);
                let curves = contour_meshes(&[mesh], origin, dir, spacing);
                vec![out("curves", PinValue::CurveList(curves))]
            }
            "transform.maelstrom" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let center = self.in_vec3(node, "center");
                let angle = finite_or(self.in_f64(node, "angle"), 90.0);
                let radius = finite_or(self.in_f64(node, "radius"), 5.0);
                let twisted = maelstrom_mesh(&mesh, center, angle, radius);
                vec![out("geometry", PinValue::Geometry(twisted))]
            }
            "transform.soft_move" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 5.0);
                let delta = self.in_vec3(node, "offset");
                let moved = soft_move_mesh(&mesh, center, radius, delta);
                vec![out("geometry", PinValue::Geometry(moved))]
            }
            "math.clash_detect" => {
                let a = self.in_geometry_or(node, "geometry", fallback_box());
                let b = self.in_geometry_or(
                    node,
                    "mesh",
                    make_box(2.0, 2.0, 2.0, Vec3::new(1.0, 0.0, 0.0)),
                );
                let clashes = clash_detect_meshes(&a, &b);
                vec![
                    out("clashes", PinValue::Bool(clashes)),
                    out("result", PinValue::Bool(clashes)),
                ]
            }
            "math.hydrostatics" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let water_z = finite_or(self.in_f64(node, "height"), 0.0);
                let (volume, centroid) = hydrostatics_report(&mesh, water_z);
                vec![
                    out("volume", PinValue::Float(volume)),
                    out("centroid", PinValue::Vec3(centroid)),
                ]
            }
            // ---- Parametric architecture Q-15A ---------------------------
            "curve.voronoi_2d" => {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = fallback_sites();
                }
                let sites: Vec<[f64; 2]> = points.iter().map(|p| [p.x, p.y]).collect();
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cells = voronoi_cells_2d(
                    &sites,
                    [bounds_min.x, bounds_min.y],
                    [bounds_max.x, bounds_max.y],
                );
                vec![out("curves", PinValue::CurveList(cells))]
            }
            "solid.delaunay_mesh" => {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = fallback_grid_points();
                }
                let mesh = delaunay_triangulation_2d(&points);
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "solid.convex_hull_3d" => {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = fallback_cube_points();
                }
                let mesh = convex_hull_3d(&points);
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "solid.diagrid_frame" => {
                let radius_bottom = finite_or(self.in_f64(node, "radius_bottom"), 8.0).abs();
                let radius_top = finite_or(self.in_f64(node, "radius_top"), 5.0).abs();
                let height = finite_or(self.in_f64(node, "height"), 20.0).abs();
                let u_divisions = clamp_usize(self.in_i64(node, "u_divisions"), 3, 128);
                let v_divisions = clamp_usize(self.in_i64(node, "v_divisions"), 1, 128);
                let member_radius = positive_or(self.in_f64(node, "member_radius"), 0.18);
                let mesh = diagrid_frame_mesh(
                    radius_bottom,
                    radius_top,
                    height,
                    u_divisions,
                    v_divisions,
                    member_radius,
                );
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "solid.waffle_ribs" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let nx = clamp_usize(self.in_i64(node, "nx"), 0, 128);
                let ny = clamp_usize(self.in_i64(node, "ny"), 0, 128);
                let thickness = positive_or(self.in_f64(node, "thickness"), 0.18);
                let ribs = waffle_ribs_from_mesh(&mesh, nx, ny, thickness);
                vec![out("geometry", PinValue::Geometry(ribs))]
            }
            "math.attractor_field" => {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = vec![
                        Vec3::zero(),
                        Vec3::new(3.0, 0.0, 0.0),
                        Vec3::new(6.0, 0.0, 0.0),
                    ];
                }
                let mut attractors = self.in_vec3_list_v9(node, "attractors");
                if attractors.is_empty() {
                    attractors = vec![Vec3::zero()];
                }
                let radius = finite_or(self.in_f64(node, "radius"), 6.0);
                let min_val = finite_or(self.in_f64(node, "min_val"), 0.0);
                let max_val = finite_or(self.in_f64(node, "max_val"), 1.0);
                let values = attractor_field_weights(&points, &attractors, radius, min_val, max_val);
                vec![out("values", PinValue::FloatList(values))]
            }
            "solid.geodesic_dome" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 5.0);
                let frequency = clamp_usize(self.in_i64(node, "frequency"), 1, 32);
                let mesh = geodesic_dome_mesh(center, radius, frequency);
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "curve.hex_grid" => {
                let origin = self.in_vec3(node, "origin");
                let cols = clamp_usize(self.in_i64(node, "cols"), 0, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 0, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let curves = hex_grid_curves(origin, cols, rows, radius);
                vec![out("curves", PinValue::CurveList(curves))]
            }
            "solid.spiral_stair" => {
                let center = self.in_vec3(node, "center");
                let inner = finite_or(self.in_f64(node, "inner_radius"), 1.5).abs();
                let outer = finite_or(self.in_f64(node, "outer_radius"), 4.0).abs();
                let height = finite_or(self.in_f64(node, "height"), 6.0);
                let turns = finite_or(self.in_f64(node, "turns"), 1.5);
                let steps = clamp_usize(self.in_i64(node, "steps"), 1, 4096);
                let mesh = spiral_stair_mesh(center, inner, outer, height, turns, steps);
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "solid.voxel_massing" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let voxel_size = positive_or(self.in_f64(node, "voxel_size"), 0.5);
                let remeshed = mesh_voxel_remesh(&mesh, voxel_size);
                vec![out("geometry", PinValue::Geometry(remeshed))]
            }
            "math.solar_incidence" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let mut sun_dir = self.in_vec3(node, "sun_dir");
                if sun_dir.length() < 1e-12 {
                    sun_dir = Vec3::new(0.5, 0.5, 1.0);
                }
                let values = solar_incidence_analysis(&mesh, sun_dir);
                vec![out("values", PinValue::FloatList(values))]
            }
            "curve.mesh_short_path" => {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let start = clamp_usize(self.in_i64(node, "start_vertex"), 0, usize::MAX);
                let end = clamp_usize(self.in_i64(node, "end_vertex"), 0, usize::MAX);
                let curve = shortest_path_on_mesh(&mesh, start, end);
                vec![out("curve", PinValue::Curve(curve))]
            }
            "curve.isolines_2d" => {
                let cols = clamp_usize(self.in_i64(node, "cols"), 2, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 2, 256);
                let mut values = self.in_float_list_v9(node, "values");
                if values.is_empty() {
                    // Canonical radial bump field over the grid.
                    values = Vec::with_capacity(cols * rows);
                    for r in 0..rows {
                        for c in 0..cols {
                            let dx = c as f64 - (cols - 1) as f64 * 0.5;
                            let dy = r as f64 - (rows - 1) as f64 * 0.5;
                            let sigma = (cols.min(rows) as f64 * 0.3).max(1.0);
                            values.push((-((dx * dx + dy * dy) / (2.0 * sigma * sigma))).exp());
                        }
                    }
                }
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let level = finite_or(self.in_f64(node, "level"), 0.5);
                let curves = marching_squares_isolines(
                    &values,
                    cols,
                    rows,
                    [bounds_min.x, bounds_min.y],
                    [bounds_max.x, bounds_max.y],
                    level,
                );
                vec![out("curves", PinValue::CurveList(curves))]
            }
            // ---- Architectural engineering Q-19A ---------------------------
            "curve.boolean_2d" => {
                let mut curve_a = self.in_curve(node, "curve_a");
                let mut curve_b = self.in_curve(node, "curve_b");
                if curve_a.points.is_empty() || curve_b.points.is_empty() {
                    curve_a = rect_curve(0.0, 0.0, 4.0, 4.0);
                    curve_b = rect_curve(2.0, 2.0, 6.0, 6.0);
                }
                let op = match self.in_string(node, "operation").to_ascii_lowercase().as_str() {
                    "difference" | "diff" | "subtract" | "minus" => CurveBool2DOp::Difference,
                    "intersection" | "intersect" | "and" => CurveBool2DOp::Intersection,
                    "xor" | "symmetric_difference" | "symmetricdifference" => CurveBool2DOp::Xor,
                    _ => CurveBool2DOp::Union,
                };
                let curves = curve_boolean_2d(&curve_a, &curve_b, op);
                vec![out("curves", PinValue::CurveList(curves))]
            }
            "curve.offset_2d_miter" => {
                let mut curve = self.in_curve(node, "curve");
                if curve.points.is_empty() {
                    curve = rect_curve(0.0, 0.0, 4.0, 4.0);
                }
                let distance = finite_or(self.in_f64(node, "distance"), 0.5);
                let miter_limit = finite_or(self.in_f64(node, "miter_limit"), 4.0);
                let offset = curve_offset_2d_miter(&curve, distance, miter_limit);
                vec![out("curve", PinValue::Curve(offset))]
            }
            "math.section_props_2d" => {
                let mut curve = self.in_curve(node, "curve");
                if curve.points.is_empty() {
                    curve = rect_curve(0.0, 0.0, 2.0, 4.0);
                }
                let pts: Vec<[f64; 2]> = curve.points.iter().map(|p| [p.x, p.y]).collect();
                let props = cross_section_properties_2d(&pts);
                let z_mean = {
                    let zs: Vec<f64> = curve
                        .points
                        .iter()
                        .map(|p| p.z)
                        .filter(|z| z.is_finite())
                        .collect();
                    if zs.is_empty() {
                        0.0
                    } else {
                        zs.iter().sum::<f64>() / zs.len() as f64
                    }
                };
                vec![
                    out("area", PinValue::Float(props.area)),
                    out("perimeter", PinValue::Float(props.perimeter)),
                    out(
                        "centroid",
                        PinValue::Vec3(Vec3::new(props.centroid[0], props.centroid[1], z_mean)),
                    ),
                    out("ixx", PinValue::Float(props.ixx)),
                    out("iyy", PinValue::Float(props.iyy)),
                    out("section_modulus_x", PinValue::Float(props.section_modulus_x)),
                    out("section_modulus_y", PinValue::Float(props.section_modulus_y)),
                ]
            }
            "curve.shadow_footprint" => {
                let mesh = self.in_geometry(node, "geometry");
                let meshes = if mesh.positions.is_empty() || mesh.triangle_count() == 0 {
                    vec![make_box(2.0, 2.0, 4.0, Vec3::new(0.0, 0.0, 2.0))]
                } else {
                    vec![mesh]
                };
                let sun_dir = self.in_vec3(node, "sun_dir");
                let ground_z = finite_or(self.in_f64(node, "ground_z"), 0.0);
                let result = shadow_cast_polygons(&meshes, sun_dir, ground_z);
                vec![
                    out("curves", PinValue::CurveList(result.curves)),
                    out("area", PinValue::Float(result.total_area)),
                ]
            }
            "solid.code_stair_run" => {
                let width = positive_or(self.in_f64(node, "width"), 1.2);
                let rise = positive_or(self.in_f64(node, "rise"), 0.17);
                let tread = positive_or(self.in_f64(node, "tread"), 0.29);
                let steps = clamp_usize(self.in_i64(node, "steps"), 1, 4096);
                let landing_depth =
                    finite_or(self.in_f64(node, "landing_depth"), 1.5).max(0.0);
                let result = code_stair_run_mesh(width, rise, tread, steps, landing_depth);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("blondel", PinValue::Float(result.blondel)),
                    out("compliant", PinValue::Bool(result.compliant)),
                ]
            }
            // ---- Solar + Grasshopper list operators Q-20A -------------------
            "list.cull_pattern" => {
                let points = self.in_vec3_list_v9(node, "points");
                let values = self.in_float_list_v9(node, "values");
                let pattern = parse_bool_pattern(&self.in_string(node, "pattern"));
                let culled_points = cull_by_pattern(&points, &pattern);
                // Values stay paired with their point by index.
                let culled_values: Vec<f64> = if values.is_empty() {
                    Vec::new()
                } else {
                    points
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| pattern[*i % pattern.len()])
                        .filter_map(|(i, _)| values.get(i).copied())
                        .collect()
                };
                vec![
                    out("points", PinValue::Vec3List(culled_points.clone())),
                    out("values", PinValue::FloatList(culled_values)),
                    out("count", PinValue::Int(culled_points.len() as i64)),
                ]
            }
            "list.dispatch" => {
                let points = self.in_vec3_list_v9(node, "points");
                let pattern = parse_bool_pattern(&self.in_string(node, "pattern"));
                let (list_a, list_b) = dispatch_by_pattern(&points, &pattern);
                vec![
                    out("list_a", PinValue::Vec3List(list_a)),
                    out("list_b", PinValue::Vec3List(list_b)),
                ]
            }
            "list.shift" => {
                let points = self.in_vec3_list_v9(node, "points");
                let offset = self.in_i64(node, "offset") as isize;
                let wrap = self.in_bool(node, "wrap");
                let shifted = shift_list(&points, offset, wrap);
                vec![out("points", PinValue::Vec3List(shifted))]
            }
            "list.weave" => {
                let list_a = self.in_vec3_list_v9(node, "list_a");
                let list_b = self.in_vec3_list_v9(node, "list_b");
                let pattern = parse_usize_pattern(&self.in_string(node, "pattern"));
                let woven = weave_lists(&list_a, &list_b, &pattern);
                vec![out("points", PinValue::Vec3List(woven))]
            }
            "list.jitter" => {
                let points = self.in_vec3_list_v9(node, "points");
                let values = self.in_float_list_v9(node, "values");
                let strength = finite_or(self.in_f64(node, "strength"), 0.5);
                let seed = self.in_i64(node, "seed") as u64;
                if points.is_empty() {
                    let jittered_values = jitter_list(&values, strength, seed);
                    vec![
                        out("points", PinValue::Vec3List(Vec::new())),
                        out("values", PinValue::FloatList(jittered_values)),
                    ]
                } else {
                    // One permutation applied to both lists keeps each
                    // value paired with its point.
                    let indices: Vec<usize> = (0..points.len()).collect();
                    let perm = jitter_list(&indices, strength, seed);
                    let jittered_points: Vec<Vec3> =
                        perm.iter().map(|&i| points[i]).collect();
                    let jittered_values: Vec<f64> = perm
                        .iter()
                        .filter_map(|&i| values.get(i).copied())
                        .collect();
                    vec![
                        out("points", PinValue::Vec3List(jittered_points)),
                        out("values", PinValue::FloatList(jittered_values)),
                    ]
                }
            }
            "list.sub_list" => {
                let points = self.in_vec3_list_v9(node, "points");
                let start = self.in_i64(node, "start").max(0) as usize;
                let end = self.in_i64(node, "end").max(0) as usize;
                let reverse = self.in_bool(node, "reverse");
                let sub = sub_list(&points, start, end, reverse);
                vec![
                    out("points", PinValue::Vec3List(sub.clone())),
                    out("count", PinValue::Int(sub.len() as i64)),
                ]
            }
            "math.sun_position" => {
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let month = self.in_i64(node, "month").clamp(1, 12) as u32;
                let day = self.in_i64(node, "day").clamp(1, 31) as u32;
                let hour = finite_or(self.in_f64(node, "hour"), 12.0);
                let north_angle = finite_or(self.in_f64(node, "north_angle"), 0.0);
                let pos =
                    compute_solar_position(latitude, month, day, hour, north_angle);
                vec![
                    out("sun_dir", PinValue::Vec3(pos.sun_dir)),
                    out("azimuth", PinValue::Float(pos.azimuth_deg)),
                    out("altitude", PinValue::Float(pos.altitude_deg)),
                    out("daylight_hours", PinValue::Float(pos.daylight_hours)),
                ]
            }
            // ---- Form finding & spatial analysis Q-21A ----------------------
            "solid.minimal_surface" => {
                let kind_text = self.in_string(node, "kind").to_ascii_lowercase();
                let kind = if kind_text.contains("schwarz") && kind_text.contains('d')
                    || kind_text.contains("diamond")
                {
                    TpmsKind::SchwarzD
                } else if kind_text.contains("schwarz") {
                    TpmsKind::SchwarzP
                } else {
                    TpmsKind::Gyroid
                };
                let size = positive_or(self.in_f64(node, "size"), 8.0);
                let periods = positive_or(self.in_f64(node, "periods"), 1.5);
                let resolution = clamp_usize(self.in_i64(node, "resolution"), 6, 24);
                let iso_level = finite_or(self.in_f64(node, "iso_level"), 0.0);
                let mesh =
                    tpms_minimal_surface_mesh(kind, size, periods, resolution, iso_level);
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "solid.tensile_membrane" => {
                let width = positive_or(self.in_f64(node, "width"), 12.0);
                let depth = positive_or(self.in_f64(node, "depth"), 10.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 4, 32);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 32);
                let high_z = finite_or(self.in_f64(node, "high_z"), 5.0);
                let low_z = finite_or(self.in_f64(node, "low_z"), 1.0);
                let load_z = finite_or(self.in_f64(node, "load_z"), -0.08);
                let iterations = clamp_usize(self.in_i64(node, "iterations"), 1, 200);
                let mesh = tensile_membrane_relax(
                    width,
                    depth,
                    nx,
                    ny,
                    [high_z, high_z, low_z, low_z],
                    load_z,
                    iterations,
                );
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "solid.space_frame" => {
                let width = positive_or(self.in_f64(node, "width"), 16.0);
                let depth = positive_or(self.in_f64(node, "depth"), 12.0);
                let depth_z = positive_or(self.in_f64(node, "depth_z"), 1.8);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 32);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 32);
                let member_radius = positive_or(self.in_f64(node, "member_radius"), 0.1);
                let mesh =
                    space_frame_truss_mesh(width, depth, depth_z, nx, ny, member_radius);
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "solid.louvre_facade" => {
                let width = positive_or(self.in_f64(node, "width"), 14.0);
                let height = positive_or(self.in_f64(node, "height"), 6.0);
                let count = clamp_usize(self.in_i64(node, "count"), 1, 64);
                let blade_depth = positive_or(self.in_f64(node, "blade_depth"), 0.45);
                let sun_dir = self.dir_or_z(node, "sun_dir");
                let horizontal = self.in_bool(node, "horizontal");
                let mesh = kinetic_louvre_facade_mesh(
                    width,
                    height,
                    count,
                    blade_depth,
                    sun_dir,
                    horizontal,
                );
                vec![out("geometry", PinValue::Geometry(mesh))]
            }
            "curve.streamlines_2d" => {
                let mut attractors = self.in_vec3_list_v9(node, "attractors");
                let mut seeds = self.in_vec3_list_v9(node, "seeds");
                let step_size = positive_or(self.in_f64(node, "step_size"), 0.4);
                let steps = clamp_usize(self.in_i64(node, "steps"), 0, 512);
                let vortex = finite_or(self.in_f64(node, "vortex"), 0.5);
                if attractors.is_empty() && seeds.is_empty() {
                    attractors = vec![Vec3::zero()];
                    seeds = vec![
                        Vec3::new(2.0, 0.0, 0.0),
                        Vec3::new(0.0, 2.0, 0.0),
                        Vec3::new(-2.0, 0.0, 0.0),
                        Vec3::new(0.0, -2.0, 0.0),
                    ];
                } else if seeds.is_empty() {
                    seeds = attractors
                        .iter()
                        .map(|a| *a + Vec3::new(2.0, 0.0, 0.0))
                        .collect();
                }
                let curves =
                    vector_field_streamlines_2d(&attractors, &seeds, step_size, steps, vortex);
                vec![out("curves", PinValue::CurveList(curves))]
            }
            "curve.medial_axis_2d" => {
                let mut curve = self.in_curve(node, "curve");
                if curve.points.is_empty() {
                    curve = rect_curve(0.0, 0.0, 8.0, 4.0);
                }
                let resolution = clamp_usize(self.in_i64(node, "resolution"), 8, 32);
                let curves = medial_axis_skeleton_2d(&curve, resolution);
                vec![out("curves", PinValue::CurveList(curves))]
            }
            "math.viewshed_isovist" => {
                let observer = self.in_vec3(node, "observer");
                let obstacles = self.in_curve_list(node, "obstacles");
                let max_radius = positive_or(self.in_f64(node, "max_radius"), 15.0);
                let rays = clamp_usize(self.in_i64(node, "rays"), 16, 360);
                let result =
                    viewshed_isovist_2d(observer, &obstacles, max_radius, rays);
                vec![
                    out("curve", PinValue::Curve(result.polygon)),
                    out("area", PinValue::Float(result.area)),
                    out("perimeter", PinValue::Float(result.perimeter)),
                    out("compactness", PinValue::Float(result.compactness)),
                ]
            }
            "math.daylight_factor" => {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = vec![
                        Vec3::zero(),
                        Vec3::new(3.0, 0.0, 0.0),
                        Vec3::new(0.0, 3.0, 0.0),
                    ];
                }
                let context = self.in_geometry(node, "context");
                let meshes = if context.positions.is_empty() || context.triangle_count() == 0 {
                    vec![make_box(4000.0, 4000.0, 0.5, Vec3::new(0.0, 0.0, 4.0))]
                } else {
                    vec![context]
                };
                let sky_rays = clamp_usize(self.in_i64(node, "sky_rays"), 8, 128);
                let values = daylight_sky_view_factor(&points, &meshes, sky_rays);
                let average = if values.is_empty() {
                    0.0
                } else {
                    values.iter().sum::<f64>() / values.len() as f64
                };
                vec![
                    out("values", PinValue::FloatList(values)),
                    out("average", PinValue::Float(average)),
                ]
            }
            // ---- MIT UNA & UCL Space Syntax (Q-24A) ----------------------
            "math.una_reach_gravity" => {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 80.0);
                let beta = finite_or(self.in_f64(node, "beta"), 0.01);
                let diagonals = self.in_bool(node, "diagonals");
                let network = UnaNetwork::from_grid(width, depth, nx, ny, diagonals);
                let reach = una_reach_all(&network, radius);
                let gravity = una_gravity_all(&network, radius, beta);
                let mean_gravity = if gravity.is_empty() {
                    0.0
                } else {
                    finite_or(gravity.iter().sum::<f64>() / gravity.len() as f64, 0.0)
                };
                let max_reach = reach
                    .iter()
                    .copied()
                    .map(|v| finite_or(v, 0.0))
                    .fold(0.0f64, f64::max);
                vec![
                    out("reach", PinValue::FloatList(reach)),
                    out("gravity", PinValue::FloatList(gravity)),
                    out("mean_gravity", PinValue::Float(mean_gravity)),
                    out("max_reach", PinValue::Float(max_reach)),
                ]
            }
            "math.una_betweenness" => {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 100.0);
                let diagonals = self.in_bool(node, "diagonals");
                let network = UnaNetwork::from_grid(width, depth, nx, ny, diagonals);
                let values = una_betweenness_within_radius(&network, radius);
                let peak = values
                    .iter()
                    .copied()
                    .map(|v| finite_or(v, 0.0))
                    .fold(0.0f64, f64::max);
                let curves: Vec<Curve> = network
                    .edges
                    .iter()
                    .filter(|e| e.from < network.nodes.len() && e.to < network.nodes.len())
                    .map(|e| Curve {
                        points: vec![
                            network.nodes[e.from].position,
                            network.nodes[e.to].position,
                        ],
                        closed: false,
                        kind: CurveKind::Polyline,
                    })
                    .collect();
                vec![
                    out("values", PinValue::FloatList(values)),
                    out("peak", PinValue::Float(peak)),
                    out("curves", PinValue::CurveList(curves)),
                ]
            }
            "math.una_closeness_straightness" => {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 120.0);
                let diagonals = self.in_bool(node, "diagonals");
                let network = UnaNetwork::from_grid(width, depth, nx, ny, diagonals);
                let mut closeness = Vec::with_capacity(network.nodes.len());
                let mut straightness = Vec::with_capacity(network.nodes.len());
                for src in 0..network.nodes.len() {
                    let (c, s) =
                        una_closeness_and_straightness(&network, src, radius);
                    closeness.push(finite_or(c, 0.0));
                    straightness.push(finite_or(s, 0.0));
                }
                let mean_straightness = if straightness.is_empty() {
                    0.0
                } else {
                    finite_or(
                        straightness.iter().sum::<f64>() / straightness.len() as f64,
                        0.0,
                    )
                };
                vec![
                    out("closeness", PinValue::FloatList(closeness)),
                    out("straightness", PinValue::FloatList(straightness)),
                    out("mean_straightness", PinValue::Float(mean_straightness)),
                ]
            }
            "math.una_huff_patronage" => {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let anchor_count = clamp_usize(self.in_i64(node, "anchor_count"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 120.0);
                let beta = finite_or(self.in_f64(node, "beta"), 0.015);
                let network = UnaNetwork::from_grid(width, depth, nx, ny, true);
                let gravity = una_gravity_all(&network, radius, beta);
                let mut ranked: Vec<usize> = (0..network.nodes.len()).collect();
                ranked.sort_by(|&a, &b| {
                    let ga = gravity.get(a).copied().map(|v| finite_or(v, 0.0)).unwrap_or(0.0);
                    let gb = gravity.get(b).copied().map(|v| finite_or(v, 0.0)).unwrap_or(0.0);
                    gb.partial_cmp(&ga).unwrap_or(std::cmp::Ordering::Equal)
                });
                let anchors: Vec<usize> = ranked
                    .into_iter()
                    .take(anchor_count.min(network.nodes.len()))
                    .collect();
                let anchor_positions: Vec<Vec3> = anchors
                    .iter()
                    .filter_map(|&id| network.nodes.get(id))
                    .map(|n| n.position)
                    .collect();
                let mut patronage = vec![0.0f64; anchors.len()];
                for origin in 0..network.nodes.len() {
                    let visits =
                        una_huff_expected_visits(&network, origin, &anchors, beta);
                    for (i, v) in visits.iter().enumerate() {
                        if let Some(slot) = patronage.get_mut(i) {
                            *slot += finite_or(*v, 0.0);
                        }
                    }
                }
                let patronage: Vec<f64> =
                    patronage.iter().map(|v| finite_or(*v, 0.0)).collect();
                let total_visits = patronage.iter().sum::<f64>();
                vec![
                    out("patronage", PinValue::FloatList(patronage)),
                    out("anchor_positions", PinValue::Vec3List(anchor_positions)),
                    out("total_visits", PinValue::Float(finite_or(total_visits, 0.0))),
                ]
            }
            "solid.commercial_cluster" => {
                let site_width = positive_or(self.in_f64(node, "site_width"), 120.0);
                let site_depth = positive_or(self.in_f64(node, "site_depth"), 90.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 2, 48);
                let ny = clamp_usize(self.in_i64(node, "ny"), 2, 48);
                let anchor_count = clamp_usize(self.in_i64(node, "anchor_count"), 1, 64);
                let target_far = finite_or(self.in_f64(node, "target_far"), 2.2);
                let beta = finite_or(self.in_f64(node, "beta"), 0.012);
                let result = generate_commercial_cluster(
                    site_width,
                    site_depth,
                    nx,
                    ny,
                    anchor_count,
                    target_far,
                    beta,
                );
                let mean_gravity = if result.gravity.is_empty() {
                    0.0
                } else {
                    finite_or(
                        result.gravity.iter().sum::<f64>() / result.gravity.len() as f64,
                        0.0,
                    )
                };
                let peak_betweenness = result
                    .betweenness
                    .iter()
                    .copied()
                    .map(|v| finite_or(v, 0.0))
                    .fold(0.0f64, f64::max);
                let achieved_far = finite_or(result.achieved_far, 0.0);
                let streets = result.street_curves.clone();
                let mut plazas = TriMesh::new("commercial_cluster_plazas");
                for plaza in &result.plazas {
                    let slab = make_box(
                        plaza.width.max(1.0),
                        plaza.depth.max(1.0),
                        0.5,
                        Vec3::new(plaza.center.x, plaza.center.y, 0.25),
                    );
                    plazas = merge_two(plazas, slab);
                }
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("plazas", PinValue::Geometry(plazas)),
                    out("streets", PinValue::CurveList(streets)),
                    out("mean_gravity", PinValue::Float(mean_gravity)),
                    out("peak_betweenness", PinValue::Float(peak_betweenness)),
                    out("achieved_far", PinValue::Float(achieved_far)),
                ]
            }
            "math.vga_analysis" => {
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let obstacles = self.in_curve_list(node, "obstacles");
                let report =
                    compute_vga_analysis(bounds_min, bounds_max, cols, rows, &obstacles);
                let integration: Vec<f64> = report
                    .cells
                    .iter()
                    .map(|c| finite_or(c.integration, 0.0))
                    .collect();
                let connectivity: Vec<f64> =
                    report.cells.iter().map(|c| c.connectivity as f64).collect();
                let mean_depth: Vec<f64> = report
                    .cells
                    .iter()
                    .map(|c| finite_or(c.mean_depth, 0.0))
                    .collect();
                vec![
                    out("integration", PinValue::FloatList(integration)),
                    out("connectivity", PinValue::FloatList(connectivity)),
                    out("mean_depth", PinValue::FloatList(mean_depth)),
                    out(
                        "intelligibility_r2",
                        PinValue::Float(finite_or(report.intelligibility_r2, 0.0)),
                    ),
                    out(
                        "mean_integration",
                        PinValue::Float(finite_or(report.mean_integration, 0.0)),
                    ),
                ]
            }
            "math.axial_analysis" => {
                let mut lines = self.in_curve_list(node, "axial_lines");
                if lines.is_empty() {
                    lines = vec![
                        Curve {
                            points: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)],
                            closed: false,
                            kind: CurveKind::Polyline,
                        },
                        Curve {
                            points: vec![Vec3::new(5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
                            closed: false,
                            kind: CurveKind::Polyline,
                        },
                    ];
                }
                let report = compute_axial_analysis(&lines);
                let integration: Vec<f64> = report
                    .lines
                    .iter()
                    .map(|l| finite_or(l.integration, 0.0))
                    .collect();
                let connectivity: Vec<f64> =
                    report.lines.iter().map(|l| l.connectivity as f64).collect();
                let choice = axial_choice(&lines);
                vec![
                    out("integration", PinValue::FloatList(integration)),
                    out("choice", PinValue::FloatList(choice)),
                    out("connectivity", PinValue::FloatList(connectivity)),
                    out(
                        "intelligibility_r2",
                        PinValue::Float(finite_or(report.intelligibility_r2, 0.0)),
                    ),
                ]
            }
            "curve.syntax_agents" => {
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let obstacles = self.in_curve_list(node, "obstacles");
                let agent_count = clamp_usize(self.in_i64(node, "agent_count"), 0, 1024);
                let steps = clamp_usize(self.in_i64(node, "steps"), 0, 512);
                let seed = self.in_i64(node, "seed") as u64;
                let report =
                    compute_vga_analysis(bounds_min, bounds_max, cols, rows, &obstacles);
                let curves = simulate_space_syntax_agents(&report, steps, agent_count, seed);
                vec![out("curves", PinValue::CurveList(curves))]
            }
            "solid.commercial_floorplan" => {
                let width = positive_or(self.in_f64(node, "width"), 60.0);
                let depth = positive_or(self.in_f64(node, "depth"), 40.0);
                let anchor_count = clamp_usize(self.in_i64(node, "anchor_count"), 0, 32);
                let atrium_ratio = finite_or(self.in_f64(node, "atrium_ratio"), 0.22);
                let target_shops = clamp_usize(self.in_i64(node, "target_shops"), 1, 128);
                let result = generate_commercial_floorplan(
                    width,
                    depth,
                    anchor_count,
                    atrium_ratio,
                    target_shops,
                );
                let shop_count = result.shop_count as i64;
                let mean_integration = finite_or(result.mean_integration, 0.0);
                let intelligibility_r2 = finite_or(result.intelligibility_r2, 0.0);
                let walls = result.wall_curves.clone();
                let corridors = result.corridor_curves.clone();
                let floor = result.floor_mesh.clone();
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("floor", PinValue::Geometry(floor)),
                    out("walls", PinValue::CurveList(walls)),
                    out("corridors", PinValue::CurveList(corridors)),
                    out("shop_count", PinValue::Int(shop_count)),
                    out("mean_integration", PinValue::Float(mean_integration)),
                    out("intelligibility_r2", PinValue::Float(intelligibility_r2)),
                ]
            }
            "solid.heatmap_grid" => {
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let elevation = finite_or(self.in_f64(node, "elevation"), 0.1);
                let height_scale = finite_or(self.in_f64(node, "height_scale"), 2.5);
                let supplied = self.in_float_list_v9(node, "values");
                let cell_count = cols.saturating_mul(rows).max(1);
                let mut values: Vec<f64> = Vec::with_capacity(cell_count);
                for idx in 0..cell_count {
                    let col = idx % cols.max(1);
                    let row = idx / cols.max(1);
                    let v = if supplied.is_empty() {
                        (((col * 7 + row * 13) % 17) as f64) / 16.0
                    } else {
                        finite_or(supplied[idx % supplied.len()], 0.0)
                    };
                    values.push(v);
                }
                let min_val = values.iter().copied().fold(f64::INFINITY, f64::min);
                let max_val = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let min_val = finite_or(min_val, 0.0);
                let max_val = finite_or(max_val, min_val);
                let span_x_raw = finite_or(bounds_max.x - bounds_min.x, 0.0);
                let span_y_raw = finite_or(bounds_max.y - bounds_min.y, 0.0);
                let span_x = if span_x_raw > 0.0 { span_x_raw } else { cols as f64 };
                let span_y = if span_y_raw > 0.0 { span_y_raw } else { rows as f64 };
                let range = max_val - min_val;
                let mut mesh = TriMesh::new("spatial_heatmap");
                let mut ids: Vec<u32> = Vec::with_capacity(cell_count);
                for row in 0..rows {
                    for col in 0..cols {
                        let idx = row * cols + col;
                        let v = values.get(idx).copied().unwrap_or(min_val);
                        let normalized = if range > 0.0 {
                            ((v - min_val) / range).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let fx = if cols > 1 {
                            col as f64 / (cols - 1) as f64
                        } else {
                            0.0
                        };
                        let fy = if rows > 1 {
                            row as f64 / (rows - 1) as f64
                        } else {
                            0.0
                        };
                        let point = Vec3::new(
                            bounds_min.x + fx * span_x,
                            bounds_min.y + fy * span_y,
                            elevation + normalized * height_scale,
                        );
                        ids.push(mesh.add_vertex(point));
                    }
                }
                for row in 0..rows.saturating_sub(1) {
                    for col in 0..cols.saturating_sub(1) {
                        let a = ids[row * cols + col];
                        let b = ids[row * cols + col + 1];
                        let c = ids[(row + 1) * cols + col];
                        let d = ids[(row + 1) * cols + col + 1];
                        mesh.add_triangle_indices(a, b, c);
                        mesh.add_triangle_indices(b, d, c);
                    }
                }
                if cols == 1 && rows == 1 {
                    mesh.add_triangle_indices(0, 0, 0);
                }
                mesh.compute_flat_normals();
                vec![
                    out("geometry", PinValue::Geometry(mesh)),
                    out("min_val", PinValue::Float(min_val)),
                    out("max_val", PinValue::Float(max_val)),
                ]
            }
            "math.tregenza_sky_dome" => {
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let albedo = finite_or(self.in_f64(node, "albedo"), 0.2);
                let cloud_cover = finite_or(self.in_f64(node, "cloud_cover"), 0.25);
                let report = tregenza_sky_dome(latitude, albedo, cloud_cover);
                vec![
                    out(
                        "patch_radiation",
                        PinValue::FloatList(
                            report.patches.iter().map(|p| p.annual_kwh_m2).collect(),
                        ),
                    ),
                    out("annual_ghi", PinValue::Float(report.annual_ghi_kwh_m2)),
                    out("direct_fraction", PinValue::Float(report.direct_fraction)),
                ]
            }
            "math.solar_radiation_grid" => {
                let width = positive_or(self.in_f64(node, "width"), 80.0);
                let depth = positive_or(self.in_f64(node, "depth"), 60.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report =
                    compute_solar_radiation_grid(width, depth, cols, rows, latitude, &obstacles);
                vec![
                    out("radiation_kwh", PinValue::FloatList(report.cell_kwh_m2)),
                    out("mean_kwh", PinValue::Float(report.mean_kwh_m2)),
                    out("max_kwh", PinValue::Float(report.max_kwh_m2)),
                    out("shaded_ratio", PinValue::Float(report.shaded_ratio)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
            }
            "math.wind_canyon" => {
                let width = positive_or(self.in_f64(node, "width"), 80.0);
                let depth = positive_or(self.in_f64(node, "depth"), 60.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let wind_speed = finite_or(self.in_f64(node, "wind_speed"), 4.5).max(0.0);
                let wind_dir_deg = finite_or(self.in_f64(node, "wind_dir_deg"), 315.0);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report = compute_wind_canyon(
                    width,
                    depth,
                    cols,
                    rows,
                    wind_speed,
                    wind_dir_deg,
                    &obstacles,
                );
                // Keep legacy Float pins connectable. These three values are
                // placeholders only when has_exterior is false.
                vec![
                    out("wind_speeds", PinValue::FloatList(report.wind_speeds_ms)),
                    out("mean_speed", PinValue::Float(report.mean_speed_ms.unwrap_or(0.0))),
                    out("venturi_peak", PinValue::Float(report.venturi_peak_ms.unwrap_or(0.0))),
                    out("comfort_ratio", PinValue::Float(report.comfort_ratio.unwrap_or(0.0))),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("exterior_mask", PinValue::FloatList(report.exterior_mask.into_iter()
                        .map(|sample| if sample { 1.0 } else { 0.0 }).collect())),
                    out("eligible_cells", PinValue::Int(report.eligible_cells as i64)),
                    out("excluded_cells", PinValue::Int(report.excluded_cells as i64)),
                    out("qualifying_cells", PinValue::Int(report.qualifying_cells as i64)),
                    out("has_exterior", PinValue::Bool(report.eligible_cells != 0)),
                ]
            }
            "math.utci_comfort" => {
                let air_temp_c = finite_or(self.in_f64(node, "air_temp_c"), 28.0);
                let rel_humidity = finite_or(self.in_f64(node, "rel_humidity"), 55.0);
                let mut wind_speeds = self.in_float_list_v9(node, "wind_speeds");
                let radiation_kwh = self.in_float_list_v9(node, "radiation_kwh");
                // Chain-friendly padding: a radiation list wired without a
                // wind list evaluates at a mild pedestrian reference wind.
                if wind_speeds.len() < radiation_kwh.len() {
                    let pad = wind_speeds.last().copied().unwrap_or(1.5);
                    wind_speeds.resize(radiation_kwh.len(), pad);
                }
                let report =
                    compute_utci_comfort(air_temp_c, rel_humidity, &wind_speeds, &radiation_kwh);
                vec![
                    out("utci_values", PinValue::FloatList(report.utci_c)),
                    out("mean_utci", PinValue::Float(report.mean_utci_c)),
                    out("comfortable_ratio", PinValue::Float(report.comfortable_ratio)),
                ]
            }
            "solid.solar_courtyard" => {
                let site_w = positive_or(self.in_f64(node, "site_w"), 100.0);
                let site_d = positive_or(self.in_f64(node, "site_d"), 80.0);
                let target_far = finite_or(self.in_f64(node, "target_far"), 2.6);
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let south_step_ratio = finite_or(self.in_f64(node, "south_step_ratio"), 0.45);
                let result = generate_solar_courtyard(
                    site_w,
                    site_d,
                    target_far,
                    latitude,
                    south_step_ratio,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("achieved_far", PinValue::Float(result.achieved_far)),
                    out("courtyard_sun_hours", PinValue::Float(result.courtyard_sun_hours)),
                    out("pv_yield_mwh", PinValue::Float(result.annual_pv_yield_mwh)),
                ]
            }
            "solid.wind_streamlines" => {
                let width = positive_or(self.in_f64(node, "width"), 80.0);
                let depth = positive_or(self.in_f64(node, "depth"), 60.0);
                let wind_dir_deg = finite_or(self.in_f64(node, "wind_dir_deg"), 315.0);
                let wind_speed = finite_or(self.in_f64(node, "wind_speed"), 4.5).max(0.0);
                let ribbon_count = clamp_usize(self.in_i64(node, "ribbon_count"), 3, 24);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let (mesh, curves) = generate_wind_streamlines(
                    width,
                    depth,
                    wind_dir_deg,
                    wind_speed,
                    ribbon_count,
                    &obstacles,
                );
                vec![
                    out("geometry", PinValue::Geometry(mesh)),
                    out("curves", PinValue::CurveList(curves)),
                ]
            }
            "math.egress_dijkstra" => {
                let width = positive_or(self.in_f64(node, "width"), 48.0);
                let depth = positive_or(self.in_f64(node, "depth"), 36.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let sprinklered = self.in_bool(node, "sprinklered");
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report =
                    compute_egress_dijkstra(width, depth, cols, rows, &[], &obstacles, sprinklered);
                vec![
                    out("distances_m", PinValue::FloatList(report.travel_distances_m)),
                    out("max_travel_m", PinValue::Float(report.max_travel_m)),
                    out("ibc_compliant", PinValue::Bool(report.ibc_compliant)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
            }
            "math.daylight_depth_check" => {
                let width = positive_or(self.in_f64(node, "width"), 48.0);
                let depth = positive_or(self.in_f64(node, "depth"), 36.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let floor_height = finite_or(self.in_f64(node, "floor_height"), 4.0);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report =
                    compute_daylight_depth(width, depth, cols, rows, floor_height, &obstacles);
                vec![
                    out("depths_m", PinValue::FloatList(report.depths_m)),
                    out("mean_depth_m", PinValue::Float(report.mean_depth_m)),
                    out("daylit_ratio", PinValue::Float(report.daylit_ratio)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
            }
            "solid.core_floorplan" => {
                let width = positive_or(self.in_f64(node, "width"), 48.0);
                let depth = positive_or(self.in_f64(node, "depth"), 36.0);
                let floors = clamp_usize(self.in_i64(node, "floors"), 4, 80);
                let floor_height = finite_or(self.in_f64(node, "floor_height"), 4.0);
                let lease_bays = clamp_usize(self.in_i64(node, "lease_bays"), 4, 16);
                let result = generate_core_floorplan(width, depth, floors, floor_height, lease_bays);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("corridors", PinValue::CurveList(result.corridor_curves)),
                    out("core_efficiency", PinValue::Float(result.core_efficiency)),
                    out("max_egress_m", PinValue::Float(result.max_egress_m)),
                    out("daylit_ratio", PinValue::Float(result.daylit_ratio)),
                ]
            }
            "solid.parking_layout" => {
                let width = positive_or(self.in_f64(node, "width"), 72.0);
                let depth = positive_or(self.in_f64(node, "depth"), 54.0);
                let stall_w = finite_or(self.in_f64(node, "stall_w"), 2.5);
                let stall_d = finite_or(self.in_f64(node, "stall_d"), 5.2);
                let aisle_w = finite_or(self.in_f64(node, "aisle_w"), 6.0);
                let result = generate_parking_layout(width, depth, stall_w, stall_d, aisle_w);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("aisles", PinValue::CurveList(result.aisle_curves)),
                    out("stall_count", PinValue::Int(result.stall_count as i64)),
                    out("area_per_stall", PinValue::Float(result.area_per_stall_m2)),
                ]
            }
            "math.truss_fea_3d" => {
                let span = positive_or(self.in_f64(node, "span"), 24.0);
                let width = positive_or(self.in_f64(node, "width"), 4.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.4);
                let bays = clamp_usize(self.in_i64(node, "bays"), 2, 24);
                let load_kn = positive_or(self.in_f64(node, "load_kn"), 120.0);
                let material_code = self.in_i64(node, "material_code").clamp(0, 2);
                let report =
                    compute_truss_fea_3d(span, width, depth, bays, load_kn, material_code);
                vec![
                    out(
                        "member_forces_kn",
                        PinValue::FloatList(report.member_forces_kn),
                    ),
                    out("max_deflection_mm", PinValue::Float(report.max_deflection_mm)),
                    out("deflection_ratio", PinValue::Float(report.deflection_ratio)),
                    out("max_utilization", PinValue::Float(report.max_utilization)),
                    out("total_mass_kg", PinValue::Float(report.total_mass_kg)),
                    out(
                        "embodied_carbon_kg",
                        PinValue::Float(report.embodied_carbon_kg),
                    ),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
            }
            "math.thrust_network_vault" => {
                let span_x = positive_or(self.in_f64(node, "span_x"), 24.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 24.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 4, 28);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 28);
                let load_kn_m2 = positive_or(self.in_f64(node, "load_kn_m2"), 6.0);
                let force_density = positive_or(self.in_f64(node, "force_density"), 18.0);
                let report = compute_thrust_network_vault(
                    span_x,
                    span_y,
                    nx,
                    ny,
                    load_kn_m2,
                    force_density,
                );
                vec![
                    out("heights_m", PinValue::FloatList(report.heights_m)),
                    out("crown_height_m", PinValue::Float(report.crown_height_m)),
                    out(
                        "horizontal_thrust_kn",
                        PinValue::Float(report.horizontal_thrust_kn),
                    ),
                    out(
                        "max_compression_mpa",
                        PinValue::Float(report.max_compression_mpa),
                    ),
                    out("shell_volume_m3", PinValue::Float(report.shell_volume_m3)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
            }
            "math.embodied_carbon_lca" => {
                let gfa_m2 = positive_or(self.in_f64(node, "gfa_m2"), 4800.0);
                let floors = clamp_usize(self.in_i64(node, "floors"), 1, 100);
                let span_m = positive_or(self.in_f64(node, "span_m"), 9.0);
                let system_code = self.in_i64(node, "system_code").clamp(0, 3);
                let report = compute_embodied_carbon_lca(gfa_m2, floors, span_m, system_code);
                vec![
                    out(
                        "carbon_intensity_kg_m2",
                        PinValue::Float(report.carbon_intensity_kg_m2),
                    ),
                    out(
                        "total_co2e_tonnes",
                        PinValue::Float(report.total_co2e_tonnes),
                    ),
                    out(
                        "timber_vs_rc_savings_pct",
                        PinValue::Float(report.timber_vs_rc_savings_pct),
                    ),
                    out(
                        "riba_2030_compliant",
                        PinValue::Float(if report.riba_2030_compliant { 1.0 } else { 0.0 }),
                    ),
                    out(
                        "comparison_kg_m2",
                        PinValue::FloatList(report.comparison_kg_m2),
                    ),
                ]
            }
            "solid.funicular_vault_shell" => {
                let span_x = positive_or(self.in_f64(node, "span_x"), 28.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 24.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 4, 28);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 28);
                let load_kn_m2 = positive_or(self.in_f64(node, "load_kn_m2"), 6.5);
                let force_density = positive_or(self.in_f64(node, "force_density"), 16.0);
                let oculus_ratio = finite_or(self.in_f64(node, "oculus_ratio"), 0.18);
                let result = generate_funicular_vault_shell(
                    span_x,
                    span_y,
                    nx,
                    ny,
                    load_kn_m2,
                    force_density,
                    oculus_ratio,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("ribs", PinValue::CurveList(result.rib_curves)),
                    out("crown_height_m", PinValue::Float(result.crown_height_m)),
                    out(
                        "horizontal_thrust_kn",
                        PinValue::Float(result.horizontal_thrust_kn),
                    ),
                    out(
                        "embodied_carbon_kg",
                        PinValue::Float(result.embodied_carbon_kg),
                    ),
                ]
            }
            "solid.timber_gridshell" => {
                let span_x = positive_or(self.in_f64(node, "span_x"), 32.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 22.0);
                let rise = positive_or(self.in_f64(node, "rise"), 6.5);
                let grid_u = clamp_usize(self.in_i64(node, "grid_u"), 3, 28);
                let grid_v = clamp_usize(self.in_i64(node, "grid_v"), 3, 28);
                let section_m = positive_or(self.in_f64(node, "section_m"), 0.24);
                let result =
                    generate_timber_gridshell(span_x, span_y, rise, grid_u, grid_v, section_m);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("lamellas", PinValue::CurveList(result.lamella_curves)),
                    out(
                        "max_deflection_mm",
                        PinValue::Float(result.max_deflection_mm),
                    ),
                    out("timber_volume_m3", PinValue::Float(result.timber_volume_m3)),
                    out(
                        "embodied_carbon_kg",
                        PinValue::Float(result.embodied_carbon_kg),
                    ),
                ]
            }
            "solid.topo_opt_cantilever" => {
                let length = positive_or(self.in_f64(node, "length"), 18.0);
                let height = positive_or(self.in_f64(node, "height"), 6.0);
                let thickness = positive_or(self.in_f64(node, "thickness"), 1.2);
                let nx = clamp_usize(self.in_i64(node, "nx"), 6, 28);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 14);
                let volume_fraction =
                    positive_or(self.in_f64(node, "volume_fraction"), 0.45);
                let result = generate_topo_opt_cantilever(
                    length,
                    height,
                    thickness,
                    nx,
                    ny,
                    volume_fraction,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("compliance_ratio", PinValue::Float(result.compliance_ratio)),
                    out(
                        "achieved_volume_fraction",
                        PinValue::Float(result.achieved_volume_fraction),
                    ),
                    out("mass_reduction_pct", PinValue::Float(result.mass_reduction_pct)),
                ]
            }
            "math.sabine_eyring_rt60" => {
                let volume_m3 = positive_or(self.in_f64(node, "volume_m3"), 15000.0);
                let surface_area_m2 = positive_or(self.in_f64(node, "surface_area_m2"), 4200.0);
                let mean_absorption = finite_or(self.in_f64(node, "mean_absorption"), 0.22);
                let audience_count = clamp_usize(self.in_i64(node, "audience_count"), 0, 10_000);
                let hall_type_code = self.in_i64(node, "hall_type_code").clamp(0, 2) as i32;
                let report = compute_sabine_eyring_rt60(
                    volume_m3,
                    surface_area_m2,
                    mean_absorption,
                    audience_count,
                    hall_type_code,
                );
                vec![
                    out("rt60_sabine_s", PinValue::Float(report.rt60_sabine_s)),
                    out("rt60_eyring_s", PinValue::Float(report.rt60_eyring_s)),
                    out("band_rt60_s", PinValue::FloatList(report.band_rt60_s)),
                    out(
                        "optimal_deviation_s",
                        PinValue::Float(report.optimal_deviation_s),
                    ),
                    out(
                        "iso3382_compliant",
                        PinValue::Float(report.iso3382_compliant),
                    ),
                ]
            }
            "math.auditorium_raytrace" => {
                let length = positive_or(self.in_f64(node, "length"), 42.0);
                let width = positive_or(self.in_f64(node, "width"), 26.0);
                let height = positive_or(self.in_f64(node, "height"), 16.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 4, 28);
                let rows = clamp_usize(self.in_i64(node, "rows"), 4, 20);
                let canopy_tilt_deg = finite_or(self.in_f64(node, "canopy_tilt_deg"), 12.0);
                let report = compute_auditorium_raytrace(
                    length,
                    width,
                    height,
                    cols,
                    rows,
                    canopy_tilt_deg,
                );
                vec![
                    out(
                        "clarity_c80_db",
                        PinValue::FloatList(report.clarity_c80_db),
                    ),
                    out("mean_c80_db", PinValue::Float(report.mean_c80_db)),
                    out("mean_sti", PinValue::Float(report.mean_sti)),
                    out(
                        "early_energy_ratio",
                        PinValue::Float(report.early_energy_ratio),
                    ),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("rays", PinValue::CurveList(report.rays)),
                ]
            }
            "solid.concert_hall_shell" => {
                let length = positive_or(self.in_f64(node, "length"), 44.0);
                let width = positive_or(self.in_f64(node, "width"), 26.0);
                let height = positive_or(self.in_f64(node, "height"), 16.0);
                let rake_deg = finite_or(self.in_f64(node, "rake_deg"), 10.0);
                let canopy_panels = clamp_usize(self.in_i64(node, "canopy_panels"), 1, 12);
                let canopy_tilt_deg = finite_or(self.in_f64(node, "canopy_tilt_deg"), 12.0);
                let result = generate_concert_hall_shell(
                    length,
                    width,
                    height,
                    rake_deg,
                    canopy_panels,
                    canopy_tilt_deg,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("rays", PinValue::CurveList(result.rays)),
                    out("rt60_eyring_s", PinValue::Float(result.rt60_eyring_s)),
                    out("mean_c80_db", PinValue::Float(result.mean_c80_db)),
                    out("mean_sti", PinValue::Float(result.mean_sti)),
                    out("seat_count", PinValue::Int(result.seat_count)),
                ]
            }
            "solid.acoustic_canopy_array" => {
                let span_x = positive_or(self.in_f64(node, "span_x"), 22.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 18.0);
                let mount_height = positive_or(self.in_f64(node, "mount_height"), 11.5);
                let panel_rows = clamp_usize(self.in_i64(node, "panel_rows"), 1, 8);
                let panel_cols = clamp_usize(self.in_i64(node, "panel_cols"), 1, 8);
                let target_focus_y = finite_or(self.in_f64(node, "target_focus_y"), 26.0);
                let result = generate_acoustic_canopy_array(
                    span_x,
                    span_y,
                    mount_height,
                    panel_rows,
                    panel_cols,
                    target_focus_y,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("rays", PinValue::CurveList(result.rays)),
                    out(
                        "coverage_uniformity",
                        PinValue::Float(result.coverage_uniformity),
                    ),
                    out("mean_gain_db", PinValue::Float(result.mean_gain_db)),
                ]
            }
            "math.isochrone_walkshed" => {
                let width = positive_or(self.in_f64(node, "width"), 600.0);
                let depth = positive_or(self.in_f64(node, "depth"), 480.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 4, 32);
                let rows = clamp_usize(self.in_i64(node, "rows"), 4, 24);
                let walk_speed_mps = finite_or(self.in_f64(node, "walk_speed_mps"), 1.35);
                let transit_stops = clamp_usize(self.in_i64(node, "transit_stops"), 1, 6);
                let report = compute_isochrone_walkshed(
                    width,
                    depth,
                    cols,
                    rows,
                    walk_speed_mps,
                    transit_stops,
                );
                vec![
                    out("walk_time_min", PinValue::FloatList(report.walk_time_min)),
                    out("pct_within_5min", PinValue::Float(report.pct_within_5min)),
                    out("pct_within_10min", PinValue::Float(report.pct_within_10min)),
                    out("pct_within_15min", PinValue::Float(report.pct_within_15min)),
                    out("mean_walk_min", PinValue::Float(report.mean_walk_min)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("contours", PinValue::CurveList(report.contours)),
                ]
            }
            "math.land_use_entropy" => {
                let residential_gfa = finite_or(self.in_f64(node, "residential_gfa"), 45000.0);
                let commercial_gfa = finite_or(self.in_f64(node, "commercial_gfa"), 18000.0);
                let office_gfa = finite_or(self.in_f64(node, "office_gfa"), 24000.0);
                let civic_gfa = finite_or(self.in_f64(node, "civic_gfa"), 9000.0);
                let park_area_m2 = finite_or(self.in_f64(node, "park_area_m2"), 16000.0);
                let site_area_m2 = positive_or(self.in_f64(node, "site_area_m2"), 120000.0);
                let report = compute_land_use_entropy(
                    residential_gfa,
                    commercial_gfa,
                    office_gfa,
                    civic_gfa,
                    park_area_m2,
                    site_area_m2,
                );
                vec![
                    out("shannon_entropy", PinValue::Float(report.shannon_entropy)),
                    out(
                        "jobs_housing_ratio",
                        PinValue::Float(report.jobs_housing_ratio),
                    ),
                    out("net_far", PinValue::Float(report.net_far)),
                    out(
                        "green_per_capita_m2",
                        PinValue::Float(report.green_per_capita_m2),
                    ),
                    out("city15_score", PinValue::Float(report.city15_score)),
                ]
            }
            "solid.tod_district_masterplan" => {
                let site_w = positive_or(self.in_f64(node, "site_w"), 360.0);
                let site_d = positive_or(self.in_f64(node, "site_d"), 280.0);
                let target_far = positive_or(self.in_f64(node, "target_far"), 3.2);
                let grid_cols = clamp_usize(self.in_i64(node, "grid_cols"), 4, 32);
                let grid_rows = clamp_usize(self.in_i64(node, "grid_rows"), 4, 24);
                let park_ratio = finite_or(self.in_f64(node, "park_ratio"), 0.22);
                let result = generate_tod_district_masterplan(
                    site_w,
                    site_d,
                    target_far,
                    grid_cols,
                    grid_rows,
                    park_ratio,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("greenways", PinValue::CurveList(result.greenways)),
                    out("achieved_far", PinValue::Float(result.achieved_far)),
                    out("city15_score", PinValue::Float(result.city15_score)),
                    out(
                        "pct_within_10min",
                        PinValue::Float(result.pct_within_10min),
                    ),
                    out("total_gfa_m2", PinValue::Float(result.total_gfa_m2)),
                ]
            }
            "solid.transit_corridor_blocks" => {
                let corridor_length = positive_or(self.in_f64(node, "corridor_length"), 320.0);
                let corridor_width = positive_or(self.in_f64(node, "corridor_width"), 140.0);
                let station_spacing = positive_or(self.in_f64(node, "station_spacing"), 160.0);
                let max_floors = clamp_usize(self.in_i64(node, "max_floors"), 1, 40);
                let street_width = positive_or(self.in_f64(node, "street_width"), 24.0);
                let result = generate_transit_corridor_blocks(
                    corridor_length,
                    corridor_width,
                    station_spacing,
                    max_floors,
                    street_width,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out(
                        "corridor_axis",
                        PinValue::CurveList(result.corridor_axis),
                    ),
                    out("mean_walk_min", PinValue::Float(result.mean_walk_min)),
                    out("total_gfa_m2", PinValue::Float(result.total_gfa_m2)),
                    out("station_count", PinValue::Int(result.station_count)),
                ]
            }
            "math.adaptive_shading_solar" => {
                let facade_w = positive_or(self.in_f64(node, "facade_w"), 48.0);
                let facade_h = positive_or(self.in_f64(node, "facade_h"), 36.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 3, 24);
                let rows = clamp_usize(self.in_i64(node, "rows"), 2, 18);
                let sun_alt_deg = finite_or(self.in_f64(node, "sun_alt_deg"), 42.0);
                let sun_az_deg = finite_or(self.in_f64(node, "sun_az_deg"), 150.0);
                let target_lux = finite_or(self.in_f64(node, "target_lux"), 500.0);
                let report = compute_adaptive_shading_solar(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                    target_lux,
                );
                vec![
                    out(
                        "louver_angles_deg",
                        PinValue::FloatList(report.louver_angles_deg),
                    ),
                    out("unshaded_shgc_kw", PinValue::Float(report.unshaded_shgc_kw)),
                    out("shaded_shgc_kw", PinValue::Float(report.shaded_shgc_kw)),
                    out(
                        "cooling_savings_pct",
                        PinValue::Float(report.cooling_savings_pct),
                    ),
                    out(
                        "daylight_autonomy_pct",
                        PinValue::Float(report.daylight_autonomy_pct),
                    ),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
            }
            "math.robotic_timber_toolpath" => {
                let span_m = positive_or(self.in_f64(node, "span_m"), 18.0);
                let bay_count = clamp_usize(self.in_i64(node, "bay_count"), 2, 24);
                let beam_depth = positive_or(self.in_f64(node, "beam_depth"), 0.32);
                let kerf_mm = finite_or(self.in_f64(node, "kerf_mm"), 4.5);
                let feed_rate_mm_s = positive_or(self.in_f64(node, "feed_rate_mm_s"), 65.0);
                let report = compute_robotic_timber_toolpath(
                    span_m,
                    bay_count,
                    beam_depth,
                    kerf_mm,
                    feed_rate_mm_s,
                );
                vec![
                    out("joint_count", PinValue::Int(report.joint_count)),
                    out(
                        "total_cut_length_m",
                        PinValue::Float(report.total_cut_length_m),
                    ),
                    out("cycle_time_min", PinValue::Float(report.cycle_time_min)),
                    out("waste_ratio_pct", PinValue::Float(report.waste_ratio_pct)),
                    out("toolpaths", PinValue::CurveList(report.toolpaths)),
                ]
            }
            "solid.kinetic_origami_facade" => {
                let facade_w = positive_or(self.in_f64(node, "facade_w"), 42.0);
                let facade_h = positive_or(self.in_f64(node, "facade_h"), 28.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 3, 24);
                let rows = clamp_usize(self.in_i64(node, "rows"), 2, 18);
                let sun_alt_deg = finite_or(self.in_f64(node, "sun_alt_deg"), 38.0);
                let sun_az_deg = finite_or(self.in_f64(node, "sun_az_deg"), 145.0);
                let result = generate_kinetic_origami_facade(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("sun_rays", PinValue::CurveList(result.sun_rays)),
                    out(
                        "cooling_savings_pct",
                        PinValue::Float(result.cooling_savings_pct),
                    ),
                    out(
                        "mean_aperture_ratio",
                        PinValue::Float(result.mean_aperture_ratio),
                    ),
                    out("panel_count", PinValue::Int(result.panel_count)),
                ]
            }
            "solid.robotic_timber_pavilion" => {
                let span_x = positive_or(self.in_f64(node, "span_x"), 22.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 16.0);
                let rise = positive_or(self.in_f64(node, "rise"), 5.8);
                let rings = clamp_usize(self.in_i64(node, "rings"), 2, 8);
                let sectors = clamp_usize(self.in_i64(node, "sectors"), 6, 24);
                let result = generate_robotic_timber_pavilion(span_x, span_y, rise, rings, sectors);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("toolpaths", PinValue::CurveList(result.toolpaths)),
                    out("cassette_count", PinValue::Int(result.cassette_count)),
                    out(
                        "total_cut_length_m",
                        PinValue::Float(result.total_cut_length_m),
                    ),
                    out(
                        "timber_volume_m3",
                        PinValue::Float(result.timber_volume_m3),
                    ),
                ]
            }
            "math.social_force_crowd" => {
                let hall_w = positive_or(self.in_f64(node, "hall_w"), 40.0);
                let hall_d = positive_or(self.in_f64(node, "hall_d"), 24.0);
                let agent_count = clamp_usize(self.in_i64(node, "agent_count"), 8, 200);
                let exit_width = positive_or(self.in_f64(node, "exit_width"), 4.0);
                let steps = clamp_usize(self.in_i64(node, "steps"), 10, 120);
                let report =
                    compute_social_force_crowd(hall_w, hall_d, agent_count, exit_width, steps);
                vec![
                    out(
                        "peak_density_p_m2",
                        PinValue::Float(report.peak_density_p_m2),
                    ),
                    out("mean_speed_mps", PinValue::Float(report.mean_speed_mps)),
                    out(
                        "evacuation_time_s",
                        PinValue::Float(report.evacuation_time_s),
                    ),
                    out("fruin_los_grade", PinValue::Int(report.fruin_los_grade)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("trajectories", PinValue::CurveList(report.trajectories)),
                ]
            }
            "math.fruin_los_audit" => {
                let occupants = clamp_usize(self.in_i64(node, "occupants"), 0, 1_000_000);
                let corridor_width_m = positive_or(self.in_f64(node, "corridor_width_m"), 6.0);
                let exit_count = clamp_usize(self.in_i64(node, "exit_count"), 1, 64);
                let exit_width_m = positive_or(self.in_f64(node, "exit_width_m"), 2.2);
                let concourse_area_m2 =
                    positive_or(self.in_f64(node, "concourse_area_m2"), 2400.0);
                let report = compute_fruin_los_audit(
                    occupants,
                    corridor_width_m,
                    exit_count,
                    exit_width_m,
                    concourse_area_m2,
                );
                vec![
                    out("density_p_m2", PinValue::Float(report.density_p_m2)),
                    out(
                        "specific_flow_p_m_min",
                        PinValue::Float(report.specific_flow_p_m_min),
                    ),
                    out(
                        "clearance_time_min",
                        PinValue::Float(report.clearance_time_min),
                    ),
                    out("fruin_los_code", PinValue::Int(report.fruin_los_code)),
                    out(
                        "nfpa130_compliant",
                        PinValue::Float(report.nfpa130_compliant),
                    ),
                ]
            }
            "solid.transit_concourse_hub" => {
                let length = positive_or(self.in_f64(node, "length"), 64.0);
                let width = positive_or(self.in_f64(node, "width"), 32.0);
                let height = positive_or(self.in_f64(node, "height"), 12.0);
                let gate_count = clamp_usize(self.in_i64(node, "gate_count"), 1, 12);
                let agent_count = clamp_usize(self.in_i64(node, "agent_count"), 8, 200);
                let result =
                    generate_transit_concourse_hub(length, width, height, gate_count, agent_count);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("trajectories", PinValue::CurveList(result.trajectories)),
                    out(
                        "peak_density_p_m2",
                        PinValue::Float(result.peak_density_p_m2),
                    ),
                    out(
                        "evacuation_time_s",
                        PinValue::Float(result.evacuation_time_s),
                    ),
                    out("fruin_los_grade", PinValue::Int(result.fruin_los_grade)),
                ]
            }
            "solid.stadium_vomitory_bowl" => {
                let outer_radius = positive_or(self.in_f64(node, "outer_radius"), 48.0);
                let inner_radius = positive_or(self.in_f64(node, "inner_radius"), 24.0);
                let tiers = clamp_usize(self.in_i64(node, "tiers"), 1, 16);
                let vomitories = clamp_usize(self.in_i64(node, "vomitories"), 1, 16);
                let occupants = clamp_usize(self.in_i64(node, "occupants"), 0, 1_000_000);
                let result = generate_stadium_vomitory_bowl(
                    outer_radius,
                    inner_radius,
                    tiers,
                    vomitories,
                    occupants,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("flow_paths", PinValue::CurveList(result.flow_paths)),
                    out(
                        "clearance_time_min",
                        PinValue::Float(result.clearance_time_min),
                    ),
                    out(
                        "peak_density_p_m2",
                        PinValue::Float(result.peak_density_p_m2),
                    ),
                    out("seat_count", PinValue::Int(result.seat_count)),
                ]
            }
            _ => return None,
        };
        Some(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Evaluator;
    use super::*;
    use crate::catalog::node_catalog;
    use crate::graph::BlueprintGraph;
    use crate::types::NodeCategory;
    use std::collections::HashSet;

    fn eval_pin(kind: &str, params: Vec<(&str, PinValue)>, pin: &str) -> PinValue {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Rhino V9 Node Test".to_string(),
            description: "Single Rhino V9/V8 node evaluated directly".to_string(),
            nodes: vec![NodeInstance {
                id: "n".to_string(),
                kind: kind.to_string(),
                position: [0.0, 0.0],
                params: params
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect(),
                label: None,
            }],
            wires: Vec::new(),
        };
        let mut evaluator = Evaluator::new(&graph);
        evaluator.evaluate_output("n", pin)
    }

    fn assert_mesh_valid(mesh: &TriMesh) {
        assert!(mesh.triangle_count() > 0, "mesh has no triangles");
        assert_eq!(mesh.indices.len() % 3, 0);
        assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
        assert!(mesh.positions.iter().all(|p| p.iter().all(|x| x.is_finite())));
    }

    fn eval_mesh(kind: &str, params: Vec<(&str, PinValue)>) -> TriMesh {
        match eval_pin(kind, params, "geometry") {
            PinValue::Geometry(mesh) => {
                assert_mesh_valid(&mesh);
                mesh
            }
            other => panic!("{kind} geometry pin gave {other:?}"),
        }
    }

    fn eval_curve(kind: &str, params: Vec<(&str, PinValue)>) -> Curve {
        match eval_pin(kind, params, "curve") {
            PinValue::Curve(curve) => {
                assert!(curve.points.len() >= 2, "{kind} curve has <2 points");
                assert!(curve.points.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()));
                curve
            }
            other => panic!("{kind} curve pin gave {other:?}"),
        }
    }

    fn eval_curves(kind: &str, params: Vec<(&str, PinValue)>) -> Vec<Curve> {
        match eval_pin(kind, params, "curves") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty(), "{kind} produced no curves");
                assert!(curves.iter().all(|c| c.points.len() >= 2));
                curves
            }
            other => panic!("{kind} curves pin gave {other:?}"),
        }
    }

    fn line(a: Vec3, b: Vec3) -> Curve {
        Curve {
            points: vec![a, b],
            closed: false,
            kind: CurveKind::Polyline,
        }
    }

    fn poly(points: Vec<Vec3>, closed: bool) -> Curve {
        Curve {
            points,
            closed,
            kind: CurveKind::Polyline,
        }
    }

    fn square_xy(half: f64, z: f64) -> Curve {
        poly(
            vec![
                Vec3::new(-half, -half, z),
                Vec3::new(half, -half, z),
                Vec3::new(half, half, z),
                Vec3::new(-half, half, z),
            ],
            true,
        )
    }

    fn curve_length(curve: &Curve) -> f64 {
        curve.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    fn box_mesh(center: Vec3) -> PinValue {
        PinValue::Geometry(make_box(2.0, 2.0, 2.0, center))
    }

    // ---- Catalog --------------------------------------------------------

    #[test]
    fn catalog_has_new_nodes_uniquely() {
        let catalog = node_catalog();
        assert!(catalog.len() >= 184, "catalog len {}", catalog.len());
        let kinds: HashSet<&str> = catalog.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds.len(), catalog.len(), "duplicate node kinds");
        for (kind, category) in [
            ("curve.catenary", NodeCategory::Curve),
            ("curve.parabola", NodeCategory::Curve),
            ("curve.hyperbola", NodeCategory::Curve),
            ("curve.elmo_rebuild", NodeCategory::Curve),
            ("curve.inflate", NodeCategory::Curve),
            ("curve.stretch", NodeCategory::Curve),
            ("curve.fillet_corners", NodeCategory::Curve),
            ("curve.sub_curve", NodeCategory::Curve),
            ("curve.offset_normal", NodeCategory::Curve),
            ("curve.gcon", NodeCategory::Curve),
            ("curve.project_to_srf", NodeCategory::Curve),
            ("curve.pull_to_srf", NodeCategory::Curve),
            ("curve.extract_isocurve", NodeCategory::Curve),
            ("solid.dev_loft", NodeCategory::Solid),
            ("solid.drape", NodeCategory::Solid),
            ("solid.paraboloid", NodeCategory::Solid),
            ("solid.truncated_pyramid", NodeCategory::Solid),
            ("solid.ribbon", NodeCategory::Solid),
            ("solid.tween_surfaces", NodeCategory::Solid),
            ("solid.variable_offset_srf", NodeCategory::Solid),
            ("solid.extrude_srf", NodeCategory::Solid),
            ("subd.multipipe", NodeCategory::SubD),
            ("subd.loft", NodeCategory::SubD),
            ("subd.sweep1", NodeCategory::SubD),
            ("subd.sweep2", NodeCategory::SubD),
            ("subd.radiate", NodeCategory::SubD),
            ("subd.quad_remesh", NodeCategory::SubD),
            ("solid.shrink_wrap", NodeCategory::Solid),
            ("curve.make2d", NodeCategory::Curve),
            ("curve.section", NodeCategory::Curve),
            ("curve.contour", NodeCategory::Curve),
            ("transform.maelstrom", NodeCategory::Transform),
            ("transform.soft_move", NodeCategory::Transform),
            ("math.clash_detect", NodeCategory::Math),
            ("math.hydrostatics", NodeCategory::Math),
            ("curve.srf_srf_intersect", NodeCategory::Curve),
            ("solid.unroll_srf", NodeCategory::Solid),
            ("curve.nurbs_contour", NodeCategory::Curve),
        ] {
            let spec = catalog
                .iter()
                .find(|s| s.kind == kind)
                .unwrap_or_else(|| panic!("missing {kind}"));
            assert_eq!(spec.category, category, "{kind} category");
            assert!(spec.is_pure, "{kind} must be pure");
        }
    }

    // ---- Curve group ----------------------------------------------------

    #[test]
    fn catenary_sags_between_endpoints() {
        let curve = eval_curve(
            "curve.catenary",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("end", PinValue::Vec3(Vec3::new(10.0, 0.0, 0.0))),
                ("length", PinValue::Float(12.0)),
                ("count", PinValue::Int(32)),
            ],
        );
        assert!(curve.points.iter().any(|p| p.z < -0.1), "catenary should sag");
        assert!(curve_length(&curve) > 11.0);
    }

    #[test]
    fn parabola_and_hyperbola_build() {
        let p = eval_curve(
            "curve.parabola",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("center", PinValue::Vec3(Vec3::new(0.0, 0.0, 2.0))),
                ("length", PinValue::Float(5.0)),
                ("count", PinValue::Int(32)),
            ],
        );
        assert!(p.points.iter().any(|pt| pt.z > 0.5));
        let h = eval_curve(
            "curve.hyperbola",
            vec![
                ("center", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(3.0)),
                ("height", PinValue::Float(2.0)),
                ("length", PinValue::Float(1.0)),
                ("count", PinValue::Int(32)),
            ],
        );
        assert!(h.points.iter().all(|pt| pt.x >= 2.9), "right branch x>=a");
    }

    #[test]
    fn elmo_rebuild_inflate_and_offset_normal() {
        let bent = poly(
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 3.0),
                Vec3::new(5.0, 0.0, 4.0),
                Vec3::new(8.0, 0.0, 0.0),
            ],
            false,
        );
        eval_curve(
            "curve.elmo_rebuild",
            vec![
                ("curve", PinValue::Curve(bent.clone())),
                ("count", PinValue::Int(16)),
                ("degree", PinValue::Int(3)),
                ("smooth", PinValue::Float(0.1)),
            ],
        );
        let inflated = eval_curve(
            "curve.inflate",
            vec![
                ("curve", PinValue::Curve(square_xy(2.0, 0.0))),
                ("distance", PinValue::Float(0.5)),
            ],
        );
        assert!(curve_length(&inflated) > 16.0, "inflated square perimeter grows");
        let offset = eval_curve(
            "curve.offset_normal",
            vec![
                ("curve", PinValue::Curve(bent)),
                ("distance", PinValue::Float(0.5)),
            ],
        );
        assert!(offset.points.iter().any(|p| p.y.abs() > 0.2));
    }

    #[test]
    fn stretch_lengthens_curve() {
        let curve = eval_curve(
            "curve.stretch",
            vec![
                ("curve", PinValue::Curve(line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0)))),
                ("length", PinValue::Float(15.0)),
                ("from_end", PinValue::Bool(true)),
            ],
        );
        assert!(curve_length(&curve) > 13.5, "length {}", curve_length(&curve));
    }

    #[test]
    fn fillet_corners_and_sub_curve() {
        let corner = poly(
            vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
            false,
        );
        // The sharp corner point itself must be cut away.
        let filleted = eval_curve(
            "curve.fillet_corners",
            vec![
                ("curve", PinValue::Curve(corner.clone())),
                ("radius", PinValue::Float(1.0)),
            ],
        );
        assert!(
            filleted.points.iter().all(|p| p.distance(Vec3::new(5.0, 0.0, 0.0)) > 0.2),
            "corner (5,0,0) should be filleted away"
        );
        let sub = eval_curve(
            "curve.sub_curve",
            vec![
                ("curve", PinValue::Curve(corner)),
                ("t0", PinValue::Float(0.25)),
                ("t1", PinValue::Float(0.75)),
            ],
        );
        assert!(curve_length(&sub) > 2.0 && curve_length(&sub) < 9.0);
    }

    #[test]
    fn gcon_measures_right_angle_join() {
        let a = line(Vec3::zero(), Vec3::new(5.0, 0.0, 0.0));
        let b = line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0));
        let angle = eval_pin(
            "curve.gcon",
            vec![
                ("curve_a", PinValue::Curve(a)),
                ("curve_b", PinValue::Curve(b)),
            ],
            "result",
        );
        let gap = eval_pin(
            "curve.gcon",
            vec![
                ("curve_a", PinValue::Curve(line(Vec3::zero(), Vec3::new(5.0, 0.0, 0.0)))),
                ("curve_b", PinValue::Curve(line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)))),
            ],
            "gap",
        );
        match (angle, gap) {
            (PinValue::Float(angle), PinValue::Float(gap)) => {
                assert!((angle.abs() - 90.0).abs() < 5.0, "angle {angle}");
                assert!(gap.abs() < 1e-6, "gap {gap}");
            }
            other => panic!("gcon pins gave {other:?}"),
        }
    }

    // ---- Project / Pull / IsoCurve --------------------------------------

    fn plane_value(half: f64, z: f64) -> PinValue {
        PinValue::NurbsSurface(NurbsSurface::plane(
            Plane::from_origin_normal(Vec3::new(0.0, 0.0, z), Vec3::unit_z()),
            half * 2.0,
            half * 2.0,
        ))
    }

    #[test]
    fn project_curve_to_surface_lands_on_plane() {
        let curves = eval_curves(
            "curve.project_to_srf",
            vec![
                (
                    "curve",
                    PinValue::Curve(line(Vec3::new(-1.0, 0.0, 2.0), Vec3::new(1.0, 0.0, 2.0))),
                ),
                ("geometry", plane_value(2.0, 0.0)),
                ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, -1.0))),
                ("samples", PinValue::Int(24)),
            ],
        );
        assert!(curves
            .iter()
            .flat_map(|curve| curve.points.iter())
            .all(|point| point.z.abs() < 1e-6));
    }

    #[test]
    fn pull_curve_to_surface_stays_on_plane() {
        let curve = eval_curve(
            "curve.pull_to_srf",
            vec![
                (
                    "curve",
                    PinValue::Curve(line(Vec3::new(-1.0, 0.5, 2.0), Vec3::new(1.0, -0.5, 2.0))),
                ),
                ("geometry", plane_value(2.0, 0.0)),
                ("samples", PinValue::Int(24)),
            ],
        );
        assert!(curve.points.iter().all(|point| point.z.abs() < 1e-6));
    }

    #[test]
    fn extract_isocurve_from_surface_and_box_geometry() {
        let iso_u = eval_curve(
            "curve.extract_isocurve",
            vec![
                ("geometry", plane_value(2.0, 0.0)),
                ("is_u", PinValue::Bool(true)),
                ("param", PinValue::Float(0.5)),
            ],
        );
        assert!(iso_u.points.iter().all(|point| point.z.abs() < 1e-6));
        // A box display mesh falls back to its dominant plane.
        let iso_box = eval_curve(
            "curve.extract_isocurve",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("is_u", PinValue::Bool(false)),
                ("param", PinValue::Float(0.25)),
            ],
        );
        assert!(iso_box.points.len() >= 2);
    }

    fn cylinder_surface_value(radius: f64, z0: f64, z1: f64) -> PinValue {
        let profile = NurbsCurve::line(
            Vec3::new(radius, 0.0, z0),
            Vec3::new(radius, 0.0, z1),
        );
        PinValue::NurbsSurface(NurbsSurface::revolve(
            &profile,
            Vec3::zero(),
            Vec3::unit_z(),
            360.0,
        ))
    }

    #[test]
    fn srf_srf_intersect_crossing_planes_on_both() {
        let vertical = PinValue::NurbsSurface(NurbsSurface::plane(
            Plane::from_origin_normal(Vec3::zero(), Vec3::unit_x()),
            8.0,
            8.0,
        ));
        let curves = eval_curves(
            "curve.srf_srf_intersect",
            vec![
                ("geometry_a", plane_value(4.0, 0.0)),
                ("geometry_b", vertical),
                ("tolerance", PinValue::Float(0.01)),
            ],
        );
        for point in curves.iter().flat_map(|c| c.points.iter()) {
            assert!(point.z.abs() < 1e-3, "off plane a: {point:?}");
            assert!(point.x.abs() < 1e-3, "off plane b: {point:?}");
        }
    }

    #[test]
    fn nurbs_contour_cylinder_rings_on_surface() {
        let curves = eval_curves(
            "curve.nurbs_contour",
            vec![
                ("geometry", cylinder_surface_value(2.0, -2.0, 2.0)),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("normal", PinValue::Vec3(Vec3::unit_z())),
                ("spacing", PinValue::Float(1.0)),
            ],
        );
        assert!(curves.len() >= 2, "expected contour rings, got {}", curves.len());
        for point in curves.iter().flat_map(|c| c.points.iter()) {
            let rho = (point.x * point.x + point.y * point.y).sqrt();
            assert!((rho - 2.0).abs() < 1e-3, "off cylinder rho={rho}: {point:?}");
            assert!((point.z - point.z.round()).abs() < 1e-3, "off level plane: {point:?}");
        }
    }

    #[test]
    fn unroll_srf_cylinder_flat_with_low_distortion() {
        let mesh = eval_mesh(
            "solid.unroll_srf",
            vec![
                ("geometry", cylinder_surface_value(2.0, 0.0, 3.0)),
                ("samples_u", PinValue::Int(16)),
                ("samples_v", PinValue::Int(32)),
            ],
        );
        assert!(
            mesh.positions.iter().all(|p| (p[2] as f64).abs() < 1e-9),
            "unrolled mesh must lie on z=0"
        );
        match eval_pin(
            "solid.unroll_srf",
            vec![
                ("geometry", cylinder_surface_value(2.0, 0.0, 3.0)),
                ("samples_u", PinValue::Int(16)),
                ("samples_v", PinValue::Int(32)),
            ],
            "distortion",
        ) {
            PinValue::Float(distortion) => {
                assert!(distortion < 0.01, "cylinder unroll distortion {distortion}");
            }
            other => panic!("distortion pin gave {other:?}"),
        }
    }

    // ---- Solid / surface group -------------------------------------------

    #[test]
    fn dev_loft_and_ribbon_build() {
        eval_mesh(
            "solid.dev_loft",
            vec![
                ("curve_a", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)))),
                ("curve_b", PinValue::Curve(line(Vec3::new(-1.0, 0.0, 5.0), Vec3::new(1.0, 0.0, 5.0)))),
                ("count", PinValue::Int(16)),
            ],
        );
        let ribbon = eval_mesh(
            "solid.ribbon",
            vec![
                ("curve", PinValue::Curve(line(Vec3::zero(), Vec3::new(6.0, 0.0, 0.0)))),
                ("distance", PinValue::Float(1.5)),
                ("origin", PinValue::Vec3(Vec3::new(0.0, 1.0, 0.0))),
            ],
        );
        let bbox = ribbon.bounding_box();
        assert!((bbox.max.y - bbox.min.y).abs() > 1.0, "ribbon width in y");
    }

    #[test]
    fn drape_paraboloid_and_pyramid_build() {
        eval_mesh(
            "solid.drape",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("count", PinValue::Int(12)),
                ("height", PinValue::Float(10.0)),
            ],
        );
        let parab = eval_mesh(
            "solid.paraboloid",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(3.0)),
                ("height", PinValue::Float(4.0)),
            ],
        );
        let bb = parab.bounding_box();
        assert!((bb.max.z - 4.0).abs() < 0.05 && (bb.max.x - 3.0).abs() < 0.1);
        eval_mesh(
            "solid.truncated_pyramid",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(3.0)),
                ("height", PinValue::Float(4.0)),
                ("count", PinValue::Int(4)),
                ("distance", PinValue::Float(1.5)),
            ],
        );
    }

    #[test]
    fn tween_variable_offset_and_extrude_srf_build() {
        eval_mesh(
            "solid.tween_surfaces",
            vec![
                ("curve_a", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)))),
                ("curve_b", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 4.0), Vec3::new(2.0, 0.0, 4.0)))),
                ("count", PinValue::Int(3)),
            ],
        );
        eval_mesh(
            "solid.variable_offset_srf",
            vec![
                ("curve", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)))),
                ("distance", PinValue::Float(0.2)),
                ("height", PinValue::Float(0.6)),
            ],
        );
        eval_mesh(
            "solid.extrude_srf",
            vec![
                ("curve", PinValue::Curve(square_xy(2.0, 0.0))),
                ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
            ],
        );
    }

    // ---- SubD group -------------------------------------------------------

    #[test]
    fn subd_multipipe_and_loft_build() {
        eval_mesh(
            "subd.multipipe",
            vec![
                (
                    "curves",
                    PinValue::CurveList(vec![
                        poly(
                            vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
                            false,
                        ),
                        line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, -5.0, 0.0)),
                    ]),
                ),
                ("radius", PinValue::Float(0.3)),
                ("count", PinValue::Int(8)),
            ],
        );
        eval_mesh(
            "subd.loft",
            vec![
                (
                    "curves",
                    PinValue::CurveList(vec![square_xy(2.0, 0.0), square_xy(1.0, 5.0)]),
                ),
                ("closed", PinValue::Bool(true)),
            ],
        );
    }

    #[test]
    fn subd_sweep1_and_sweep2_build() {
        let rail = poly(
            vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
            false,
        );
        let profile = poly(
            vec![
                Vec3::new(0.0, 1.0, 1.0),
                Vec3::new(0.0, -1.0, 1.0),
                Vec3::new(0.0, -1.0, -1.0),
                Vec3::new(0.0, 1.0, -1.0),
            ],
            true,
        );
        eval_mesh(
            "subd.sweep1",
            vec![
                ("curve", PinValue::Curve(rail.clone())),
                ("profile", PinValue::Curve(profile.clone())),
            ],
        );
        eval_mesh(
            "subd.sweep2",
            vec![
                ("curve", PinValue::Curve(rail)),
                (
                    "curve_a",
                    PinValue::Curve(poly(
                        vec![Vec3::new(0.0, 3.0, 0.0), Vec3::new(5.0, 3.0, 0.0), Vec3::new(5.0, 8.0, 0.0)],
                        false,
                    )),
                ),
                ("profile", PinValue::Curve(profile)),
            ],
        );
    }

    #[test]
    fn subd_radiate_and_quad_remesh_build() {
        let radiated = eval_mesh(
            "subd.radiate",
            vec![
                ("geometry", PinValue::Geometry(TriMesh::new(""))),
                ("center", PinValue::Vec3(Vec3::zero())),
                ("direction", PinValue::Vec3(Vec3::unit_z())),
                ("count", PinValue::Int(4)),
                ("angle", PinValue::Float(360.0)),
            ],
        );
        let bb = radiated.bounding_box();
        assert!(
            bb.max.x - bb.min.x > 5.0 && bb.max.y - bb.min.y > 5.0,
            "radiated copies should span around the axis: {bb:?}"
        );
        eval_mesh(
            "subd.quad_remesh",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("count", PinValue::Int(32)),
                ("level", PinValue::Int(1)),
            ],
        );
    }

    // ---- Mesh / V8 / drafting / analysis group ---------------------------

    #[test]
    fn shrink_wrap_builds() {
        eval_mesh(
            "solid.shrink_wrap",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("distance", PinValue::Float(0.5)),
                ("radius", PinValue::Float(0.05)),
                ("count", PinValue::Int(2)),
            ],
        );
    }

    #[test]
    fn make2d_section_and_contour_build() {
        eval_curves(
            "curve.make2d",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("curves", PinValue::CurveList(vec![])),
                ("view", PinValue::String("Top".to_string())),
                ("closed", PinValue::Bool(true)),
            ],
        );
        eval_curves(
            "curve.section",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("direction", PinValue::Vec3(Vec3::unit_z())),
            ],
        );
        let contours = eval_curves(
            "curve.contour",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("direction", PinValue::Vec3(Vec3::unit_z())),
                ("distance", PinValue::Float(0.5)),
            ],
        );
        assert!(contours.len() >= 2, "several contour levels expected");
    }

    #[test]
    fn maelstrom_and_soft_move_deform() {
        let src = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let twisted = eval_mesh(
            "transform.maelstrom",
            vec![
                ("geometry", PinValue::Geometry(src.clone())),
                ("center", PinValue::Vec3(Vec3::zero())),
                ("angle", PinValue::Float(90.0)),
                ("radius", PinValue::Float(5.0)),
            ],
        );
        assert_ne!(twisted.positions, src.positions, "maelstrom must move points");
        let moved = eval_mesh(
            "transform.soft_move",
            vec![
                ("geometry", PinValue::Geometry(src.clone())),
                ("center", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(10.0)),
                ("offset", PinValue::Vec3(Vec3::new(0.0, 0.0, 1.0))),
            ],
        );
        assert_ne!(moved.positions, src.positions, "soft move must move points");
        let dz: f32 = moved.positions.iter().zip(&src.positions).map(|(a, b)| a[2] - b[2]).sum();
        assert!(dz > 0.0, "soft move should lift points in +z");
    }

    #[test]
    fn clash_detect_and_hydrostatics_report() {
        let hit = eval_pin(
            "math.clash_detect",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("mesh", box_mesh(Vec3::new(0.5, 0.0, 0.0))),
            ],
            "clashes",
        );
        assert_eq!(hit, PinValue::Bool(true));
        let miss = eval_pin(
            "math.clash_detect",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("mesh", box_mesh(Vec3::new(10.0, 0.0, 0.0))),
            ],
            "clashes",
        );
        assert_eq!(miss, PinValue::Bool(false));
        let volume = eval_pin(
            "math.hydrostatics",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("height", PinValue::Float(0.0)),
            ],
            "volume",
        );
        let centroid = eval_pin(
            "math.hydrostatics",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("height", PinValue::Float(0.0)),
            ],
            "centroid",
        );
        match (volume, centroid) {
            (PinValue::Float(v), PinValue::Vec3(c)) => {
                // Half of the 2x2x2 box lies below z=0.
                assert!(v > 3.0 && v < 5.0, "displaced volume {v}");
                assert!(c.z < 0.0, "centroid below waterline: {c:?}");
            }
            other => panic!("hydrostatics pins gave {other:?}"),
        }
    }

    #[test]
    fn default_wired_nodes_still_build() {
        // No params at all: catalog defaults plus evaluator fallbacks
        // must still yield visible output for representative nodes.
        eval_mesh("solid.paraboloid", vec![]);
        eval_mesh("subd.quad_remesh", vec![]);
        eval_curve("curve.catenary", vec![]);
        eval_curves("curve.section", vec![]);
    }

    // ---- Q-19A architectural engineering --------------------------------

    fn rect_pin(x0: f64, y0: f64, x1: f64, y1: f64) -> PinValue {
        PinValue::Curve(poly(
            vec![
                Vec3::new(x0, y0, 0.0),
                Vec3::new(x1, y0, 0.0),
                Vec3::new(x1, y1, 0.0),
                Vec3::new(x0, y1, 0.0),
            ],
            true,
        ))
    }

    fn float_pin(kind: &str, params: Vec<(&str, PinValue)>, pin: &str) -> f64 {
        match eval_pin(kind, params, pin) {
            PinValue::Float(v) => v,
            other => panic!("{kind} {pin} gave {other:?}"),
        }
    }

    fn signed_area_of(curve: &Curve) -> f64 {
        let mut s = 0.0;
        for i in 0..curve.points.len() {
            let a = curve.points[i];
            let b = curve.points[(i + 1) % curve.points.len()];
            s += a.x * b.y - b.x * a.y;
        }
        0.5 * s
    }

    #[test]
    fn q19a_boolean_2d_operations_and_fallback() {
        let params = |op: &str| {
            vec![
                ("curve_a", rect_pin(0.0, 0.0, 4.0, 4.0)),
                ("curve_b", rect_pin(2.0, 2.0, 6.0, 6.0)),
                ("operation", PinValue::String(op.to_string())),
            ]
        };
        let union = eval_curves("curve.boolean_2d", params("union"));
        assert_eq!(union.len(), 1);
        assert!((signed_area_of(&union[0]).abs() - 28.0).abs() < 1e-6);
        let inter = eval_curves("curve.boolean_2d", params("intersection"));
        assert!((signed_area_of(&inter[0]).abs() - 4.0).abs() < 1e-6);
        let diff = eval_curves("curve.boolean_2d", params("difference"));
        assert!((signed_area_of(&diff[0]).abs() - 12.0).abs() < 1e-6);
        let xor = eval_curves("curve.boolean_2d", params("xor"));
        let xor_area: f64 = xor.iter().map(|c| signed_area_of(c).abs()).sum();
        assert!((xor_area - 24.0).abs() < 1e-6);
        // Default-wired fallback: overlapping 4x4 squares, union = 28.
        let fallback = eval_curves("curve.boolean_2d", vec![]);
        let fb_area: f64 = fallback.iter().map(|c| signed_area_of(c).abs()).sum();
        assert!((fb_area - 28.0).abs() < 1e-6, "fallback area {fb_area}");
    }

    #[test]
    fn q19a_offset_2d_miter_grows_square_and_fallback() {
        let curve = eval_curve(
            "curve.offset_2d_miter",
            vec![
                ("curve", rect_pin(0.0, 0.0, 4.0, 4.0)),
                ("distance", PinValue::Float(0.5)),
                ("miter_limit", PinValue::Float(4.0)),
            ],
        );
        assert!(curve.closed);
        let xs: Vec<f64> = curve.points.iter().map(|p| p.x).collect();
        assert!((xs.iter().copied().fold(f64::INFINITY, f64::min) + 0.5).abs() < 1e-9);
        assert!((signed_area_of(&curve).abs() - 25.0).abs() < 1e-6);
        // Fallback 4x4 square at the default 0.5 offset.
        let fb = eval_curve("curve.offset_2d_miter", vec![]);
        assert!((signed_area_of(&fb).abs() - 25.0).abs() < 1e-6);
    }

    #[test]
    fn q19a_section_props_values_and_fallback() {
        let area = float_pin(
            "math.section_props_2d",
            vec![("curve", rect_pin(0.0, 0.0, 2.0, 4.0))],
            "area",
        );
        assert!((area - 8.0).abs() < 1e-9);
        let ixx = float_pin(
            "math.section_props_2d",
            vec![("curve", rect_pin(0.0, 0.0, 2.0, 4.0))],
            "ixx",
        );
        assert!((ixx - 32.0 / 3.0).abs() < 1e-6, "ixx {ixx}");
        let centroid = match eval_pin(
            "math.section_props_2d",
            vec![("curve", rect_pin(0.0, 0.0, 2.0, 4.0))],
            "centroid",
        ) {
            PinValue::Vec3(v) => v,
            other => panic!("centroid gave {other:?}"),
        };
        assert!((centroid.x - 1.0).abs() < 1e-9 && (centroid.y - 2.0).abs() < 1e-9);
        // Fallback 2x4 rectangle gives the same area.
        let fb_area = float_pin("math.section_props_2d", vec![], "area");
        assert!((fb_area - 8.0).abs() < 1e-9);
    }

    #[test]
    fn q19a_shadow_footprint_and_fallback() {
        let area = float_pin(
            "curve.shadow_footprint",
            vec![
                ("geometry", box_mesh(Vec3::new(0.0, 0.0, 1.0))),
                ("sun_dir", PinValue::Vec3(Vec3::unit_z())),
                ("ground_z", PinValue::Float(0.0)),
            ],
            "area",
        );
        // 2x2 top face shadow straight down has area 4.
        assert!((area - 4.0).abs() < 1e-6, "shadow area {area}");
        let curves = eval_curves(
            "curve.shadow_footprint",
            vec![
                ("geometry", box_mesh(Vec3::new(0.0, 0.0, 1.0))),
                ("sun_dir", PinValue::Vec3(Vec3::unit_z())),
            ],
        );
        assert!(curves[0].points.iter().all(|p| p.z.abs() < 1e-9));
        // Default-wired fallback box still casts a footprint.
        let fb = eval_curves("curve.shadow_footprint", vec![]);
        assert!((signed_area_of(&fb[0]).abs() - 4.0).abs() < 1e-6);
    }

    #[test]
    fn q19a_code_stair_run_outputs() {
        let mesh = eval_mesh("solid.code_stair_run", vec![]);
        let bbox = mesh.bounding_box();
        assert!((bbox.max.x - 4.98).abs() < 1e-4, "max x {}", bbox.max.x);
        assert!((bbox.max.z - 2.04).abs() < 1e-4, "max z {}", bbox.max.z);
        let blondel = float_pin("solid.code_stair_run", vec![], "blondel");
        assert!((blondel - 0.63).abs() < 1e-9, "blondel {blondel}");
        let compliant = match eval_pin("solid.code_stair_run", vec![], "compliant") {
            PinValue::Bool(b) => b,
            other => panic!("compliant gave {other:?}"),
        };
        assert!(compliant);
        // Steep, short-tread input is non-compliant.
        let steep = match eval_pin(
            "solid.code_stair_run",
            vec![
                ("width", PinValue::Float(1.0)),
                ("rise", PinValue::Float(0.25)),
                ("tread", PinValue::Float(0.2)),
                ("steps", PinValue::Int(5)),
                ("landing_depth", PinValue::Float(0.0)),
            ],
            "compliant",
        ) {
            PinValue::Bool(b) => b,
            other => panic!("compliant gave {other:?}"),
        };
        assert!(!steep);
    }

    // ---- Q-20A solar + Grasshopper list operators -------------------------

    fn q20_points(count: i64) -> PinValue {
        PinValue::Vec3List(
            (0..count).map(|i| Vec3::new(i as f64, 0.0, 0.0)).collect(),
        )
    }

    fn q20_values(count: i64) -> PinValue {
        PinValue::FloatList((0..count).map(|i| i as f64).collect())
    }

    fn q20_vec3_list(kind: &str, params: Vec<(&str, PinValue)>, pin: &str) -> Vec<Vec3> {
        match eval_pin(kind, params, pin) {
            PinValue::Vec3List(values) => values,
            other => panic!("{kind} {pin} gave {other:?}"),
        }
    }

    fn q20_xs(points: &[Vec3]) -> Vec<f64> {
        points.iter().map(|p| p.x).collect()
    }

    #[test]
    fn q20a_cull_pattern_pairs_values_and_counts() {
        let params = vec![
            ("points", q20_points(5)),
            ("values", q20_values(5)),
            ("pattern", PinValue::String("1,0".to_string())),
        ];
        let points = q20_vec3_list("list.cull_pattern", params.clone(), "points");
        assert_eq!(q20_xs(&points), vec![0.0, 2.0, 4.0]);
        let values = match eval_pin("list.cull_pattern", params.clone(), "values") {
            PinValue::FloatList(values) => values,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(values, vec![0.0, 2.0, 4.0]);
        let count = match eval_pin("list.cull_pattern", params, "count") {
            PinValue::Int(count) => count,
            other => panic!("count gave {other:?}"),
        };
        assert_eq!(count, 3);
        // Word pattern and default-wired empty input.
        let words = q20_vec3_list(
            "list.cull_pattern",
            vec![
                ("points", q20_points(3)),
                ("pattern", PinValue::String("true,false,true".to_string())),
            ],
            "points",
        );
        assert_eq!(q20_xs(&words), vec![0.0, 2.0]);
        assert!(q20_vec3_list("list.cull_pattern", vec![], "points").is_empty());
    }

    #[test]
    fn q20a_dispatch_splits_points() {
        let params = vec![
            ("points", q20_points(4)),
            ("pattern", PinValue::String("1,0".to_string())),
        ];
        let a = q20_vec3_list("list.dispatch", params.clone(), "list_a");
        let b = q20_vec3_list("list.dispatch", params, "list_b");
        assert_eq!(q20_xs(&a), vec![0.0, 2.0]);
        assert_eq!(q20_xs(&b), vec![1.0, 3.0]);
    }

    #[test]
    fn q20a_shift_wrap_and_no_wrap() {
        let wrapped = q20_vec3_list(
            "list.shift",
            vec![
                ("points", q20_points(4)),
                ("offset", PinValue::Int(1)),
                ("wrap", PinValue::Bool(true)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&wrapped), vec![1.0, 2.0, 3.0, 0.0]);
        let dropped = q20_vec3_list(
            "list.shift",
            vec![
                ("points", q20_points(4)),
                ("offset", PinValue::Int(-1)),
                ("wrap", PinValue::Bool(false)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&dropped), vec![0.0, 1.0, 2.0]);
        // Catalog defaults: offset 1, wrap true.
        let defaulted = q20_vec3_list(
            "list.shift",
            vec![("points", q20_points(3))],
            "points",
        );
        assert_eq!(q20_xs(&defaulted), vec![1.0, 2.0, 0.0]);
    }

    #[test]
    fn q20a_weave_alternates_lists() {
        let params = vec![
            (
                "list_a",
                PinValue::Vec3List(vec![
                    Vec3::new(1.0, 0.0, 0.0),
                    Vec3::new(3.0, 0.0, 0.0),
                ]),
            ),
            (
                "list_b",
                PinValue::Vec3List(vec![
                    Vec3::new(2.0, 0.0, 0.0),
                    Vec3::new(4.0, 0.0, 0.0),
                ]),
            ),
            ("pattern", PinValue::String("0,1".to_string())),
        ];
        let woven = q20_vec3_list("list.weave", params, "points");
        assert_eq!(q20_xs(&woven), vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(parse_usize_pattern(""), vec![0, 1]);
        assert_eq!(parse_usize_pattern("0;1 0"), vec![0, 1, 0]);
    }

    #[test]
    fn q20a_jitter_is_deterministic_and_paired() {
        let params = vec![
            ("points", q20_points(10)),
            ("values", q20_values(10)),
            ("strength", PinValue::Float(0.5)),
            ("seed", PinValue::Int(42)),
        ];
        let points = q20_vec3_list("list.jitter", params.clone(), "points");
        let values = match eval_pin("list.jitter", params.clone(), "values") {
            PinValue::FloatList(values) => values,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(points.len(), 10);
        // Each value still equals its point's x coordinate (paired move).
        for (point, value) in points.iter().zip(&values) {
            assert_eq!(point.x, *value);
        }
        let mut sorted: Vec<f64> = points.iter().map(|p| p.x).collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(sorted, (0..10).map(|i| i as f64).collect::<Vec<_>>());
        // Same seed, same order; strength 0 is the identity.
        let again = q20_vec3_list("list.jitter", params, "points");
        assert_eq!(q20_xs(&points), q20_xs(&again));
        let identity = q20_vec3_list(
            "list.jitter",
            vec![
                ("points", q20_points(5)),
                ("strength", PinValue::Float(0.0)),
                ("seed", PinValue::Int(7)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&identity), vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn q20a_sub_list_slices_reverses_and_counts() {
        let params = vec![
            ("points", q20_points(6)),
            ("start", PinValue::Int(1)),
            ("end", PinValue::Int(4)),
            ("reverse", PinValue::Bool(false)),
        ];
        let sub = q20_vec3_list("list.sub_list", params.clone(), "points");
        assert_eq!(q20_xs(&sub), vec![1.0, 2.0, 3.0]);
        let count = match eval_pin("list.sub_list", params, "count") {
            PinValue::Int(count) => count,
            other => panic!("count gave {other:?}"),
        };
        assert_eq!(count, 3);

        let reversed = q20_vec3_list(
            "list.sub_list",
            vec![
                ("points", q20_points(5)),
                ("start", PinValue::Int(0)),
                ("end", PinValue::Int(5)),
                ("reverse", PinValue::Bool(true)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&reversed), vec![4.0, 3.0, 2.0, 1.0, 0.0]);
        // Negative start clamps to 0.
        let clamped = q20_vec3_list(
            "list.sub_list",
            vec![
                ("points", q20_points(4)),
                ("start", PinValue::Int(-3)),
                ("end", PinValue::Int(2)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&clamped), vec![0.0, 1.0]);
    }

    #[test]
    fn q20a_sun_position_defaults_are_beijing_summer_noon() {
        let azimuth = float_pin("math.sun_position", vec![], "azimuth");
        assert!((azimuth - 180.0).abs() < 1e-6, "azimuth {azimuth}");
        let altitude = float_pin("math.sun_position", vec![], "altitude");
        assert!(altitude > 70.0 && altitude < 75.0, "altitude {altitude}");
        let daylight = float_pin("math.sun_position", vec![], "daylight_hours");
        assert!(daylight > 14.0 && daylight < 15.5, "daylight {daylight}");
        let sun_dir = match eval_pin("math.sun_position", vec![], "sun_dir") {
            PinValue::Vec3(v) => v,
            other => panic!("sun_dir gave {other:?}"),
        };
        assert!((sun_dir.length() - 1.0).abs() < 1e-9);
        assert!(sun_dir.y < 0.0 && sun_dir.z > 0.9, "sun_dir {sun_dir:?}");
    }

    #[test]
    fn q20a_sun_position_equator_equinox_and_north_angle() {
        let params = vec![
            ("latitude", PinValue::Float(0.0)),
            ("month", PinValue::Int(3)),
            ("day", PinValue::Int(22)),
            ("hour", PinValue::Float(12.0)),
            ("north_angle", PinValue::Float(0.0)),
        ];
        let altitude = float_pin("math.sun_position", params.clone(), "altitude");
        assert!((altitude - 90.0).abs() < 1e-6, "altitude {altitude}");
        let daylight = float_pin("math.sun_position", params.clone(), "daylight_hours");
        assert!((daylight - 12.0).abs() < 1e-9, "daylight {daylight}");

        // Rotating north by 90 degrees rotates sun_dir but not azimuth.
        let rotated_params = vec![
            ("latitude", PinValue::Float(39.9)),
            ("month", PinValue::Int(6)),
            ("day", PinValue::Int(21)),
            ("hour", PinValue::Float(12.0)),
            ("north_angle", PinValue::Float(90.0)),
        ];
        let sun_dir = match eval_pin("math.sun_position", rotated_params, "sun_dir") {
            PinValue::Vec3(v) => v,
            other => panic!("sun_dir gave {other:?}"),
        };
        assert!(sun_dir.x < -0.25, "rotated sun_dir {sun_dir:?}");
    }

    #[test]
    fn q21a_minimal_surface_kinds() {
        let gyroid = eval_mesh("solid.minimal_surface", vec![]);
        assert_eq!(gyroid.name, "TPMS Gyroid");
        let p = eval_mesh(
            "solid.minimal_surface",
            vec![("kind", PinValue::String("schwarz_p".to_string()))],
        );
        assert_eq!(p.name, "TPMS SchwarzP");
        let d = eval_mesh(
            "solid.minimal_surface",
            vec![("kind", PinValue::String("schwarz_d".to_string()))],
        );
        assert_eq!(d.name, "TPMS SchwarzD");
    }

    #[test]
    fn q21a_tensile_space_frame_louvre_meshes() {
        fn z_span(mesh: &TriMesh) -> (f32, f32) {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for p in &mesh.positions {
                lo = lo.min(p[2]);
                hi = hi.max(p[2]);
            }
            (lo, hi)
        }

        let membrane = eval_mesh(
            "solid.tensile_membrane",
            vec![
                ("high_z", PinValue::Float(5.0)),
                ("low_z", PinValue::Float(1.0)),
            ],
        );
        let (lo, hi) = z_span(&membrane);
        assert!((hi - 5.0).abs() < 0.02, "pinned high corner {hi}");
        assert!(lo > 0.5 && lo < 3.0, "sagged low edge {lo}");

        let frame = eval_mesh("solid.space_frame", vec![]);
        let (_, top) = z_span(&frame);
        assert!(top > 1.85 && top < 2.0, "space frame top {top}");

        let louvre = eval_mesh("solid.louvre_facade", vec![]);
        // 14 blades x 12 triangles each.
        assert_eq!(louvre.triangle_count(), 168);
    }

    #[test]
    fn q21a_streamlines_and_medial_axis_curves() {
        let curves = eval_curves(
            "curve.streamlines_2d",
            vec![
                (
                    "attractors",
                    PinValue::Vec3List(vec![Vec3::zero()]),
                ),
                (
                    "seeds",
                    PinValue::Vec3List(vec![Vec3::new(2.0, 0.0, 0.0)]),
                ),
                ("steps", PinValue::Int(24)),
            ],
        );
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].points.len(), 25);
        // Vortex curls the streamline off the x-axis.
        assert!(curves[0].points[24].y.abs() > 0.05);

        let spines = eval_curves("curve.medial_axis_2d", vec![]);
        let pts = spines.iter().map(|c| c.points.len()).sum::<usize>();
        assert!(pts >= 6, "medial spine points {pts}");
        // Fallback rectangle is 8x4 centred on y=2.
        let mean_y = spines
            .iter()
            .flat_map(|c| c.points.iter())
            .map(|p| (p.y - 2.0).abs())
            .sum::<f64>()
            / pts as f64;
        assert!(mean_y < 0.8, "spine drift {mean_y}");
    }

    #[test]
    fn q21a_viewshed_isovist_pins() {
        let curve = eval_curve("math.viewshed_isovist", vec![]);
        assert!(curve.closed);
        let area = float_pin("math.viewshed_isovist", vec![], "area");
        assert!(area > 600.0 && area < 800.0, "open disc area {area}");
        let compactness = float_pin("math.viewshed_isovist", vec![], "compactness");
        assert!(compactness > 0.9 && compactness <= 1.0, "{compactness}");

        // A wall east of the observer cuts the visible polygon.
        let wall = poly(
            vec![Vec3::new(3.0, -5.0, 0.0), Vec3::new(3.0, 5.0, 0.0)],
            false,
        );
        let blocked = float_pin(
            "math.viewshed_isovist",
            vec![
                ("obstacles", PinValue::CurveList(vec![wall])),
                ("rays", PinValue::Int(72)),
            ],
            "area",
        );
        assert!(blocked < area * 0.9, "blocked {blocked} vs open {area}");
    }

    #[test]
    fn q21a_daylight_factor_pins() {
        // Default context is a canopy slab overhead: sky fully blocked.
        let average = float_pin("math.daylight_factor", vec![], "average");
        assert!(average < 0.05, "canopy average {average}");
        let values = match eval_pin("math.daylight_factor", vec![], "values") {
            PinValue::FloatList(v) => v,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(values.len(), 3);
        assert!(values.iter().all(|v| *v >= 0.0 && *v <= 1.0));

        // Context below the points never blocks the upper hemisphere.
        let below = make_box(12.0, 12.0, 0.5, Vec3::new(0.0, 0.0, -5.0));
        let open_average = float_pin(
            "math.daylight_factor",
            vec![("context", PinValue::Geometry(below))],
            "average",
        );
        assert!((open_average - 1.0).abs() < 1e-9, "open {open_average}");
    }

    #[test]
    fn q24a_una_reach_gravity_defaults_and_custom_grid() {
        let reach = match eval_pin("math.una_reach_gravity", vec![], "reach") {
            PinValue::FloatList(v) => v,
            other => panic!("reach gave {other:?}"),
        };
        let gravity = match eval_pin("math.una_reach_gravity", vec![], "gravity") {
            PinValue::FloatList(v) => v,
            other => panic!("gravity gave {other:?}"),
        };
        assert_eq!(reach.len(), 16);
        assert_eq!(gravity.len(), 16);
        assert!(reach.iter().all(|v| v.is_finite() && *v > 0.0 && *v <= 16.0));
        assert!(gravity.iter().all(|v| v.is_finite() && *v >= 0.0));
        let mean = float_pin("math.una_reach_gravity", vec![], "mean_gravity");
        let expect = gravity.iter().sum::<f64>() / gravity.len() as f64;
        assert!((mean - expect).abs() < 1e-9, "{mean} vs {expect}");
        let max_reach = float_pin("math.una_reach_gravity", vec![], "max_reach");
        assert!(max_reach > 0.0 && max_reach <= 16.0, "{max_reach}");

        let small = match eval_pin(
            "math.una_reach_gravity",
            vec![
                ("nx", PinValue::Int(2)),
                ("ny", PinValue::Int(2)),
                ("diagonals", PinValue::Bool(false)),
            ],
            "gravity",
        ) {
            PinValue::FloatList(v) => v,
            other => panic!("small gravity gave {other:?}"),
        };
        assert_eq!(small.len(), 4);
    }

    #[test]
    fn q24a_una_betweenness_values_peak_and_street_curves() {
        let values = match eval_pin("math.una_betweenness", vec![], "values") {
            PinValue::FloatList(v) => v,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(values.len(), 16);
        assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        let peak = float_pin("math.una_betweenness", vec![], "peak");
        assert!(peak > 0.0 && peak <= 1.0, "peak {peak}");
        assert!((peak - values.iter().copied().fold(0.0, f64::max)).abs() < 1e-12);
        let curves = match eval_pin("math.una_betweenness", vec![], "curves") {
            PinValue::CurveList(c) => c,
            other => panic!("curves gave {other:?}"),
        };
        // 4x4 grid with diagonals: 12 horizontal + 12 vertical + 18 diagonal.
        assert_eq!(curves.len(), 42);
        assert!(curves.iter().all(|c| c.points.len() == 2));
    }

    #[test]
    fn q24a_una_closeness_straightness_ranges_and_mean() {
        let closeness = match eval_pin("math.una_closeness_straightness", vec![], "closeness") {
            PinValue::FloatList(v) => v,
            other => panic!("closeness gave {other:?}"),
        };
        let straightness =
            match eval_pin("math.una_closeness_straightness", vec![], "straightness") {
                PinValue::FloatList(v) => v,
                other => panic!("straightness gave {other:?}"),
            };
        assert_eq!(closeness.len(), 16);
        assert_eq!(straightness.len(), 16);
        assert!(straightness.iter().all(|v| *v >= 0.0 && *v <= 1.0));
        assert!(closeness.iter().all(|v| v.is_finite() && *v > 0.0));
        let mean = float_pin(
            "math.una_closeness_straightness",
            vec![],
            "mean_straightness",
        );
        let expect = straightness.iter().sum::<f64>() / straightness.len() as f64;
        assert!((mean - expect).abs() < 1e-9, "{mean} vs {expect}");
        assert!(mean > 0.0 && mean <= 1.0);
    }

    #[test]
    fn q24a_una_huff_patronage_anchors_and_totals() {
        let patronage = match eval_pin("math.una_huff_patronage", vec![], "patronage") {
            PinValue::FloatList(v) => v,
            other => panic!("patronage gave {other:?}"),
        };
        let positions =
            match eval_pin("math.una_huff_patronage", vec![], "anchor_positions") {
                PinValue::Vec3List(v) => v,
                other => panic!("anchor_positions gave {other:?}"),
            };
        assert_eq!(patronage.len(), 3);
        assert_eq!(positions.len(), 3);
        assert!(patronage.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(positions
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()));
        let total = float_pin("math.una_huff_patronage", vec![], "total_visits");
        assert!(total > 0.0 && total.is_finite());
        assert!((total - patronage.iter().sum::<f64>()).abs() < 1e-9);
    }

    #[test]
    fn q24a_commercial_cluster_mesh_plazas_streets_far() {
        let geometry = eval_mesh("solid.commercial_cluster", vec![]);
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.commercial_cluster", vec![], "plazas") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("plazas gave {other:?}"),
        }
        let streets = match eval_pin("solid.commercial_cluster", vec![], "streets") {
            PinValue::CurveList(c) => c,
            other => panic!("streets gave {other:?}"),
        };
        assert!(!streets.is_empty());
        let far = float_pin("solid.commercial_cluster", vec![], "achieved_far");
        assert!(far > 0.0 && far.is_finite(), "far {far}");
        let mean_gravity =
            float_pin("solid.commercial_cluster", vec![], "mean_gravity");
        assert!(mean_gravity > 0.0 && mean_gravity.is_finite());
        let peak = float_pin("solid.commercial_cluster", vec![], "peak_betweenness");
        assert!(peak >= 0.0 && peak <= 1.0, "peak {peak}");
    }

    #[test]
    fn q24a_vga_analysis_lists_and_obstacle() {
        let integration = match eval_pin("math.vga_analysis", vec![], "integration") {
            PinValue::FloatList(v) => v,
            other => panic!("integration gave {other:?}"),
        };
        let connectivity =
            match eval_pin("math.vga_analysis", vec![], "connectivity") {
                PinValue::FloatList(v) => v,
                other => panic!("connectivity gave {other:?}"),
            };
        let mean_depth = match eval_pin("math.vga_analysis", vec![], "mean_depth") {
            PinValue::FloatList(v) => v,
            other => panic!("mean_depth gave {other:?}"),
        };
        assert_eq!(integration.len(), 80);
        assert_eq!(connectivity.len(), 80);
        assert_eq!(mean_depth.len(), 80);
        assert!(integration.iter().all(|v| v.is_finite() && *v >= 0.0));
        let mean = float_pin("math.vga_analysis", vec![], "mean_integration");
        let expect = integration.iter().sum::<f64>() / integration.len() as f64;
        assert!((mean - expect).abs() < 1e-9, "{mean} vs {expect}");
        let r2 = float_pin("math.vga_analysis", vec![], "intelligibility_r2");
        assert!(r2.is_finite() && r2 >= 0.0 && r2 <= 1.0, "r2 {r2}");

        let wall = line(Vec3::new(20.0, 0.0, 0.0), Vec3::new(20.0, 30.0, 0.0));
        let blocked = match eval_pin(
            "math.vga_analysis",
            vec![("obstacles", PinValue::CurveList(vec![wall]))],
            "connectivity",
        ) {
            PinValue::FloatList(v) => v,
            other => panic!("blocked connectivity gave {other:?}"),
        };
        assert_eq!(blocked.len(), 80);
        let open_mean = connectivity.iter().sum::<f64>() / connectivity.len() as f64;
        let blocked_mean = blocked.iter().sum::<f64>() / blocked.len() as f64;
        assert!(blocked_mean < open_mean, "{blocked_mean} vs {open_mean}");
    }

    #[test]
    fn q24a_axial_analysis_choice_chain_and_fallback() {
        let lines = vec![
            line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)),
            line(Vec3::new(5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 0.0)),
            line(Vec3::new(0.0, 5.0, 0.0), Vec3::new(10.0, 5.0, 0.0)),
        ];
        let params = vec![("axial_lines", PinValue::CurveList(lines))];
        let integration = match eval_pin("math.axial_analysis", params.clone(), "integration") {
            PinValue::FloatList(v) => v,
            other => panic!("integration gave {other:?}"),
        };
        let connectivity =
            match eval_pin("math.axial_analysis", params.clone(), "connectivity") {
                PinValue::FloatList(v) => v,
                other => panic!("connectivity gave {other:?}"),
            };
        let choice = match eval_pin("math.axial_analysis", params, "choice") {
            PinValue::FloatList(v) => v,
            other => panic!("choice gave {other:?}"),
        };
        assert_eq!(integration.len(), 3);
        assert_eq!(connectivity.len(), 3);
        assert_eq!(choice.len(), 3);
        assert!(integration.iter().all(|v| v.is_finite()));
        // Middle line carries the only shortest path between lines 0 and 2.
        assert!(choice[1] > 0.0, "choice {choice:?}");
        assert!((choice.iter().copied().fold(0.0, f64::max) - 1.0).abs() < 1e-9);
        let r2 = float_pin("math.axial_analysis", vec![], "intelligibility_r2");
        assert!(r2.is_finite());
    }

    #[test]
    fn q24a_syntax_agents_counts_points_and_seed_determinism() {
        let curves = eval_curves("curve.syntax_agents", vec![]);
        assert_eq!(curves.len(), 8);
        assert!(curves.iter().all(|c| c.points.len() == 21));
        let again = eval_curves("curve.syntax_agents", vec![]);
        assert_eq!(curves[0].points, again[0].points);

        let small = eval_curves(
            "curve.syntax_agents",
            vec![
                ("agent_count", PinValue::Int(2)),
                ("steps", PinValue::Int(5)),
                ("seed", PinValue::Int(7)),
            ],
        );
        assert_eq!(small.len(), 2);
        assert!(small.iter().all(|c| c.points.len() == 6));
    }

    #[test]
    fn q24a_commercial_floorplan_mesh_curves_and_counts() {
        let geometry = eval_mesh("solid.commercial_floorplan", vec![]);
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.commercial_floorplan", vec![], "floor") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("floor gave {other:?}"),
        }
        for pin in ["walls", "corridors"] {
            match eval_pin("solid.commercial_floorplan", vec![], pin) {
                PinValue::CurveList(c) => assert!(!c.is_empty(), "{pin} empty"),
                other => panic!("{pin} gave {other:?}"),
            }
        }
        let shop_count = match eval_pin("solid.commercial_floorplan", vec![], "shop_count") {
            PinValue::Int(v) => v,
            other => panic!("shop_count gave {other:?}"),
        };
        assert!(shop_count >= 4 && shop_count <= 128, "shops {shop_count}");
        let mean = float_pin("solid.commercial_floorplan", vec![], "mean_integration");
        assert!(mean.is_finite() && mean >= 0.0);
        let r2 = float_pin("solid.commercial_floorplan", vec![], "intelligibility_r2");
        assert!(r2.is_finite());
    }

    #[test]
    fn q24a_heatmap_grid_defaults_values_and_elevation() {
        let mesh = eval_mesh("solid.heatmap_grid", vec![]);
        assert_eq!(mesh.positions.len(), 80);
        // 9 x 7 quads = 63 quads = 126 triangles.
        assert_eq!(mesh.triangle_count(), 126);
        let min_val = float_pin("solid.heatmap_grid", vec![], "min_val");
        let max_val = float_pin("solid.heatmap_grid", vec![], "max_val");
        assert!(max_val > min_val, "{min_val}..{max_val}");

        let params = vec![
            ("cols", PinValue::Int(3)),
            ("rows", PinValue::Int(3)),
            (
                "values",
                PinValue::FloatList(vec![0.0, 5.0, 10.0, 2.0, 4.0, 6.0, 8.0, 1.0, 3.0]),
            ),
            ("elevation", PinValue::Float(0.5)),
            ("height_scale", PinValue::Float(2.0)),
        ];
        let mesh = eval_mesh("solid.heatmap_grid", params.clone());
        assert_eq!(mesh.positions.len(), 9);
        assert_eq!(mesh.triangle_count(), 8);
        assert_eq!(float_pin("solid.heatmap_grid", params.clone(), "min_val"), 0.0);
        assert_eq!(float_pin("solid.heatmap_grid", params.clone(), "max_val"), 10.0);
        let max_z = mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((max_z - 2.5).abs() < 1e-5, "max z {max_z}");
        let min_z = mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::INFINITY, f32::min);
        assert!((min_z - 0.5).abs() < 1e-5, "min z {min_z}");
    }

    // ---- Q-26A microclimate nodes ---------------------------------------

    #[test]
    fn q26a_tregenza_sky_dome_evaluates() {
        let params = vec![
            ("latitude", PinValue::Float(39.9)),
            ("albedo", PinValue::Float(0.2)),
            ("cloud_cover", PinValue::Float(0.25)),
        ];
        match eval_pin("math.tregenza_sky_dome", params.clone(), "patch_radiation") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 145);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("patch_radiation gave {other:?}"),
        }
        let ghi = float_pin("math.tregenza_sky_dome", params.clone(), "annual_ghi");
        assert!(ghi.is_finite() && ghi > 0.0, "annual_ghi {ghi}");
        let direct = float_pin("math.tregenza_sky_dome", params, "direct_fraction");
        assert!(direct.is_finite() && (0.0..=1.0).contains(&direct));
    }

    #[test]
    fn q26a_solar_radiation_grid_evaluates() {
        let obstacle = PinValue::Geometry(make_box(
            20.0,
            16.0,
            18.0,
            Vec3::new(40.0, 30.0, 9.0),
        ));
        let params = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(60.0)),
            ("cols", PinValue::Int(8)),
            ("rows", PinValue::Int(6)),
            ("latitude", PinValue::Float(39.9)),
            ("obstacles", PinValue::GeometryList(vec![match obstacle {
                PinValue::Geometry(m) => m,
                other => panic!("obstacle gave {other:?}"),
            }])),
        ];
        match eval_pin("math.solar_radiation_grid", params.clone(), "radiation_kwh") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 48);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("radiation_kwh gave {other:?}"),
        }
        assert!(float_pin("math.solar_radiation_grid", params.clone(), "mean_kwh") > 0.0);
        assert!(float_pin("math.solar_radiation_grid", params.clone(), "max_kwh") > 0.0);
        let shaded = float_pin("math.solar_radiation_grid", params.clone(), "shaded_ratio");
        assert!((0.0..=1.0).contains(&shaded));
        match eval_pin("math.solar_radiation_grid", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn wind_canyon_covered_grid_exposes_no_valid_pedestrian_statistic() {
        let kind = "math.wind_canyon";
        let parameters = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(80.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(16)),
            ("obstacles", PinValue::GeometryList(vec![
                make_box(80.0, 80.0, 20.0, Vec3::new(40.0, 40.0, 10.0)),
            ])),
        ];
        assert!(matches!(eval_pin(kind, parameters.clone(), "has_exterior"), PinValue::Bool(false)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "eligible_cells"), PinValue::Int(0)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "excluded_cells"), PinValue::Int(256)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "qualifying_cells"), PinValue::Int(0)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "exterior_mask"),
            PinValue::FloatList(mask) if mask == vec![0.0; 256]));
        assert_eq!(float_pin(kind, parameters, "comfort_ratio"), 0.0);
    }

    #[test]
    fn q26a_wind_canyon_and_utci_comfort_evaluate() {
        let params = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(60.0)),
            ("cols", PinValue::Int(8)),
            ("rows", PinValue::Int(6)),
            ("wind_speed", PinValue::Float(4.5)),
            ("wind_dir_deg", PinValue::Float(315.0)),
        ];
        match eval_pin("math.wind_canyon", params.clone(), "wind_speeds") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 48);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("wind_speeds gave {other:?}"),
        }
        assert!(float_pin("math.wind_canyon", params.clone(), "mean_speed").is_finite());
        assert!(float_pin("math.wind_canyon", params.clone(), "venturi_peak").is_finite());
        let comfort = float_pin("math.wind_canyon", params, "comfort_ratio");
        assert!((0.0..=1.0).contains(&comfort));

        let utci_params = vec![
            ("air_temp_c", PinValue::Float(28.0)),
            ("rel_humidity", PinValue::Float(55.0)),
            ("wind_speeds", PinValue::FloatList(vec![1.0, 2.0, 4.0, 6.0])),
            (
                "radiation_kwh",
                PinValue::FloatList(vec![1200.0, 900.0, 1400.0, 600.0]),
            ),
        ];
        match eval_pin("math.utci_comfort", utci_params.clone(), "utci_values") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 4);
                assert!(values.iter().all(|v| v.is_finite()));
            }
            other => panic!("utci_values gave {other:?}"),
        }
        assert!(float_pin("math.utci_comfort", utci_params.clone(), "mean_utci").is_finite());
        let ratio = float_pin("math.utci_comfort", utci_params, "comfortable_ratio");
        assert!((0.0..=1.0).contains(&ratio));
    }

    #[test]
    fn q26a_solar_courtyard_evaluates() {
        let params = vec![
            ("site_w", PinValue::Float(100.0)),
            ("site_d", PinValue::Float(80.0)),
            ("target_far", PinValue::Float(2.6)),
            ("latitude", PinValue::Float(39.9)),
            ("south_step_ratio", PinValue::Float(0.45)),
        ];
        let geometry = eval_mesh("solid.solar_courtyard", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.solar_courtyard", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        let far = float_pin("solid.solar_courtyard", params.clone(), "achieved_far");
        assert!(far.is_finite() && far > 0.0, "achieved_far {far}");
        let sun_hours =
            float_pin("solid.solar_courtyard", params.clone(), "courtyard_sun_hours");
        assert!(sun_hours.is_finite() && sun_hours >= 0.0);
        let pv = float_pin("solid.solar_courtyard", params, "pv_yield_mwh");
        assert!(pv.is_finite() && pv >= 0.0);
    }

    #[test]
    fn q26a_wind_streamlines_evaluate() {
        let params = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(60.0)),
            ("wind_dir_deg", PinValue::Float(315.0)),
            ("wind_speed", PinValue::Float(4.5)),
            ("ribbon_count", PinValue::Int(5)),
        ];
        let mesh = eval_mesh("solid.wind_streamlines", params.clone());
        assert!(mesh.triangle_count() > 0);
        let curves = eval_curves("solid.wind_streamlines", params);
        assert!(curves.len() >= 3);
        assert!(curves
            .iter()
            .all(|c| c.points.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())));
    }

    // ---- Q-27A building code nodes ------------------------------------

    #[test]
    fn q27a_egress_dijkstra_evaluates() {
        let params = vec![
            ("width", PinValue::Float(48.0)),
            ("depth", PinValue::Float(36.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(12)),
            ("sprinklered", PinValue::Bool(true)),
        ];
        match eval_pin("math.egress_dijkstra", params.clone(), "distances_m") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 192);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("distances_m gave {other:?}"),
        }
        let max_travel = float_pin("math.egress_dijkstra", params.clone(), "max_travel_m");
        assert!(max_travel.is_finite() && max_travel > 0.0, "max_travel {max_travel}");
        match eval_pin("math.egress_dijkstra", params.clone(), "ibc_compliant") {
            PinValue::Bool(compliant) => assert!(compliant),
            other => panic!("ibc_compliant gave {other:?}"),
        }
        match eval_pin("math.egress_dijkstra", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q27a_daylight_depth_check_evaluates() {
        let params = vec![
            ("width", PinValue::Float(48.0)),
            ("depth", PinValue::Float(36.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(12)),
            ("floor_height", PinValue::Float(4.0)),
        ];
        match eval_pin("math.daylight_depth_check", params.clone(), "depths_m") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 192);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("depths_m gave {other:?}"),
        }
        assert!(float_pin("math.daylight_depth_check", params.clone(), "mean_depth_m") > 0.0);
        let ratio = float_pin("math.daylight_depth_check", params.clone(), "daylit_ratio");
        assert!(ratio > 0.0 && ratio <= 1.0, "daylit_ratio {ratio}");
        match eval_pin("math.daylight_depth_check", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q27a_core_floorplan_evaluates() {
        let params = vec![
            ("width", PinValue::Float(48.0)),
            ("depth", PinValue::Float(36.0)),
            ("floors", PinValue::Int(24)),
            ("floor_height", PinValue::Float(4.0)),
            ("lease_bays", PinValue::Int(8)),
        ];
        let geometry = eval_mesh("solid.core_floorplan", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.core_floorplan", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.core_floorplan", params.clone(), "corridors") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("corridors gave {other:?}"),
        }
        let efficiency = float_pin("solid.core_floorplan", params.clone(), "core_efficiency");
        assert!(efficiency >= 0.72 && efficiency <= 0.88, "efficiency {efficiency}");
        assert!(float_pin("solid.core_floorplan", params.clone(), "max_egress_m") > 0.0);
        let daylit = float_pin("solid.core_floorplan", params, "daylit_ratio");
        assert!(daylit > 0.0 && daylit <= 1.0);
    }

    #[test]
    fn q27a_parking_layout_evaluates() {
        let params = vec![
            ("width", PinValue::Float(72.0)),
            ("depth", PinValue::Float(54.0)),
            ("stall_w", PinValue::Float(2.5)),
            ("stall_d", PinValue::Float(5.2)),
            ("aisle_w", PinValue::Float(6.0)),
        ];
        let geometry = eval_mesh("solid.parking_layout", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.parking_layout", params.clone(), "aisles") {
            PinValue::CurveList(curves) => {
                assert!(curves.len() >= 3);
                assert!(curves
                    .iter()
                    .all(|c| c.points.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())));
            }
            other => panic!("aisles gave {other:?}"),
        }
        match eval_pin("solid.parking_layout", params.clone(), "stall_count") {
            PinValue::Int(count) => assert!(count > 50, "stall_count {count}"),
            other => panic!("stall_count gave {other:?}"),
        }
        let area = float_pin("solid.parking_layout", params, "area_per_stall");
        assert!(area.is_finite() && area > 0.0, "area_per_stall {area}");
    }

    #[test]
    fn q27a_building_code_nodes_in_catalog() {
        let catalog = node_catalog();
        for kind in [
            "math.egress_dijkstra",
            "math.daylight_depth_check",
            "solid.core_floorplan",
            "solid.parking_layout",
        ] {
            assert!(
                catalog.iter().any(|s| s.kind == kind),
                "missing catalog node {kind}"
            );
        }
    }

    #[test]
    fn q26a_microclimate_nodes_in_catalog() {
        let catalog = node_catalog();
        for kind in [
            "math.tregenza_sky_dome",
            "math.solar_radiation_grid",
            "math.wind_canyon",
            "math.utci_comfort",
            "solid.solar_courtyard",
            "solid.wind_streamlines",
        ] {
            assert!(
                catalog.iter().any(|s| s.kind == kind),
                "missing catalog node {kind}"
            );
        }
    }

    // ---- Q-28A structural nodes ---------------------------------------

    #[test]
    fn q28a_truss_fea_3d_evaluates() {
        let params = vec![
            ("span", PinValue::Float(24.0)),
            ("width", PinValue::Float(4.0)),
            ("depth", PinValue::Float(2.4)),
            ("bays", PinValue::Int(8)),
            ("load_kn", PinValue::Float(120.0)),
            ("material_code", PinValue::Int(0)),
        ];
        match eval_pin("math.truss_fea_3d", params.clone(), "member_forces_kn") {
            PinValue::FloatList(values) => {
                assert!(!values.is_empty());
                assert!(values.iter().all(|v| v.is_finite()));
            }
            other => panic!("member_forces_kn gave {other:?}"),
        }
        let deflection = float_pin("math.truss_fea_3d", params.clone(), "max_deflection_mm");
        assert!(deflection.is_finite() && deflection > 0.0, "deflection {deflection}");
        let ratio = float_pin("math.truss_fea_3d", params.clone(), "deflection_ratio");
        assert!(ratio.is_finite() && ratio > 0.0, "ratio {ratio}");
        assert!(float_pin("math.truss_fea_3d", params.clone(), "max_utilization") > 0.0);
        assert!(float_pin("math.truss_fea_3d", params.clone(), "total_mass_kg") > 0.0);
        assert!(float_pin("math.truss_fea_3d", params.clone(), "embodied_carbon_kg") > 0.0);
        match eval_pin("math.truss_fea_3d", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q28a_thrust_network_vault_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(24.0)),
            ("span_y", PinValue::Float(24.0)),
            ("nx", PinValue::Int(12)),
            ("ny", PinValue::Int(12)),
            ("load_kn_m2", PinValue::Float(6.0)),
            ("force_density", PinValue::Float(18.0)),
        ];
        match eval_pin("math.thrust_network_vault", params.clone(), "heights_m") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 13 * 13);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("heights_m gave {other:?}"),
        }
        assert!(float_pin("math.thrust_network_vault", params.clone(), "crown_height_m") > 0.0);
        assert!(
            float_pin("math.thrust_network_vault", params.clone(), "horizontal_thrust_kn") > 0.0
        );
        assert!(
            float_pin("math.thrust_network_vault", params.clone(), "max_compression_mpa") > 0.0
        );
        assert!(float_pin("math.thrust_network_vault", params.clone(), "shell_volume_m3") > 0.0);
        match eval_pin("math.thrust_network_vault", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q28a_embodied_carbon_lca_evaluates() {
        let params = vec![
            ("gfa_m2", PinValue::Float(4800.0)),
            ("floors", PinValue::Int(6)),
            ("span_m", PinValue::Float(9.0)),
            ("system_code", PinValue::Int(0)),
        ];
        let intensity = float_pin(
            "math.embodied_carbon_lca",
            params.clone(),
            "carbon_intensity_kg_m2",
        );
        assert!(intensity > 0.0, "intensity {intensity}");
        assert!(
            float_pin("math.embodied_carbon_lca", params.clone(), "total_co2e_tonnes") > 0.0
        );
        let savings = float_pin(
            "math.embodied_carbon_lca",
            params.clone(),
            "timber_vs_rc_savings_pct",
        );
        assert!((0.0..=100.0).contains(&savings), "savings {savings}");
        assert_eq!(
            float_pin("math.embodied_carbon_lca", params.clone(), "riba_2030_compliant"),
            1.0
        );
        match eval_pin("math.embodied_carbon_lca", params, "comparison_kg_m2") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 4);
                assert!(values.windows(2).all(|w| w[0] < w[1]));
            }
            other => panic!("comparison gave {other:?}"),
        }
    }

    #[test]
    fn q28a_funicular_vault_shell_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(28.0)),
            ("span_y", PinValue::Float(24.0)),
            ("nx", PinValue::Int(14)),
            ("ny", PinValue::Int(12)),
            ("load_kn_m2", PinValue::Float(6.5)),
            ("force_density", PinValue::Float(16.0)),
            ("oculus_ratio", PinValue::Float(0.18)),
        ];
        let geometry = eval_mesh("solid.funicular_vault_shell", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.funicular_vault_shell", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.funicular_vault_shell", params.clone(), "ribs") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("ribs gave {other:?}"),
        }
        assert!(
            float_pin("solid.funicular_vault_shell", params.clone(), "crown_height_m") > 0.0
        );
        assert!(
            float_pin("solid.funicular_vault_shell", params.clone(), "horizontal_thrust_kn") > 0.0
        );
        assert!(
            float_pin("solid.funicular_vault_shell", params, "embodied_carbon_kg") > 0.0
        );
    }

    #[test]
    fn q28a_timber_gridshell_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(32.0)),
            ("span_y", PinValue::Float(22.0)),
            ("rise", PinValue::Float(6.5)),
            ("grid_u", PinValue::Int(10)),
            ("grid_v", PinValue::Int(8)),
            ("section_m", PinValue::Float(0.24)),
        ];
        let geometry = eval_mesh("solid.timber_gridshell", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.timber_gridshell", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.timber_gridshell", params.clone(), "lamellas") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("lamellas gave {other:?}"),
        }
        assert!(float_pin("solid.timber_gridshell", params.clone(), "max_deflection_mm") > 0.0);
        assert!(float_pin("solid.timber_gridshell", params.clone(), "timber_volume_m3") > 0.0);
        assert!(float_pin("solid.timber_gridshell", params, "embodied_carbon_kg") > 0.0);
    }

    #[test]
    fn q28a_topo_opt_cantilever_evaluates() {
        let params = vec![
            ("length", PinValue::Float(18.0)),
            ("height", PinValue::Float(6.0)),
            ("thickness", PinValue::Float(1.2)),
            ("nx", PinValue::Int(18)),
            ("ny", PinValue::Int(6)),
            ("volume_fraction", PinValue::Float(0.45)),
        ];
        let geometry = eval_mesh("solid.topo_opt_cantilever", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.topo_opt_cantilever", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        let compliance = float_pin("solid.topo_opt_cantilever", params.clone(), "compliance_ratio");
        assert!(compliance > 0.0 && compliance < 1.0, "compliance {compliance}");
        let achieved = float_pin(
            "solid.topo_opt_cantilever",
            params.clone(),
            "achieved_volume_fraction",
        );
        assert!(achieved > 0.0 && achieved <= 1.0, "achieved {achieved}");
        let reduction = float_pin("solid.topo_opt_cantilever", params, "mass_reduction_pct");
        assert!((0.0..100.0).contains(&reduction), "reduction {reduction}");
    }

    #[test]
    fn q28a_structural_nodes_in_catalog() {
        let catalog = node_catalog();
        for kind in [
            "math.truss_fea_3d",
            "math.thrust_network_vault",
            "math.embodied_carbon_lca",
            "solid.funicular_vault_shell",
            "solid.timber_gridshell",
            "solid.topo_opt_cantilever",
        ] {
            assert!(
                catalog.iter().any(|s| s.kind == kind),
                "missing catalog node {kind}"
            );
        }
    }

    // ---- Q-29A acoustics nodes -----------------------------------------

    #[test]
    fn q29a_sabine_eyring_rt60_evaluates() {
        let params = vec![
            ("volume_m3", PinValue::Float(15000.0)),
            ("surface_area_m2", PinValue::Float(4200.0)),
            ("mean_absorption", PinValue::Float(0.22)),
            ("audience_count", PinValue::Int(1200)),
            ("hall_type_code", PinValue::Int(0)),
        ];
        let sabine = float_pin("math.sabine_eyring_rt60", params.clone(), "rt60_sabine_s");
        let eyring = float_pin("math.sabine_eyring_rt60", params.clone(), "rt60_eyring_s");
        assert!(sabine.is_finite() && sabine > 0.0, "sabine {sabine}");
        assert!(eyring.is_finite() && eyring > 0.0, "eyring {eyring}");
        match eval_pin("math.sabine_eyring_rt60", params.clone(), "band_rt60_s") {
            PinValue::FloatList(bands) => {
                assert_eq!(bands.len(), 6);
                assert!(bands.iter().all(|b| b.is_finite() && *b > 0.0));
            }
            other => panic!("band_rt60_s gave {other:?}"),
        }
        assert!(
            float_pin("math.sabine_eyring_rt60", params.clone(), "optimal_deviation_s") >= 0.0
        );
        let compliant = float_pin("math.sabine_eyring_rt60", params, "iso3382_compliant");
        assert!(compliant == 0.0 || compliant == 1.0, "compliant {compliant}");
    }

    #[test]
    fn q29a_auditorium_raytrace_evaluates() {
        let params = vec![
            ("length", PinValue::Float(42.0)),
            ("width", PinValue::Float(26.0)),
            ("height", PinValue::Float(16.0)),
            ("cols", PinValue::Int(14)),
            ("rows", PinValue::Int(10)),
            ("canopy_tilt_deg", PinValue::Float(12.0)),
        ];
        match eval_pin("math.auditorium_raytrace", params.clone(), "clarity_c80_db") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 14 * 10);
                assert!(values.iter().all(|v| v.is_finite()));
            }
            other => panic!("clarity_c80_db gave {other:?}"),
        }
        assert!(float_pin("math.auditorium_raytrace", params.clone(), "mean_c80_db").is_finite());
        assert!(float_pin("math.auditorium_raytrace", params.clone(), "mean_sti") > 0.0);
        assert!(
            float_pin("math.auditorium_raytrace", params.clone(), "early_energy_ratio") > 0.0
        );
        match eval_pin("math.auditorium_raytrace", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("math.auditorium_raytrace", params, "rays") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("rays gave {other:?}"),
        }
    }

    #[test]
    fn q29a_concert_hall_shell_evaluates() {
        let params = vec![
            ("length", PinValue::Float(44.0)),
            ("width", PinValue::Float(26.0)),
            ("height", PinValue::Float(16.0)),
            ("rake_deg", PinValue::Float(10.0)),
            ("canopy_panels", PinValue::Int(7)),
            ("canopy_tilt_deg", PinValue::Float(12.0)),
        ];
        let geometry = eval_mesh("solid.concert_hall_shell", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.concert_hall_shell", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.concert_hall_shell", params.clone(), "rays") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("rays gave {other:?}"),
        }
        assert!(float_pin("solid.concert_hall_shell", params.clone(), "rt60_eyring_s") > 0.0);
        assert!(float_pin("solid.concert_hall_shell", params.clone(), "mean_c80_db").is_finite());
        assert!(float_pin("solid.concert_hall_shell", params.clone(), "mean_sti") > 0.0);
        match eval_pin("solid.concert_hall_shell", params, "seat_count") {
            PinValue::Int(seats) => assert!(seats > 0, "seats {seats}"),
            other => panic!("seat_count gave {other:?}"),
        }
    }

    #[test]
    fn q29a_acoustic_canopy_array_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(22.0)),
            ("span_y", PinValue::Float(18.0)),
            ("mount_height", PinValue::Float(11.5)),
            ("panel_rows", PinValue::Int(5)),
            ("panel_cols", PinValue::Int(4)),
            ("target_focus_y", PinValue::Float(26.0)),
        ];
        let geometry = eval_mesh("solid.acoustic_canopy_array", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.acoustic_canopy_array", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.acoustic_canopy_array", params.clone(), "rays") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("rays gave {other:?}"),
        }
        let uniformity =
            float_pin("solid.acoustic_canopy_array", params.clone(), "coverage_uniformity");
        assert!(
            (0.0..=1.0).contains(&uniformity),
            "uniformity {uniformity}"
        );
        assert!(float_pin("solid.acoustic_canopy_array", params, "mean_gain_db").is_finite());
    }

    // ---- Q-30A2 urban 15-minute city nodes --------------------------------

    #[test]
    fn q30a_isochrone_walkshed_evaluates() {
        let params = vec![
            ("width", PinValue::Float(600.0)),
            ("depth", PinValue::Float(480.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(12)),
            ("walk_speed_mps", PinValue::Float(1.35)),
            ("transit_stops", PinValue::Int(2)),
        ];
        match eval_pin("math.isochrone_walkshed", params.clone(), "walk_time_min") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 16 * 12);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("walk_time_min gave {other:?}"),
        }
        let pct5 = float_pin("math.isochrone_walkshed", params.clone(), "pct_within_5min");
        let pct10 = float_pin("math.isochrone_walkshed", params.clone(), "pct_within_10min");
        let pct15 = float_pin("math.isochrone_walkshed", params.clone(), "pct_within_15min");
        assert!((0.0..=100.0).contains(&pct5), "pct5 {pct5}");
        assert!(pct5 <= pct10 && pct10 <= pct15, "{pct5} {pct10} {pct15}");
        assert!(float_pin("math.isochrone_walkshed", params.clone(), "mean_walk_min") > 0.0);
        match eval_pin("math.isochrone_walkshed", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("math.isochrone_walkshed", params, "contours") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 6);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("contours gave {other:?}"),
        }
    }

    #[test]
    fn q30a_land_use_entropy_evaluates() {
        let params = vec![
            ("residential_gfa", PinValue::Float(45000.0)),
            ("commercial_gfa", PinValue::Float(18000.0)),
            ("office_gfa", PinValue::Float(24000.0)),
            ("civic_gfa", PinValue::Float(9000.0)),
            ("park_area_m2", PinValue::Float(16000.0)),
            ("site_area_m2", PinValue::Float(120000.0)),
        ];
        let entropy = float_pin("math.land_use_entropy", params.clone(), "shannon_entropy");
        assert!((0.0..=1.0).contains(&entropy), "entropy {entropy}");
        assert!(
            float_pin("math.land_use_entropy", params.clone(), "jobs_housing_ratio") > 0.0
        );
        assert!(float_pin("math.land_use_entropy", params.clone(), "net_far") > 0.0);
        assert!(float_pin("math.land_use_entropy", params.clone(), "green_per_capita_m2") > 0.0);
        let score = float_pin("math.land_use_entropy", params, "city15_score");
        assert!((0.0..=100.0).contains(&score), "score {score}");
    }

    #[test]
    fn q30a_tod_district_masterplan_evaluates() {
        let params = vec![
            ("site_w", PinValue::Float(360.0)),
            ("site_d", PinValue::Float(280.0)),
            ("target_far", PinValue::Float(3.2)),
            ("grid_cols", PinValue::Int(6)),
            ("grid_rows", PinValue::Int(4)),
            ("park_ratio", PinValue::Float(0.22)),
        ];
        let geometry = eval_mesh("solid.tod_district_masterplan", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.tod_district_masterplan", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.tod_district_masterplan", params.clone(), "greenways") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("greenways gave {other:?}"),
        }
        assert!(float_pin("solid.tod_district_masterplan", params.clone(), "achieved_far") > 0.0);
        let score = float_pin("solid.tod_district_masterplan", params.clone(), "city15_score");
        assert!((0.0..=100.0).contains(&score), "score {score}");
        let pct =
            float_pin("solid.tod_district_masterplan", params.clone(), "pct_within_10min");
        assert!((0.0..=100.0).contains(&pct), "pct {pct}");
        assert!(float_pin("solid.tod_district_masterplan", params, "total_gfa_m2") > 0.0);
    }

    #[test]
    fn q30a_transit_corridor_blocks_evaluates() {
        let params = vec![
            ("corridor_length", PinValue::Float(320.0)),
            ("corridor_width", PinValue::Float(140.0)),
            ("station_spacing", PinValue::Float(160.0)),
            ("max_floors", PinValue::Int(18)),
            ("street_width", PinValue::Float(24.0)),
        ];
        let geometry = eval_mesh("solid.transit_corridor_blocks", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.transit_corridor_blocks", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.transit_corridor_blocks", params.clone(), "corridor_axis") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("corridor_axis gave {other:?}"),
        }
        assert!(
            float_pin("solid.transit_corridor_blocks", params.clone(), "mean_walk_min") >= 0.0
        );
        assert!(float_pin("solid.transit_corridor_blocks", params.clone(), "total_gfa_m2") > 0.0);
        match eval_pin("solid.transit_corridor_blocks", params, "station_count") {
            PinValue::Int(count) => assert!(count > 0, "count {count}"),
            other => panic!("station_count gave {other:?}"),
        }
    }

    #[test]
    fn q31a_adaptive_shading_solar_evaluates() {
        let params = vec![
            ("facade_w", PinValue::Float(48.0)),
            ("facade_h", PinValue::Float(36.0)),
            ("cols", PinValue::Int(12)),
            ("rows", PinValue::Int(9)),
            ("sun_alt_deg", PinValue::Float(42.0)),
            ("sun_az_deg", PinValue::Float(150.0)),
            ("target_lux", PinValue::Float(500.0)),
        ];
        match eval_pin("math.adaptive_shading_solar", params.clone(), "louver_angles_deg") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 12 * 9);
                assert!(values.iter().all(|v| v.is_finite() && (10.0..=82.0).contains(v)));
            }
            other => panic!("louver_angles_deg gave {other:?}"),
        }
        let unshaded = float_pin("math.adaptive_shading_solar", params.clone(), "unshaded_shgc_kw");
        let shaded = float_pin("math.adaptive_shading_solar", params.clone(), "shaded_shgc_kw");
        assert!(unshaded > shaded && shaded > 0.0, "{unshaded} {shaded}");
        let cooling =
            float_pin("math.adaptive_shading_solar", params.clone(), "cooling_savings_pct");
        assert!((0.0..=85.0).contains(&cooling), "cooling {cooling}");
        let daylight =
            float_pin("math.adaptive_shading_solar", params.clone(), "daylight_autonomy_pct");
        assert!((0.0..=100.0).contains(&daylight), "daylight {daylight}");
        match eval_pin("math.adaptive_shading_solar", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q31a_robotic_timber_toolpath_evaluates() {
        let params = vec![
            ("span_m", PinValue::Float(18.0)),
            ("bay_count", PinValue::Int(8)),
            ("beam_depth", PinValue::Float(0.32)),
            ("kerf_mm", PinValue::Float(4.5)),
            ("feed_rate_mm_s", PinValue::Float(65.0)),
        ];
        match eval_pin("math.robotic_timber_toolpath", params.clone(), "joint_count") {
            PinValue::Int(count) => assert_eq!(count, 8 * 12),
            other => panic!("joint_count gave {other:?}"),
        }
        assert!(float_pin("math.robotic_timber_toolpath", params.clone(), "total_cut_length_m") > 0.0);
        assert!(float_pin("math.robotic_timber_toolpath", params.clone(), "cycle_time_min") > 0.0);
        let waste = float_pin("math.robotic_timber_toolpath", params.clone(), "waste_ratio_pct");
        assert!((0.0..=45.0).contains(&waste), "waste {waste}");
        match eval_pin("math.robotic_timber_toolpath", params, "toolpaths") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 16);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("toolpaths gave {other:?}"),
        }
    }

    #[test]
    fn q31a_kinetic_origami_facade_evaluates() {
        let params = vec![
            ("facade_w", PinValue::Float(42.0)),
            ("facade_h", PinValue::Float(28.0)),
            ("cols", PinValue::Int(10)),
            ("rows", PinValue::Int(7)),
            ("sun_alt_deg", PinValue::Float(38.0)),
            ("sun_az_deg", PinValue::Float(145.0)),
        ];
        let geometry = eval_mesh("solid.kinetic_origami_facade", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.kinetic_origami_facade", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.kinetic_origami_facade", params.clone(), "sun_rays") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("sun_rays gave {other:?}"),
        }
        let cooling = float_pin("solid.kinetic_origami_facade", params.clone(), "cooling_savings_pct");
        assert!((0.0..=85.0).contains(&cooling), "cooling {cooling}");
        let aperture =
            float_pin("solid.kinetic_origami_facade", params.clone(), "mean_aperture_ratio");
        assert!((0.0..=1.0).contains(&aperture), "aperture {aperture}");
        match eval_pin("solid.kinetic_origami_facade", params, "panel_count") {
            PinValue::Int(count) => assert_eq!(count, 70),
            other => panic!("panel_count gave {other:?}"),
        }
    }

    #[test]
    fn q31a_robotic_timber_pavilion_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(22.0)),
            ("span_y", PinValue::Float(16.0)),
            ("rise", PinValue::Float(5.8)),
            ("rings", PinValue::Int(4)),
            ("sectors", PinValue::Int(12)),
        ];
        let geometry = eval_mesh("solid.robotic_timber_pavilion", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.robotic_timber_pavilion", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.robotic_timber_pavilion", params.clone(), "toolpaths") {
            PinValue::CurveList(curves) => assert_eq!(curves.len(), 48),
            other => panic!("toolpaths gave {other:?}"),
        }
        match eval_pin("solid.robotic_timber_pavilion", params.clone(), "cassette_count") {
            PinValue::Int(count) => assert_eq!(count, 48),
            other => panic!("cassette_count gave {other:?}"),
        }
        assert!(float_pin("solid.robotic_timber_pavilion", params.clone(), "total_cut_length_m") > 0.0);
        assert!(float_pin("solid.robotic_timber_pavilion", params, "timber_volume_m3") > 0.0);
    }

    #[test]
    fn q32a_social_force_crowd_evaluates() {
        let params = vec![
            ("hall_w", PinValue::Float(40.0)),
            ("hall_d", PinValue::Float(24.0)),
            ("agent_count", PinValue::Int(60)),
            ("exit_width", PinValue::Float(4.0)),
            ("steps", PinValue::Int(50)),
        ];
        assert!(float_pin("math.social_force_crowd", params.clone(), "peak_density_p_m2") > 0.0);
        let mean_speed = float_pin("math.social_force_crowd", params.clone(), "mean_speed_mps");
        assert!(mean_speed > 0.0 && mean_speed <= 2.2, "mean_speed {mean_speed}");
        assert!(float_pin("math.social_force_crowd", params.clone(), "evacuation_time_s") > 0.0);
        match eval_pin("math.social_force_crowd", params.clone(), "fruin_los_grade") {
            PinValue::Int(grade) => assert!((1..=6).contains(&grade), "grade {grade}"),
            other => panic!("fruin_los_grade gave {other:?}"),
        }
        match eval_pin("math.social_force_crowd", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("math.social_force_crowd", params, "trajectories") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 12);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("trajectories gave {other:?}"),
        }
    }

    #[test]
    fn q32a_fruin_los_audit_evaluates() {
        let params = vec![
            ("occupants", PinValue::Int(1800)),
            ("corridor_width_m", PinValue::Float(6.0)),
            ("exit_count", PinValue::Int(4)),
            ("exit_width_m", PinValue::Float(2.2)),
            ("concourse_area_m2", PinValue::Float(2400.0)),
        ];
        let density = float_pin("math.fruin_los_audit", params.clone(), "density_p_m2");
        assert!((density - 0.75).abs() < 1e-9, "density {density}");
        let specific_flow =
            float_pin("math.fruin_los_audit", params.clone(), "specific_flow_p_m_min");
        assert!(specific_flow > 0.0 && specific_flow <= 82.0, "specific_flow {specific_flow}");
        assert!(float_pin("math.fruin_los_audit", params.clone(), "clearance_time_min") > 0.0);
        match eval_pin("math.fruin_los_audit", params.clone(), "fruin_los_code") {
            PinValue::Int(code) => assert!((1..=6).contains(&code), "code {code}"),
            other => panic!("fruin_los_code gave {other:?}"),
        }
        let compliant = float_pin("math.fruin_los_audit", params, "nfpa130_compliant");
        assert!(compliant == 0.0 || compliant == 1.0, "nfpa130_compliant {compliant}");
    }

    #[test]
    fn q32a_transit_concourse_hub_evaluates() {
        let params = vec![
            ("length", PinValue::Float(64.0)),
            ("width", PinValue::Float(32.0)),
            ("height", PinValue::Float(12.0)),
            ("gate_count", PinValue::Int(6)),
            ("agent_count", PinValue::Int(72)),
        ];
        let geometry = eval_mesh("solid.transit_concourse_hub", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.transit_concourse_hub", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.transit_concourse_hub", params.clone(), "trajectories") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 12);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("trajectories gave {other:?}"),
        }
        assert!(float_pin("solid.transit_concourse_hub", params.clone(), "peak_density_p_m2") > 0.0);
        assert!(float_pin("solid.transit_concourse_hub", params.clone(), "evacuation_time_s") > 0.0);
        match eval_pin("solid.transit_concourse_hub", params, "fruin_los_grade") {
            PinValue::Int(grade) => assert!((1..=6).contains(&grade), "grade {grade}"),
            other => panic!("fruin_los_grade gave {other:?}"),
        }
    }

    #[test]
    fn q32a_stadium_vomitory_bowl_evaluates() {
        let params = vec![
            ("outer_radius", PinValue::Float(48.0)),
            ("inner_radius", PinValue::Float(24.0)),
            ("tiers", PinValue::Int(10)),
            ("vomitories", PinValue::Int(8)),
            ("occupants", PinValue::Int(6000)),
        ];
        let geometry = eval_mesh("solid.stadium_vomitory_bowl", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.stadium_vomitory_bowl", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.stadium_vomitory_bowl", params.clone(), "flow_paths") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 8);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("flow_paths gave {other:?}"),
        }
        assert!(float_pin("solid.stadium_vomitory_bowl", params.clone(), "clearance_time_min") > 0.0);
        assert!(float_pin("solid.stadium_vomitory_bowl", params.clone(), "peak_density_p_m2") > 0.0);
        match eval_pin("solid.stadium_vomitory_bowl", params, "seat_count") {
            PinValue::Int(count) => assert!(count > 0, "seat_count {count}"),
            other => panic!("seat_count gave {other:?}"),
        }
    }
}

//! Rhino V9 / V8 pure node evaluators: conic & catenary curves, Elmo
//! rebuild, curve inflate/stretch/fillet/sub/offset/GCon, developable
//! loft, drape, paraboloid, truncated pyramid, ribbon, tween and
//! variable-offset surfaces, SubD multipipe/loft/sweeps/radiate/quad
//! remesh, shrink-wrap, Make2D, section/contour curves, maelstrom and
//! soft-move mesh edits, clash detection and hydrostatics.
//!
//! Every node calls the real kernel function in `tomo-nurbs`,
//! `tomo-subd` or `tomo-geom`, coercing sampled blueprint
//! curves/meshes to exact NURBS/SubD types with the shared evaluator
//! helpers, and tessellates NURBS/SubD results back to blueprint
//! `Geometry`/`Curve`/`CurveList` pins. Empty curve/mesh inputs fall
//! back to a small canonical sample so a default-wired node still
//! evaluates to visible geometry; kernel failures warn and emit the
//! pin's empty default.

use tomo_geom::{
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
use tomo_nurbs::{
    elmo_rebuild_curve, inflate_curve_2d, nurbs_catenary, nurbs_dev_loft, nurbs_drape_surface,
    nurbs_extract_isocurve, nurbs_extrude_srf, nurbs_fillet_corners, nurbs_gcon, nurbs_hyperbola,
    nurbs_offset_normal, nurbs_parabola, nurbs_paraboloid, nurbs_project_curve_to_surface,
    nurbs_contour_surface, nurbs_pull_curve_to_surface, nurbs_ribbon_offset, nurbs_sub_crv,
    nurbs_surface_surface_intersect, nurbs_truncated_pyramid, nurbs_tween_surfaces,
    nurbs_variable_offset_srf, stretch_curve, FilletCorners, NurbsCurve, NurbsSurface,
    OffsetNormal, SubCrv, TweenSurfaces, VariableOffsetSrf,
};
use tomo_nurbs::ssi_unroll::nurbs_unroll_developable as nurbs_unroll_developable_ssi;
use tomo_subd::{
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

mod curves_surface;
mod subd_mesh_drafting;
mod architectural_geometry;
mod list_form;
mod urban_network;
mod climate_code;
mod structural_acoustic;
mod transport_robotics;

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
            "curve.catenary" => self.v9_curve_catenary(node),
            "curve.parabola" => self.v9_curve_parabola(node),
            "curve.hyperbola" => self.v9_curve_hyperbola(node),
            "curve.elmo_rebuild" => self.v9_curve_elmo_rebuild(node),
            "curve.inflate" => self.v9_curve_inflate(node),
            "curve.stretch" => self.v9_curve_stretch(node),
            "curve.fillet_corners" => self.v9_curve_fillet_corners(node),
            "curve.sub_curve" => self.v9_curve_sub_curve(node),
            "curve.offset_normal" => self.v9_curve_offset_normal(node),
            "curve.gcon" => self.v9_curve_gcon(node),
            "curve.project_to_srf" => self.v9_curve_project_to_srf(node),
            "curve.pull_to_srf" => self.v9_curve_pull_to_srf(node),
            "curve.extract_isocurve" => self.v9_curve_extract_isocurve(node),
            "curve.srf_srf_intersect" => self.v9_curve_srf_srf_intersect(node),
            "curve.nurbs_contour" => self.v9_curve_nurbs_contour(node),
            "solid.unroll_srf" => self.v9_solid_unroll_srf(node),
            // ---- Solid / surface ---------------------------------------
            "solid.dev_loft" => self.v9_solid_dev_loft(node),
            "solid.drape" => self.v9_solid_drape(node),
            "solid.paraboloid" => self.v9_solid_paraboloid(node),
            "solid.truncated_pyramid" => self.v9_solid_truncated_pyramid(node),
            "solid.ribbon" => self.v9_solid_ribbon(node),
            "solid.tween_surfaces" => self.v9_solid_tween_surfaces(node),
            "solid.variable_offset_srf" => self.v9_solid_variable_offset_srf(node),
            "solid.extrude_srf" => self.v9_solid_extrude_srf(node),
            // ---- SubD ---------------------------------------------------
            "subd.multipipe" => self.v9_subd_multipipe(node),
            "subd.loft" => self.v9_subd_loft(node),
            "subd.sweep1" => self.v9_subd_sweep1(node),
            "subd.sweep2" => self.v9_subd_sweep2(node),
            "subd.radiate" => self.v9_subd_radiate(node),
            "subd.quad_remesh" => self.v9_subd_quad_remesh(node),
            // ---- Mesh / V8 / drafting / analysis -----------------------
            "solid.shrink_wrap" => self.v9_solid_shrink_wrap(node),
            "curve.make2d" => self.v9_curve_make2d(node),
            "curve.section" => self.v9_curve_section(node),
            "curve.contour" => self.v9_curve_contour(node),
            "transform.maelstrom" => self.v9_transform_maelstrom(node),
            "transform.soft_move" => self.v9_transform_soft_move(node),
            "math.clash_detect" => self.v9_math_clash_detect(node),
            "math.hydrostatics" => self.v9_math_hydrostatics(node),
            // ---- Parametric architecture Q-15A ---------------------------
            "curve.voronoi_2d" => self.v9_curve_voronoi_2d(node),
            "solid.delaunay_mesh" => self.v9_solid_delaunay_mesh(node),
            "solid.convex_hull_3d" => self.v9_solid_convex_hull_3d(node),
            "solid.diagrid_frame" => self.v9_solid_diagrid_frame(node),
            "solid.waffle_ribs" => self.v9_solid_waffle_ribs(node),
            "math.attractor_field" => self.v9_math_attractor_field(node),
            "solid.geodesic_dome" => self.v9_solid_geodesic_dome(node),
            "curve.hex_grid" => self.v9_curve_hex_grid(node),
            "solid.spiral_stair" => self.v9_solid_spiral_stair(node),
            "solid.voxel_massing" => self.v9_solid_voxel_massing(node),
            "math.solar_incidence" => self.v9_math_solar_incidence(node),
            "curve.mesh_short_path" => self.v9_curve_mesh_short_path(node),
            "curve.isolines_2d" => self.v9_curve_isolines_2d(node),
            // ---- Architectural engineering Q-19A ---------------------------
            "curve.boolean_2d" => self.v9_curve_boolean_2d(node),
            "curve.offset_2d_miter" => self.v9_curve_offset_2d_miter(node),
            "math.section_props_2d" => self.v9_math_section_props_2d(node),
            "curve.shadow_footprint" => self.v9_curve_shadow_footprint(node),
            "solid.code_stair_run" => self.v9_solid_code_stair_run(node),
            // ---- Solar + Grasshopper list operators Q-20A -------------------
            "list.cull_pattern" => self.v9_list_cull_pattern(node),
            "list.dispatch" => self.v9_list_dispatch(node),
            "list.shift" => self.v9_list_shift(node),
            "list.weave" => self.v9_list_weave(node),
            "list.jitter" => self.v9_list_jitter(node),
            "list.sub_list" => self.v9_list_sub_list(node),
            "math.sun_position" => self.v9_math_sun_position(node),
            // ---- Form finding & spatial analysis Q-21A ----------------------
            "solid.minimal_surface" => self.v9_solid_minimal_surface(node),
            "solid.tensile_membrane" => self.v9_solid_tensile_membrane(node),
            "solid.space_frame" => self.v9_solid_space_frame(node),
            "solid.louvre_facade" => self.v9_solid_louvre_facade(node),
            "curve.streamlines_2d" => self.v9_curve_streamlines_2d(node),
            "curve.medial_axis_2d" => self.v9_curve_medial_axis_2d(node),
            "math.viewshed_isovist" => self.v9_math_viewshed_isovist(node),
            "math.daylight_factor" => self.v9_math_daylight_factor(node),
            // ---- MIT UNA & UCL Space Syntax (Q-24A) ----------------------
            "math.una_reach_gravity" => self.v9_math_una_reach_gravity(node),
            "math.una_betweenness" => self.v9_math_una_betweenness(node),
            "math.una_closeness_straightness" => self.v9_math_una_closeness_straightness(node),
            "math.una_huff_patronage" => self.v9_math_una_huff_patronage(node),
            "solid.commercial_cluster" => self.v9_solid_commercial_cluster(node),
            "math.vga_analysis" => self.v9_math_vga_analysis(node),
            "math.axial_analysis" => self.v9_math_axial_analysis(node),
            "curve.syntax_agents" => self.v9_curve_syntax_agents(node),
            "solid.commercial_floorplan" => self.v9_solid_commercial_floorplan(node),
            "solid.heatmap_grid" => self.v9_solid_heatmap_grid(node),
            "math.tregenza_sky_dome" => self.v9_math_tregenza_sky_dome(node),
            "math.solar_radiation_grid" => self.v9_math_solar_radiation_grid(node),
            "math.wind_canyon" => self.v9_math_wind_canyon(node),
            "math.utci_comfort" => self.v9_math_utci_comfort(node),
            "solid.solar_courtyard" => self.v9_solid_solar_courtyard(node),
            "solid.wind_streamlines" => self.v9_solid_wind_streamlines(node),
            "math.egress_dijkstra" => self.v9_math_egress_dijkstra(node),
            "math.daylight_depth_check" => self.v9_math_daylight_depth_check(node),
            "solid.core_floorplan" => self.v9_solid_core_floorplan(node),
            "solid.parking_layout" => self.v9_solid_parking_layout(node),
            "math.truss_fea_3d" => self.v9_math_truss_fea_3d(node),
            "math.thrust_network_vault" => self.v9_math_thrust_network_vault(node),
            "math.embodied_carbon_lca" => self.v9_math_embodied_carbon_lca(node),
            "solid.funicular_vault_shell" => self.v9_solid_funicular_vault_shell(node),
            "solid.timber_gridshell" => self.v9_solid_timber_gridshell(node),
            "solid.topo_opt_cantilever" => self.v9_solid_topo_opt_cantilever(node),
            "math.sabine_eyring_rt60" => self.v9_math_sabine_eyring_rt60(node),
            "math.auditorium_raytrace" => self.v9_math_auditorium_raytrace(node),
            "solid.concert_hall_shell" => self.v9_solid_concert_hall_shell(node),
            "solid.acoustic_canopy_array" => self.v9_solid_acoustic_canopy_array(node),
            "math.isochrone_walkshed" => self.v9_math_isochrone_walkshed(node),
            "math.land_use_entropy" => self.v9_math_land_use_entropy(node),
            "solid.tod_district_masterplan" => self.v9_solid_tod_district_masterplan(node),
            "solid.transit_corridor_blocks" => self.v9_solid_transit_corridor_blocks(node),
            "math.adaptive_shading_solar" => self.v9_math_adaptive_shading_solar(node),
            "math.robotic_timber_toolpath" => self.v9_math_robotic_timber_toolpath(node),
            "solid.kinetic_origami_facade" => self.v9_solid_kinetic_origami_facade(node),
            "solid.robotic_timber_pavilion" => self.v9_solid_robotic_timber_pavilion(node),
            "math.social_force_crowd" => self.v9_math_social_force_crowd(node),
            "math.fruin_los_audit" => self.v9_math_fruin_los_audit(node),
            "solid.transit_concourse_hub" => self.v9_solid_transit_concourse_hub(node),
            "solid.stadium_vomitory_bowl" => self.v9_solid_stadium_vomitory_bowl(node),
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

    include!("rhino_v9_nodes/tests_curves.rs");
    include!("rhino_v9_nodes/tests_architecture.rs");
    include!("rhino_v9_nodes/tests_urban.rs");
    include!("rhino_v9_nodes/tests_engineering.rs");
}

#[cfg(test)]
#[path="i5_node_behavior.rs"]
mod i5_node_behavior;

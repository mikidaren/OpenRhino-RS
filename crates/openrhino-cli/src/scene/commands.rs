//! Rhino text command parsing and execution for `SceneDoc`.

use std::collections::{BTreeMap, HashMap};

use openrhino_geom::{
    beam_between, clash_detect_meshes, csg_difference, csg_intersection, csg_union,
    export_clipping_drawing_svg, extract_clipping_drawing, extract_coplanar_face_region,
    hydrostatics_report, inset_face_region, linear_array, maelstrom_mesh,
    make_box, make_cone, make_cylinder, make_plane_surface, make_sphere, make_torus,
    mesh_close_planar_holes, mesh_laplacian_taubin_smooth, mesh_offset_solid,
    mesh_volume_and_area, mesh_watertight_diagnostics, mirror_mesh,
    nest_2d_polygons_sheet, pipe_curve, polar_array, try_push_pull_face_region,
    shrink_wrap_meshes, split_mesh_by_plane, sweep_rect_along_curve, ClippingSectionPlane,
    Curve, CurveKind, HatchPattern, Plane, TriMesh, Vec3,
};
use openrhino_geom::arch_engineering_v9::{
    code_stair_run_mesh, cross_section_properties_2d, curve_boolean_2d, curve_offset_2d_miter,
    shadow_cast_polygons, CurveBool2DOp,
};
use openrhino_geom::microclimate_v9::{
    compute_solar_radiation_grid, compute_wind_canyon, generate_solar_courtyard,
    generate_wind_streamlines,
};
use openrhino_geom::building_code_v9::{
    compute_daylight_depth, compute_egress_dijkstra, generate_core_floorplan,
    generate_parking_layout,
};
use openrhino_geom::structural_v9::{
    compute_embodied_carbon_lca, compute_truss_fea_3d,
    generate_funicular_vault_shell, generate_timber_gridshell, generate_topo_opt_cantilever,
};
use openrhino_geom::acoustics_v9::{
    compute_auditorium_raytrace, compute_sabine_eyring_rt60, generate_acoustic_canopy_array,
    generate_concert_hall_shell,
};
use openrhino_geom::urban_15min_v9::{
    compute_isochrone_walkshed, compute_land_use_entropy, generate_tod_district_masterplan,
    generate_transit_corridor_blocks,
};
use openrhino_geom::adaptive_facade_v9::{
    compute_adaptive_shading_solar, compute_robotic_timber_toolpath, generate_kinetic_origami_facade,
    generate_robotic_timber_pavilion,
};
use openrhino_geom::crowd_pedsim_v9::{
    compute_fruin_los_audit, compute_social_force_crowd, generate_stadium_vomitory_bowl,
    generate_transit_concourse_hub,
};
use openrhino_geom::solar_and_data_v9::compute_solar_position;
use openrhino_geom::space_syntax_v9::{compute_vga_analysis, generate_commercial_floorplan};
use openrhino_geom::una_urban_v9::{
    generate_commercial_cluster, optimize_commercial_cluster_pareto, una_betweenness,
    una_closeness_and_straightness, una_gravity_all, una_reach_all, UnaNetwork,
};
use openrhino_geom::form_finding_v9::{
    daylight_sky_view_factor, space_frame_truss_mesh, tensile_membrane_relax,
    tpms_minimal_surface_mesh, viewshed_isovist_2d, TpmsKind,
};
use openrhino_geom::parametric_arch_v9::{
    attractor_field_weights, convex_hull_3d, delaunay_triangulation_2d, diagrid_frame_mesh,
    geodesic_dome_mesh, hex_grid_curves, marching_squares_isolines, mesh_voxel_remesh,
    shortest_path_on_mesh, solar_incidence_analysis, spiral_stair_mesh, voronoi_cells_2d,
    waffle_ribs_from_mesh,
};
use openrhino_geom::drafting_r6::{
    contour_meshes, export_make2d_dxf, export_make2d_svg, make_2d_projection, section_meshes,
    silhouette_edges, Make2DView,
};
use openrhino_geom::solid_edit_r6::*;
use openrhino_nurbs::{
    elmo_rebuild_curve, global_edge_continuity, inflate_curve_2d, nurbs_catenary, nurbs_dev_loft,
    nurbs_drape_surface, nurbs_extract_isocurve, nurbs_hyperbola, nurbs_parabola, nurbs_paraboloid,
    nurbs_contour_surface, nurbs_project_curve_to_surface, nurbs_pull_curve_to_surface,
    nurbs_surface_surface_intersect, nurbs_truncated_pyramid,
    nurbs_tween_surfaces, nurbs_variable_fillet_srf, stretch_curve, BrepFace, BrepSolid,
    ControlPoint, NurbsCurve, NurbsSurface, TweenSurfaces, VariableFilletSrf,
};
use openrhino_nurbs::ssi_unroll::nurbs_unroll_developable as nurbs_unroll_developable_ssi;
use openrhino_subd::{
    crease_edges, delete_face, quad_remesh_trimesh, remove_all_creases, scale_face, subd_ellipsoid,
    subd_knife_cut, subd_multipipe, subd_radiate, subd_soft_transform, subd_sweep2,
    subd_truncated_cone, subdivide_cage, SubDMesh,
};
use serde_json::{json, Value};

use openrhino_blueprint::{evaluate_graph, import_gh_file};

use super::{BlockDef, BlockInstance, CPlane, CliResult, LayerState, SceneDoc};

impl SceneDoc {
    /// Apply one command string. Several commands may be chained with `;`
    /// (or newlines); each is applied in order and the returned JSON is the
    /// final document summary plus `command` and `message` fields.
    pub fn apply_command(&mut self, command: &str) -> CliResult<Value> {
        let parts: Vec<&str> = command
            .split([';', '\n'])
            .map(str::trim)
            .filter(|p| !p.is_empty() && !p.starts_with('#') && !p.starts_with("//"))
            .collect();
        if parts.is_empty() {
            return Err("empty command".to_string());
        }
        let mut message = String::new();
        for part in &parts {
            message = self.apply_one(part)?;
        }
        let mut value = self.summary();
        if let Value::Object(map) = &mut value {
            map.insert("command".to_string(), json!(command));
            map.insert("message".to_string(), json!(message));
        }
        Ok(value)
    }

    /// Apply a script text: empty lines and `#`/`//` comments (whole-line
    /// or trailing) are dropped and the remaining commands are chained.
    pub fn apply_script(&mut self, script: &str) -> CliResult<Value> {
        let cleaned = clean_script(script);
        if cleaned.trim().is_empty() {
            return Err("empty script: no commands found".to_string());
        }
        self.apply_command(&cleaned)
    }

    /// Store a SubD cage and push its display mesh: smooth
    /// (2 subdivision levels) in smooth mode, the flat cage in box mode.
    fn push_subd_mesh(&mut self, mesh: SubDMesh) {
        let display = if self.subd_smooth {
            mesh.to_smooth_trimesh(2)
        } else {
            mesh.to_box_trimesh()
        };
        self.subd_meshes.push(mesh);
        self.meshes.push(display);
    }

    /// Sample a NURBS curve into the scene's polyline curves and store
    /// the exact NURBS curve alongside it. Returns the sample count.
    fn push_sampled_nurbs_curve(&mut self, curve: NurbsCurve) -> usize {
        let (u0, u1) = curve.domain();
        let samples = 33usize;
        let points: Vec<Vec3> = (0..samples)
            .map(|i| {
                let t = i as f64 / (samples - 1) as f64;
                curve.evaluate(u0 + (u1 - u0) * t)
            })
            .collect();
        let count = points.len();
        self.curves.push(Curve {
            points,
            closed: false,
            kind: CurveKind::Nurbs,
        });
        self.nurbs_curves.push(curve);
        count
    }

    /// Tessellate a NURBS surface into the scene meshes and store it as
    /// a single-face Brep solid.
    fn push_nurbs_surface(&mut self, surface: NurbsSurface, name: &str) {
        let mesh = surface.tessellate(16, 16, name);
        self.meshes.push(mesh);
        self.nurbs_solids
            .push(BrepSolid::from_surface(surface, name.to_string()));
    }

    /// Two compatible surfaces for tween/fillet commands: the first
    /// faces of the last two NURBS solids when available, otherwise
    /// canonical planes (the second raised +2 in Z) so the command
    /// still executes on an empty document.
    fn surface_pair(&self) -> (NurbsSurface, NurbsSurface) {
        let plane_at = |z: f64| {
            NurbsSurface::plane(
                Plane::from_origin_normal(Vec3::new(0.0, 0.0, z), Vec3::unit_z()),
                10.0,
                10.0,
            )
        };
        let mut solids: Vec<NurbsSurface> = self
            .nurbs_solids
            .iter()
            .filter_map(|solid| solid.faces.first().map(|face| face.surface.clone()))
            .collect();
        match solids.len() {
            0 => (plane_at(0.0), plane_at(2.0)),
            1 => {
                let first = solids.pop().unwrap();
                (first, plane_at(2.0))
            }
            _ => {
                let second = solids.pop().unwrap();
                let first = solids.pop().unwrap();
                (first, second)
            }
        }
    }

    /// The last exact surface in the document: the first face of the
    /// last NURBS solid, else a canonical XY plane, so surface commands
    /// still run on an empty document.
    fn last_surface(&self) -> NurbsSurface {
        self.nurbs_solids
            .iter()
            .rev()
            .find_map(|solid| solid.faces.first().map(|face| face.surface.clone()))
            .unwrap_or_else(|| NurbsSurface::plane(Plane::xy(), 10.0, 10.0))
    }

    /// No persistent cage ID exists in old scenes. A slice can consume a
    /// display but leave its cage; name-only refresh then replaces a neighbour.
    /// Require creation order, matching geometry and a distinguishable target.
    fn check_subd_extrude_display(&self, current: &SubDMesh) -> CliResult<()> {
        const ERROR: &str = "SubDExtrude: missing, stale or ambiguous cage display";
        let smooth = format!("{} Smooth", current.name);
        let boxed = format!("{} Box", current.name);
        let mut displays = self
            .meshes
            .iter()
            .filter(|m| m.name == smooth || m.name == boxed);
        let target = displays.clone().next_back().ok_or(ERROR)?;
        if (target.name == smooth) != self.subd_smooth {
            return Err(ERROR.into());
        }
        let matches = |a: &TriMesh, b: &TriMesh| {
            a.indices == b.indices && a.positions == b.positions
        };
        if displays.clone().filter(|m| matches(m, target)).count() != 1 {
            return Err(ERROR.into());
        }
        for cage in self.subd_meshes.iter().filter(|s| s.name == current.name) {
            let display = displays.next().ok_or(ERROR)?;
            let expected = if display.name == smooth {
                cage.to_smooth_trimesh(2)
            } else {
                cage.to_box_trimesh()
            };
            if !matches(display, &expected) {
                return Err(ERROR.into());
            }
        }
        if displays.next().is_some() {
            return Err(ERROR.into());
        }
        Ok(())
    }

    /// Rebuild the display mesh of the last SubD cage in place (found by
    /// its `"<name> Smooth"` / `"<name> Box"` display name), pushing a
    /// new mesh when none exists yet.
    fn refresh_last_subd_display(&mut self) {
        let (display, smooth_name, box_name) = {
            let Some(subd) = self.subd_meshes.last() else {
                return;
            };
            let display = if self.subd_smooth {
                subd.to_smooth_trimesh(2)
            } else {
                subd.to_box_trimesh()
            };
            (
                display,
                format!("{} Smooth", subd.name),
                format!("{} Box", subd.name),
            )
        };
        if let Some(index) = self
            .meshes
            .iter()
            .rposition(|m| m.name == smooth_name || m.name == box_name)
        {
            self.meshes[index] = display;
        } else {
            self.meshes.push(display);
        }
    }

    /// Apply `transform` to the last SubD cage, but only when the last
    /// display mesh is that cage's mesh (so parcel transforms of an
    /// unrelated mesh never move a stale cage).
    fn map_last_subd_if_display_is_last(&mut self, transform: impl Fn(Vec3) -> Vec3) {
        let is_last_display = {
            let Some(subd) = self.subd_meshes.last() else {
                return;
            };
            let smooth_name = format!("{} Smooth", subd.name);
            let box_name = format!("{} Box", subd.name);
            self.meshes
                .last()
                .map(|m| m.name == smooth_name || m.name == box_name)
                .unwrap_or(false)
        };
        if !is_last_display {
            return;
        }
        if let Some(subd) = self.subd_meshes.last_mut() {
            for vertex in subd.vertices.iter_mut() {
                *vertex = transform(*vertex);
            }
        }
    }

    // Group and block instance membership shares the same reference strings.
    // Include stale references so a newly minted result cannot inherit them.
    fn split_output_id_reserved(&self, id: &str) -> bool {
        split_curve_reference(id)
            || self.meshes.iter().any(|mesh| mesh.id == id)
            || self.selection.iter().chain(&self.hidden).chain(&self.locked).any(|reference| reference == id)
            || self.groups.values().flatten().any(|member| member == id)
            || self.block_instances.iter().flat_map(|instance| &instance.members).any(|member| member == id)
    }

    /// Shared `BooleanUnion`/`BooleanDifference`/`BooleanIntersection`
    /// driver: resolve the two operand meshes, run `op`, drop both
    /// inputs and push the result (now the last mesh, i.e. the target
    /// of following commands) carrying `mesh_a`'s material.
    fn apply_boolean(
        &mut self,
        parsed: &Parsed,
        label: &str,
        suffix: &str,
        op: fn(&TriMesh, &TriMesh) -> TriMesh,
    ) -> CliResult<String> {
        let (index_a, index_b) = resolve_csg_pair(&self.meshes, parsed, label)?;
        let mesh_a = self.meshes[index_a].clone();
        let mesh_b = self.meshes[index_b].clone();
        let name_a = mesh_a.name.clone();
        let name_b = mesh_b.name.clone();
        let mut result = op(&mesh_a, &mesh_b);
        // `csg_*` already preserves `a`'s metadata; restate it so the
        // material survives any operand-specific shortcut in `geom`.
        result.id = mesh_a.id.clone();
        result.layer = mesh_a.layer.clone();
        result.color = mesh_a.color;
        result.opacity = mesh_a.opacity;
        result.roughness = mesh_a.roughness;
        result.metalness = mesh_a.metalness;
        result.name = if name_a.trim().is_empty() {
            label.to_string()
        } else {
            format!("{name_a}_{suffix}")
        };
        let result_name = result.name.clone();
        let (high, low) = if index_a > index_b {
            (index_a, index_b)
        } else {
            (index_b, index_a)
        };
        self.meshes.remove(high);
        self.meshes.remove(low);
        self.meshes.push(result);
        Ok(format!(
            "{label}: '{name_a}' and '{name_b}' replaced by '{result_name}'"
        ))
    }

    /// Every live object reference: mesh ids first, then `curve:<index>`.
    fn all_refs(&self) -> Vec<String> {
        let mut refs: Vec<String> = self.meshes.iter().map(|mesh| mesh.id.clone()).collect();
        refs.extend((0..self.curves.len()).map(|index| format!("curve:{index}")));
        refs
    }

    /// Resolve object references to (mesh indices, curve indices).
    fn resolve_refs(&self, references: &[String]) -> (Vec<usize>, Vec<usize>) {
        let mut meshes = Vec::new();
        let mut curves = Vec::new();
        for reference in references {
            if let Some(rest) = reference.strip_prefix("curve:") {
                if let Ok(index) = rest.parse::<usize>() {
                    if index < self.curves.len() && !curves.contains(&index) {
                        curves.push(index);
                    }
                }
                continue;
            }
            for (index, mesh) in self.meshes.iter().enumerate() {
                if (mesh.id == *reference || mesh.name == *reference) && !meshes.contains(&index) {
                    meshes.push(index);
                }
            }
        }
        (meshes, curves)
    }

    /// Objects a command acts on: the selection when non-empty, else the
    /// last mesh, else the last curve. Stale references are dropped.
    fn target_refs(&self) -> Vec<String> {
        let raw: Vec<String> = if !self.selection.is_empty() {
            self.selection.clone()
        } else if let Some(mesh) = self.meshes.last() {
            vec![mesh.id.clone()]
        } else if !self.curves.is_empty() {
            vec![format!("curve:{}", self.curves.len() - 1)]
        } else {
            Vec::new()
        };
        let (meshes, curves) = self.resolve_refs(&raw);
        let mut refs: Vec<String> = meshes
            .iter()
            .map(|&index| self.meshes[index].id.clone())
            .collect();
        refs.extend(curves.iter().map(|&index| format!("curve:{index}")));
        refs
    }

    /// Object references currently on a layer.
    fn layer_refs(&self, layer: &str) -> Vec<String> {
        self.meshes
            .iter()
            .filter(|mesh| mesh.layer == layer)
            .map(|mesh| mesh.id.clone())
            .collect()
    }

    /// Drop references of removed objects from selection, groups,
    /// hidden/locked lists and block instances.
    fn forget_refs(&mut self, references: &[String]) {
        self.selection
            .retain(|reference| !references.contains(reference));
        self.hidden
            .retain(|reference| !references.contains(reference));
        self.locked
            .retain(|reference| !references.contains(reference));
        let groups = std::mem::take(&mut self.groups);
        for (name, members) in groups {
            let kept: Vec<String> = members
                .into_iter()
                .filter(|member| !references.contains(member))
                .collect();
            if !kept.is_empty() {
                self.groups.insert(name, kept);
            }
        }
        for instance in &mut self.block_instances {
            instance
                .members
                .retain(|member| !references.contains(member));
        }
    }

    /// Remove curves by index and renumber every stored `curve:<n>` reference.
    fn remove_curves(&mut self, indices: &[usize]) {
        if indices.is_empty() {
            return;
        }
        let mut sorted = indices.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        for &index in sorted.iter().rev() {
            if index < self.curves.len() {
                self.curves.remove(index);
            }
        }
        let remap = |reference: &mut String| {
            let Some(rest) = reference.strip_prefix("curve:") else {
                return;
            };
            let Ok(index) = rest.parse::<usize>() else {
                return;
            };
            if sorted.contains(&index) {
                *reference = String::new();
                return;
            }
            let removed_below = sorted.iter().filter(|&&removed| removed < index).count();
            if removed_below > 0 {
                *reference = format!("curve:{}", index - removed_below);
            }
        };
        for reference in &mut self.selection {
            remap(reference);
        }
        self.selection.retain(|reference| !reference.is_empty());
        for reference in &mut self.hidden {
            remap(reference);
        }
        self.hidden.retain(|reference| !reference.is_empty());
        for reference in &mut self.locked {
            remap(reference);
        }
        self.locked.retain(|reference| !reference.is_empty());
        let groups = std::mem::take(&mut self.groups);
        for (name, mut members) in groups {
            for member in &mut members {
                remap(member);
            }
            members.retain(|member| !member.is_empty());
            if !members.is_empty() {
                self.groups.insert(name, members);
            }
        }
        for instance in &mut self.block_instances {
            for member in &mut instance.members {
                remap(member);
            }
            instance.members.retain(|member| !member.is_empty());
        }
    }

    /// Whether a stored reference matches a name pattern.
    fn ref_matches(&self, reference: &str, pattern: &str) -> bool {
        if reference.starts_with("curve:") {
            return wildcard_match(pattern, "curve") || wildcard_match(pattern, reference);
        }
        match self.meshes.iter().find(|mesh| mesh.id == reference) {
            Some(mesh) => wildcard_match(pattern, &mesh.name) || wildcard_match(pattern, &mesh.id),
            None => false,
        }
    }

    fn apply_one(&mut self, raw: &str) -> CliResult<String> {
        let parsed = parse_command(raw)?;
        match parsed.verb.as_str() {
            "box" => {
                let w = parsed.num(0, &["width", "w"], 10.0)?;
                let d = parsed.num(1, &["depth", "d"], 10.0)?;
                let h = parsed.num(2, &["height", "h"], 10.0)?;
                let center = parsed.center(3)?;
                require_positive("Box width", w)?;
                require_positive("Box depth", d)?;
                require_positive("Box height", h)?;
                self.meshes.push(make_box(w, d, h, center));
                self.nurbs_solids
                    .push(BrepSolid::box_solid(center, w, d, h));
                Ok(format!("Created Box {w} x {d} x {h}"))
            }
            "cylinder" | "cyl" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let height = parsed.num(1, &["height", "h"], 2.0)?;
                let segments = parsed.segments(2, &["segments", "segment_count"], 32);
                let base = parsed.center(3)?;
                require_positive("Cylinder radius", radius)?;
                require_positive("Cylinder height", height)?;
                self.meshes.push(make_cylinder(radius, height, segments, base));
                self.nurbs_solids
                    .push(BrepSolid::cylinder(base, radius, height));
                Ok(format!("Created Cylinder r={radius} h={height}"))
            }
            "sphere" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let segments = parsed.segments(1, &["segments", "segment_count"], 24);
                let center = parsed.center(2)?;
                require_positive("Sphere radius", radius)?;
                let v_segments = (segments / 2).max(3);
                self.meshes.push(make_sphere(radius, segments, v_segments, center));
                self.nurbs_solids.push(BrepSolid::sphere(center, radius));
                Ok(format!("Created Sphere r={radius}"))
            }
            "cone" => {
                let radius = parsed.num(0, &["radius", "r"], 4.0)?;
                let height = parsed.num(1, &["height", "h"], 10.0)?;
                let segments = parsed.segments(2, &["segments", "segment_count"], 24);
                let base = parsed.center(3)?;
                require_positive("Cone radius", radius)?;
                require_positive("Cone height", height)?;
                self.meshes.push(make_cone(radius, height, segments, base));
                self.nurbs_solids.push(BrepSolid::cone(base, radius, height));
                Ok(format!("Created Cone r={radius} h={height}"))
            }
            "torus" => {
                let major = parsed.num(0, &["major_radius", "major", "r"], 6.0)?;
                let minor = parsed.num(1, &["minor_radius", "minor", "tube_radius"], 1.8)?;
                let u_segments = parsed.segments(2, &["u_segments", "segments"], 28);
                let v_segments = parsed.segments(3, &["v_segments"], 16);
                let center = parsed.center(4)?;
                require_positive("Torus major radius", major)?;
                require_positive("Torus minor radius", minor)?;
                self.meshes
                    .push(make_torus(major, minor, u_segments, v_segments, center));
                self.nurbs_solids
                    .push(BrepSolid::torus(center, major, minor));
                Ok(format!("Created Torus R={major} r={minor}"))
            }
            "plane" => {
                let width = parsed.num(0, &["width", "w"], 20.0)?;
                let depth = parsed.num(1, &["depth", "d"], 20.0)?;
                let center = parsed.center(2)?;
                require_positive("Plane width", width)?;
                require_positive("Plane depth", depth)?;
                self.meshes.push(make_plane_surface(width, depth, center));
                self.nurbs_solids.push(BrepSolid::from_surface(
                    NurbsSurface::plane(
                        Plane::from_origin_normal(center, Vec3::unit_z()),
                        width,
                        depth,
                    ),
                    "Plane",
                ));
                Ok(format!("Created Plane {width} x {depth}"))
            }
            "rectangle" | "rect" => {
                let width = parsed.num(0, &["width", "w"], 10.0)?;
                let depth = parsed.num(1, &["depth", "d"], 10.0)?;
                let center = parsed.center(2)?;
                require_positive("Rectangle width", width)?;
                require_positive("Rectangle depth", depth)?;
                let curve = Curve::rectangle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    width,
                    depth,
                );
                self.curves.push(curve);
                self.nurbs_curves.push(NurbsCurve::rectangle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    width,
                    depth,
                ));
                Ok(format!("Created Rectangle {width} x {depth}"))
            }
            "circle" => {
                // Forms: `Circle <radius> [<center>]` and
                // `Circle <cx,cy,cz> <radius>`.
                let first_is_vec = parsed
                    .pos
                    .first()
                    .map(|t| t.contains(','))
                    .unwrap_or(false);
                let (radius, center, seg_index) = if first_is_vec {
                    let center = parsed.vec_at(0, "Circle center")?;
                    let radius = parsed.num(1, &["radius", "r"], 5.0)?;
                    (radius, center, 2usize)
                } else {
                    let radius = parsed.num(0, &["radius", "r"], 5.0)?;
                    (radius, parsed.center(1)?, 2usize)
                };
                require_positive("Circle radius", radius)?;
                let segments = parsed.segments(seg_index, &["segments", "segment_count"], 32);
                let curve = Curve::circle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    radius,
                    segments,
                );
                self.curves.push(curve);
                self.nurbs_curves.push(NurbsCurve::circle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    radius,
                ));
                Ok(format!("Created Circle r={radius}"))
            }
            "line" => {
                let (start, end) = parse_line(&parsed)?;
                self.curves.push(Curve::line(start, end));
                self.nurbs_curves.push(NurbsCurve::line(start, end));
                Ok("Created Line".to_string())
            }
            "extrudecrv" | "extrudecurve" | "extrude_crv" | "extrude" => {
                let curve = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| "ExtrudeCrv needs a curve; create one with Line/Circle/Rectangle first".to_string())?;
                let direction = parse_extrude_direction(&parsed)?;
                let cap = parse_cap(&parsed);
                let mesh = super::extrusion::world_mesh(&curve, direction, cap)?;
                self.meshes.push(mesh);
                Ok(format!(
                    "Extruded last curve along ({}, {}, {})",
                    direction.x, direction.y, direction.z
                ))
            }
            "pipe" => {
                let curve = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| "Pipe needs a curve; create one with Line/Circle/Rectangle first".to_string())?;
                let radius = parsed.num(0, &["radius", "r"], 0.5)?;
                let segments = parsed.segments(1, &["segments", "segment_count"], 12);
                require_positive("Pipe radius", radius)?;
                let mesh = pipe_curve(&curve, radius, segments, true);
                self.meshes.push(mesh);
                Ok(format!("Created Pipe r={radius} along last curve"))
            }
            "beam" => {
                let (start, end) = parse_line(&parsed)?;
                let width = parsed.num(2, &["width", "w"], 1.0)?;
                let depth = parsed.num(3, &["depth", "d"], 1.0)?;
                let end_width = parsed.num(4, &["end_width", "ew"], 0.0)?;
                let end_depth = parsed.num(5, &["end_depth", "ed"], 0.0)?;
                let mesh = beam_between(start, end, width, depth, end_width, end_depth)
                    .map_err(|e| e.to_string())?;
                self.meshes.push(mesh);
                Ok(format!(
                    "Created Beam ({}, {}, {}) to ({}, {}, {}) {} x {}",
                    start.x, start.y, start.z, end.x, end.y, end.z, width, depth
                ))
            }
            "arcplane" | "arc_plane" => {
                let origin = parsed
                    .vec_arg(Some(0), &["origin", "at", "center", "o"])?
                    .ok_or_else(|| {
                        "ArcPlane usage: ArcPlane ox,oy,oz nx,ny,nz r start_deg end_deg [segments]"
                            .to_string()
                    })?;
                let normal = parsed
                    .vec_arg(Some(1), &["normal", "n", "axis"])?
                    .ok_or_else(|| {
                        "ArcPlane usage: ArcPlane ox,oy,oz nx,ny,nz r start_deg end_deg [segments]"
                            .to_string()
                    })?;
                let radius = parsed.num(2, &["radius", "r"], f64::NAN)?;
                if !radius.is_finite() {
                    return Err(
                        "ArcPlane usage: ArcPlane ox,oy,oz nx,ny,nz r start_deg end_deg [segments]"
                            .to_string(),
                    );
                }
                let start_deg = parsed.num(3, &["start", "start_deg", "from"], 0.0)?;
                let end_deg = parsed.num(4, &["end", "end_deg", "to"], 90.0)?;
                let segments = parsed.segments(5, &["segments", "segment_count"], 32);
                let curve = Curve::arc_on_plane(
                    Plane::from_origin_normal(origin, normal),
                    radius,
                    start_deg,
                    end_deg,
                    segments,
                )
                .map_err(|e| e.to_string())?;
                self.curves.push(curve);
                self.nurbs_curves.push(NurbsCurve::arc(
                    Plane::from_origin_normal(origin, normal),
                    radius,
                    start_deg,
                    end_deg,
                ));
                Ok(format!(
                    "Created ArcPlane r={radius} from {start_deg} to {end_deg} degrees"
                ))
            }
            "sweeprect" | "sweep_rect" => {
                let curve = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| "SweepRect needs a curve; create one with Line/ArcPlane/Circle first".to_string())?;
                let width = parsed.num(0, &["width", "w"], 1.0)?;
                let depth = parsed.num(1, &["depth", "d"], 1.0)?;
                let up = parsed
                    .vec_arg(Some(2), &["up", "up_hint", "hint", "direction"])?
                    .unwrap_or(Vec3::unit_z());
                let mesh = sweep_rect_along_curve(&curve, width, depth, up)
                    .map_err(|e| e.to_string())?;
                self.meshes.push(mesh);
                Ok(format!("Swept {width} x {depth} rectangle along last curve"))
            }
            "arraypolar" | "array_polar" => {
                let count_value = parsed.num(0, &["count", "n"], f64::NAN)?;
                if !count_value.is_finite() || count_value < 1.0 {
                    return Err("ArrayPolar usage: ArrayPolar <count> [total_deg]".to_string());
                }
                let count = count_value as usize;
                let total_deg = parsed.num(1, &["total", "total_deg", "angle", "degrees"], 360.0)?;
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "ArrayPolar needs a mesh; create one first".to_string())?;
                let merged = polar_array(&source, count, Vec3::zero(), total_deg);
                if let Some(last) = self.meshes.last_mut() {
                    *last = merged;
                }
                Ok(format!(
                    "Created polar array of {count} copies over {total_deg} degrees"
                ))
            }
            "arraylinear" | "array_linear" => {
                let count_value = parsed.num(0, &["count", "n"], f64::NAN)?;
                if !count_value.is_finite() || count_value < 1.0 {
                    return Err("ArrayLinear usage: ArrayLinear <count> dx,dy,dz".to_string());
                }
                let count = count_value as usize;
                let step = parsed
                    .vec_arg(Some(1), &["step", "offset", "delta", "by"])?
                    .ok_or_else(|| "ArrayLinear usage: ArrayLinear <count> dx,dy,dz".to_string())?;
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "ArrayLinear needs a mesh; create one first".to_string())?;
                let merged = linear_array(&source, count, step);
                if let Some(last) = self.meshes.last_mut() {
                    *last = merged;
                }
                Ok(format!(
                    "Created linear array of {count} copies stepping ({}, {}, {})",
                    step.x, step.y, step.z
                ))
            }
            "duplicate" | "copy" => {
                let mesh = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "Copy needs a mesh; create one first".to_string())?;
                let name = mesh.name.clone();
                self.meshes.push(mesh);
                Ok(format!("Duplicated last mesh '{name}'"))
            }
            "move" | "translate" => {
                let delta = parse_move_delta(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        mesh.translate(delta);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let moved = solid.translate(delta);
                        *solid = moved;
                    }
                    self.map_last_subd_if_display_is_last(|p| p + delta);
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = curve.translate(delta);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let moved = nurbs.translate(delta);
                        *nurbs = moved;
                    }
                } else {
                    return Err("Move: nothing to move (document is empty)".to_string());
                }
                Ok(format!(
                    "Moved by ({}, {}, {})",
                    delta.x, delta.y, delta.z
                ))
            }
            "rotate" | "rot" | "rotate3d" => {
                let (axis, degrees, center) = parse_rotate(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        rotate_mesh(mesh, axis, degrees, center);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let rotated = solid.rotate_axis(center, axis, degrees);
                        *solid = rotated;
                    }
                    let radians = degrees.to_radians();
                    self.map_last_subd_if_display_is_last(|p| {
                        (p - center).rotate_axis(axis, radians) + center
                    });
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = rotate_curve(curve, axis, degrees, center);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let rotated = nurbs.rotate_axis(center, axis, degrees);
                        *nurbs = rotated;
                    }
                } else {
                    return Err("Rotate: nothing to rotate (document is empty)".to_string());
                }
                Ok(format!("Rotated {degrees} degrees"))
            }
            "scale" => {
                let (factor, center) = parse_scale(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        mesh.scale(factor, center);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let scaled = solid.scale(factor, center);
                        *solid = scaled;
                    }
                    self.map_last_subd_if_display_is_last(|p| {
                        let d = p - center;
                        center + Vec3::new(d.x * factor.x, d.y * factor.y, d.z * factor.z)
                    });
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = curve.scale(factor, center);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let scaled = nurbs.scale(factor, center);
                        *nurbs = scaled;
                    }
                } else {
                    return Err("Scale: nothing to scale (document is empty)".to_string());
                }
                Ok(format!(
                    "Scaled by ({}, {}, {})",
                    factor.x, factor.y, factor.z
                ))
            }
            "mirror" | "flip" => {
                let (origin, normal) = parse_mirror(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        let source = mesh.clone();
                        *mesh = mirror_mesh(&source, origin, normal);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let mirrored = mirror_brep_solid(solid, origin, normal);
                        *solid = mirrored;
                    }
                    self.map_last_subd_if_display_is_last(|p| mirror_point(p, origin, normal));
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = mirror_curve(curve, origin, normal);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let mirrored = mirror_nurbs_curve(nurbs, origin, normal);
                        *nurbs = mirrored;
                    }
                } else {
                    return Err("Mirror: nothing to mirror (document is empty)".to_string());
                }
                Ok("Mirrored last object".to_string())
            }
            "pushpull" | "push_pull" => {
                let tri = parsed.tri_index(0)?;
                let distance = parsed.num(1, &["distance", "dist", "d"], f64::NAN)?;
                if !distance.is_finite() {
                    return Err(
                        "PushPull usage: PushPull <tri_idx> <dist> [extrude|extend]".to_string(),
                    );
                }
                let extrude = !parsed.has_token(&["extend"]);
                let mesh = self
                    .meshes
                    .iter_mut()
                    .rev()
                    .find(|m| tri < m.triangle_count())
                    .ok_or_else(|| {
                        format!("PushPull: triangle index {tri} out of range (no mesh has it)")
                    })?;
                let region = extract_coplanar_face_region(mesh, tri, 5.0)
                    .ok_or_else(|| format!("PushPull: triangle {tri} is degenerate"))?;
                let result =
                    try_push_pull_face_region(mesh, &region.triangle_indices, distance, extrude)
                        .map_err(|message| format!("PushPull: {message}"))?;
                *mesh = result;
                Ok(format!(
                    "PushPull triangle {tri} by {distance} ({})",
                    if extrude { "extrude" } else { "extend" }
                ))
            }
            "inset" => {
                let (tri, ratio) = parsed.inset_args()?;
                let mesh = self.meshes.last_mut().ok_or("Inset: no mesh")?;
                if tri >= mesh.triangle_count() {
                    return Err(format!("Inset: triangle {tri} out of range on last mesh"));
                }
                let region = extract_coplanar_face_region(mesh, tri, 5.0)
                    .ok_or_else(|| format!("Inset: triangle {tri} is degenerate"))?;
                let result = inset_face_region(mesh, &region.triangle_indices, ratio);
                *mesh = result;
                Ok(format!("Inset triangle {tri} by {ratio}"))
            }
            "subdbox" | "subd_box" => {
                let w = parsed.num(0, &["width", "w"], 2.0)?;
                let d = parsed.num(1, &["depth", "d"], 2.0)?;
                let h = parsed.num(2, &["height", "h"], 2.0)?;
                require_positive("SubDBox width", w)?;
                require_positive("SubDBox depth", d)?;
                require_positive("SubDBox height", h)?;
                let sx = subd_seg(&parsed, 3, &["sx", "seg_x", "segments_x"], 1)?;
                let sy = subd_seg(&parsed, 4, &["sy", "seg_y", "segments_y"], 1)?;
                let sz = subd_seg(&parsed, 5, &["sz", "seg_z", "segments_z"], 1)?;
                let mesh = SubDMesh::subd_box(Vec3::zero(), w, d, h, sx, sy, sz);
                self.push_subd_mesh(mesh);
                Ok(format!("Created SubDBox {w} x {d} x {h} ({sx} x {sy} x {sz})"))
            }
            "subdsphere" | "subd_sphere" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                require_positive("SubDSphere radius", radius)?;
                self.push_subd_mesh(SubDMesh::subd_sphere(Vec3::zero(), radius));
                Ok(format!("Created SubDSphere r={radius}"))
            }
            "subdcylinder" | "subd_cylinder" | "subdcyl" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let height = parsed.num(1, &["height", "h"], 2.0)?;
                require_positive("SubDCylinder radius", radius)?;
                require_positive("SubDCylinder height", height)?;
                let sides = subd_seg(&parsed, 2, &["sides", "segments", "segment_count"], 12)?;
                let height_segs = subd_seg(&parsed, 3, &["height_segs", "z_segs"], 1)?;
                self.push_subd_mesh(SubDMesh::subd_cylinder(
                    Vec3::zero(),
                    radius,
                    height,
                    sides,
                    height_segs,
                ));
                Ok(format!("Created SubDCylinder r={radius} h={height} sides={sides}"))
            }
            "subdtorus" | "subd_torus" => {
                let major = parsed.num(0, &["major_radius", "major", "r"], 3.0)?;
                let minor = parsed.num(1, &["minor_radius", "minor", "tube_radius"], 1.0)?;
                require_positive("SubDTorus major radius", major)?;
                require_positive("SubDTorus minor radius", minor)?;
                let u_segs = subd_seg(&parsed, 2, &["u", "u_segs", "segments"], 12)?;
                let v_segs = subd_seg(&parsed, 3, &["v", "v_segs"], 8)?;
                self.push_subd_mesh(SubDMesh::subd_torus(
                    Vec3::zero(),
                    major,
                    minor,
                    u_segs,
                    v_segs,
                ));
                Ok(format!("Created SubDTorus R={major} r={minor}"))
            }
            "subdplane" | "subd_plane" => {
                let width = parsed.num(0, &["width", "w"], 4.0)?;
                let depth = parsed.num(1, &["depth", "d"], 4.0)?;
                require_positive("SubDPlane width", width)?;
                require_positive("SubDPlane depth", depth)?;
                let sx = subd_seg(&parsed, 2, &["sx", "seg_x", "segments_x"], 1)?;
                let sy = subd_seg(&parsed, 3, &["sy", "seg_y", "segments_y"], 1)?;
                self.push_subd_mesh(SubDMesh::subd_plane(Vec3::zero(), width, depth, sx, sy));
                Ok(format!("Created SubDPlane {width} x {depth} ({sx} x {sy})"))
            }
            "subdsubdivide" | "subd_subdivide" => {
                let levels_value = parsed.num(0, &["levels", "level"], 1.0)?;
                if !levels_value.is_finite() || levels_value < 0.0 {
                    return Err("SubDSubdivide usage: SubDSubdivide [levels]".to_string());
                }
                // `subdivide_cage` clamps levels to 1..=3 and permanently
                // refines the control cage (not just the display mesh).
                let levels = levels_value as usize;
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDSubdivide needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let subdivided = subdivide_cage(&current, levels);
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = subdivided;
                }
                self.refresh_last_subd_display();
                Ok(format!("Subdivided last SubD mesh {levels} level(s)"))
            }
            "subdextrude" | "subd_extrude" => {
                let face = parsed.tri_index(0)?;
                let distance = parsed.num(1, &["distance", "dist", "d"], f64::NAN)?;
                if !distance.is_finite() {
                    return Err("SubDExtrude usage: SubDExtrude <face_idx> <dist>".to_string());
                }
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDExtrude needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                self.check_subd_extrude_display(&current)?;
                let result = current
                    .extrude_faces(&[face], distance)
                    .map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("SubDExtruded face {face} of last SubD mesh by {distance}"))
            }
            "subdinset" | "subd_inset" => {
                let face = parsed.tri_index(0)?;
                let ratio_raw = parsed.num(1, &["ratio", "amount", "inset"], f64::NAN)?;
                if !ratio_raw.is_finite() {
                    return Err("SubDInset usage: SubDInset <face_idx> <ratio>".to_string());
                }
                let ratio = if ratio_raw > 1.0 {
                    ratio_raw / 100.0
                } else {
                    ratio_raw
                };
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDInset needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let result = current
                    .inset_faces(&[face], ratio)
                    .map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("SubDInset face {face} of last SubD mesh by {ratio}"))
            }
            "subdcrease" | "subd_crease" | "crease" => {
                // Forms: `SubDCrease [weight]` (every edge of face 0, or
                // of `face=<idx>`, default weight 2.0), `SubDCrease
                // <a>,<b> [weight]`, and the legacy `SubDCrease <v0> <v1>
                // [sharpness]` / `v0=<a> v1=<b> [weight]` single-edge forms.
                const USAGE: &str = "SubDCrease usage: SubDCrease [weight] | SubDCrease <v0> <v1> [sharpness] | SubDCrease face=<idx> [weight]";
                let kv_weight = kv_num(&parsed, &["weight", "sharpness", "sharp"])?;
                let v0_kv = kv_num(&parsed, &["v0", "a"])?;
                let v1_kv = kv_num(&parsed, &["v1", "b"])?;
                let mut edges: Vec<(usize, usize)> = Vec::new();
                let mut face_edges: Option<usize> = None;
                let weight: f64;
                if v0_kv.is_some() || v1_kv.is_some() {
                    let (a, b) = match (v0_kv, v1_kv) {
                        (Some(a), Some(b)) => (a, b),
                        _ => return Err(USAGE.to_string()),
                    };
                    edges.push((subd_index(a, "SubDCrease v0")?, subd_index(b, "SubDCrease v1")?));
                    weight = match (kv_weight, parsed.pos.first()) {
                        (Some(w), _) => w,
                        (None, Some(token)) if !token.contains(',') => {
                            parse_f64(token, "SubDCrease weight")?
                        }
                        (None, _) => 1.0,
                    };
                    if parsed.pos.len() > 1 {
                        return Err(USAGE.to_string());
                    }
                } else if parsed.pos.len() >= 2 && !parsed.pos[0].contains(',') {
                    if parsed.pos.len() > 3 {
                        return Err(USAGE.to_string());
                    }
                    let a = parse_f64(&parsed.pos[0], "SubDCrease v0")?;
                    let b = parse_f64(&parsed.pos[1], "SubDCrease v1")?;
                    edges.push((subd_index(a, "SubDCrease v0")?, subd_index(b, "SubDCrease v1")?));
                    weight = match (kv_weight, parsed.pos.get(2)) {
                        (Some(w), _) => w,
                        (None, Some(token)) => parse_f64(token, "SubDCrease weight")?,
                        (None, None) => 1.0,
                    };
                } else {
                    // No explicit edge indices: all edges of the chosen face.
                    let face_value = kv_num(&parsed, &["face", "face_idx"])?;
                    face_edges = Some(match face_value {
                        Some(v) => subd_index(v, "SubDCrease face")?,
                        None => 0,
                    });
                    if let Some(first) = parsed.pos.first() {
                        if first.contains(',') {
                            if parsed.pos.len() > 2 {
                                return Err(USAGE.to_string());
                            }
                            edges.push(parse_vertex_pair(first, USAGE)?);
                            face_edges = None;
                            weight = match (kv_weight, parsed.pos.get(1)) {
                                (Some(w), _) => w,
                                (None, Some(token)) => parse_f64(token, "SubDCrease weight")?,
                                (None, None) => 2.0,
                            };
                        } else {
                            if parsed.pos.len() > 1 {
                                return Err(USAGE.to_string());
                            }
                            weight = match kv_weight {
                                Some(w) => w,
                                None => parse_f64(first, "SubDCrease weight")?,
                            };
                        }
                    } else {
                        weight = kv_weight.unwrap_or(2.0);
                    }
                }
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDCrease needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    if let Some(face_idx) = face_edges {
                        let face = subd.faces.get(face_idx).cloned().ok_or_else(|| {
                            format!("SubDCrease: invalid face index {face_idx}")
                        })?;
                        if face.len() < 2 {
                            return Err(format!("SubDCrease: degenerate face {face_idx}"));
                        }
                        for i in 0..face.len() {
                            edges.push((face[i], face[(i + 1) % face.len()]));
                        }
                    }
                    crease_edges(subd, &edges, weight);
                }
                let edge_count = edges.len();
                self.refresh_last_subd_display();
                Ok(format!(
                    "SubDCreased {edge_count} edge(s) of last SubD mesh with weight {weight}"
                ))
            }
            "subdremovecrease" | "subd_remove_crease" | "removecrease" | "remove_crease" => {
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDRemoveCrease needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    remove_all_creases(subd);
                }
                self.refresh_last_subd_display();
                Ok("Removed all creases from last SubD mesh".to_string())
            }
            "subdscaleface" | "subd_scale_face" | "scaleface" | "scale_face" => {
                let face = subd_face_arg(&parsed)?;
                let kv_factor = kv_num(&parsed, &["factor", "scale", "f"])?;
                let factor = if let Some(f) = kv_factor {
                    f
                } else if parsed.pos.len() == 1
                    && kv_num(&parsed, &["face", "face_idx", "tri", "triangle", "index"])?
                        .is_some()
                {
                    // `SubDScaleFace <factor> face=<idx>`.
                    parse_f64(&parsed.pos[0], "SubDScaleFace factor")?
                } else {
                    parsed.num(1, &["factor", "scale", "f"], 0.6)?
                };
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDScaleFace needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    scale_face(subd, face, factor)?;
                }
                self.refresh_last_subd_display();
                Ok(format!(
                    "Scaled face {face} of last SubD mesh by {factor}"
                ))
            }
            "subddeleteface" | "subd_delete_face" | "deleteface" | "delete_face" => {
                let face = subd_face_arg(&parsed)?;
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDDeleteFace needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    delete_face(subd, face)?;
                }
                self.refresh_last_subd_display();
                Ok(format!("Deleted face {face} of last SubD mesh"))
            }
            "subdreflect" | "subd_reflect" => {
                let normal = if let Some(value) = parsed.kv.get("axis") {
                    axis_from_word(value).ok_or_else(|| {
                        format!("SubDReflect axis must be x/y/z, got '{value}'")
                    })?
                } else {
                    let word = parsed.pos.first().map(|t| t.to_ascii_lowercase());
                    match word.as_deref() {
                        Some("y") => Vec3::unit_y(),
                        Some("z") => Vec3::unit_z(),
                        _ => Vec3::unit_x(),
                    }
                };
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDReflect needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let plane = Plane::from_origin_normal(Vec3::zero(), normal);
                let result = current.reflect(plane).map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok("Reflected last SubD mesh".to_string())
            }
            "subdtab" | "subd_tab" | "togglesubd" | "toggle_subd" => {
                self.subd_smooth = !self.subd_smooth;
                self.refresh_last_subd_display();
                Ok(format!(
                    "SubD display mode: {}",
                    if self.subd_smooth { "Smooth" } else { "Box" }
                ))
            }
            "tonurbs" | "to_nurbs" | "subdtonurbs" => {
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "ToNURBS needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let name = current.name.clone();
                let patches = current.to_nurbs_patches();
                let mut faces = Vec::new();
                for patch in &patches {
                    if patch.len() != 4 || patch.iter().any(|row| row.len() != 4) {
                        continue;
                    }
                    let mut control_points = Vec::with_capacity(16);
                    for row in patch {
                        for &point in row {
                            control_points.push(ControlPoint::unweighted(point));
                        }
                    }
                    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
                    if let Ok(surface) =
                        NurbsSurface::new(3, 3, knots.clone(), knots, 4, 4, control_points)
                    {
                        faces.push(BrepFace::new(surface));
                    }
                }
                if faces.is_empty() {
                    return Err("ToNURBS: last SubD mesh produced no NURBS patches".to_string());
                }
                let face_count = faces.len();
                self.nurbs_solids
                    .push(BrepSolid::join(faces, format!("{name} ToNURBS")));
                Ok(format!(
                    "Converted last SubD mesh '{name}' to NURBS ({face_count} patches)"
                ))
            }
            "booleanunion" | "union" | "csgunion" | "meshbooleanunion" | "mesh_boolean_union" => {
                self.apply_boolean(&parsed, "BooleanUnion", "union", csg_union)
            }
            "booleandifference" | "diff" | "subtract" | "csgdiff" | "meshbooleandifference"
            | "mesh_boolean_difference" => {
                self.apply_boolean(&parsed, "BooleanDifference", "difference", csg_difference)
            }
            "booleanintersection" | "intersect" | "csgintersect" | "meshbooleanintersection"
            | "mesh_boolean_intersection" => {
                self.apply_boolean(
                    &parsed,
                    "BooleanIntersection",
                    "intersection",
                    csg_intersection,
                )
            }
            "filletedge" | "fillet_edge" | "fillet" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let segments = (parsed.num(1, &["segments", "segment_count"], 3.0)? as usize)
                    .clamp(1, 16);
                require_positive("FilletEdge radius", radius)?;
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "FilletEdge needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let name = mesh.name.clone();
                let before = mesh.triangle_count();
                let result = fillet_mesh_edges(mesh, radius, segments);
                let after = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "Filleted edges of '{name}' r={radius} segments={segments}: {before} -> {after} triangles"
                ))
            }
            "chamferedge" | "chamfer_edge" | "chamfer" => {
                let distance = parsed.num(0, &["distance", "dist", "d"], 1.0)?;
                require_positive("ChamferEdge distance", distance)?;
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "ChamferEdge needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let name = mesh.name.clone();
                let before = mesh.triangle_count();
                let result = chamfer_mesh_edges(mesh, distance);
                let after = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "Chamfered edges of '{name}' distance={distance}: {before} -> {after} triangles"
                ))
            }
            "shell" | "shellsolid" | "shell_solid" => {
                let thickness = parsed.num(0, &["thickness", "t", "distance", "d"], 0.5)?;
                require_positive("Shell thickness", thickness)?;
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "Shell needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let name = mesh.name.clone();
                let before = mesh.triangle_count();
                let result = shell_mesh(mesh, thickness);
                let after = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "Shelled '{name}' thickness={thickness}: {before} -> {after} triangles"
                ))
            }
            "wirecut" | "wire_cut" => {
                let wire = self.curves.last().cloned().ok_or_else(|| {
                    "WireCut needs a wire curve; create one with Rectangle/Circle first".to_string()
                })?;
                let mesh = self.meshes.last().cloned().ok_or_else(|| {
                    "WireCut needs a mesh; create one first".to_string()
                })?;
                let base = if mesh.name.trim().is_empty() {
                    "WireCut".to_string()
                } else {
                    mesh.name.clone()
                };
                let (mut inside, mut outside) = wire_cut(&mesh, &wire);
                if inside.triangle_count() == 0 {
                    return Err(
                        "WireCut: the wire does not cut the mesh (no inside piece)".to_string(),
                    );
                }
                inside.name = format!("{base}_inside");
                outside.name = format!("{base}_outside");
                self.meshes.pop();
                let mut parts: Vec<String> = Vec::new();
                if outside.triangle_count() > 0 {
                    parts.push(format!("outside '{}'", outside.name));
                    self.meshes.push(outside);
                }
                parts.push(format!("inside '{}'", inside.name));
                self.meshes.push(inside);
                Ok(format!("WireCut split '{base}' into {}", parts.join(" + ")))
            }
            "booleansplit" | "boolean_split" => {
                let (index_a, index_b) = explicit_split_operands(&self.meshes, &parsed)?;
                // These authorities have no reliable mesh ownership IDs.
                // A mesh-only mutation could leave stale exact STEP geometry.
                if !self.nurbs_solids.is_empty() || !self.subd_meshes.is_empty() {
                    return Err("BooleanSplit: exact or SubD authority cannot be updated safely; no geometry changed".into());
                }
                let mesh_a = &self.meshes[index_a];
                let mesh_b = &self.meshes[index_b];
                if [mesh_a, mesh_b].iter().any(|mesh| {
                    self.hidden.contains(&mesh.id) || self.locked.contains(&mesh.id)
                        || self.groups.values().any(|members| members.contains(&mesh.id))
                        || self.block_instances.iter().any(|instance| instance.members.contains(&mesh.id))
                        || self.layers.iter().any(|layer| layer.name.eq_ignore_ascii_case(&mesh.layer) && (!layer.visible || layer.locked))
                }) {
                    return Err("BooleanSplit: operands must be visible, unlocked, and standalone; no geometry changed".into());
                }
                if [mesh_a, mesh_b].iter().any(|mesh| !mesh.vertex_colors.is_empty() || mesh.heatmap_meta.is_some()) {
                    return Err("BooleanSplit: per-vertex colors or heatmap data cannot be preserved; no geometry changed".into());
                }
                let (outside, inside) = super::boolean_split::certified_box_split(mesh_a, mesh_b)
                    .ok_or_else(|| "BooleanSplit: cannot verify two closed parts of one axis-aligned split; no geometry changed".to_string())?;
                if outside.id == inside.id || self.split_output_id_reserved(&outside.id)
                    || self.split_output_id_reserved(&inside.id)
                {
                    return Err("BooleanSplit: result identity collision; no geometry changed".into());
                }
                let replaced = [mesh_a.id.clone(), mesh_b.id.clone()];
                // Stage both outputs and edited references before replacing the model.
                let message = format!("BooleanSplit: two verified closed pieces '{}' and '{}'; replaced both operands", outside.name, inside.name);
                let next = self.meshes.iter().enumerate()
                    .filter(|(i, _)| *i != index_a && *i != index_b)
                    .map(|(_, mesh)| mesh.clone()).chain([outside, inside]).collect();
                self.meshes = next;
                self.selection.retain(|reference| !replaced.contains(reference));
                Ok(message)
            }
            "cap" | "capholes" | "cap_holes" => {
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "Cap needs a mesh; create one first".to_string()
                })?;
                let name = mesh.name.clone();
                let before = mesh.triangle_count();
                let result = cap_planar_mesh_holes(mesh);
                let after = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "Capped planar holes of '{name}': {before} -> {after} triangles"
                ))
            }
            "mergecoplanar" | "merge_coplanar" | "mergeallcoplanarfaces" | "mergefaces"
            | "merge_faces" => {
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "MergeCoplanar needs a mesh; create one first".to_string()
                })?;
                let name = mesh.name.clone();
                let before = mesh.triangle_count();
                let result = merge_all_coplanar_faces(mesh);
                let after = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "Merged coplanar faces of '{name}': {before} -> {after} triangles"
                ))
            }
            "sliceplane" | "splitplane" | "clipplane" => {
                let (origin, normal, cap) = parse_slice_plane(&parsed)?;
                let index = self.meshes.len().checked_sub(1).ok_or_else(|| {
                    "SlicePlane needs a mesh; create one first".to_string()
                })?;
                let source = self.meshes[index].clone();
                if source.triangle_count() == 0 {
                    return Err("SlicePlane: target mesh has no triangles".to_string());
                }
                let base_name = if source.name.trim().is_empty() {
                    "Mesh".to_string()
                } else {
                    source.name.clone()
                };
                let (mut front, mut back) =
                    split_mesh_by_plane(&source, origin, normal, cap);
                front.name = format!("{base_name}_front");
                back.name = format!("{base_name}_back");
                let mut parts: Vec<String> = Vec::new();
                let mut replacements: Vec<TriMesh> = Vec::new();
                if front.triangle_count() > 0 {
                    parts.push(format!("front '{}'", front.name));
                    replacements.push(front);
                }
                if back.triangle_count() > 0 {
                    parts.push(format!("back '{}'", back.name));
                    replacements.push(back);
                }
                if replacements.is_empty() {
                    return Err(
                        "SlicePlane: plane does not cut the target mesh (both halves empty)"
                            .to_string(),
                    );
                }
                self.meshes.remove(index);
                self.meshes.extend(replacements);
                Ok(format!(
                    "SlicePlane split '{base_name}' into {} (cap={cap})",
                    parts.join(" + ")
                ))
            }
            "setmaterial" | "material" | "pbr" => {
                let red = parsed.num(0, &["red", "r"], f64::NAN)?;
                let green = parsed.num(1, &["green", "g"], f64::NAN)?;
                let blue = parsed.num(2, &["blue", "b"], f64::NAN)?;
                if !red.is_finite() || !green.is_finite() || !blue.is_finite() {
                    return Err(
                        "SetMaterial usage: SetMaterial <r> <g> <b> [opacity] [roughness] [metalness]"
                            .to_string(),
                    );
                }
                for (label, value) in [("red", red), ("green", green), ("blue", blue)] {
                    if !(0.0..=255.0).contains(&value) {
                        return Err(format!(
                            "SetMaterial {label} must be in 0..=255, got {value}"
                        ));
                    }
                }
                let opacity = parsed.num(3, &["opacity", "alpha", "a"], 1.0)? as f32;
                let roughness = parsed.num(4, &["roughness"], 0.55)? as f32;
                let metalness = parsed.num(5, &["metalness", "metallic"], 0.0)? as f32;
                let color = [red as u8, green as u8, blue as u8];
                // `SceneDoc` has no selection list: like Move/Rotate/Scale,
                // the target is the last mesh.
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "SetMaterial needs a mesh; create one first".to_string()
                })?;
                let name = mesh.name.clone();
                let mut updated = mesh.clone().with_pbr(opacity, roughness, metalness);
                updated.color = color;
                *mesh = updated;
                Ok(format!(
                    "SetMaterial on '{name}': color {:?} opacity {} roughness {} metalness {}",
                    mesh.color, mesh.opacity, mesh.roughness, mesh.metalness
                ))
            }
            "selall" | "sel_all" | "selectall" | "select_all" => {
                self.selection = self.all_refs();
                Ok(format!("Selected {} object(s)", self.selection.len()))
            }
            "selcrv" | "sel_crv" | "selcurves" | "sel_curves" => {
                self.selection = (0..self.curves.len())
                    .map(|index| format!("curve:{index}"))
                    .collect();
                Ok(format!("Selected {} curve(s)", self.selection.len()))
            }
            "sellayer" | "sel_layer" => {
                let layer = parsed
                    .pos
                    .first()
                    .cloned()
                    .or_else(|| parsed.kv.get("layer").cloned())
                    .or_else(|| parsed.kv.get("name").cloned())
                    .ok_or_else(|| "SelLayer usage: SelLayer <layer>".to_string())?;
                self.selection = self
                    .meshes
                    .iter()
                    .filter(|mesh| mesh.layer.eq_ignore_ascii_case(&layer))
                    .map(|mesh| mesh.id.clone())
                    .collect();
                Ok(format!(
                    "Selected {} object(s) on layer '{layer}'",
                    self.selection.len()
                ))
            }
            "selname" | "sel_name" => {
                let mut patterns: Vec<String> = parsed.pos.clone();
                if let Some(name) = parsed.kv.get("name").or_else(|| parsed.kv.get("pattern")) {
                    patterns.push(name.clone());
                }
                if patterns.is_empty() {
                    return Err("SelName usage: SelName <pattern> [pattern...]".to_string());
                }
                self.selection = self
                    .meshes
                    .iter()
                    .filter(|mesh| {
                        patterns.iter().any(|pattern| {
                            wildcard_match(pattern, &mesh.name)
                                || id_matches(pattern, &mesh.id)
                        })
                    })
                    .map(|mesh| mesh.id.clone())
                    .collect();
                Ok(format!(
                    "Selected {} object(s) matching {}",
                    self.selection.len(),
                    patterns.join(", ")
                ))
            }
            "group" => {
                let targets = self.target_refs();
                if targets.is_empty() {
                    return Err(
                        "Group needs objects; create or select something first".to_string()
                    );
                }
                let name = parsed
                    .pos
                    .first()
                    .cloned()
                    .or_else(|| parsed.kv.get("name").cloned())
                    .unwrap_or_else(|| next_group_name(&self.groups));
                let entry = self.groups.entry(name.clone()).or_default();
                for reference in targets {
                    if !entry.contains(&reference) {
                        entry.push(reference);
                    }
                }
                let count = self.groups[&name].len();
                Ok(format!("Group '{name}' has {count} member(s)"))
            }
            "ungroup" => {
                let names: Vec<String> = if let Some(name) = parsed.pos.first() {
                    vec![name.clone()]
                } else if !self.selection.is_empty() {
                    self.groups
                        .iter()
                        .filter(|(_, members)| {
                            members.iter().any(|member| self.selection.contains(member))
                        })
                        .map(|(name, _)| name.clone())
                        .collect()
                } else {
                    return Err(
                        "Ungroup usage: Ungroup <group> (or select group members first)"
                            .to_string(),
                    );
                };
                if names.is_empty() {
                    return Err("Ungroup: no group matches the selection".to_string());
                }
                let mut removed = Vec::new();
                for name in names {
                    let key = self
                        .groups
                        .keys()
                        .find(|key| key.eq_ignore_ascii_case(&name))
                        .cloned()
                        .ok_or_else(|| format!("Ungroup: no group named '{name}'"))?;
                    self.groups.remove(&key);
                    removed.push(key);
                }
                Ok(format!("Ungrouped {}", removed.join(", ")))
            }
            "block" => {
                let name = parsed
                    .pos
                    .first()
                    .cloned()
                    .or_else(|| parsed.kv.get("name").cloned())
                    .unwrap_or_else(|| next_block_name(&self.blocks));
                if self.blocks.contains_key(&name) {
                    return Err(format!("Block '{name}' already exists; use another name"));
                }
                let targets = self.target_refs();
                if targets.is_empty() {
                    return Err(
                        "Block needs objects; create or select something first".to_string()
                    );
                }
                let (mut mesh_indices, curve_indices) = self.resolve_refs(&targets);
                let mut refs: Vec<String> = mesh_indices
                    .iter()
                    .map(|&index| self.meshes[index].id.clone())
                    .collect();
                refs.extend(
                    curve_indices
                        .iter()
                        .map(|&index| format!("curve:{index}")),
                );
                let definition = BlockDef {
                    name: name.clone(),
                    meshes: mesh_indices
                        .iter()
                        .map(|&index| self.meshes[index].clone())
                        .collect(),
                    curves: curve_indices
                        .iter()
                        .map(|&index| self.curves[index].clone())
                        .collect(),
                };
                mesh_indices.sort_unstable();
                for &index in mesh_indices.iter().rev() {
                    self.meshes.remove(index);
                }
                self.remove_curves(&curve_indices);
                self.forget_refs(&refs);
                let count = definition.meshes.len() + definition.curves.len();
                self.blocks.insert(name.clone(), definition);
                Ok(format!("Created block '{name}' with {count} object(s)"))
            }
            "insert" | "insertblock" | "insert_block" => {
                let name = parsed
                    .pos
                    .first()
                    .cloned()
                    .or_else(|| {
                        parsed
                            .kv
                            .get("name")
                            .or_else(|| parsed.kv.get("block"))
                            .cloned()
                    })
                    .or_else(|| self.blocks.keys().last().cloned())
                    .ok_or_else(|| "Insert usage: Insert <block> [x,y,z] [scale]".to_string())?;
                let definition = self.blocks.get(&name).cloned().ok_or_else(|| {
                    format!("Insert: no block named '{name}' (create one with Block first)")
                })?;
                let offset = parsed
                    .vec_arg(
                        Some(1),
                        &["at", "origin", "offset", "position", "base"],
                    )?
                    .unwrap_or(Vec3::zero());
                let mut scale = parsed.num(2, &["scale", "factor", "s"], 1.0)?;
                if parsed.pos.len() == 2 && !parsed.pos[1].contains(',') {
                    scale = parse_f64(&parsed.pos[1], "Insert scale")?;
                }
                require_positive("Insert scale", scale)?;
                let instance_index = self.block_instances.len();
                let mut members = Vec::new();
                for mesh in definition.meshes.iter().cloned() {
                    let mut mesh = mesh;
                    mesh.id = format!("{}-inst{instance_index}", mesh.id);
                    if offset != Vec3::zero() {
                        mesh.translate(offset);
                    }
                    if scale != 1.0 {
                        mesh.scale(Vec3::new(scale, scale, scale), Vec3::zero());
                    }
                    members.push(mesh.id.clone());
                    self.meshes.push(mesh);
                }
                for curve in definition.curves.iter().cloned() {
                    let mut curve = curve;
                    if offset != Vec3::zero() {
                        curve = curve.translate(offset);
                    }
                    if scale != 1.0 {
                        curve = curve.scale(Vec3::new(scale, scale, scale), Vec3::zero());
                    }
                    members.push(format!("curve:{}", self.curves.len()));
                    self.curves.push(curve);
                }
                let count = members.len();
                self.block_instances.push(BlockInstance {
                    name: name.clone(),
                    members,
                });
                Ok(format!(
                    "Inserted block '{name}' as instance {instance_index} ({count} object(s))"
                ))
            }
            "explodeblock" | "explode_block" | "explode" => {
                if self.block_instances.is_empty() {
                    return Err("ExplodeBlock: no inserted block instances".to_string());
                }
                let which = match parsed.pos.first() {
                    Some(token) => {
                        if let Ok(index) = token.parse::<usize>() {
                            if index >= self.block_instances.len() {
                                return Err(format!(
                                    "ExplodeBlock: instance index {index} out of range ({} instance(s))",
                                    self.block_instances.len()
                                ));
                            }
                            index
                        } else {
                            self.block_instances
                                .iter()
                                .rposition(|instance| instance.name.eq_ignore_ascii_case(token))
                                .ok_or_else(|| {
                                    format!("ExplodeBlock: no instance of block '{token}'")
                                })?
                        }
                    }
                    None => self.block_instances.len() - 1,
                };
                let instance = self.block_instances.remove(which);
                Ok(format!(
                    "Exploded block instance '{}' #{} ({} object(s))",
                    instance.name,
                    which,
                    instance.members.len()
                ))
            }
            "cplane" | "c_plane" => {
                if parsed.pos.is_empty() && parsed.kv.is_empty() {
                    let plane = self.cplane;
                    return Ok(format!(
                        "CPlane: origin ({}, {}, {}) normal ({}, {}, {})",
                        plane.origin.x,
                        plane.origin.y,
                        plane.origin.z,
                        plane.normal.x,
                        plane.normal.y,
                        plane.normal.z
                    ));
                }
                let mut origin: Option<Vec3> = None;
                let mut normal: Option<Vec3> = None;
                if let Some(value) = parsed.vec_arg(None, &["origin", "at", "o"])? {
                    origin = Some(value);
                }
                if let Some(value) = parsed.vec_arg(None, &["normal", "n", "axis"])? {
                    normal = Some(value);
                }
                let mut vectors: Vec<Vec3> = Vec::new();
                for token in &parsed.pos {
                    match token.to_ascii_lowercase().as_str() {
                        "world" | "top" | "xy" => {
                            origin = Some(Vec3::zero());
                            normal = Some(Vec3::unit_z());
                        }
                        "front" | "xz" => {
                            origin = Some(Vec3::zero());
                            normal = Some(Vec3::unit_y());
                        }
                        "right" | "yz" => {
                            origin = Some(Vec3::zero());
                            normal = Some(Vec3::unit_x());
                        }
                        _ => {
                            if token.contains(',')
                                || token.starts_with('[')
                                || token.starts_with('(')
                            {
                                vectors.push(parse_vec3(token, "CPlane vector")?);
                            } else {
                                return Err(format!(
                                    "CPlane: expected a vector or world/top/front/right, got '{token}'"
                                ));
                            }
                        }
                    }
                }
                match vectors.len() {
                    0 => {}
                    1 => {
                        if parsed.kv.contains_key("origin")
                            || parsed.kv.contains_key("at")
                            || parsed.kv.contains_key("o")
                        {
                            normal = Some(vectors[0]);
                        } else if parsed.kv.contains_key("normal")
                            || parsed.kv.contains_key("n")
                            || parsed.kv.contains_key("axis")
                        {
                            origin = Some(vectors[0]);
                        } else {
                            origin = Some(vectors[0]);
                        }
                    }
                    2 => {
                        origin = Some(vectors[0]);
                        normal = Some(vectors[1]);
                    }
                    _ => {
                        return Err(
                            "CPlane usage: CPlane [origin] [normal] | CPlane world|top|front|right"
                                .to_string(),
                        )
                    }
                }
                let origin = origin.unwrap_or(self.cplane.origin);
                let normal = normal.unwrap_or(self.cplane.normal).normalize();
                if normal == Vec3::zero() {
                    return Err("CPlane normal must be a non-zero vector".to_string());
                }
                self.cplane = CPlane { origin, normal };
                Ok(format!(
                    "CPlane set: origin ({}, {}, {}) normal ({}, {}, {})",
                    origin.x, origin.y, origin.z, normal.x, normal.y, normal.z
                ))
            }
            "hide" => {
                let targets = self.target_refs();
                if targets.is_empty() {
                    return Err("Hide needs objects; create or select something first".to_string());
                }
                let mut count = 0;
                for reference in targets {
                    if !self.hidden.contains(&reference) {
                        self.hidden.push(reference);
                        count += 1;
                    }
                }
                Ok(format!("Hid {count} object(s)"))
            }
            "show" => {
                let patterns: Vec<String> = parsed.pos.clone();
                if patterns.is_empty()
                    || patterns
                        .iter()
                        .any(|pattern| pattern.eq_ignore_ascii_case("all"))
                {
                    let count = self.hidden.len();
                    self.hidden.clear();
                    return Ok(format!("Showed all {count} hidden object(s)"));
                }
                let hidden = std::mem::take(&mut self.hidden);
                self.hidden = hidden
                    .into_iter()
                    .filter(|reference| {
                        !patterns
                            .iter()
                            .any(|pattern| self.ref_matches(reference, pattern))
                    })
                    .collect();
                Ok(format!(
                    "Showed {} object(s)",
                    self.all_refs().len() - self.hidden.len()
                ))
            }
            "isolate" => {
                let keep = self.target_refs();
                if keep.is_empty() {
                    return Err(
                        "Isolate needs objects; create or select something first".to_string()
                    );
                }
                self.hidden = self
                    .all_refs()
                    .into_iter()
                    .filter(|reference| !keep.contains(reference))
                    .collect();
                Ok(format!(
                    "Isolated {} object(s); hid {} other(s)",
                    keep.len(),
                    self.hidden.len()
                ))
            }
            "lock" => {
                let targets = self.target_refs();
                if targets.is_empty() {
                    return Err("Lock needs objects; create or select something first".to_string());
                }
                let mut count = 0;
                for reference in targets {
                    if !self.locked.contains(&reference) {
                        self.locked.push(reference);
                        count += 1;
                    }
                }
                Ok(format!("Locked {count} object(s)"))
            }
            "unlock" => {
                let patterns: Vec<String> = parsed.pos.clone();
                if patterns.is_empty()
                    || patterns
                        .iter()
                        .any(|pattern| pattern.eq_ignore_ascii_case("all"))
                {
                    let count = self.locked.len();
                    self.locked.clear();
                    return Ok(format!("Unlocked all {count} locked object(s)"));
                }
                let locked = std::mem::take(&mut self.locked);
                self.locked = locked
                    .into_iter()
                    .filter(|reference| {
                        !patterns
                            .iter()
                            .any(|pattern| self.ref_matches(reference, pattern))
                    })
                    .collect();
                Ok(format!(
                    "Unlocked {} object(s)",
                    self.all_refs().len() - self.locked.len()
                ))
            }
            "layer" | "layers" => {
                if parsed.pos.is_empty() && parsed.kv.is_empty() {
                    let mut entries: Vec<String> = Vec::new();
                    for layer in &self.layers {
                        let count =
                            self.meshes.iter().filter(|m| m.layer == layer.name).count();
                        let mut flags = vec![if layer.visible { "visible" } else { "hidden" }];
                        if layer.locked {
                            flags.push("locked");
                        }
                        let color = layer
                            .color
                            .map(|c| format!(", color {},{},{}", c[0], c[1], c[2]))
                            .unwrap_or_default();
                        entries.push(format!(
                            "{} ({} object(s), {}{})",
                            layer.name,
                            count,
                            flags.join(", "),
                            color
                        ));
                    }
                    let default_count =
                        self.meshes.iter().filter(|m| m.layer == "Default").count();
                    if !self.layers.iter().any(|layer| layer.name == "Default") {
                        entries.insert(
                            0,
                            format!("Default ({default_count} object(s), visible)"),
                        );
                    }
                    return Ok(format!("Layers: {}", entries.join("; ")));
                }
                let requested = parsed
                    .pos
                    .first()
                    .cloned()
                    .or_else(|| parsed.kv.get("layer").cloned())
                    .or_else(|| parsed.kv.get("name").cloned())
                    .ok_or_else(|| {
                        "Layer usage: Layer <name> [hide|show|lock|unlock|delete]".to_string()
                    })?;
                let canonical = self
                    .layers
                    .iter()
                    .find(|layer| layer.name.eq_ignore_ascii_case(&requested))
                    .map(|layer| layer.name.clone())
                    .unwrap_or_else(|| requested.clone());
                if !self.layers.iter().any(|layer| layer.name == canonical) {
                    self.layers.push(LayerState::new(canonical.clone()));
                }
                let action = parsed.pos.get(1).map(|token| token.to_ascii_lowercase());
                let mut message;
                match action.as_deref() {
                    None => {
                        let meshes = self.resolve_refs(&self.target_refs()).0;
                        let (visible, locked) = {
                            let entry = self
                                .layers
                                .iter()
                                .find(|layer| layer.name == canonical)
                                .expect("layer entry was just ensured");
                            (entry.visible, entry.locked)
                        };
                        let mut refs = Vec::new();
                        for &index in &meshes {
                            self.meshes[index].layer = canonical.clone();
                            refs.push(self.meshes[index].id.clone());
                        }
                        for reference in refs {
                            if !visible && !self.hidden.contains(&reference) {
                                self.hidden.push(reference.clone());
                            }
                            if locked && !self.locked.contains(&reference) {
                                self.locked.push(reference);
                            }
                        }
                        message = if meshes.is_empty() {
                            format!("Layer '{canonical}' ready")
                        } else {
                            format!(
                                "Assigned {} object(s) to layer '{canonical}'",
                                meshes.len()
                            )
                        };
                    }
                    Some("hide") | Some("off") => {
                        if let Some(entry) =
                            self.layers.iter_mut().find(|layer| layer.name == canonical)
                        {
                            entry.visible = false;
                        }
                        let refs = self.layer_refs(&canonical);
                        for reference in refs {
                            if !self.hidden.contains(&reference) {
                                self.hidden.push(reference);
                            }
                        }
                        message = format!("Layer '{canonical}' hidden");
                    }
                    Some("show") | Some("on") => {
                        if let Some(entry) =
                            self.layers.iter_mut().find(|layer| layer.name == canonical)
                        {
                            entry.visible = true;
                        }
                        let refs = self.layer_refs(&canonical);
                        self.hidden.retain(|reference| !refs.contains(reference));
                        message = format!("Layer '{canonical}' shown");
                    }
                    Some("lock") => {
                        if let Some(entry) =
                            self.layers.iter_mut().find(|layer| layer.name == canonical)
                        {
                            entry.locked = true;
                        }
                        let refs = self.layer_refs(&canonical);
                        for reference in refs {
                            if !self.locked.contains(&reference) {
                                self.locked.push(reference);
                            }
                        }
                        message = format!("Layer '{canonical}' locked");
                    }
                    Some("unlock") => {
                        if let Some(entry) =
                            self.layers.iter_mut().find(|layer| layer.name == canonical)
                        {
                            entry.locked = false;
                        }
                        let refs = self.layer_refs(&canonical);
                        self.locked.retain(|reference| !refs.contains(reference));
                        message = format!("Layer '{canonical}' unlocked");
                    }
                    Some("delete") | Some("remove") => {
                        let refs = self.layer_refs(&canonical);
                        let mut moved = 0;
                        for mesh in self.meshes.iter_mut() {
                            if mesh.layer == canonical {
                                mesh.layer = "Default".to_string();
                                moved += 1;
                            }
                        }
                        self.hidden.retain(|reference| !refs.contains(reference));
                        self.locked.retain(|reference| !refs.contains(reference));
                        self.layers.retain(|layer| layer.name != canonical);
                        message = format!(
                            "Deleted layer '{canonical}' ({moved} object(s) moved to Default)"
                        );
                    }
                    Some(other) => {
                        return Err(format!(
                            "Layer: unknown action '{other}'; use hide/show/lock/unlock/delete or color=r,g,b"
                        ))
                    }
                }
                if let Some(value) = parsed.kv.get("color") {
                    let color = parse_vec3(value, "layer color")?;
                    let rgb = [
                        color.x.clamp(0.0, 255.0).round() as u8,
                        color.y.clamp(0.0, 255.0).round() as u8,
                        color.z.clamp(0.0, 255.0).round() as u8,
                    ];
                    if let Some(entry) =
                        self.layers.iter_mut().find(|layer| layer.name == canonical)
                    {
                        entry.color = Some(rgb);
                    }
                    for mesh in self.meshes.iter_mut() {
                        if mesh.layer == canonical {
                            mesh.color = rgb;
                        }
                    }
                    message.push_str(&format!(
                        "; color set to {},{},{}",
                        rgb[0], rgb[1], rgb[2]
                    ));
                }
                Ok(message)
            }
            "what" | "info" => Ok(format!(
                "What: {} mesh(es), {} curve(s), volume {}, surface area {}",
                self.meshes.len(),
                self.curves.len(),
                self.volume(),
                self.surface_area()
            )),
            "clear" => {
                self.meshes.clear();
                self.curves.clear();
                self.nurbs_solids.clear();
                self.nurbs_curves.clear();
                self.subd_meshes.clear();
                self.subd_smooth = true;
                self.selection.clear();
                self.groups.clear();
                self.blocks.clear();
                self.block_instances.clear();
                self.layers.clear();
                self.hidden.clear();
                self.locked.clear();
                self.cplane = CPlane::default();
                Ok("Cleared document".to_string())
            }
            "contour" => {
                // `Contour <spacing> [nx,ny,nz]` sections every mesh with
                // planes perpendicular to the normal and stores the loops.
                let spacing = parsed.num(0, &["spacing", "step", "distance"], 1.0)?;
                if !spacing.is_finite() || spacing <= 0.0 {
                    return Err(
                        "Contour usage: Contour <spacing> [nx,ny,nz]".to_string()
                    );
                }
                let normal = parsed
                    .vec_arg(Some(1), &["normal", "n", "axis", "dir", "direction"])?
                    .unwrap_or(Vec3::unit_z());
                let curves = contour_meshes(&self.meshes, Vec3::zero(), normal, spacing);
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created {count} contour curve(s) at spacing {spacing}"
                ))
            }
            "section" => {
                // `Section <px,py,pz> [nx,ny,nz]` slices every mesh with
                // one plane through the point with the given normal.
                let origin = parsed.vec_at(0, "Section plane origin")?;
                let normal = parsed
                    .vec_arg(Some(1), &["normal", "n", "axis"])?
                    .unwrap_or(Vec3::unit_z());
                let plane = Plane::from_origin_normal(origin, normal);
                let curves = section_meshes(&self.meshes, &plane);
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created {count} section curve(s) through ({}, {}, {})",
                    origin.x, origin.y, origin.z
                ))
            }
            "silhouette" => {
                // `Silhouette [vx,vy,vz]` keeps crease, boundary and
                // front/back facing edges for the view direction.
                let view_dir = parsed
                    .vec_arg(Some(0), &["view", "dir", "direction", "from"])?
                    .unwrap_or(Vec3::unit_z());
                let edges = silhouette_edges(&self.meshes, view_dir);
                let count = edges.len();
                for (start, end) in edges {
                    self.curves.push(Curve::line(start, end));
                }
                Ok(format!("Created {count} silhouette edge(s)"))
            }
            "shrinkwrap" | "shrink_wrap" => {
                // `ShrinkWrap [target_edge_len] [offset] [smooth_iters]`
                // wraps every mesh in the document into one watertight mesh.
                if self.meshes.is_empty() {
                    return Err(
                        "ShrinkWrap needs a mesh; create one with Box/Sphere first".to_string(),
                    );
                }
                let target_edge_len = parsed.num(0, &["edge", "target_edge_len", "target", "resolution"], 0.5)?;
                let offset = parsed.num(1, &["offset"], 0.0)?;
                let smooth_raw = parsed.num(2, &["smooth", "smooth_iters", "iters", "iterations"], 2.0)?;
                if !smooth_raw.is_finite() || smooth_raw < 0.0 {
                    return Err("ShrinkWrap usage: ShrinkWrap [target_edge_len] [offset] [smooth_iters]".to_string());
                }
                require_positive("ShrinkWrap target_edge_len", target_edge_len)?;
                let first = self.meshes[0].clone();
                let mut result = shrink_wrap_meshes(&self.meshes, target_edge_len, offset, smooth_raw as usize)
                    .map_err(|e| e.to_string())?;
                result.id = first.id.clone();
                result.layer = first.layer.clone();
                result.color = first.color;
                result.opacity = first.opacity;
                result.roughness = first.roughness;
                result.metalness = first.metalness;
                result.name = if first.name.trim().is_empty() {
                    "ShrinkWrap".to_string()
                } else {
                    format!("{}_ShrinkWrap", first.name)
                };
                let name = result.name.clone();
                let tris = result.triangle_count();
                self.meshes = vec![result];
                Ok(format!("ShrinkWrap created '{name}' ({tris} triangles, edge={target_edge_len} offset={offset} smooth={} )", smooth_raw as usize))
            }
            "quadremesh" | "quad_remesh" => {
                // `QuadRemesh [target_quads] [smooth_iters]` remeshes the
                // last mesh into a quad-dominant SubD cage.
                let source = self.meshes.last().cloned().ok_or_else(|| {
                    "QuadRemesh needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let default_target = (source.triangle_count() / 2).max(6) as f64;
                let target_raw = parsed.num(0, &["target", "target_quads", "quads", "count"], default_target)?;
                let smooth_raw = parsed.num(1, &["smooth", "smooth_iters", "iters"], 0.0)?;
                if !target_raw.is_finite() || target_raw < 1.0 || !smooth_raw.is_finite() || smooth_raw < 0.0 {
                    return Err("QuadRemesh usage: QuadRemesh [target_quads] [smooth_iters]".to_string());
                }
                let remeshed = quad_remesh_trimesh(&source, target_raw as usize, smooth_raw as usize)
                    .map_err(|e| e.to_string())?;
                let faces = remeshed.face_count();
                let name = remeshed.name.clone();
                self.push_subd_mesh(remeshed);
                Ok(format!("QuadRemesh created SubD '{name}' with {faces} face(s) (target {} smooth {})", target_raw as usize, smooth_raw as usize))
            }
            "multipipe" | "multi_pipe" | "subdmultipipe" | "subd_multipipe" => {
                // `MultiPipe [radius] [struts]` builds a SubD pipe network
                // around every curve in the document (each curve is a branch).
                let polylines: Vec<Vec<Vec3>> = self.curves.iter().map(|c| c.points.clone()).filter(|p| p.len() >= 2).collect();
                if polylines.is_empty() {
                    return Err("MultiPipe needs at least one curve with 2+ points; create one with Line/Circle/Rectangle first".to_string());
                }
                let radius = parsed.num(0, &["radius", "r"], 0.5)?;
                require_positive("MultiPipe radius", radius)?;
                let struts_raw = parsed.num(1, &["struts", "segments", "segment_count"], 6.0)?;
                if !struts_raw.is_finite() || struts_raw < 3.0 {
                    return Err("MultiPipe usage: MultiPipe [radius] [struts>=3]".to_string());
                }
                let pipe = subd_multipipe(&polylines, radius, struts_raw as usize).map_err(|e| e.to_string())?;
                let name = pipe.name.clone();
                let faces = pipe.face_count();
                self.push_subd_mesh(pipe);
                Ok(format!("MultiPipe created SubD '{name}' from {} branch(es) r={radius} struts={} ({faces} faces)", polylines.len(), struts_raw as usize))
            }
            "knife" | "knifecut" | "knife_cut" | "subdknife" | "subd_knife" | "subdknifecut" | "subd_knife_cut" => {
                // `Knife [origin] [normal]` cuts the last SubD cage with a plane.
                let (origin, normal, _cap) = parse_slice_plane(&parsed)?;
                let plane = Plane::from_origin_normal(origin, normal);
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "Knife needs a SubD mesh; create one with SubDBox/SubDSphere first".to_string()
                })?;
                let result = subd_knife_cut(&current, &plane).map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("Knife cut last SubD mesh with plane at ({}, {}, {}) normal ({}, {}, {})", origin.x, origin.y, origin.z, normal.x, normal.y, normal.z))
            }
            "softtransform" | "soft_transform" | "subdsofttransform" | "subd_soft_transform" => {
                // `SoftTransform <center x,y,z> <delta x,y,z> [radius]`
                // (or `center=`/`delta=`/`radius=` keys).
                let center = parsed.vec_arg(Some(0), &["center", "centre", "at", "c"])?
                    .unwrap_or(Vec3::zero());
                // Delta is the second vector token unless given by key.
                let delta_from_key = parsed.vec_arg(None, &["delta", "by", "move", "offset"])?;
                let delta = match delta_from_key {
                    Some(d) => Some(d),
                    None => {
                        let vectors: Vec<Vec3> = parsed.pos.iter()
                            .filter(|t| t.contains(',') || t.starts_with('[') || t.starts_with('('))
                            .map(|t| parse_vec3(t, "SoftTransform vector"))
                            .collect::<CliResult<Vec<_>>>()?;
                        vectors.get(1).copied()
                    }
                };
                let delta = delta.ok_or_else(|| "SoftTransform usage: SoftTransform <center x,y,z> <delta x,y,z> [radius]".to_string())?;
                let radius = match kv_num(&parsed, &["radius", "r"])? {
                    Some(r) => r,
                    None => {
                        let number = parsed.pos.iter()
                            .filter(|t| !t.contains(',') && !t.starts_with('[') && !t.starts_with('('))
                            .next()
                            .map(|t| parse_f64(t, "SoftTransform radius"))
                            .transpose()?;
                        number.unwrap_or(2.0)
                    }
                };
                require_positive("SoftTransform radius", radius)?;
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SoftTransform needs a SubD mesh; create one with SubDBox/SubDSphere/SubDPlane first".to_string()
                })?;
                let result = subd_soft_transform(&current, center, radius, delta);
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("SoftTransform moved last SubD mesh around ({}, {}, {}) radius={radius} by ({}, {}, {})", center.x, center.y, center.z, delta.x, delta.y, delta.z))
            }
            "elmo" => {
                // `Elmo [target_cps] [degree] [smooth_weight]` rebuilds the
                // last NURBS curve.
                let current = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "Elmo needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let target_raw = parsed.num(0, &["cps", "count", "control_points", "points", "target"], current.control_points.len() as f64)?;
                let degree_raw = parsed.num(1, &["degree", "deg"], current.degree as f64)?;
                let smooth = parsed.num(2, &["smooth", "weight", "smooth_weight"], 0.0)?;
                if !target_raw.is_finite() || target_raw < 2.0 || !degree_raw.is_finite() || degree_raw < 1.0 {
                    return Err("Elmo usage: Elmo [target_cps>=2] [degree>=1] [smooth_weight]".to_string());
                }
                let rebuilt = elmo_rebuild_curve(&current, target_raw as usize, degree_raw as usize, smooth)
                    .map_err(|e| e.to_string())?;
                let cps = rebuilt.control_points.len();
                let degree = rebuilt.degree;
                if let Some(last) = self.nurbs_curves.last_mut() {
                    *last = rebuilt;
                }
                Ok(format!("Elmo rebuilt last NURBS curve with {cps} control point(s) degree={degree} smooth={smooth}"))
            }
            "inflatecrv" | "inflate_crv" | "inflatecurve" | "inflate_curve" => {
                // `InflateCrv [amount]` offsets the last NURBS curve in its plane.
                let current = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "InflateCrv needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let amount = parsed.num(0, &["amount", "dist", "distance", "offset"], 0.5)?;
                let inflated = inflate_curve_2d(&current, amount).map_err(|e| e.to_string())?;
                if let Some(last) = self.nurbs_curves.last_mut() {
                    *last = inflated;
                }
                Ok(format!("InflateCrv inflated last NURBS curve by {amount}"))
            }
            "stretchcrv" | "stretch_crv" | "stretchcurve" | "stretch_curve" => {
                // `StretchCrv [target_length] [start|end]` (end is default).
                let current = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "StretchCrv needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let from_end = if parsed.has_token(&["start"]) || parsed.kv.get("from").map(|v| v.eq_ignore_ascii_case("start")).unwrap_or(false) {
                    false
                } else {
                    true
                };
                let default_len = current.approximate_length(65) * 1.5;
                let target_len = parsed.num(0, &["length", "target", "target_len", "len"], default_len)?;
                require_positive("StretchCrv target length", target_len)?;
                let stretched = stretch_curve(&current, from_end, target_len).map_err(|e| e.to_string())?;
                if let Some(last) = self.nurbs_curves.last_mut() {
                    *last = stretched;
                }
                Ok(format!("StretchCrv stretched last NURBS curve to length {target_len} from {}", if from_end { "end" } else { "start" }))
            }
            "project" | "projecttosrf" | "project_to_srf" => {
                // `Project [direction x,y,z] [samples]` projects the last
                // NURBS curve onto the last surface along a direction.
                let curve = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "Project needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let surface = self.last_surface();
                let direction_arg = parsed.vec_arg(Some(0), &["direction", "dir", "d"])?;
                let direction = direction_arg.unwrap_or(Vec3::new(0.0, 0.0, -1.0));
                let samples_index = if direction_arg.is_some() { 1 } else { 0 };
                let samples = parsed.segments(samples_index, &["samples", "sample_count"], 32);
                let projected = nurbs_project_curve_to_surface(&curve, &surface, direction, samples)
                    .map_err(|e| e.to_string())?;
                let count = projected.len();
                for projected_curve in projected {
                    self.push_sampled_nurbs_curve(projected_curve);
                }
                Ok(format!("Project created {count} curve(s) on the last surface along ({}, {}, {})", direction.x, direction.y, direction.z))
            }
            "pull" | "pulltosrf" | "pull_to_srf" => {
                // `Pull [samples]` pulls the last NURBS curve onto the
                // last surface by closest point.
                let curve = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "Pull needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let surface = self.last_surface();
                let samples = parsed.segments(0, &["samples", "sample_count"], 32);
                let pulled = nurbs_pull_curve_to_surface(&curve, &surface, samples)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(pulled);
                Ok(format!("Pull created a curve on the last surface ({points} points)"))
            }
            "extractisocurve" | "extract_isocurve" | "isocurve" => {
                // `ExtractIsoCurve [u|v] [param]` extracts an exact
                // isoparametric curve from the last surface.
                let surface = self.last_surface();
                let mut is_u = true;
                let mut param_index = 0usize;
                if let Some(first) = parsed.pos.first() {
                    if first.eq_ignore_ascii_case("u") {
                        is_u = true;
                        param_index = 1;
                    } else if first.eq_ignore_ascii_case("v") {
                        is_u = false;
                        param_index = 1;
                    }
                }
                if let Some(value) = parsed.kv.get("is_u") {
                    is_u = !matches!(value.to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off");
                }
                let param = match parsed.kv.get(if is_u { "u" } else { "v" }) {
                    Some(value) => parse_f64(value, "param")?,
                    None => parsed.num(param_index, &["param", "t"], 0.5)?,
                };
                let curve = nurbs_extract_isocurve(&surface, is_u, param)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("ExtractIsoCurve {}={param} ({points} points)", if is_u { "u" } else { "v" }))
            }
            "globaledgecontinuity" | "global_edge_continuity" => {
                // `GlobalEdgeContinuity [g0_tol] [g1_tol_deg] [samples]`
                // audits shared edges of every NURBS solid (read-only).
                if self.nurbs_solids.is_empty() {
                    return Err("GlobalEdgeContinuity needs a NURBS solid; create one with Box/Sphere first".to_string());
                }
                let g0_tol = parsed.num(0, &["g0", "g0_tol", "tol"], 1e-6)?;
                let g1_tol = parsed.num(1, &["g1", "g1_tol", "g1_tol_deg", "angle"], 1.0)?;
                let samples_raw = parsed.num(2, &["samples", "sample_count"], 9.0)?;
                if !g0_tol.is_finite() || g0_tol < 0.0 || !g1_tol.is_finite() || g1_tol < 0.0 || !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("GlobalEdgeContinuity usage: GlobalEdgeContinuity [g0_tol] [g1_tol_deg] [samples>=2]".to_string());
                }
                let solids = self.nurbs_solids.clone();
                let report = global_edge_continuity(&solids, g0_tol, g1_tol, samples_raw as usize);
                Ok(format!("GlobalEdgeContinuity: {} shared edge(s), worst G0 gap {:.6}, worst G1 angle {:.3} deg, G0 {}, G1 {}", report.pairs.len(), report.worst_g0_gap, report.worst_g1_angle_deg, if report.all_pass_g0 { "pass" } else { "fail" }, if report.all_pass_g1 { "pass" } else { "fail" }))
            }
            "clash" => {
                // `Clash [a] [b]` (read-only): reports whether two meshes clash.
                let (index_a, index_b) = resolve_csg_pair(&self.meshes, &parsed, "Clash")?;
                let mesh_a = self.meshes[index_a].clone();
                let mesh_b = self.meshes[index_b].clone();
                let clashing = clash_detect_meshes(&mesh_a, &mesh_b);
                if clashing {
                    Ok(format!("Clash detected between '{}' and '{}'", mesh_a.name, mesh_b.name))
                } else {
                    Ok(format!("No clash between '{}' and '{}'", mesh_a.name, mesh_b.name))
                }
            }
            "hydrostatics" => {
                // `Hydrostatics [water_z]` reports submerged volume/COB.
                let mesh = self.meshes.last().cloned().ok_or_else(|| {
                    "Hydrostatics needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let water_z = parsed.num(0, &["water_z", "waterline", "level", "z"], 0.0)?;
                if !water_z.is_finite() {
                    return Err("Hydrostatics usage: Hydrostatics [water_z]".to_string());
                }
                let (volume, cob) = hydrostatics_report(&mesh, water_z);
                Ok(format!("Hydrostatics at water_z={water_z}: submerged volume {volume:.6}, centre of buoyancy ({:.6}, {:.6}, {:.6})", cob.x, cob.y, cob.z))
            }
            "maelstrom" => {
                // `Maelstrom [angle_deg] [radius] [center]` twists the last mesh.
                let angle = parsed.num(0, &["angle", "angle_deg", "degrees"], 90.0)?;
                let radius = parsed.num(1, &["radius", "r"], 2.0)?;
                let center = parsed.center(2)?;
                if !angle.is_finite() || !radius.is_finite() || radius < 0.0 {
                    return Err("Maelstrom usage: Maelstrom [angle_deg] [radius] [center x,y,z]".to_string());
                }
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "Maelstrom needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let name = mesh.name.clone();
                let source = mesh.clone();
                let result = maelstrom_mesh(&source, center, angle, radius);
                let tris = result.triangle_count();
                *mesh = result;
                mesh.name = name.clone();
                Ok(format!("Maelstrom twisted '{name}' by {angle} deg radius={radius} ({tris} triangles)"))
            }
            "catenary" => {
                // `Catenary [start x,y,z] [end x,y,z] [length] [samples]`
                let start = parsed
                    .vec_arg(Some(0), &["start", "from", "p1"])?
                    .unwrap_or(Vec3::new(-5.0, 0.0, 0.0));
                let end = parsed
                    .vec_arg(Some(1), &["end", "to", "p2"])?
                    .unwrap_or(Vec3::new(5.0, 0.0, 0.0));
                let length = parsed.num(2, &["length", "len"], 14.0)?;
                let samples_raw = parsed.num(3, &["samples", "sample_count"], 24.0)?;
                require_positive("Catenary length", length)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("Catenary usage: Catenary [start x,y,z] [end x,y,z] [length] [samples>=2]".to_string());
                }
                let curve = nurbs_catenary(start, end, length, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("Created Catenary from ({}, {}, {}) to ({}, {}, {}) length={length} ({points} points)", start.x, start.y, start.z, end.x, end.y, end.z))
            }
            "parabola" => {
                // `Parabola [vertex x,y,z] [focus x,y,z] [extent] [samples]`
                let vertex = parsed
                    .vec_arg(Some(0), &["vertex", "at", "origin"])?
                    .unwrap_or(Vec3::zero());
                let focus = parsed
                    .vec_arg(Some(1), &["focus"])?
                    .unwrap_or(Vec3::new(0.0, 0.0, 2.0));
                let extent = parsed.num(2, &["extent", "size"], 6.0)?;
                let samples_raw = parsed.num(3, &["samples", "sample_count"], 24.0)?;
                require_positive("Parabola extent", extent)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("Parabola usage: Parabola [vertex x,y,z] [focus x,y,z] [extent] [samples>=2]".to_string());
                }
                let curve = nurbs_parabola(vertex, focus, extent, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("Created Parabola vertex=({:.3}, {:.3}, {:.3}) extent={extent} ({points} points)", vertex.x, vertex.y, vertex.z))
            }
            "hyperbola" => {
                // `Hyperbola [center x,y,z] [a] [b] [extent] [samples]`
                let center = parsed.center(0)?;
                let a = parsed.num(1, &["a", "semi_major"], 4.0)?;
                let b = parsed.num(2, &["b", "semi_minor"], 2.0)?;
                let extent = parsed.num(3, &["extent"], 1.2)?;
                let samples_raw = parsed.num(4, &["samples", "sample_count"], 24.0)?;
                require_positive("Hyperbola a", a)?;
                require_positive("Hyperbola b", b)?;
                require_positive("Hyperbola extent", extent)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("Hyperbola usage: Hyperbola [center x,y,z] [a] [b] [extent] [samples>=2]".to_string());
                }
                let curve = nurbs_hyperbola(center, a, b, extent, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("Created Hyperbola centre=({:.3}, {:.3}, {:.3}) a={a} b={b} extent={extent} ({points} points)", center.x, center.y, center.z))
            }
            "drape" => {
                // `Drape [nx] [ny] [z_top]` drapes a surface over the last mesh.
                let target = self.meshes.last().cloned().ok_or_else(|| {
                    "Drape needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let nx_raw = parsed.num(0, &["nx", "u_samples"], 8.0)?;
                let ny_raw = parsed.num(1, &["ny", "v_samples"], 8.0)?;
                let default_top = target
                    .positions
                    .iter()
                    .map(|p| p[2] as f64)
                    .fold(f64::NEG_INFINITY, f64::max)
                    + 1.0;
                let z_top = parsed.num(2, &["z_top", "top", "z"], default_top)?;
                if !nx_raw.is_finite() || nx_raw < 2.0 || !ny_raw.is_finite() || ny_raw < 2.0 || !z_top.is_finite() {
                    return Err("Drape usage: Drape [nx>=2] [ny>=2] [z_top]".to_string());
                }
                let surface = nurbs_drape_surface(&target, nx_raw as usize, ny_raw as usize, z_top)
                    .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(surface, "Drape");
                Ok(format!("Created Drape surface over '{}' {}x{} z_top={z_top}", target.name, nx_raw as usize, ny_raw as usize))
            }
            "devloft" | "dev_loft" => {
                // `DevLoft [samples]` lofts between the last two NURBS curves.
                if self.nurbs_curves.len() < 2 {
                    return Err("DevLoft needs two NURBS curves; create them with Line/Circle/Rectangle first".to_string());
                }
                let samples_raw = parsed.num(0, &["samples", "sample_count"], 16.0)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("DevLoft usage: DevLoft [samples>=2]".to_string());
                }
                let (c1, c2) = {
                    let n = self.nurbs_curves.len();
                    (self.nurbs_curves[n - 2].clone(), self.nurbs_curves[n - 1].clone())
                };
                let surface = nurbs_dev_loft(&c1, &c2, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(surface, "DevLoft");
                Ok(format!("Created DevLoft surface from last two curves samples={}", samples_raw as usize))
            }
            "paraboloid" => {
                // `Paraboloid [radius] [height] [origin x,y,z]`
                let radius = parsed.num(0, &["radius", "r"], 2.0)?;
                let height = parsed.num(1, &["height", "h"], 2.0)?;
                let origin = parsed.center(2)?;
                require_positive("Paraboloid radius", radius)?;
                require_positive("Paraboloid height", height)?;
                let solid = nurbs_paraboloid(origin, radius, height)
                    .map_err(|e| e.to_string())?;
                let mesh = solid.tessellate(20, 20);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                self.nurbs_solids.push(solid);
                Ok(format!("Created Paraboloid r={radius} h={height} ({tris} triangles)"))
            }
            "truncatedpyramid" | "truncated_pyramid" => {
                // `TruncatedPyramid [sides] [r_bottom] [r_top] [height] [origin x,y,z]`
                let sides_raw = parsed.num(0, &["sides", "segment_count", "segments"], 4.0)?;
                let r_bottom = parsed.num(1, &["r_bottom", "radius_bottom", "bottom"], 3.0)?;
                let r_top = parsed.num(2, &["r_top", "radius_top", "top"], 1.5)?;
                let height = parsed.num(3, &["height", "h"], 3.0)?;
                let origin = parsed.center(4)?;
                if !sides_raw.is_finite() || sides_raw < 3.0 {
                    return Err("TruncatedPyramid usage: TruncatedPyramid [sides>=3] [r_bottom] [r_top>=0] [height] [origin]".to_string());
                }
                require_positive("TruncatedPyramid r_bottom", r_bottom)?;
                if !r_top.is_finite() || r_top < 0.0 {
                    return Err("TruncatedPyramid r_top must be finite and >= 0".to_string());
                }
                require_positive("TruncatedPyramid height", height)?;
                let solid = nurbs_truncated_pyramid(origin, sides_raw as usize, r_bottom, r_top, height)
                    .map_err(|e| e.to_string())?;
                let mesh = solid.tessellate(8, 8);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                self.nurbs_solids.push(solid);
                Ok(format!("Created TruncatedPyramid sides={} r_bottom={r_bottom} r_top={r_top} h={height} ({tris} triangles)", sides_raw as usize))
            }
            "subdellipsoid" | "subd_ellipsoid" => {
                // `SubDEllipsoid [rx] [ry] [rz] [center x,y,z]`
                let rx = parsed.num(0, &["rx", "x"], 3.0)?;
                let ry = parsed.num(1, &["ry", "y"], 2.0)?;
                let rz = parsed.num(2, &["rz", "z"], 1.5)?;
                let center = parsed.center(3)?;
                require_positive("SubDEllipsoid rx", rx)?;
                require_positive("SubDEllipsoid ry", ry)?;
                require_positive("SubDEllipsoid rz", rz)?;
                let mesh = subd_ellipsoid(center, Vec3::new(rx, ry, rz))
                    .map_err(|e| e.to_string())?;
                let name = mesh.name.clone();
                let faces = mesh.face_count();
                self.push_subd_mesh(mesh);
                Ok(format!("Created SubDEllipsoid '{name}' radii=({rx}, {ry}, {rz}) ({faces} faces)"))
            }
            "subdtruncatedcone" | "subd_truncated_cone" => {
                // `SubDTruncatedCone [r_bottom] [r_top] [height] [sides] [height_segs]`
                let r_bottom = parsed.num(0, &["r_bottom", "radius_bottom", "bottom"], 3.0)?;
                let r_top = parsed.num(1, &["r_top", "radius_top", "top"], 1.5)?;
                let height = parsed.num(2, &["height", "h"], 3.0)?;
                let sides = subd_seg(&parsed, 3, &["sides", "segments", "segment_count"], 12)?;
                let height_segs = subd_seg(&parsed, 4, &["height_segs", "z_segs"], 2)?;
                require_positive("SubDTruncatedCone r_bottom", r_bottom)?;
                if !r_top.is_finite() || r_top < 0.0 {
                    return Err("SubDTruncatedCone r_top must be finite and >= 0".to_string());
                }
                require_positive("SubDTruncatedCone height", height)?;
                let mesh = subd_truncated_cone(Vec3::zero(), r_bottom, r_top, height, sides, height_segs)
                    .map_err(|e| e.to_string())?;
                let name = mesh.name.clone();
                let faces = mesh.face_count();
                self.push_subd_mesh(mesh);
                Ok(format!("Created SubDTruncatedCone '{name}' r_bottom={r_bottom} r_top={r_top} h={height} sides={sides} ({faces} faces)"))
            }
            "sweep2subd" | "sweep2_subd" | "sweep2" => {
                // `Sweep2SubD` sweeps a profile along a rail guided by a
                // second rail. With 3+ scene curves the last three are
                // rail, guide rail and profile (in creation order);
                // fewer curves fall back to synthetic guide/profile data.
                let square_at = |c: Vec3| {
                    vec![
                        c + Vec3::new(-0.5, -0.5, 0.0),
                        c + Vec3::new(0.5, -0.5, 0.0),
                        c + Vec3::new(0.5, 0.5, 0.0),
                        c + Vec3::new(-0.5, 0.5, 0.0),
                    ]
                };
                let curve_points: Vec<Vec<Vec3>> = self
                    .curves
                    .iter()
                    .map(|c| c.points.clone())
                    .filter(|p| p.len() >= 2)
                    .collect();
                let (rail, guide, profile) = match curve_points.len() {
                    0 => (
                        vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)],
                        vec![Vec3::new(0.0, 2.0, 0.0), Vec3::new(5.0, 2.0, 0.0), Vec3::new(10.0, 2.0, 0.0)],
                        square_at(Vec3::zero()),
                    ),
                    1 => {
                        let rail = curve_points[0].clone();
                        let guide: Vec<Vec3> = rail.iter().map(|p| *p + Vec3::new(0.0, 2.0, 0.0)).collect();
                        let profile = square_at(rail[0]);
                        (rail, guide, profile)
                    }
                    2 => {
                        let rail = curve_points[1].clone();
                        let profile = square_at(rail[0]);
                        (rail, curve_points[0].clone(), profile)
                    }
                    _ => {
                        let n = curve_points.len();
                        (curve_points[n - 3].clone(), curve_points[n - 2].clone(), curve_points[n - 1].clone())
                    }
                };
                let mesh = subd_sweep2(&rail, &guide, &profile).map_err(|e| e.to_string())?;
                let name = mesh.name.clone();
                let faces = mesh.face_count();
                self.push_subd_mesh(mesh);
                Ok(format!("Created Sweep2SubD '{name}' rail={}pts guide={}pts profile={}pts ({faces} faces)", rail.len(), guide.len(), profile.len()))
            }
            "radiate" | "subdradiate" | "subd_radiate" => {
                // `Radiate [copies] [total_angle_deg] [center x,y,z] [axis x,y,z]`:
                // fans copies of the last SubD mesh around an axis.
                let copies_raw = parsed.num(0, &["copies", "count", "n"], 4.0)?;
                let angle_deg = parsed.num(1, &["angle", "total_angle", "degrees"], 360.0)?;
                let center = parsed.center(2)?;
                let axis = parsed
                    .vec_arg(Some(3), &["axis"])?
                    .unwrap_or(Vec3::unit_z());
                if !copies_raw.is_finite() || copies_raw < 1.0 || copies_raw > 64.0 || !angle_deg.is_finite() {
                    return Err("Radiate usage: Radiate [copies 1..=64] [total_angle_deg] [center x,y,z] [axis x,y,z]".to_string());
                }
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "Radiate needs a SubD mesh; create one with SubDBox/SubDEllipsoid first".to_string()
                })?;
                let before = current.vertices.len();
                let result = subd_radiate(&current, center, axis, copies_raw as usize, angle_deg.to_radians())
                    .map_err(|e| e.to_string())?;
                let after = result.vertices.len();
                let name = result.name.clone();
                self.push_subd_mesh(result);
                Ok(format!("Radiate created '{name}' with {} copies ({angle_deg} deg, {before} -> {after} vertices)", copies_raw as usize))
            }
            "tweensurfaces" | "tween_surfaces" | "tween" => {
                // `TweenSurfaces [count]` interpolates between the
                // surface pair (see `surface_pair`).
                let count_raw = parsed.num(0, &["count", "n", "surfaces"], 3.0)?;
                if !count_raw.is_finite() || count_raw < 1.0 || count_raw > 32.0 {
                    return Err("TweenSurfaces usage: TweenSurfaces [count 1..=32]".to_string());
                }
                let (s1, s2) = self.surface_pair();
                let surfaces = nurbs_tween_surfaces(&s1, &s2, &TweenSurfaces::new(count_raw as usize))
                    .map_err(|e| e.to_string())?;
                let count = surfaces.len();
                for (i, surface) in surfaces.into_iter().enumerate() {
                    self.push_nurbs_surface(surface, &format!("TweenSurfaces{i}"));
                }
                Ok(format!("Created {count} TweenSurfaces surface(s)"))
            }
            "variablefillet" | "variable_fillet" | "variablefilletsrf" | "variable_fillet_srf" => {
                // `VariableFilletSrf [radius] [samples] [edge]`
                let radius = parsed.num(0, &["radius", "r"], 0.5)?;
                let samples_raw = parsed.num(1, &["samples", "sample_count"], 12.0)?;
                let edge_raw = parsed.num(2, &["edge", "edge_idx"], 0.0)?;
                require_positive("VariableFilletSrf radius", radius)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 || !edge_raw.is_finite() || edge_raw < 0.0 {
                    return Err("VariableFilletSrf usage: VariableFilletSrf [radius>0] [samples>=2] [edge>=0]".to_string());
                }
                let (s1, s2) = self.surface_pair();
                let params = VariableFilletSrf::constant(radius, samples_raw as usize);
                let surface = nurbs_variable_fillet_srf(&s1, &s2, edge_raw as usize, &params)
                    .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(surface, "VariableFilletSrf");
                Ok(format!("Created VariableFilletSrf radius={radius} samples={} edge={}", samples_raw as usize, edge_raw as usize))
            }
            "intersectsrf" | "intersect_srf" => {
                // `IntersectSrf [tolerance]` intersects the surface pair
                // (see `surface_pair`) and pushes the intersection curves.
                let tol = parsed.num(0, &["tolerance", "tol"], 0.01)?;
                require_positive("IntersectSrf tolerance", tol)?;
                let (s1, s2) = self.surface_pair();
                let curves = nurbs_surface_surface_intersect(&s1, &s2, tol)
                    .map_err(|e| e.to_string())?;
                let count = curves.len();
                for curve in curves {
                    self.push_sampled_nurbs_curve(curve);
                }
                Ok(format!("Created {count} IntersectSrf curve(s) tol={tol}"))
            }
            "unrollsrf" | "unroll_srf" => {
                // `UnrollSrf [samples_u] [samples_v]` unrolls the last
                // surface into the plane z=0 and pushes the flat surface.
                let su_raw = parsed.num(0, &["samples_u", "u_samples", "u"], 16.0)?;
                let sv_raw = parsed.num(1, &["samples_v", "v_samples", "v"], 8.0)?;
                if !su_raw.is_finite() || su_raw < 1.0 || !sv_raw.is_finite() || sv_raw < 1.0 {
                    return Err("UnrollSrf usage: UnrollSrf [samples_u>=1] [samples_v>=1]".to_string());
                }
                let surface = self.last_surface();
                let (flat, distortion) =
                    nurbs_unroll_developable_ssi(&surface, su_raw as usize, sv_raw as usize)
                        .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(flat, "UnrollSrf");
                Ok(format!("Created UnrollSrf distortion={distortion}"))
            }
            "contournurbs" | "contour_nurbs" => {
                // `ContourNurbs [spacing] [origin x,y,z] [normal x,y,z]`
                // (also `spacing=`/`origin=`/`normal=` keys) contours the
                // last surface at parallel level planes.
                let origin = parsed
                    .vec_arg(None, &["origin", "at", "o"])?
                    .unwrap_or(Vec3::zero());
                let normal = parsed
                    .vec_arg(None, &["normal", "n", "axis"])?
                    .unwrap_or(Vec3::unit_z());
                let spacing = match kv_num(&parsed, &["spacing", "distance", "dist"])? {
                    Some(value) => value,
                    None => parsed
                        .pos
                        .iter()
                        .filter_map(|token| token.parse::<f64>().ok())
                        .next()
                        .unwrap_or(1.0),
                };
                require_positive("ContourNurbs spacing", spacing)?;
                let surface = self.last_surface();
                let curves = nurbs_contour_surface(&surface, origin, normal, spacing)
                    .map_err(|e| e.to_string())?;
                let count = curves.len();
                for curve in curves {
                    self.push_sampled_nurbs_curve(curve);
                }
                Ok(format!("Created {count} ContourNurbs curve(s) spacing={spacing}"))
            }
            "clippingdrawing" | "clipping_drawing" => {
                // `ClippingDrawing [origin] [normal] [depth] [out.svg]`
                // (also `origin=`/`normal=`/`depth=`/`out=`/`name=` keys).
                if self.meshes.is_empty() {
                    return Err("ClippingDrawing needs a mesh; create one with Box/Sphere first".to_string());
                }
                let mut origin = parsed.vec_arg(None, &["origin", "at", "o"])?
                    .unwrap_or(Vec3::zero());
                let mut normal = parsed.vec_arg(None, &["normal", "n", "axis"])?
                    .unwrap_or(Vec3::unit_z());
                let mut depth = kv_num(&parsed, &["depth", "d"])?;
                let mut out_path = parsed.kv.get("out").cloned();
                let mut vectors: Vec<Vec3> = Vec::new();
                for token in &parsed.pos {
                    if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
                        vectors.push(parse_vec3(token, "ClippingDrawing vector")?);
                    } else if let Ok(value) = token.parse::<f64>() {
                        if depth.is_none() {
                            depth = Some(value);
                        }
                    } else if out_path.is_none() {
                        out_path = Some(token.clone());
                    }
                }
                if vectors.len() > 2 {
                    return Err("ClippingDrawing usage: ClippingDrawing [origin x,y,z] [normal x,y,z] [depth] [out.svg]".to_string());
                }
                if vectors.len() >= 1 {
                    if parsed.kv.contains_key("origin") || parsed.kv.contains_key("at") || parsed.kv.contains_key("o") {
                        normal = vectors[0];
                    } else if parsed.kv.contains_key("normal") || parsed.kv.contains_key("n") || parsed.kv.contains_key("axis") {
                        origin = vectors[0];
                    } else {
                        origin = vectors[0];
                    }
                }
                if vectors.len() >= 2 {
                    normal = vectors[1];
                }
                if normal == Vec3::zero() {
                    return Err("ClippingDrawing normal must be a non-zero vector".to_string());
                }
                let depth = depth.unwrap_or(5.0);
                if !depth.is_finite() || depth < 0.0 {
                    return Err("ClippingDrawing usage: ClippingDrawing [origin x,y,z] [normal x,y,z] [depth>=0] [out.svg]".to_string());
                }
                let show_fill = !parsed.has_token(&["nofill", "no_fill"])
                    && !matches!(parsed.kv.get("fill").map(|v| v.to_ascii_lowercase()).as_deref(), Some("false" | "0" | "no" | "off"));
                let name = parsed.kv.get("name").cloned().unwrap_or_else(|| "ClippingDrawing".to_string());
                let section = ClippingSectionPlane {
                    id: name.clone(),
                    name: name.clone(),
                    plane: Plane::from_origin_normal(origin, normal),
                    depth,
                    hatch_pattern: HatchPattern::Parallel { spacing: 1.0, angle_deg: 45.0 },
                    show_fill,
                };
                if let Some(path) = &out_path {
                    let extension = std::path::Path::new(path)
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext.to_ascii_lowercase())
                        .unwrap_or_default();
                    if extension != "svg" {
                        return Err(format!("ClippingDrawing out path must end in .svg, got '{extension}'"));
                    }
                }
                let drawing = extract_clipping_drawing(&self.meshes, &section);
                let cut_count = drawing.cut_curves.len();
                let hatch_count = drawing.hatch_segments.len();
                let background = drawing.background_make2d.segments.len();
                self.curves.extend(drawing.cut_curves.clone());
                let mut message = format!("ClippingDrawing '{name}': {cut_count} cut curve(s), {hatch_count} hatch segment(s), {background} background segment(s)");
                if let Some(path) = out_path {
                    let content = export_clipping_drawing_svg(&drawing, 297.0, 210.0);
                    std::fs::write(&path, content).map_err(|e| format!("failed to write ClippingDrawing output {path}: {e}"))?;
                    message.push_str(&format!("; exported to {path}"));
                }
                Ok(message)
            }
            "make2d" => {
                // `Make2D [top|front|right|perspective|4view] [out_path] [hidden]`
                let include_hidden = parsed.kv.contains_key("hidden")
                    || parsed
                        .pos
                        .iter()
                        .any(|token| token.eq_ignore_ascii_case("hidden"));
                let tokens: Vec<&String> = parsed
                    .pos
                    .iter()
                    .filter(|token| !token.eq_ignore_ascii_case("hidden"))
                    .collect();
                let (view, view_name, out_index) = match tokens
                    .first()
                    .map(|token| token.to_ascii_lowercase())
                    .as_deref()
                {
                    Some("top") => (Make2DView::Top, "top", 1),
                    Some("front") => (Make2DView::Front, "front", 1),
                    Some("right") => (Make2DView::Right, "right", 1),
                    Some("perspective") | Some("persp") | Some("3d") => {
                        (Make2DView::Perspective, "perspective", 1)
                    }
                    Some("4view") | Some("quad") | Some("4") => {
                        (Make2DView::FourView, "4view", 1)
                    }
                    _ => (Make2DView::FourView, "4view", 0),
                };
                let result = make_2d_projection(
                    &self.meshes,
                    &self.curves,
                    view,
                    include_hidden,
                );
                let visible = result.segments.iter().filter(|seg| !seg.hidden).count();
                let hidden = result.segments.len() - visible;
                let mut message = format!(
                    "Make2D {view_name}: {visible} visible, {hidden} hidden segment(s)"
                );
                let out_path = tokens
                    .get(out_index)
                    .map(|token| token.to_string())
                    .or_else(|| parsed.kv.get("out").cloned());
                if let Some(path) = out_path {
                    let extension = std::path::Path::new(&path)
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext.to_ascii_lowercase())
                        .unwrap_or_default();
                    let content = match extension.as_str() {
                        "svg" => export_make2d_svg(&result, 297.0, 210.0),
                        "dxf" => export_make2d_dxf(&result),
                        other => {
                            return Err(format!(
                                "Make2D out path must end in .svg or .dxf, got '{other}'"
                            ))
                        }
                    };
                    std::fs::write(&path, content).map_err(|e| {
                        format!("failed to write Make2D output {path}: {e}")
                    })?;
                    message.push_str(&format!("; exported to {path}"));
                }
                Ok(message)
            }
            "voronoi2d" | "voronoi_2d" | "voronoi-2d" | "voronoi" => {
                // `Voronoi2D [width] [height] [site x,y ...]`
                // (also `width=`/`height=`/`min=`/`max=`/`bounds=`/`sites=` keys;
                // sites fall back to the last mesh's XY points, then a seed grid).
                let mut site_points = arch_site_points(&parsed)?;
                if site_points.is_empty() {
                    if let Some(mesh) = self.meshes.last() {
                        site_points = arch_mesh_points(mesh);
                    }
                }
                let numbers = arch_number_tokens(&parsed);
                let width = match kv_num(&parsed, &["width", "w"])? {
                    Some(v) => Some(v),
                    None => numbers.first().copied(),
                };
                let height = match kv_num(&parsed, &["height", "h"])? {
                    Some(v) => Some(v),
                    None => numbers.get(1).copied(),
                };
                if let Some(w) = width {
                    require_positive("Voronoi2D width", w)?;
                }
                if let Some(h) = height {
                    require_positive("Voronoi2D height", h)?;
                }
                let (bounds_min, bounds_max) = if let Some(bounds) = arch_bounds(&parsed)? {
                    bounds
                } else if width.is_some() || height.is_some() {
                    (
                        [0.0, 0.0],
                        [width.unwrap_or(10.0), height.unwrap_or(10.0)],
                    )
                } else if !site_points.is_empty() {
                    arch_padded_bounds(&site_points)
                } else {
                    ([0.0, 0.0], [10.0, 10.0])
                };
                let mut sites: Vec<[f64; 2]> =
                    site_points.iter().map(|p| [p.x, p.y]).collect();
                if sites.is_empty() {
                    let (x0, x1) = (bounds_min[0], bounds_max[0]);
                    let (y0, y1) = (bounds_min[1], bounds_max[1]);
                    for fy in [0.25, 0.5, 0.75] {
                        for fx in [0.25, 0.5, 0.75] {
                            sites.push([x0 + (x1 - x0) * fx, y0 + (y1 - y0) * fy]);
                        }
                    }
                }
                let cells = voronoi_cells_2d(&sites, bounds_min, bounds_max);
                let cell_count = cells.len();
                let point_count = sites.len();
                self.curves.extend(cells);
                Ok(format!(
                    "Created Voronoi2D with {cell_count} cell(s) from {point_count} site(s) bounds {:?}..{:?}",
                    bounds_min, bounds_max
                ))
            }
            "delaunaymesh" | "delaunay_mesh" | "delaunay" => {
                // `DelaunayMesh [point x,y,z ...]` (else last mesh, else defaults).
                let mut points = arch_site_points(&parsed)?;
                if points.len() < 3 {
                    if let Some(mesh) = self.meshes.last() {
                        points = arch_mesh_points(mesh);
                    }
                }
                if points.len() < 3 {
                    points = vec![
                        Vec3::new(0.0, 0.0, 0.0),
                        Vec3::new(10.0, 0.0, 0.0),
                        Vec3::new(10.0, 10.0, 0.0),
                        Vec3::new(0.0, 10.0, 0.0),
                        Vec3::new(5.0, 5.0, 1.0),
                    ];
                }
                let mesh = delaunay_triangulation_2d(&points);
                let tris = mesh.triangle_count();
                let point_count = points.len();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created DelaunayMesh with {tris} triangle(s) from {point_count} point(s)"
                ))
            }
            "convexhull" | "convex_hull" | "convexhull3d" | "convex_hull_3d" => {
                // `ConvexHull [point x,y,z ...]` (else last mesh, else a cube).
                let mut points = arch_site_points(&parsed)?;
                if points.len() < 4 {
                    if let Some(mesh) = self.meshes.last() {
                        let mesh_points = arch_mesh_points(mesh);
                        if mesh_points.len() >= 4 {
                            points = mesh_points;
                        }
                    }
                }
                if points.len() < 4 {
                    points = vec![
                        Vec3::new(-5.0, -5.0, -5.0),
                        Vec3::new(5.0, -5.0, -5.0),
                        Vec3::new(5.0, 5.0, -5.0),
                        Vec3::new(-5.0, 5.0, -5.0),
                        Vec3::new(-5.0, -5.0, 5.0),
                        Vec3::new(5.0, -5.0, 5.0),
                        Vec3::new(5.0, 5.0, 5.0),
                        Vec3::new(-5.0, 5.0, 5.0),
                    ];
                }
                let mesh = convex_hull_3d(&points);
                let tris = mesh.triangle_count();
                let point_count = points.len();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created ConvexHull with {tris} triangle(s) from {point_count} point(s)"
                ))
            }
            "unaanalyze" | "una_analyze" | "una" => {
                // `UnaAnalyze [width] [depth] [nx] [ny] [radius] [beta]`
                // builds a diagonal pedestrian grid, reports the MIT
                // UNA reach/gravity/betweenness leaders, and pushes the
                // street network curves into the document.
                let width = parsed.num(0, &["width", "w", "site_width"], 200.0)?;
                let depth = parsed.num(1, &["depth", "d", "site_depth"], 200.0)?;
                let nx = arch_count(&parsed, 2, &["nx", "columns", "cols"], 8)?.min(48);
                let ny = arch_count(&parsed, 3, &["ny", "rows"], 8)?.min(48);
                let default_radius = width.hypot(depth);
                let radius = parsed.num(4, &["radius", "r"], default_radius)?;
                let beta = parsed.num(5, &["beta", "decay"], 1.0)?;
                require_positive("UnaAnalyze width", width)?;
                require_positive("UnaAnalyze depth", depth)?;
                if !radius.is_finite() || radius < 0.0 {
                    return Err(format!(
                        "UnaAnalyze radius must be a non-negative number, got {radius}"
                    ));
                }
                if !beta.is_finite() || beta < 0.0 {
                    return Err(format!(
                        "UnaAnalyze beta must be a non-negative number, got {beta}"
                    ));
                }
                let network =
                    UnaNetwork::from_grid(width, depth, nx, ny, true);
                let reach = una_reach_all(&network, radius);
                let gravity = una_gravity_all(&network, radius, beta);
                let betweenness = una_betweenness(&network);
                let best_of = |values: &[f64]| -> usize {
                    values
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.total_cmp(b.1))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                let reach_node = best_of(&reach);
                let gravity_node = best_of(&gravity);
                let betweenness_node = best_of(&betweenness);
                let (closeness, straightness) =
                    una_closeness_and_straightness(&network, gravity_node, radius);
                let mean_betweenness =
                    betweenness.iter().sum::<f64>() / betweenness.len().max(1) as f64;
                for edge in &network.edges {
                    self.curves.push(Curve::line(
                        network.nodes[edge.from].position,
                        network.nodes[edge.to].position,
                    ));
                }
                Ok(format!(
                    "UnaAnalyze width={width} depth={depth} nx={nx} ny={ny} radius={radius} beta={beta} nodes={} edges={} max_reach_node={reach_node} max_reach={} max_gravity_node={gravity_node} max_gravity={:.4} max_betweenness_node={betweenness_node} max_betweenness={:.4} mean_betweenness={mean_betweenness:.4} closeness={closeness:.4} straightness={straightness:.4}",
                    network.node_count(),
                    network.edge_count(),
                    reach[reach_node],
                    gravity[gravity_node],
                    betweenness[betweenness_node],
                ))
            }
            "commercialcluster" | "commercial_cluster" => {
                // `CommercialCluster [site_w] [site_d] [nx] [ny]
                // [anchors] [target_far] [beta]`
                let site_w = parsed.num(0, &["width", "w", "site_width"], 240.0)?;
                let site_d = parsed.num(1, &["depth", "d", "site_depth"], 240.0)?;
                let nx = arch_count(&parsed, 2, &["nx", "columns", "cols"], 10)?.min(48);
                let ny = arch_count(&parsed, 3, &["ny", "rows"], 10)?.min(48);
                let anchors = arch_count(&parsed, 4, &["anchors", "anchor_count"], 4)?;
                let target_far = parsed.num(5, &["target_far", "far"], 2.5)?;
                let beta = parsed.num(6, &["beta", "decay"], 1.0)?;
                require_positive("CommercialCluster width", site_w)?;
                require_positive("CommercialCluster depth", site_d)?;
                require_positive("CommercialCluster target_far", target_far)?;
                if !beta.is_finite() || beta < 0.0 {
                    return Err(format!(
                        "CommercialCluster beta must be a non-negative number, got {beta}"
                    ));
                }
                let result = generate_commercial_cluster(
                    site_w,
                    site_d,
                    nx,
                    ny,
                    anchors,
                    target_far,
                    beta,
                );
                let buildings = result.buildings.len();
                let anchor_count = result.anchor_count();
                let plazas = result.plazas.len();
                let achieved_far = result.achieved_far;
                let far_target = result.target_far;
                let total_floor_area = result.total_floor_area;
                let tris = result.mesh.triangle_count();
                let street_count = result.street_curves.len();
                self.meshes.push(result.mesh);
                self.curves.extend(result.street_curves);
                Ok(format!(
                    "Created CommercialCluster site={site_w}x{site_d} nx={nx} ny={ny} anchors={anchor_count} plazas={plazas} buildings={buildings} streets={street_count} achieved_far={achieved_far:.4} target_far={far_target:.4} FAR={achieved_far:.4} total_floor_area={total_floor_area:.2} triangles={tris}"
                ))
            }
            "optimizecluster" | "optimize_cluster" => {
                // `OptimizeCluster [site_w] [site_d] [target_far]
                // [candidates] [beta]` — Pareto sweep over
                // CommercialCluster configurations.
                let site_w = parsed.num(0, &["width", "w", "site_width"], 180.0)?;
                let site_d = parsed.num(1, &["depth", "d", "site_depth"], 140.0)?;
                let target_far = parsed.num(2, &["target_far", "far"], 3.0)?;
                let candidates =
                    arch_count(&parsed, 3, &["candidates", "num_candidates", "count"], 8)?
                        .clamp(3, 16);
                let beta = parsed.num(4, &["beta", "decay"], 1.0)?;
                require_positive("OptimizeCluster width", site_w)?;
                require_positive("OptimizeCluster depth", site_d)?;
                require_positive("OptimizeCluster target_far", target_far)?;
                if !beta.is_finite() || beta < 0.0 {
                    return Err(format!(
                        "OptimizeCluster beta must be a non-negative number, got {beta}"
                    ));
                }
                let report = optimize_commercial_cluster_pareto(
                    site_w,
                    site_d,
                    target_far,
                    candidates,
                    beta,
                );
                let candidate_count = report.candidates.len();
                let pareto_count = report.pareto_indices.len();
                let pareto_indices = report.pareto_indices.clone();
                let recommended = report.recommended_index;
                let best_candidate = &report.candidates[recommended];
                let (nx, ny, anchors) = (best_candidate.nx, best_candidate.ny, best_candidate.anchor_count);
                let achieved_far = best_candidate.achieved_far;
                let far_target = best_candidate.target_far;
                let far_accuracy = best_candidate.far_accuracy;
                let mean_gravity = best_candidate.mean_gravity;
                let daylight_svf = best_candidate.mean_daylight_svf;
                let best = report.best_cluster;
                let buildings = best.buildings.len();
                let plazas = best.plazas.len();
                let tris = best.mesh.triangle_count();
                let street_count = best.street_curves.len();
                self.meshes.push(best.mesh);
                self.meshes.push(best.heatmap_mesh);
                self.curves.extend(best.street_curves);
                Ok(format!(
                    "Created OptimizeCluster site={site_w}x{site_d} candidates={candidate_count} pareto={pareto_count} pareto_indices={pareto_indices:?} recommended={recommended} nx={nx} ny={ny} anchors={anchors} buildings={buildings} plazas={plazas} streets={street_count} target_far={far_target:.4} far={achieved:.4} FAR={achieved:.4} far_accuracy={far_accuracy:.4} gravity={mean_gravity:.4} svf={daylight_svf:.4} triangles={tris}",
                    achieved = achieved_far,
                ))
            }
            "spacesyntaxvga" | "space_syntax_vga" | "spacesyntax" | "vga" => {
                // `SpaceSyntaxVGA [width] [depth] [cols] [rows]`
                // analyses the document curves as obstacle walls (an
                // empty rectangle boundary when the document has no
                // curves) and reports depthmapX VGA aggregates.
                let width = parsed.num(0, &["width", "w"], 80.0)?;
                let depth = parsed.num(1, &["depth", "d"], 60.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 24)?.min(64);
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 18)?.min(64);
                require_positive("SpaceSyntaxVGA width", width)?;
                require_positive("SpaceSyntaxVGA depth", depth)?;
                let walls: Vec<Curve> = if self.curves.is_empty() {
                    vec![Curve::rectangle(
                        Plane::from_origin_normal(
                            Vec3::new(width * 0.5, depth * 0.5, 0.0),
                            Vec3::unit_z(),
                        ),
                        width,
                        depth,
                    )]
                } else {
                    self.curves.clone()
                };
                let report = compute_vga_analysis(
                    Vec3::new(0.0, 0.0, 0.0),
                    Vec3::new(width, depth, 0.0),
                    cols,
                    rows,
                    &walls,
                );
                Ok(format!(
                    "SpaceSyntaxVGA width={width} depth={depth} cols={} rows={} cells={} free_cells={} obstacles={} mean_connectivity={:.4} mean_depth={:.4} mean_integration={:.4} vga_mean_integration={:.4} max_integration={:.4} mean_clustering={:.4} intelligibility_r2={:.4} vga_intelligibility_r2={:.4}",
                    report.cols,
                    report.rows,
                    report.cell_count,
                    report.free_cell_count,
                    report.obstacle_count,
                    report.mean_connectivity,
                    report.mean_depth,
                    report.mean_integration,
                    report.mean_integration,
                    report.max_integration,
                    report.mean_clustering_coefficient,
                    report.intelligibility_r2,
                    report.intelligibility_r2,
                ))
            }
            "commercialfloorplan" | "commercial_floorplan" => {
                // `CommercialFloorplan [width] [depth] [anchors]
                // [atrium_ratio] [shops]`
                let width = parsed.num(0, &["width", "w"], 100.0)?;
                let depth = parsed.num(1, &["depth", "d"], 70.0)?;
                let anchors = arch_count(&parsed, 2, &["anchors", "anchor_count"], 4)?;
                let atrium_ratio = parsed.num(3, &["atrium_ratio", "atrium"], 0.18)?;
                let shops = arch_count(
                    &parsed,
                    4,
                    &["shops", "shop_count", "target_shop_count"],
                    28,
                )?;
                require_positive("CommercialFloorplan width", width)?;
                require_positive("CommercialFloorplan depth", depth)?;
                if !atrium_ratio.is_finite() || !(0.0..=0.6).contains(&atrium_ratio) {
                    return Err(format!(
                        "CommercialFloorplan atrium_ratio must be between 0 and 0.6, got {atrium_ratio}"
                    ));
                }
                let plan = generate_commercial_floorplan(
                    width,
                    depth,
                    anchors,
                    atrium_ratio,
                    shops,
                );
                let anchor_count = plan.anchor_count;
                let shop_count = plan.shop_count;
                let wall_count = plan.wall_curves.len();
                let walls_tris = plan.walls_mesh.triangle_count();
                let floor_tris = plan.floor_mesh.triangle_count();
                let integration = plan.vga_mean_integration;
                let intelligibility = plan.vga_intelligibility_r2;
                let actual_ratio = plan.actual_atrium_ratio;
                self.meshes.push(plan.walls_mesh);
                self.meshes.push(plan.floor_mesh);
                self.curves.extend(plan.wall_curves);
                Ok(format!(
                    "Created CommercialFloorplan width={width} depth={depth} anchors={anchor_count} shops={shop_count} atrium_ratio={atrium_ratio} actual_atrium_ratio={actual_ratio:.4} vga_mean_integration={integration:.4} mean_integration={integration:.4} vga_intelligibility_r2={intelligibility:.4} intelligibility_r2={intelligibility:.4} wall_curves={wall_count} walls_triangles={walls_tris} floor_triangles={floor_tris}"
                ))
            }
            "solarradiation" | "solar_radiation" => {
                // `SolarRadiation [width] [depth] [cols] [rows] [latitude]`
                // — annual solar radiation over the existing document
                // meshes as obstacles, as a heatmap mesh.
                let width = parsed.num(0, &["width", "w"], 80.0)?;
                let depth = parsed.num(1, &["depth", "d"], 60.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 12)?.min(256);
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 10)?.min(256);
                let latitude = parsed.num(4, &["latitude", "lat"], 39.9)?;
                require_positive("SolarRadiation width", width)?;
                require_positive("SolarRadiation depth", depth)?;
                let obstacles = self.meshes.clone();
                let report =
                    compute_solar_radiation_grid(width, depth, cols, rows, latitude, &obstacles);
                let (cols, rows) = (report.cols, report.rows);
                let mean_kwh = report.mean_kwh_m2;
                let max_kwh = report.max_kwh_m2;
                let shaded_ratio = report.shaded_ratio;
                let tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created SolarRadiation width={width} depth={depth} cols={cols} rows={rows} latitude={latitude} mean_kwh={mean_kwh:.4} mean_kwh_m2={mean_kwh:.4} max_kwh={max_kwh:.4} max_kwh_m2={max_kwh:.4} shaded_ratio={shaded_ratio:.4} obstacles={} triangles={tris}",
                    obstacles.len()
                ))
            }
            "windcanyon" | "wind_canyon" => {
                // `WindCanyon [width] [depth] [cols] [rows] [wind_speed]
                // [wind_dir_deg] [ribbon_count]` — pedestrian wind over
                // the existing document meshes as obstacles, as a
                // heatmap plus streamline ribbons and curves.
                let width = parsed.num(0, &["width", "w"], 80.0)?;
                let depth = parsed.num(1, &["depth", "d"], 60.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 12)?.min(256);
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 10)?.min(256);
                let wind_speed = parsed.num(4, &["wind_speed", "speed"], 4.5)?;
                let wind_dir_deg =
                    parsed.num(5, &["wind_dir_deg", "wind_dir", "direction"], 315.0)?;
                let ribbon_count = arch_count(
                    &parsed,
                    6,
                    &["ribbon_count", "ribbons", "streamline_count"],
                    9,
                )?;
                require_positive("WindCanyon width", width)?;
                require_positive("WindCanyon depth", depth)?;
                if !wind_speed.is_finite() || wind_speed < 0.0 {
                    return Err(format!(
                        "WindCanyon wind_speed must be a non-negative number, got {wind_speed}"
                    ));
                }
                let obstacles = self.meshes.clone();
                let report = compute_wind_canyon(
                    width,
                    depth,
                    cols,
                    rows,
                    wind_speed,
                    wind_dir_deg,
                    &obstacles,
                );
                let (cols, rows) = (report.cols, report.rows);
                let format_stat = |v: Option<f64>| {
                    v.map_or_else(|| "unavailable".to_owned(), |x| format!("{x:.4}"))
                };
                let mean_speed = format_stat(report.mean_speed_ms);
                let venturi_peak = format_stat(report.venturi_peak_ms);
                let comfort_ratio = format_stat(report.comfort_ratio);
                let (eligible, excluded, qualifying) =
                    (report.eligible_cells, report.excluded_cells, report.qualifying_cells);
                let (ribbon_mesh, streamline_curves) = generate_wind_streamlines(
                    width,
                    depth,
                    wind_dir_deg,
                    wind_speed,
                    ribbon_count,
                    &obstacles,
                );
                let streamline_count = streamline_curves.len();
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                let ribbon_tris = ribbon_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                self.meshes.push(ribbon_mesh);
                self.curves.extend(streamline_curves);
                Ok(format!(
                    "Created WindCanyon width={width} depth={depth} cols={cols} rows={rows} wind_speed={wind_speed} wind_dir_deg={wind_dir_deg} mean_speed={mean_speed} mean_speed_ms={mean_speed} venturi_peak={venturi_peak} venturi_peak_ms={venturi_peak} comfort_ratio={comfort_ratio} eligible_cells={eligible} excluded_cells={excluded} qualifying_cells={qualifying} streamlines={streamline_count} obstacles={} heatmap_triangles={heatmap_tris} ribbon_triangles={ribbon_tris}",
                    obstacles.len()
                ))
            }
            "solarcourtyard" | "solar_courtyard" => {
                // `SolarCourtyard [site_w] [site_d] [target_far]
                // [latitude] [south_step_ratio]`
                let site_w = parsed.num(0, &["site_w", "width", "w"], 100.0)?;
                let site_d = parsed.num(1, &["site_d", "depth", "d"], 80.0)?;
                let target_far = parsed.num(2, &["target_far", "far"], 2.6)?;
                let latitude = parsed.num(3, &["latitude", "lat"], 39.9)?;
                let south_step_ratio =
                    parsed.num(4, &["south_step_ratio", "step_ratio"], 0.45)?;
                require_positive("SolarCourtyard site_w", site_w)?;
                require_positive("SolarCourtyard site_d", site_d)?;
                require_positive("SolarCourtyard target_far", target_far)?;
                let result =
                    generate_solar_courtyard(site_w, site_d, target_far, latitude, south_step_ratio);
                let far = result.achieved_far;
                let sun_hours = result.courtyard_sun_hours;
                let pv_mwh = result.annual_pv_yield_mwh;
                let mean_kwh = result.mean_solar_kwh_m2;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                Ok(format!(
                    "Created SolarCourtyard site_w={site_w} site_d={site_d} target_far={target_far} latitude={latitude} far={far:.4} achieved_far={far:.4} sun_hours={sun_hours:.4} courtyard_sun_hours={sun_hours:.4} pv_mwh={pv_mwh:.4} pv_yield_mwh={pv_mwh:.4} mean_kwh={mean_kwh:.4} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "egressanalyze" | "egress_analyze" => {
                // `EgressAnalyze [width] [depth] [cols] [rows]
                // [sprinklered=1]` — multi-source Dijkstra fire
                // egress over the existing document meshes as
                // obstacles, emitted as a depthmapX heatmap mesh.
                let width = parsed.num(0, &["width", "w"], 48.0)?;
                let depth = parsed.num(1, &["depth", "d"], 36.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 16)?;
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 12)?;
                let sprinklered = if parsed.has_token(&["true", "yes"]) {
                    true
                } else if parsed.has_token(&["false", "no"]) {
                    false
                } else {
                    parsed.num(4, &["sprinklered", "sprinkler"], 1.0)? != 0.0
                };
                require_positive("EgressAnalyze width", width)?;
                require_positive("EgressAnalyze depth", depth)?;
                let obstacles = self.meshes.clone();
                let report =
                    compute_egress_dijkstra(width, depth, cols, rows, &[], &obstacles, sprinklered);
                let (cols, rows) = (report.cols, report.rows);
                let max_travel_m = report.max_travel_m;
                let mean_travel_m = report.mean_travel_m;
                let ibc_compliant = report.ibc_compliant;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created EgressAnalyze width={width} depth={depth} cols={cols} rows={rows} sprinklered={} max_travel_m={max_travel_m:.4} mean_travel_m={mean_travel_m:.4} max_allowed_m={:.1} ibc_compliant={} reachable_ratio={:.4} obstacles={} heatmap_triangles={heatmap_tris}",
                    sprinklered as u8,
                    report.max_allowed_m,
                    ibc_compliant,
                    report.reachable_ratio,
                    obstacles.len()
                ))
            }
            "daylightdepth" | "daylight_depth" => {
                // `DaylightDepth [width] [depth] [cols] [rows]
                // [floor_height]` — EN 17037 perimeter daylight
                // depth over the existing document meshes as
                // obstacles, emitted as a viridis heatmap mesh.
                let width = parsed.num(0, &["width", "w"], 48.0)?;
                let depth = parsed.num(1, &["depth", "d"], 36.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 16)?;
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 12)?;
                let floor_height = parsed.num(4, &["floor_height", "height"], 4.0)?;
                require_positive("DaylightDepth width", width)?;
                require_positive("DaylightDepth depth", depth)?;
                require_positive("DaylightDepth floor_height", floor_height)?;
                let obstacles = self.meshes.clone();
                let report =
                    compute_daylight_depth(width, depth, cols, rows, floor_height, &obstacles);
                let (cols, rows) = (report.cols, report.rows);
                let mean_depth_m = report.mean_depth_m;
                let daylit_ratio = report.daylit_ratio;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created DaylightDepth width={width} depth={depth} cols={cols} rows={rows} floor_height={floor_height} mean_depth_m={mean_depth_m:.4} daylit_ratio={daylit_ratio:.4} daylit_threshold_m={:.4} obstacles={} heatmap_triangles={heatmap_tris}",
                    report.daylit_threshold_m,
                    obstacles.len()
                ))
            }
            "towercoreplan" | "tower_core_plan" | "corefloorplan" => {
                // `TowerCorePlan [width] [depth] [floors]
                // [floor_height] [lease_bays]` — high-rise core &
                // leasing floorplan with egress/daylight
                // certification, emitted as mesh + heatmap +
                // loop corridor curves.
                let width = parsed.num(0, &["width", "w"], 48.0)?;
                let depth = parsed.num(1, &["depth", "d"], 36.0)?;
                let floors = arch_count(&parsed, 2, &["floors", "floor_count", "levels"], 24)?;
                let floor_height = parsed.num(3, &["floor_height", "height"], 4.0)?;
                let lease_bays =
                    arch_count(&parsed, 4, &["lease_bays", "bays"], 8)?;
                require_positive("TowerCorePlan width", width)?;
                require_positive("TowerCorePlan depth", depth)?;
                require_positive("TowerCorePlan floor_height", floor_height)?;
                let result = generate_core_floorplan(width, depth, floors, floor_height, lease_bays);
                let efficiency = result.core_efficiency;
                let max_egress_m = result.max_egress_m;
                let daylit_ratio = result.daylit_ratio;
                let ibc_compliant = result.ibc_compliant;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let corridor_count = result.corridor_curves.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.corridor_curves);
                Ok(format!(
                    "Created TowerCorePlan width={width} depth={depth} floors={} floor_height={floor_height} lease_bays={lease_bays} efficiency={efficiency:.4} core_efficiency={efficiency:.4} max_egress_m={max_egress_m:.4} daylit_ratio={daylit_ratio:.4} ibc_compliant={} elevators={} stair_separation_m={:.4} corridors={corridor_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}",
                    result.floors,
                    ibc_compliant,
                    result.elevator_count,
                    result.stair_separation_m
                ))
            }
            "parkinglayout" | "parking_layout" => {
                // `ParkingLayout [width] [depth] [stall_w]
                // [stall_d] [aisle_w]` — automated underground
                // parking layout with ADA bays, column grid and
                // drive-aisle curves.
                let width = parsed.num(0, &["width", "w"], 72.0)?;
                let depth = parsed.num(1, &["depth", "d"], 54.0)?;
                let stall_w = parsed.num(2, &["stall_w", "stall_width"], 2.5)?;
                let stall_d = parsed.num(3, &["stall_d", "stall_depth"], 5.2)?;
                let aisle_w = parsed.num(4, &["aisle_w", "aisle_width", "aisle"], 6.0)?;
                require_positive("ParkingLayout width", width)?;
                require_positive("ParkingLayout depth", depth)?;
                require_positive("ParkingLayout stall_w", stall_w)?;
                require_positive("ParkingLayout stall_d", stall_d)?;
                require_positive("ParkingLayout aisle_w", aisle_w)?;
                let result = generate_parking_layout(width, depth, stall_w, stall_d, aisle_w);
                let stalls = result.stall_count;
                let ada = result.ada_stall_count;
                let area_per_stall = result.area_per_stall_m2;
                let mesh_tris = result.mesh.triangle_count();
                let aisle_count = result.aisle_curves.len();
                self.meshes.push(result.mesh);
                self.curves.extend(result.aisle_curves);
                Ok(format!(
                    "Created ParkingLayout width={width} depth={depth} stall_w={stall_w} stall_d={stall_d} aisle_w={aisle_w} stalls={stalls} stall_count={stalls} ada={ada} ada_stall_count={ada} columns={} area_per_stall={area_per_stall:.4} area_per_stall_m2={area_per_stall:.4} aisles={aisle_count} triangles={mesh_tris}",
                    result.column_count
                ))
            }
            "trussfea" | "truss_fea" => {
                // `TrussFEA [span] [width] [depth] [bays] [load_kn] [material_code]`
                // — 3D Warren-Pratt space truss FEA with conjugate-gradient
                // direct stiffness, emitted as a Turbo utilization heatmap.
                let span = parsed.num(0, &["span"], 24.0)?;
                let width = parsed.num(1, &["width", "w"], 4.0)?;
                let depth = parsed.num(2, &["depth", "d"], 2.4)?;
                let bays = arch_count(&parsed, 3, &["bays"], 8)?.min(24);
                let load_kn = parsed.num(4, &["load_kn", "load"], 120.0)?;
                let material_code = parsed.num(5, &["material_code", "material"], 0.0)?;
                require_positive("TrussFEA span", span)?;
                require_positive("TrussFEA width", width)?;
                require_positive("TrussFEA depth", depth)?;
                require_positive("TrussFEA load_kn", load_kn)?;
                if !material_code.is_finite() || material_code < 0.0 {
                    return Err(format!(
                        "TrussFEA material_code must be a non-negative integer, got {material_code}"
                    ));
                }
                let material_code = material_code as i64;
                let report =
                    compute_truss_fea_3d(span, width, depth, bays, load_kn, material_code);
                let members = report.member_forces_kn.len();
                let max_deflection_mm = report.max_deflection_mm;
                let deflection_ratio = report.deflection_ratio;
                let max_utilization = report.max_utilization;
                let total_mass_kg = report.total_mass_kg;
                let embodied_carbon_kg = report.embodied_carbon_kg;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created TrussFEA span={span} width={width} depth={depth} bays={bays} load_kn={load_kn} material_code={material_code} members={members} max_deflection_mm={max_deflection_mm:.4} deflection_ratio={deflection_ratio:.4} max_utilization={max_utilization:.4} total_mass_kg={total_mass_kg:.4} embodied_carbon_kg={embodied_carbon_kg:.4} heatmap_triangles={heatmap_tris}"
                ))
            }
            "funicularvault" | "funicular_vault" => {
                // `FunicularVault [span_x] [span_y] [nx] [ny] [load_kn_m2]
                // [force_density] [oculus_ratio]` — funicular compression
                // vault shell, Turbo heatmap and thrust rib curves.
                let span_x = parsed.num(0, &["span_x"], 28.0)?;
                let span_y = parsed.num(1, &["span_y"], 24.0)?;
                let nx = arch_count(&parsed, 2, &["nx"], 14)?.min(28);
                let ny = arch_count(&parsed, 3, &["ny"], 12)?.min(28);
                let load_kn_m2 = parsed.num(4, &["load_kn_m2", "load"], 6.5)?;
                let force_density = parsed.num(5, &["force_density", "q"], 16.0)?;
                let oculus_ratio = parsed.num(6, &["oculus_ratio", "oculus"], 0.18)?;
                require_positive("FunicularVault span_x", span_x)?;
                require_positive("FunicularVault span_y", span_y)?;
                require_positive("FunicularVault load_kn_m2", load_kn_m2)?;
                require_positive("FunicularVault force_density", force_density)?;
                if !oculus_ratio.is_finite() || !(0.0..=0.35).contains(&oculus_ratio) {
                    return Err(format!(
                        "FunicularVault oculus_ratio must be within 0..=0.35, got {oculus_ratio}"
                    ));
                }
                let result = generate_funicular_vault_shell(
                    span_x,
                    span_y,
                    nx,
                    ny,
                    load_kn_m2,
                    force_density,
                    oculus_ratio,
                );
                let crown_height_m = result.crown_height_m;
                let horizontal_thrust_kn = result.horizontal_thrust_kn;
                let embodied_carbon_kg = result.embodied_carbon_kg;
                let shell_volume_m3 = result.shell_volume_m3;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let rib_count = result.rib_curves.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.rib_curves);
                Ok(format!(
                    "Created FunicularVault span_x={span_x} span_y={span_y} nx={nx} ny={ny} load_kn_m2={load_kn_m2} force_density={force_density} oculus_ratio={oculus_ratio} crown_height_m={crown_height_m:.4} horizontal_thrust_kn={horizontal_thrust_kn:.4} embodied_carbon_kg={embodied_carbon_kg:.4} shell_volume_m3={shell_volume_m3:.4} ribs={rib_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "timbergridshell" | "timber_gridshell" => {
                // `TimberGridshell [span_x] [span_y] [rise] [grid_u]
                // [grid_v] [section_m]` — glulam diagrid gridshell with a
                // viridis utilization heatmap and lamella curves.
                let span_x = parsed.num(0, &["span_x"], 32.0)?;
                let span_y = parsed.num(1, &["span_y"], 22.0)?;
                let rise = parsed.num(2, &["rise"], 6.5)?;
                let grid_u = arch_count(&parsed, 3, &["grid_u", "u"], 10)?.min(28);
                let grid_v = arch_count(&parsed, 4, &["grid_v", "v"], 8)?.min(28);
                let section_m = parsed.num(5, &["section_m", "section"], 0.24)?;
                require_positive("TimberGridshell span_x", span_x)?;
                require_positive("TimberGridshell span_y", span_y)?;
                require_positive("TimberGridshell rise", rise)?;
                require_positive("TimberGridshell section_m", section_m)?;
                let result = generate_timber_gridshell(
                    span_x, span_y, rise, grid_u, grid_v, section_m,
                );
                let max_deflection_mm = result.max_deflection_mm;
                let timber_volume_m3 = result.timber_volume_m3;
                let embodied_carbon_kg = result.embodied_carbon_kg;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let lamella_count = result.lamella_curves.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.lamella_curves);
                Ok(format!(
                    "Created TimberGridshell span_x={span_x} span_y={span_y} rise={rise} grid_u={grid_u} grid_v={grid_v} section_m={section_m} max_deflection_mm={max_deflection_mm:.4} timber_volume_m3={timber_volume_m3:.4} embodied_carbon_kg={embodied_carbon_kg:.4} lamellas={lamella_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "topooptcantilever" | "topo_opt_cantilever" => {
                // `TopoOptCantilever [length] [height] [thickness] [nx]
                // [ny] [volume_fraction]` — SIMP topology optimization with
                // a Turbo density heatmap.
                let length = parsed.num(0, &["length", "l"], 18.0)?;
                let height = parsed.num(1, &["height", "h"], 6.0)?;
                let thickness = parsed.num(2, &["thickness", "t"], 1.2)?;
                let nx = arch_count(&parsed, 3, &["nx"], 18)?.clamp(6, 28);
                let ny = arch_count(&parsed, 4, &["ny"], 6)?.clamp(4, 14);
                let volume_fraction =
                    parsed.num(5, &["volume_fraction", "vf", "fraction"], 0.45)?;
                require_positive("TopoOptCantilever length", length)?;
                require_positive("TopoOptCantilever height", height)?;
                require_positive("TopoOptCantilever thickness", thickness)?;
                if !volume_fraction.is_finite() || !(0.20..=0.85).contains(&volume_fraction) {
                    return Err(format!(
                        "TopoOptCantilever volume_fraction must be within 0.20..=0.85, got {volume_fraction}"
                    ));
                }
                let result = generate_topo_opt_cantilever(
                    length,
                    height,
                    thickness,
                    nx,
                    ny,
                    volume_fraction,
                );
                let compliance_ratio = result.compliance_ratio;
                let achieved_volume_fraction = result.achieved_volume_fraction;
                let mass_reduction_pct = result.mass_reduction_pct;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                Ok(format!(
                    "Created TopoOptCantilever length={length} height={height} thickness={thickness} nx={nx} ny={ny} volume_fraction={volume_fraction} compliance_ratio={compliance_ratio:.4} achieved_volume_fraction={achieved_volume_fraction:.4} mass_reduction_pct={mass_reduction_pct:.4} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "embodiedcarbon" | "embodied_carbon" => {
                // `EmbodiedCarbon [gfa_m2] [floors] [span_m] [system_code]`
                // — EN 15978 A1-A3 structural carbon against RIBA 2030.
                let gfa_m2 = parsed.num(0, &["gfa_m2", "gfa", "area"], 4800.0)?;
                let floors = arch_count(&parsed, 1, &["floors"], 6)?.min(100);
                let span_m = parsed.num(2, &["span_m", "span"], 9.0)?;
                let system_code = parsed.num(3, &["system_code", "system"], 0.0)?;
                require_positive("EmbodiedCarbon gfa_m2", gfa_m2)?;
                require_positive("EmbodiedCarbon span_m", span_m)?;
                if !system_code.is_finite() || !(0.0..=3.0).contains(&system_code) {
                    return Err(format!(
                        "EmbodiedCarbon system_code must be within 0..=3, got {system_code}"
                    ));
                }
                let report =
                    compute_embodied_carbon_lca(gfa_m2, floors, span_m, system_code as i64);
                let carbon_intensity_kg_m2 = report.carbon_intensity_kg_m2;
                let total_co2e_tonnes = report.total_co2e_tonnes;
                let timber_vs_rc_savings_pct = report.timber_vs_rc_savings_pct;
                let riba_2030_compliant = report.riba_2030_compliant;
                let comparison = report
                    .comparison_kg_m2
                    .iter()
                    .map(|value| format!("{value:.1}"))
                    .collect::<Vec<_>>()
                    .join(",");
                Ok(format!(
                    "Created EmbodiedCarbon gfa_m2={gfa_m2} floors={floors} span_m={span_m} system_code={} carbon_intensity_kg_m2={carbon_intensity_kg_m2:.4} total_co2e_tonnes={total_co2e_tonnes:.4} timber_vs_rc_savings_pct={timber_vs_rc_savings_pct:.4} riba_2030_compliant={riba_2030_compliant} comparison_kg_m2=[{comparison}]",
                    system_code as i64
                ))
            }
            "sabinert60" | "sabine_rt60" => {
                // `SabineRT60 [volume_m3] [surface_area_m2] [mean_absorption]
                // [audience_count] [hall_type_code]` — Sabine and Eyring
                // RT60 with six octave bands and the ISO 3382 target.
                let volume_m3 = parsed.num(0, &["volume_m3", "volume"], 15000.0)?;
                let surface_area_m2 = parsed.num(1, &["surface_area_m2", "surface"], 4200.0)?;
                let mean_absorption =
                    parsed.num(2, &["mean_absorption", "absorption", "alpha"], 0.22)?;
                let audience_count =
                    arch_count(&parsed, 3, &["audience_count", "audience"], 1200)?.min(10_000);
                let hall_type_code =
                    parsed.num(4, &["hall_type_code", "hall_type", "hall"], 0.0)?;
                require_positive("SabineRT60 volume_m3", volume_m3)?;
                require_positive("SabineRT60 surface_area_m2", surface_area_m2)?;
                if !mean_absorption.is_finite() || !(0.0..=1.0).contains(&mean_absorption) {
                    return Err(format!(
                        "SabineRT60 mean_absorption must be within 0..=1, got {mean_absorption}"
                    ));
                }
                if !hall_type_code.is_finite() || !(0.0..=2.0).contains(&hall_type_code) {
                    return Err(format!(
                        "SabineRT60 hall_type_code must be within 0..=2, got {hall_type_code}"
                    ));
                }
                let report = compute_sabine_eyring_rt60(
                    volume_m3,
                    surface_area_m2,
                    mean_absorption,
                    audience_count,
                    hall_type_code as i32,
                );
                let bands = report
                    .band_rt60_s
                    .iter()
                    .map(|value| format!("{value:.4}"))
                    .collect::<Vec<_>>()
                    .join(",");
                Ok(format!(
                    "Created SabineRT60 volume_m3={volume_m3} surface_area_m2={surface_area_m2} mean_absorption={mean_absorption} audience_count={audience_count} hall_type_code={} rt60_sabine_s={:.4} rt60_eyring_s={:.4} band_rt60_s=[{bands}] optimal_deviation_s={:.4} iso3382_compliant={:.0}",
                    hall_type_code as i32,
                    report.rt60_sabine_s,
                    report.rt60_eyring_s,
                    report.optimal_deviation_s,
                    report.iso3382_compliant,
                ))
            }
            "auditoriumraytrace" | "auditorium_raytrace" => {
                // `AuditoriumRaytrace [length] [width] [height] [cols]
                // [rows] [canopy_tilt_deg]` — image-source C80 clarity,
                // STI estimate and a Viridis heatmap with reflection rays.
                let length = parsed.num(0, &["length", "l"], 42.0)?;
                let width = parsed.num(1, &["width", "w"], 26.0)?;
                let height = parsed.num(2, &["height", "h"], 16.0)?;
                let cols = arch_count(&parsed, 3, &["cols"], 14)?.clamp(4, 28);
                let rows = arch_count(&parsed, 4, &["rows"], 10)?.clamp(4, 20);
                let canopy_tilt_deg = parsed.num(5, &["canopy_tilt_deg", "tilt"], 12.0)?;
                require_positive("AuditoriumRaytrace length", length)?;
                require_positive("AuditoriumRaytrace width", width)?;
                require_positive("AuditoriumRaytrace height", height)?;
                if !canopy_tilt_deg.is_finite() || !(-35.0..=35.0).contains(&canopy_tilt_deg) {
                    return Err(format!(
                        "AuditoriumRaytrace canopy_tilt_deg must be within -35..=35, got {canopy_tilt_deg}"
                    ));
                }
                let report = compute_auditorium_raytrace(
                    length,
                    width,
                    height,
                    cols,
                    rows,
                    canopy_tilt_deg,
                );
                let receivers = report.clarity_c80_db.len();
                let mean_c80_db = report.mean_c80_db;
                let mean_sti = report.mean_sti;
                let early_energy_ratio = report.early_energy_ratio;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                let ray_count = report.rays.len();
                self.meshes.push(report.heatmap_mesh);
                self.curves.extend(report.rays);
                Ok(format!(
                    "Created AuditoriumRaytrace length={length} width={width} height={height} cols={cols} rows={rows} canopy_tilt_deg={canopy_tilt_deg} receivers={receivers} mean_c80_db={mean_c80_db:.4} mean_sti={mean_sti:.4} early_energy_ratio={early_energy_ratio:.4} rays={ray_count} heatmap_triangles={heatmap_tris}"
                ))
            }
            "concerthall" | "concert_hall" => {
                // `ConcertHall [length] [width] [height] [rake_deg]
                // [canopy_panels] [canopy_tilt_deg]` — hall shell, seats,
                // C80 heatmap, ray paths and Eyring RT60.
                let length = parsed.num(0, &["length", "l"], 44.0)?;
                let width = parsed.num(1, &["width", "w"], 26.0)?;
                let height = parsed.num(2, &["height", "h"], 16.0)?;
                let rake_deg = parsed.num(3, &["rake_deg", "rake"], 10.0)?;
                let canopy_panels =
                    arch_count(&parsed, 4, &["canopy_panels", "panels"], 7)?.clamp(1, 12);
                let canopy_tilt_deg = parsed.num(5, &["canopy_tilt_deg", "tilt"], 12.0)?;
                require_positive("ConcertHall length", length)?;
                require_positive("ConcertHall width", width)?;
                require_positive("ConcertHall height", height)?;
                if !rake_deg.is_finite() || !(0.0..=30.0).contains(&rake_deg) {
                    return Err(format!(
                        "ConcertHall rake_deg must be within 0..=30, got {rake_deg}"
                    ));
                }
                if !canopy_tilt_deg.is_finite() || !(-35.0..=35.0).contains(&canopy_tilt_deg) {
                    return Err(format!(
                        "ConcertHall canopy_tilt_deg must be within -35..=35, got {canopy_tilt_deg}"
                    ));
                }
                let result = generate_concert_hall_shell(
                    length,
                    width,
                    height,
                    rake_deg,
                    canopy_panels,
                    canopy_tilt_deg,
                );
                let rt60_eyring_s = result.rt60_eyring_s;
                let mean_c80_db = result.mean_c80_db;
                let mean_sti = result.mean_sti;
                let seat_count = result.seat_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let ray_count = result.rays.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.rays);
                Ok(format!(
                    "Created ConcertHall length={length} width={width} height={height} rake_deg={rake_deg} canopy_panels={canopy_panels} canopy_tilt_deg={canopy_tilt_deg} seats={seat_count} rt60_eyring_s={rt60_eyring_s:.4} mean_c80_db={mean_c80_db:.4} mean_sti={mean_sti:.4} rays={ray_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "acousticcanopy" | "acoustic_canopy" => {
                // `AcousticCanopy [span_x] [span_y] [mount_height]
                // [panel_rows] [panel_cols] [target_focus_y]` — suspended
                // reflector panels, coverage heatmap and focus rays.
                let span_x = parsed.num(0, &["span_x"], 22.0)?;
                let span_y = parsed.num(1, &["span_y"], 18.0)?;
                let mount_height = parsed.num(2, &["mount_height", "height", "mount"], 11.5)?;
                let panel_rows = arch_count(&parsed, 3, &["panel_rows", "rows"], 5)?.clamp(1, 8);
                let panel_cols = arch_count(&parsed, 4, &["panel_cols", "cols"], 4)?.clamp(1, 8);
                let target_focus_y =
                    parsed.num(5, &["target_focus_y", "focus_y", "focus"], 26.0)?;
                require_positive("AcousticCanopy span_x", span_x)?;
                require_positive("AcousticCanopy span_y", span_y)?;
                require_positive("AcousticCanopy mount_height", mount_height)?;
                let result = generate_acoustic_canopy_array(
                    span_x,
                    span_y,
                    mount_height,
                    panel_rows,
                    panel_cols,
                    target_focus_y,
                );
                let coverage_uniformity = result.coverage_uniformity;
                let mean_gain_db = result.mean_gain_db;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let ray_count = result.rays.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.rays);
                Ok(format!(
                    "Created AcousticCanopy span_x={span_x} span_y={span_y} mount_height={mount_height} panel_rows={panel_rows} panel_cols={panel_cols} target_focus_y={target_focus_y} coverage_uniformity={coverage_uniformity:.4} mean_gain_db={mean_gain_db:.4} rays={ray_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "walkshedisochrone" | "walkshed_isochrone" => {
                // `WalkshedIsochrone [width] [depth] [cols] [rows]
                // [walk_speed_mps] [transit_stops]` — 15-minute walkshed
                // heatmap, 5/10/15-minute coverage and contours.
                let width = parsed.num(0, &["width", "w"], 600.0)?;
                let depth = parsed.num(1, &["depth", "d"], 480.0)?;
                let cols = arch_count(&parsed, 2, &["cols"], 16)?.clamp(4, 32);
                let rows = arch_count(&parsed, 3, &["rows"], 12)?.clamp(4, 24);
                let walk_speed_mps =
                    parsed.num(4, &["walk_speed_mps", "walk_speed", "speed"], 1.35)?;
                let transit_stops =
                    arch_count(&parsed, 5, &["transit_stops", "stops"], 2)?.clamp(1, 6);
                require_positive("WalkshedIsochrone width", width)?;
                require_positive("WalkshedIsochrone depth", depth)?;
                require_positive("WalkshedIsochrone walk_speed_mps", walk_speed_mps)?;
                let report = compute_isochrone_walkshed(
                    width,
                    depth,
                    cols,
                    rows,
                    walk_speed_mps,
                    transit_stops,
                );
                let pct_within_5min = report.pct_within_5min;
                let pct_within_10min = report.pct_within_10min;
                let pct_within_15min = report.pct_within_15min;
                let mean_walk_min = report.mean_walk_min;
                let walk_cells = report.walk_time_min.len();
                let contour_count = report.contours.len();
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                self.curves.extend(report.contours);
                Ok(format!(
                    "Created WalkshedIsochrone width={width} depth={depth} cols={cols} rows={rows} walk_speed_mps={walk_speed_mps} transit_stops={transit_stops} cells={walk_cells} pct_within_5min={pct_within_5min:.4} pct_within_10min={pct_within_10min:.4} pct_within_15min={pct_within_15min:.4} mean_walk_min={mean_walk_min:.4} contours={contour_count} heatmap_triangles={heatmap_tris}"
                ))
            }
            "landuseentropy" | "land_use_entropy" => {
                // `LandUseEntropy [residential_gfa] [commercial_gfa]
                // [office_gfa] [civic_gfa] [park_area_m2] [site_area_m2]`
                // — Shannon entropy, jobs-housing balance and city15 score.
                let residential_gfa =
                    parsed.num(0, &["residential_gfa", "residential"], 45000.0)?;
                let commercial_gfa =
                    parsed.num(1, &["commercial_gfa", "commercial"], 18000.0)?;
                let office_gfa = parsed.num(2, &["office_gfa", "office"], 24000.0)?;
                let civic_gfa = parsed.num(3, &["civic_gfa", "civic"], 9000.0)?;
                let park_area_m2 = parsed.num(4, &["park_area_m2", "park"], 16000.0)?;
                let site_area_m2 = parsed.num(5, &["site_area_m2", "site_area", "site"], 120000.0)?;
                require_positive("LandUseEntropy site_area_m2", site_area_m2)?;
                for (label, value) in [
                    ("residential_gfa", residential_gfa),
                    ("commercial_gfa", commercial_gfa),
                    ("office_gfa", office_gfa),
                    ("civic_gfa", civic_gfa),
                    ("park_area_m2", park_area_m2),
                ] {
                    if !value.is_finite() || value < 0.0 {
                        return Err(format!(
                            "LandUseEntropy {label} must be a non-negative number, got {value}"
                        ));
                    }
                }
                let report = compute_land_use_entropy(
                    residential_gfa,
                    commercial_gfa,
                    office_gfa,
                    civic_gfa,
                    park_area_m2,
                    site_area_m2,
                );
                Ok(format!(
                    "Created LandUseEntropy residential_gfa={residential_gfa} commercial_gfa={commercial_gfa} office_gfa={office_gfa} civic_gfa={civic_gfa} park_area_m2={park_area_m2} site_area_m2={site_area_m2} shannon_entropy={:.4} jobs_housing_ratio={:.4} net_far={:.4} green_per_capita_m2={:.4} city15_score={:.4}",
                    report.shannon_entropy,
                    report.jobs_housing_ratio,
                    report.net_far,
                    report.green_per_capita_m2,
                    report.city15_score,
                ))
            }
            "todmasterplan" | "tod_masterplan" => {
                // `TodMasterplan [site_w] [site_d] [target_far] [grid_cols]
                // [grid_rows] [park_ratio]` — TOD district masterplan with
                // greenways, walk-time heatmap and city15 scoring.
                let site_w = parsed.num(0, &["site_w", "width", "w"], 360.0)?;
                let site_d = parsed.num(1, &["site_d", "depth", "d"], 280.0)?;
                let target_far = parsed.num(2, &["target_far", "far"], 3.2)?;
                let grid_cols = arch_count(&parsed, 3, &["grid_cols", "cols"], 6)?.clamp(4, 32);
                let grid_rows = arch_count(&parsed, 4, &["grid_rows", "rows"], 4)?.clamp(4, 24);
                let park_ratio = parsed.num(5, &["park_ratio", "park"], 0.22)?;
                require_positive("TodMasterplan site_w", site_w)?;
                require_positive("TodMasterplan site_d", site_d)?;
                require_positive("TodMasterplan target_far", target_far)?;
                if !park_ratio.is_finite() || !(0.0..=0.6).contains(&park_ratio) {
                    return Err(format!(
                        "TodMasterplan park_ratio must be within 0..=0.6, got {park_ratio}"
                    ));
                }
                let result = generate_tod_district_masterplan(
                    site_w,
                    site_d,
                    target_far,
                    grid_cols,
                    grid_rows,
                    park_ratio,
                );
                let achieved_far = result.achieved_far;
                let city15_score = result.city15_score;
                let pct_within_10min = result.pct_within_10min;
                let total_gfa_m2 = result.total_gfa_m2;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let greenway_count = result.greenways.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.greenways);
                Ok(format!(
                    "Created TodMasterplan site_w={site_w} site_d={site_d} target_far={target_far} grid_cols={grid_cols} grid_rows={grid_rows} park_ratio={park_ratio} achieved_far={achieved_far:.4} city15_score={city15_score:.4} pct_within_10min={pct_within_10min:.4} total_gfa_m2={total_gfa_m2:.4} greenways={greenway_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "transitcorridor" | "transit_corridor" => {
                // `TransitCorridor [corridor_length] [corridor_width]
                // [station_spacing] [max_floors] [street_width]` — linear
                // transit corridor blocks, stations and catchment heatmap.
                let corridor_length =
                    parsed.num(0, &["corridor_length", "length"], 320.0)?;
                let corridor_width = parsed.num(1, &["corridor_width", "width"], 140.0)?;
                let station_spacing =
                    parsed.num(2, &["station_spacing", "spacing"], 160.0)?;
                let max_floors =
                    arch_count(&parsed, 3, &["max_floors", "floors"], 18)?.clamp(1, 40);
                let street_width =
                    parsed.num(4, &["street_width", "street"], 24.0)?;
                require_positive("TransitCorridor corridor_length", corridor_length)?;
                require_positive("TransitCorridor corridor_width", corridor_width)?;
                require_positive("TransitCorridor station_spacing", station_spacing)?;
                require_positive("TransitCorridor street_width", street_width)?;
                let result = generate_transit_corridor_blocks(
                    corridor_length,
                    corridor_width,
                    station_spacing,
                    max_floors,
                    street_width,
                );
                let mean_walk_min = result.mean_walk_min;
                let total_gfa_m2 = result.total_gfa_m2;
                let station_count = result.station_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let axis_count = result.corridor_axis.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.corridor_axis);
                Ok(format!(
                    "Created TransitCorridor corridor_length={corridor_length} corridor_width={corridor_width} station_spacing={station_spacing} max_floors={max_floors} street_width={street_width} station_count={station_count} mean_walk_min={mean_walk_min:.4} total_gfa_m2={total_gfa_m2:.4} corridor_axis={axis_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "adaptiveshading" | "adaptive_shading" => {
                // `AdaptiveShading [facade_w] [facade_h] [cols] [rows]
                // [sun_alt_deg] [sun_az_deg] [target_lux]` — adaptive
                // louver solar shading, SHGC savings and heatmap.
                let facade_w = parsed.num(0, &["facade_w", "width", "w"], 48.0)?;
                let facade_h = parsed.num(1, &["facade_h", "height", "h"], 36.0)?;
                let cols = arch_count(&parsed, 2, &["cols"], 12)?.clamp(3, 24);
                let rows = arch_count(&parsed, 3, &["rows"], 9)?.clamp(2, 18);
                let sun_alt_deg = parsed.num(4, &["sun_alt_deg", "sun_alt", "altitude"], 42.0)?;
                let sun_az_deg = parsed.num(5, &["sun_az_deg", "sun_az", "azimuth"], 150.0)?;
                let target_lux = parsed.num(6, &["target_lux", "lux"], 500.0)?;
                require_positive("AdaptiveShading facade_w", facade_w)?;
                require_positive("AdaptiveShading facade_h", facade_h)?;
                require_positive("AdaptiveShading sun_alt_deg", sun_alt_deg)?;
                require_positive("AdaptiveShading target_lux", target_lux)?;
                let report = compute_adaptive_shading_solar(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                    target_lux,
                );
                let louver_count = report.louver_angles_deg.len();
                let unshaded_shgc_kw = report.unshaded_shgc_kw;
                let shaded_shgc_kw = report.shaded_shgc_kw;
                let cooling_savings_pct = report.cooling_savings_pct;
                let daylight_autonomy_pct = report.daylight_autonomy_pct;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created AdaptiveShading facade_w={facade_w} facade_h={facade_h} cols={cols} rows={rows} sun_alt_deg={sun_alt_deg} sun_az_deg={sun_az_deg} target_lux={target_lux} louvers={louver_count} unshaded_shgc_kw={unshaded_shgc_kw:.4} shaded_shgc_kw={shaded_shgc_kw:.4} cooling_savings_pct={cooling_savings_pct:.4} daylight_autonomy_pct={daylight_autonomy_pct:.4} heatmap_triangles={heatmap_tris}"
                ))
            }
            "robotictoolpath" | "robotic_toolpath" => {
                // `RoboticToolpath [span_m] [bay_count] [beam_depth]
                // [kerf_mm] [feed_rate_mm_s]` — robotic timber CNC
                // finger-joint toolpaths, cut length and cycle time.
                let span_m = parsed.num(0, &["span_m", "span"], 18.0)?;
                let bay_count =
                    arch_count(&parsed, 1, &["bay_count", "bays"], 8)?.clamp(2, 24);
                let beam_depth = parsed.num(2, &["beam_depth", "depth"], 0.32)?;
                let kerf_mm = parsed.num(3, &["kerf_mm", "kerf"], 4.5)?;
                let feed_rate_mm_s =
                    parsed.num(4, &["feed_rate_mm_s", "feed_rate", "feed"], 65.0)?;
                require_positive("RoboticToolpath span_m", span_m)?;
                require_positive("RoboticToolpath beam_depth", beam_depth)?;
                require_positive("RoboticToolpath feed_rate_mm_s", feed_rate_mm_s)?;
                if !kerf_mm.is_finite() || kerf_mm < 0.0 {
                    return Err(format!(
                        "RoboticToolpath kerf_mm must be a non-negative number, got {kerf_mm}"
                    ));
                }
                let report = compute_robotic_timber_toolpath(
                    span_m,
                    bay_count,
                    beam_depth,
                    kerf_mm,
                    feed_rate_mm_s,
                );
                let joint_count = report.joint_count;
                let total_cut_length_m = report.total_cut_length_m;
                let cycle_time_min = report.cycle_time_min;
                let waste_ratio_pct = report.waste_ratio_pct;
                let toolpath_count = report.toolpaths.len();
                self.curves.extend(report.toolpaths);
                Ok(format!(
                    "Created RoboticToolpath span_m={span_m} bay_count={bay_count} beam_depth={beam_depth} kerf_mm={kerf_mm} feed_rate_mm_s={feed_rate_mm_s} joint_count={joint_count} total_cut_length_m={total_cut_length_m:.4} cycle_time_min={cycle_time_min:.4} waste_ratio_pct={waste_ratio_pct:.4} toolpaths={toolpath_count}"
                ))
            }
            "kineticorigamifacade" | "kinetic_origami_facade" => {
                // `KineticOrigamiFacade [facade_w] [facade_h] [cols]
                // [rows] [sun_alt_deg] [sun_az_deg]` — responsive
                // kinetic origami facade, sun rays and heatmap.
                let facade_w = parsed.num(0, &["facade_w", "width", "w"], 42.0)?;
                let facade_h = parsed.num(1, &["facade_h", "height", "h"], 28.0)?;
                let cols = arch_count(&parsed, 2, &["cols"], 10)?.clamp(3, 24);
                let rows = arch_count(&parsed, 3, &["rows"], 7)?.clamp(2, 18);
                let sun_alt_deg = parsed.num(4, &["sun_alt_deg", "sun_alt", "altitude"], 38.0)?;
                let sun_az_deg = parsed.num(5, &["sun_az_deg", "sun_az", "azimuth"], 145.0)?;
                require_positive("KineticOrigamiFacade facade_w", facade_w)?;
                require_positive("KineticOrigamiFacade facade_h", facade_h)?;
                require_positive("KineticOrigamiFacade sun_alt_deg", sun_alt_deg)?;
                let result = generate_kinetic_origami_facade(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                );
                let cooling_savings_pct = result.cooling_savings_pct;
                let mean_aperture_ratio = result.mean_aperture_ratio;
                let panel_count = result.panel_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let ray_count = result.sun_rays.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.sun_rays);
                Ok(format!(
                    "Created KineticOrigamiFacade facade_w={facade_w} facade_h={facade_h} cols={cols} rows={rows} sun_alt_deg={sun_alt_deg} sun_az_deg={sun_az_deg} panel_count={panel_count} cooling_savings_pct={cooling_savings_pct:.4} mean_aperture_ratio={mean_aperture_ratio:.4} sun_rays={ray_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "robotictimberpavilion" | "robotic_timber_pavilion" => {
                // `RoboticTimberPavilion [span_x] [span_y] [rise]
                // [rings] [sectors]` — segmented robotic timber
                // pavilion shell, heatmap and CNC kerf toolpaths.
                let span_x = parsed.num(0, &["span_x", "span", "width"], 22.0)?;
                let span_y = parsed.num(1, &["span_y", "depth"], 16.0)?;
                let rise = parsed.num(2, &["rise", "height"], 5.8)?;
                let rings = arch_count(&parsed, 3, &["rings"], 4)?.clamp(2, 8);
                let sectors = arch_count(&parsed, 4, &["sectors"], 12)?.clamp(6, 24);
                require_positive("RoboticTimberPavilion span_x", span_x)?;
                require_positive("RoboticTimberPavilion span_y", span_y)?;
                require_positive("RoboticTimberPavilion rise", rise)?;
                let result =
                    generate_robotic_timber_pavilion(span_x, span_y, rise, rings, sectors);
                let cassette_count = result.cassette_count;
                let total_cut_length_m = result.total_cut_length_m;
                let timber_volume_m3 = result.timber_volume_m3;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let toolpath_count = result.toolpaths.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.toolpaths);
                Ok(format!(
                    "Created RoboticTimberPavilion span_x={span_x} span_y={span_y} rise={rise} rings={rings} sectors={sectors} cassette_count={cassette_count} total_cut_length_m={total_cut_length_m:.4} timber_volume_m3={timber_volume_m3:.4} toolpaths={toolpath_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "socialforcecrowd" | "social_force_crowd" => {
                // `SocialForceCrowd [hall_w] [hall_d] [agent_count]
                // [exit_width] [steps]` — Helbing social-force crowd
                // evacuation, Fruin LOS grade, heatmap and trajectories.
                let hall_w = parsed.num(0, &["hall_w", "width", "w"], 40.0)?;
                let hall_d = parsed.num(1, &["hall_d", "depth", "d"], 24.0)?;
                let agent_count =
                    arch_count(&parsed, 2, &["agent_count", "agents"], 60)?.clamp(8, 200);
                let exit_width = parsed.num(3, &["exit_width"], 4.0)?;
                let steps = arch_count(&parsed, 4, &["steps"], 50)?.clamp(10, 120);
                require_positive("SocialForceCrowd hall_w", hall_w)?;
                require_positive("SocialForceCrowd hall_d", hall_d)?;
                require_positive("SocialForceCrowd exit_width", exit_width)?;
                let report =
                    compute_social_force_crowd(hall_w, hall_d, agent_count, exit_width, steps);
                let peak_density_p_m2 = report.peak_density_p_m2;
                let mean_speed_mps = report.mean_speed_mps;
                let evacuation_time_s = report.evacuation_time_s;
                let fruin_los_grade = report.fruin_los_grade;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                let trajectory_count = report.trajectories.len();
                self.meshes.push(report.heatmap_mesh);
                self.curves.extend(report.trajectories);
                Ok(format!(
                    "Created SocialForceCrowd hall_w={hall_w} hall_d={hall_d} agent_count={agent_count} exit_width={exit_width} steps={steps} peak_density_p_m2={peak_density_p_m2:.4} mean_speed_mps={mean_speed_mps:.4} evacuation_time_s={evacuation_time_s:.4} fruin_los_grade={fruin_los_grade} trajectories={trajectory_count} heatmap_triangles={heatmap_tris}"
                ))
            }
            "fruinlosaudit" | "fruin_los_audit" => {
                // `FruinLosAudit [occupants] [corridor_width_m]
                // [exit_count] [exit_width_m] [concourse_area_m2]` —
                // Fruin LOS & NFPA 130 egress audit.
                let occupants_f =
                    parsed.num(0, &["occupants", "occupant_count", "people"], 1800.0)?;
                let corridor_width_m =
                    parsed.num(1, &["corridor_width_m", "corridor_width", "corridor"], 6.0)?;
                let exit_count =
                    arch_count(&parsed, 2, &["exit_count", "exits"], 4)?.clamp(1, 64);
                let exit_width_m = parsed.num(3, &["exit_width_m", "exit_width"], 2.2)?;
                let concourse_area_m2 =
                    parsed.num(4, &["concourse_area_m2", "concourse_area", "area"], 2400.0)?;
                require_positive("FruinLosAudit occupants", occupants_f)?;
                require_positive("FruinLosAudit corridor_width_m", corridor_width_m)?;
                require_positive("FruinLosAudit exit_width_m", exit_width_m)?;
                require_positive("FruinLosAudit concourse_area_m2", concourse_area_m2)?;
                let occupants = occupants_f as usize;
                let report = compute_fruin_los_audit(
                    occupants,
                    corridor_width_m,
                    exit_count,
                    exit_width_m,
                    concourse_area_m2,
                );
                let density_p_m2 = report.density_p_m2;
                let specific_flow_p_m_min = report.specific_flow_p_m_min;
                let clearance_time_min = report.clearance_time_min;
                let fruin_los_code = report.fruin_los_code;
                let nfpa130_compliant = report.nfpa130_compliant;
                Ok(format!(
                    "Created FruinLosAudit occupants={occupants} corridor_width_m={corridor_width_m} exit_count={exit_count} exit_width_m={exit_width_m} concourse_area_m2={concourse_area_m2} density_p_m2={density_p_m2:.4} specific_flow_p_m_min={specific_flow_p_m_min:.4} clearance_time_min={clearance_time_min:.4} fruin_los_code={fruin_los_code} nfpa130_compliant={nfpa130_compliant:.4}"
                ))
            }
            "transitconcourse" | "transit_concourse" | "transitconcoursehub"
            | "transit_concourse_hub" => {
                // `TransitConcourse [length] [width] [height]
                // [gate_count] [agent_count]` — transit concourse
                // crowd hub, heatmap and trajectories.
                let length = parsed.num(0, &["length", "span_x", "x"], 64.0)?;
                let width = parsed.num(1, &["width", "span_y", "y"], 32.0)?;
                let height = parsed.num(2, &["height", "h"], 12.0)?;
                let gate_count =
                    arch_count(&parsed, 3, &["gate_count", "gates"], 6)?.clamp(1, 12);
                let agent_count =
                    arch_count(&parsed, 4, &["agent_count", "agents"], 72)?.clamp(8, 200);
                require_positive("TransitConcourse length", length)?;
                require_positive("TransitConcourse width", width)?;
                require_positive("TransitConcourse height", height)?;
                let result =
                    generate_transit_concourse_hub(length, width, height, gate_count, agent_count);
                let peak_density_p_m2 = result.peak_density_p_m2;
                let evacuation_time_s = result.evacuation_time_s;
                let fruin_los_grade = result.fruin_los_grade;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let trajectory_count = result.trajectories.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.trajectories);
                Ok(format!(
                    "Created TransitConcourse length={length} width={width} height={height} gate_count={gate_count} agent_count={agent_count} peak_density_p_m2={peak_density_p_m2:.4} evacuation_time_s={evacuation_time_s:.4} fruin_los_grade={fruin_los_grade} trajectories={trajectory_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "stadiumvomitory" | "stadium_vomitory" | "stadiumvomitorybowl"
            | "stadium_vomitory_bowl" => {
                // `StadiumVomitory [outer_radius] [inner_radius]
                // [tiers] [vomitories] [occupants]` — stadium
                // vomitory egress bowl, heatmap and flow paths.
                let outer_radius =
                    parsed.num(0, &["outer_radius", "outer", "radius"], 48.0)?;
                let inner_radius = parsed.num(1, &["inner_radius", "inner"], 24.0)?;
                let tiers = arch_count(&parsed, 2, &["tiers"], 10)?.clamp(1, 16);
                let vomitories =
                    arch_count(&parsed, 3, &["vomitories", "vomitory_count"], 8)?.clamp(1, 16);
                let occupants_f = parsed.num(4, &["occupants", "occupant_count", "people"], 6000.0)?;
                require_positive("StadiumVomitory outer_radius", outer_radius)?;
                require_positive("StadiumVomitory inner_radius", inner_radius)?;
                require_positive("StadiumVomitory occupants", occupants_f)?;
                let occupants = occupants_f as usize;
                let result = generate_stadium_vomitory_bowl(
                    outer_radius,
                    inner_radius,
                    tiers,
                    vomitories,
                    occupants,
                );
                let clearance_time_min = result.clearance_time_min;
                let peak_density_p_m2 = result.peak_density_p_m2;
                let seat_count = result.seat_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let flow_path_count = result.flow_paths.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.flow_paths);
                Ok(format!(
                    "Created StadiumVomitory outer_radius={outer_radius} inner_radius={inner_radius} tiers={tiers} vomitories={vomitories} occupants={occupants} clearance_time_min={clearance_time_min:.4} peak_density_p_m2={peak_density_p_m2:.4} seat_count={seat_count} flow_paths={flow_path_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "diagrid" => {
                // `Diagrid [rb] [rt] [height] [u] [v] [member] [center]`
                let radius_bottom =
                    parsed.num(0, &["radius_bottom", "bottom_radius", "rb", "radius"], 10.0)?;
                let radius_top =
                    parsed.num(1, &["radius_top", "top_radius", "rt"], 8.0)?;
                let height = parsed.num(2, &["height", "h"], 30.0)?;
                let u = arch_count(
                    &parsed,
                    3,
                    &["u_divisions", "divisions_u", "count_u", "u"],
                    12,
                )?;
                let v = arch_count(
                    &parsed,
                    4,
                    &["v_divisions", "divisions_v", "count_v", "v"],
                    6,
                )?;
                let member =
                    parsed.num(5, &["member_radius", "member", "tube_radius"], 0.25)?;
                let center = parsed.center(6)?;
                require_positive("Diagrid radius_bottom", radius_bottom)?;
                require_positive("Diagrid radius_top", radius_top)?;
                require_positive("Diagrid height", height)?;
                if !member.is_finite() || member < 0.0 {
                    return Err(format!(
                        "Diagrid member_radius must be a non-negative number, got {member}"
                    ));
                }
                let mut mesh =
                    diagrid_frame_mesh(radius_bottom, radius_top, height, u, v, member);
                if center != Vec3::zero() {
                    mesh.translate(center);
                }
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created Diagrid frame {u} x {v} rb={radius_bottom} rt={radius_top} h={height} with {tris} triangle(s)"
                ))
            }
            "waffle" => {
                // `Waffle [nx] [ny] [thickness]` ribs inside the last mesh
                // (a default 10x10x10 box when the document is empty).
                let nx = arch_count(&parsed, 0, &["nx", "cells_x", "divisions_x", "cols"], 4)?;
                let ny = arch_count(&parsed, 1, &["ny", "cells_y", "divisions_y", "rows"], 4)?;
                let thickness = parsed.num(2, &["thickness", "t"], 0.2)?;
                if !thickness.is_finite() || thickness < 0.0 {
                    return Err(format!(
                        "Waffle thickness must be a non-negative number, got {thickness}"
                    ));
                }
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| make_box(10.0, 10.0, 10.0, Vec3::zero()));
                let mesh = waffle_ribs_from_mesh(&source, nx.min(256), ny.min(256), thickness);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created Waffle ribs {nx} x {ny} thickness={thickness} with {tris} triangle(s)"
                ))
            }
            "geodesicdome" | "geodesic_dome" => {
                // `GeodesicDome [radius] [frequency] [center]`
                let radius = parsed.num(0, &["radius", "r"], 10.0)?;
                let frequency =
                    arch_count(&parsed, 1, &["frequency", "freq", "detail"], 3)?;
                let center = parsed.center(2)?;
                require_positive("GeodesicDome radius", radius)?;
                let mesh = geodesic_dome_mesh(center, radius, frequency);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created GeodesicDome r={radius} frequency={frequency} with {tris} triangle(s)"
                ))
            }
            "hexgrid" | "hex_grid" => {
                // `HexGrid [cols] [rows] [radius] [origin]`
                let cols = arch_count(&parsed, 0, &["cols", "columns", "count_x"], 4)?;
                let rows = arch_count(&parsed, 1, &["rows", "count_y"], 3)?;
                let radius = parsed.num(2, &["radius", "r"], 1.0)?;
                let origin = parsed.center(3)?;
                require_positive("HexGrid radius", radius)?;
                let curves =
                    hex_grid_curves(origin, cols.min(256), rows.min(256), radius);
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created HexGrid with {count} hexagon(s) {cols} x {rows} r={radius}"
                ))
            }
            "spiralstair" | "spiral_stair" => {
                // `SpiralStair [inner] [outer] [height] [turns] [steps] [center]`
                let inner = parsed.num(
                    0,
                    &["inner_radius", "inner", "r_inner", "inner_r"],
                    1.0,
                )?;
                let outer = parsed.num(
                    1,
                    &["outer_radius", "outer", "r_outer", "outer_r"],
                    4.0,
                )?;
                let height = parsed.num(2, &["height", "h"], 3.0)?;
                let turns = parsed.num(3, &["turns", "revolutions", "turn"], 1.0)?;
                let steps =
                    arch_count(&parsed, 4, &["steps", "step_count", "count"], 16)?;
                let center = parsed.center(5)?;
                if !inner.is_finite() || inner < 0.0 {
                    return Err(format!(
                        "SpiralStair inner radius must be a non-negative number, got {inner}"
                    ));
                }
                if !outer.is_finite() || outer <= inner {
                    return Err(format!(
                        "SpiralStair outer radius must exceed inner radius {inner}, got {outer}"
                    ));
                }
                if !height.is_finite() || height == 0.0 {
                    return Err(format!(
                        "SpiralStair height must be a non-zero number, got {height}"
                    ));
                }
                if !turns.is_finite() {
                    return Err(format!(
                        "SpiralStair turns must be a finite number, got {turns}"
                    ));
                }
                let mesh = spiral_stair_mesh(center, inner, outer, height, turns, steps);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created SpiralStair inner={inner} outer={outer} h={height} turns={turns} steps={steps} with {tris} triangle(s)"
                ))
            }
            "nest2d" | "nest_2d" | "nest" => {
                // `Nest2D [sheet_width sheet_height margin]` nests the
                // closed-curve outlines (or, failing those, each mesh's
                // XY hull; a default 10x10 part on an empty document)
                // onto one sheet and reports the exact utilization.
                let sheet_width = parsed.num(0, &["sheet_width", "width", "w"], 100.0)?;
                let sheet_height =
                    parsed.num(1, &["sheet_height", "height", "h", "depth", "d"], 100.0)?;
                let margin = parsed.num(2, &["margin", "m"], 0.0)?;
                require_positive("Nest2D sheet_width", sheet_width)?;
                require_positive("Nest2D sheet_height", sheet_height)?;
                if !margin.is_finite() || margin < 0.0 {
                    return Err(format!(
                        "Nest2D margin must be a non-negative number, got {margin}"
                    ));
                }
                if 2.0 * margin >= sheet_width.min(sheet_height) {
                    return Err("Nest2D margin leaves no usable sheet area".to_string());
                }
                let polygons = fab_nest_polygons(self);
                let total = polygons.len();
                let result =
                    nest_2d_polygons_sheet(&polygons, sheet_width, sheet_height, margin);
                Ok(format!(
                    "Nest2D placed {}/{} utilization={} usable_utilization={} unplaced={} sheet={}x{} margin={}",
                    result.placed_count,
                    total,
                    result.utilization,
                    result.usable_utilization,
                    result.unplaced_count,
                    sheet_width,
                    sheet_height,
                    margin
                ))
            }
            "checkmesh" | "check_mesh" => {
                // `CheckMesh` audits the last mesh's topological health.
                let mesh = self.meshes.last().ok_or_else(|| {
                    "CheckMesh needs a mesh; create one first".to_string()
                })?;
                let report = mesh_watertight_diagnostics(mesh);
                Ok(format!(
                    "CheckMesh '{}' watertight={} is_watertight={} vertices={} triangles={} edges={} boundary_edges={} nonmanifold_edges={} degenerate_triangles={} holes={} components={} volume={} area={}",
                    mesh.name,
                    report.is_watertight,
                    report.is_watertight,
                    report.vertex_count,
                    report.triangle_count,
                    report.edge_count,
                    report.boundary_edges,
                    report.nonmanifold_edges,
                    report.degenerate_triangles,
                    report.holes,
                    report.connected_components,
                    report.volume,
                    report.surface_area
                ))
            }
            "fillmeshholes" | "fill_mesh_holes" | "fillholes" | "fill_holes" => {
                // `FillMeshHoles` closes every boundary loop of the last
                // mesh with a consistent fan triangulation.
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "FillMeshHoles needs a mesh; create one first".to_string()
                })?;
                let name = mesh.name.clone();
                let before = mesh_watertight_diagnostics(mesh);
                let before_tris = mesh.triangle_count();
                let result = mesh_close_planar_holes(mesh);
                let after = mesh_watertight_diagnostics(&result);
                let after_tris = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "FillMeshHoles '{name}': holes {} -> {}, boundary_edges {} -> {}, triangles {} -> {}, watertight={}",
                    before.holes, after.holes, before.boundary_edges, after.boundary_edges,
                    before_tris, after_tris, after.is_watertight
                ))
            }
            "taubinsmooth" | "taubin_smooth" | "taubin" => {
                // `TaubinSmooth [iterations lambda mu]` volume-preserving
                // smoothing of the last mesh (defaults 10 / 0.5 / -0.53).
                let iter_raw = parsed.num(0, &["iterations", "iteration", "iter", "iters"], 10.0)?;
                let lambda = parsed.num(1, &["lambda", "lam"], 0.5)?;
                let mu = parsed.num(2, &["mu"], -0.53)?;
                if !iter_raw.is_finite() || iter_raw < 0.0 || !lambda.is_finite() || !mu.is_finite()
                {
                    return Err(
                        "TaubinSmooth usage: TaubinSmooth [iterations>=0] [lambda] [mu]"
                            .to_string(),
                    );
                }
                let iterations = (iter_raw as usize).min(1000);
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "TaubinSmooth needs a mesh; create one first".to_string()
                })?;
                let name = mesh.name.clone();
                let (volume_before, _) = mesh_volume_and_area(mesh);
                let result = mesh_laplacian_taubin_smooth(mesh, iterations, lambda, mu);
                let (volume_after, _) = mesh_volume_and_area(&result);
                let tris = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "TaubinSmooth '{name}' iterations={iterations} lambda={lambda} mu={mu} volume {volume_before} -> {volume_after} triangles={tris}"
                ))
            }
            "offsetmeshsolid" | "offset_mesh_solid" | "offsetmesh" | "offset_mesh" => {
                // `OffsetMeshSolid [thickness]` turns the last mesh into
                // a watertight printable solid: outer shell offset along
                // averaged vertex normals, reversed inner shell, and a
                // boundary skirt (a sheet becomes a slab).
                let thickness = parsed
                    .num(0, &["thickness", "t", "distance", "amount", "offset"], 0.5)?;
                if !thickness.is_finite() || thickness == 0.0 {
                    return Err(format!(
                        "OffsetMeshSolid thickness must be a nonzero number, got {thickness}"
                    ));
                }
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "OffsetMeshSolid needs a mesh; create one first".to_string()
                })?;
                let name = mesh.name.clone();
                let before_tris = mesh.triangle_count();
                let result = mesh_offset_solid(mesh, thickness);
                let after = mesh_watertight_diagnostics(&result);
                let after_tris = result.triangle_count();
                *mesh = result;
                Ok(format!(
                    "OffsetMeshSolid '{name}' thickness={} triangles {} -> {} watertight={} is_watertight={} volume={}",
                    thickness, before_tris, after_tris, after.is_watertight,
                    after.is_watertight, after.volume
                ))
            }
            "voxelmassing" | "voxel_massing" | "voxelremesh" | "voxel_remesh" => {
                // `VoxelMassing [voxel_size]` over the last mesh
                // (a default 10x10x10 box when the document is empty).
                let voxel = parsed.num(0, &["voxel_size", "voxel", "size", "cell"], 1.0)?;
                if !voxel.is_finite() || voxel < 0.0 {
                    return Err(format!(
                        "VoxelMassing voxel size must be a non-negative number, got {voxel}"
                    ));
                }
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| make_box(10.0, 10.0, 10.0, Vec3::zero()));
                let mesh = mesh_voxel_remesh(&source, voxel);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created VoxelMassing voxel_size={voxel} with {tris} triangle(s)"
                ))
            }
            "solaranalysis" | "solar_analysis" | "solar" => {
                // `SolarAnalysis [sun x,y,z]` (also `sun=`/`azimuth=`+`elevation=`)
                // over the last mesh (default box when empty); prints metrics.
                let sun = arch_sun_dir(&parsed)?;
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| make_box(10.0, 10.0, 10.0, Vec3::zero()));
                let values = solar_incidence_analysis(&source, sun);
                let (mean, min_value, max_value) = arch_metrics(&values);
                let lit = values.iter().filter(|v| **v > 0.0).count();
                Ok(format!(
                    "SolarAnalysis triangles={} mean={} min={} max={} lit={} sun=({},{},{})",
                    values.len(),
                    mean,
                    min_value,
                    max_value,
                    lit,
                    sun.x,
                    sun.y,
                    sun.z
                ))
            }
            "shortpath" | "short_path" | "shortestpath" | "shortest_path" => {
                // `ShortPath [start_vertex] [end_vertex]` along last-mesh edges
                // (default box, vertices 0 and last, when empty).
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| make_box(10.0, 10.0, 10.0, Vec3::zero()));
                let vertex_count = source.positions.len();
                let start = arch_index(
                    &parsed,
                    0,
                    &["start", "from", "v0", "start_vertex"],
                    0,
                )?;
                let end = arch_index(
                    &parsed,
                    1,
                    &["end", "to", "v1", "end_vertex"],
                    vertex_count.saturating_sub(1),
                )?;
                if vertex_count == 0 || start >= vertex_count || end >= vertex_count {
                    return Err(format!(
                        "ShortPath vertex indices {start}..{end} out of range for {vertex_count} vertices"
                    ));
                }
                let curve = shortest_path_on_mesh(&source, start, end);
                if curve.points.is_empty() {
                    return Err(format!(
                        "ShortPath: no mesh path from vertex {start} to {end}"
                    ));
                }
                let length: f64 = curve
                    .points
                    .windows(2)
                    .map(|pair| pair[0].distance(pair[1]))
                    .sum();
                let point_count = curve.points.len();
                self.curves.push(curve);
                Ok(format!(
                    "Created ShortPath with {point_count} point(s) from vertex {start} to {end} length={length}"
                ))
            }
            "isolines" | "isoline" | "marching_squares" | "marchingsquares" => {
                // `Isolines [level] [cols] [rows] [width] [height] [origin]`
                // (also `level=`/`cols=`/`rows=`/`field=`/`values=a|b|...` keys).
                let level = parsed.num(0, &["level", "iso", "value"], 0.5)?;
                let cols = arch_count(&parsed, 1, &["cols", "columns"], 16)?;
                let rows = arch_count(&parsed, 2, &["rows"], 16)?;
                let width = parsed.num(3, &["width", "w"], 10.0)?;
                let height = parsed.num(4, &["height", "h"], 10.0)?;
                let origin = parsed.center(5)?;
                if !level.is_finite() {
                    return Err(format!(
                        "Isolines level must be a finite number, got {level}"
                    ));
                }
                if cols < 2 || rows < 2 {
                    return Err("Isolines usage: Isolines [level] [cols>=2] [rows>=2] [width] [height] [origin]".to_string());
                }
                require_positive("Isolines width", width)?;
                require_positive("Isolines height", height)?;
                let explicit_values = arch_kv_values(&parsed)?;
                let values = match explicit_values {
                    Some(values) if !values.is_empty() => values,
                    _ => {
                        let kind = parsed
                            .kv
                            .get("field")
                            .or_else(|| parsed.kv.get("kind"))
                            .map(|s| s.as_str())
                            .unwrap_or("gaussian");
                        arch_isoline_field(kind, cols, rows)
                    }
                };
                let bounds_min = [origin.x, origin.y];
                let bounds_max = [origin.x + width, origin.y + height];
                let curves = marching_squares_isolines(
                    &values,
                    cols,
                    rows,
                    bounds_min,
                    bounds_max,
                    level,
                );
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created Isolines with {count} segment(s) level={level} grid={cols}x{rows}"
                ))
            }
            "attractorfield" | "attractor_field" => {
                // `AttractorField [radius] [min] [max] [attractor x,y,z ...]`
                // over the last mesh's vertices (5x5 grid when empty); prints metrics.
                let radius = parsed.num(0, &["radius", "influence", "falloff"], 10.0)?;
                let min_val = parsed.num(1, &["min", "min_val", "minimum"], 0.0)?;
                let max_val = parsed.num(2, &["max", "max_val", "maximum"], 1.0)?;
                if !radius.is_finite() || radius < 0.0 {
                    return Err(format!(
                        "AttractorField radius must be a non-negative number, got {radius}"
                    ));
                }
                if !min_val.is_finite() || !max_val.is_finite() {
                    return Err("AttractorField min/max must be finite numbers".to_string());
                }
                let mut attractors = arch_site_points(&parsed)?;
                let points: Vec<Vec3> = match self.meshes.last() {
                    Some(mesh) => arch_mesh_points(mesh),
                    None => (0..5)
                        .flat_map(|iy| {
                            (0..5).map(move |ix| {
                                Vec3::new(ix as f64 * 2.5, iy as f64 * 2.5, 0.0)
                            })
                        })
                        .collect(),
                };
                if attractors.is_empty() {
                    let centroid = if points.is_empty() {
                        Vec3::new(5.0, 5.0, 0.0)
                    } else {
                        points
                            .iter()
                            .fold(Vec3::zero(), |acc, p| acc + *p)
                            .scale(1.0 / points.len() as f64)
                    };
                    attractors.push(centroid);
                }
                let weights =
                    attractor_field_weights(&points, &attractors, radius, min_val, max_val);
                let (mean, min_weight, max_weight) = arch_metrics(&weights);
                Ok(format!(
                    "AttractorField points={} attractors={} mean_weight={} min_weight={} max_weight={} radius={}",
                    points.len(),
                    attractors.len(),
                    mean,
                    min_weight,
                    max_weight,
                    radius
                ))
            }
            "curveboolean2d" | "curve_boolean_2d" | "curveboolean" => {
                // `CurveBoolean2D [union|difference|intersection|xor]`
                // (also `operation=`/`op=`) over the last two curves;
                // falls back to overlapping 4x4 squares when fewer exist.
                let rect = |x0: f64, y0: f64, x1: f64, y1: f64| Curve {
                    points: vec![
                        Vec3::new(x0, y0, 0.0),
                        Vec3::new(x1, y0, 0.0),
                        Vec3::new(x1, y1, 0.0),
                        Vec3::new(x0, y1, 0.0),
                    ],
                    closed: true,
                    kind: CurveKind::Polyline,
                };
                let op_word = parsed
                    .kv
                    .get("operation")
                    .or_else(|| parsed.kv.get("op"))
                    .cloned()
                    .unwrap_or_else(|| {
                        parsed
                            .pos
                            .first()
                            .map(|t| t.to_ascii_lowercase())
                            .unwrap_or_else(|| "union".to_string())
                    });
                let (op, op_name) = match op_word.as_str() {
                    "difference" | "diff" | "subtract" | "minus" => {
                        (CurveBool2DOp::Difference, "difference")
                    }
                    "intersection" | "intersect" | "and" => {
                        (CurveBool2DOp::Intersection, "intersection")
                    }
                    "xor" | "symmetric_difference" => (CurveBool2DOp::Xor, "xor"),
                    _ => (CurveBool2DOp::Union, "union"),
                };
                let usable: Vec<Curve> = self
                    .curves
                    .iter()
                    .filter(|c| c.points.len() >= 3)
                    .cloned()
                    .collect();
                let (curve_a, curve_b) = if usable.len() >= 2 {
                    (
                        usable[usable.len() - 2].clone(),
                        usable[usable.len() - 1].clone(),
                    )
                } else if usable.len() == 1 {
                    (usable[0].clone(), rect(2.0, 2.0, 6.0, 6.0))
                } else {
                    (rect(0.0, 0.0, 4.0, 4.0), rect(2.0, 2.0, 6.0, 6.0))
                };
                let result = curve_boolean_2d(&curve_a, &curve_b, op);
                let area: f64 = result
                    .iter()
                    .map(|c| {
                        let mut s = 0.0;
                        for i in 0..c.points.len() {
                            let p = c.points[i];
                            let q = c.points[(i + 1) % c.points.len()];
                            s += p.x * q.y - q.x * p.y;
                        }
                        (0.5 * s).abs()
                    })
                    .sum();
                let count = result.len();
                self.curves.extend(result);
                Ok(format!(
                    "Created CurveBoolean2D operation={op_name} with {count} curve(s) area={area}"
                ))
            }
            "offsetmiter2d" | "offset_miter_2d" | "offset2dmiter" => {
                // `OffsetMiter2D [distance] [miter_limit]` over the last
                // curve (a 4x4 square fallback on an empty document).
                let distance = parsed.num(0, &["distance", "dist", "d"], 0.5)?;
                let miter_limit = parsed.num(1, &["miter_limit", "limit", "miter"], 4.0)?;
                let source = self.curves.last().cloned().unwrap_or_else(|| Curve {
                    points: vec![
                        Vec3::new(0.0, 0.0, 0.0),
                        Vec3::new(4.0, 0.0, 0.0),
                        Vec3::new(4.0, 4.0, 0.0),
                        Vec3::new(0.0, 4.0, 0.0),
                    ],
                    closed: true,
                    kind: CurveKind::Polyline,
                });
                let offset = curve_offset_2d_miter(&source, distance, miter_limit);
                self.curves.push(offset);
                Ok(format!(
                    "Created OffsetMiter2D distance={distance} miter_limit={miter_limit}"
                ))
            }
            "sectionprops2d" | "section_props_2d" | "sectionprops" => {
                // `SectionProps2D` reports exact section properties of
                // the last curve (a 2x4 rectangle fallback when empty).
                let source = self.curves.last().cloned().unwrap_or_else(|| Curve {
                    points: vec![
                        Vec3::new(0.0, 0.0, 0.0),
                        Vec3::new(2.0, 0.0, 0.0),
                        Vec3::new(2.0, 4.0, 0.0),
                        Vec3::new(0.0, 4.0, 0.0),
                    ],
                    closed: true,
                    kind: CurveKind::Polyline,
                });
                let pts: Vec<[f64; 2]> = source.points.iter().map(|p| [p.x, p.y]).collect();
                let props = cross_section_properties_2d(&pts);
                Ok(format!(
                    "SectionProps2D area={} perimeter={} centroid=({},{}) ixx={} iyy={} ixy={} section_modulus_x={} section_modulus_y={} rx={} ry={}",
                    props.area,
                    props.perimeter,
                    props.centroid[0],
                    props.centroid[1],
                    props.ixx,
                    props.iyy,
                    props.ixy,
                    props.section_modulus_x,
                    props.section_modulus_y,
                    props.rx,
                    props.ry
                ))
            }
            "shadowstudy" | "shadow_study" => {
                // `ShadowStudy [sun x,y,z] [ground_z]` (also `sun=` and
                // `ground_z=` keys) over all meshes; a 2x2x4 box on
                // z=0..4 is the empty-document fallback.
                let sun = parsed
                    .vec_arg(Some(0), &["sun", "sun_dir", "direction"])?
                    .unwrap_or(Vec3::new(0.5, -0.5, 1.0));
                let ground_z = parsed.num(1, &["ground_z", "ground", "z"], 0.0)?;
                let meshes: Vec<TriMesh> = if self.meshes.is_empty() {
                    vec![make_box(2.0, 2.0, 4.0, Vec3::new(0.0, 0.0, 2.0))]
                } else {
                    self.meshes.clone()
                };
                let result = shadow_cast_polygons(&meshes, sun, ground_z);
                let count = result.curves.len();
                let area = result.total_area;
                self.curves.extend(result.curves);
                Ok(format!(
                    "Created ShadowStudy with {count} footprint curve(s) area={area} ground_z={ground_z} sun=({},{},{})",
                    sun.x, sun.y, sun.z
                ))
            }
            "codestairrun" | "code_stair_run" | "codestair" => {
                // `CodeStairRun [width] [rise] [tread] [steps] [landing_depth]`
                let width = parsed.num(0, &["width", "w"], 1.2)?;
                let rise = parsed.num(1, &["rise", "r"], 0.17)?;
                let tread = parsed.num(2, &["tread", "t"], 0.29)?;
                let steps =
                    arch_count(&parsed, 3, &["steps", "step_count", "count"], 12)?;
                let landing_depth =
                    parsed.num(4, &["landing_depth", "landing"], 1.5)?;
                require_positive("CodeStairRun width", width)?;
                require_positive("CodeStairRun rise", rise)?;
                require_positive("CodeStairRun tread", tread)?;
                if !landing_depth.is_finite() || landing_depth < 0.0 {
                    return Err(format!(
                        "CodeStairRun landing_depth must be a non-negative number, got {landing_depth}"
                    ));
                }
                let result =
                    code_stair_run_mesh(width, rise, tread, steps, landing_depth);
                let tris = result.mesh.triangle_count();
                self.meshes.push(result.mesh);
                Ok(format!(
                    "Created CodeStairRun width={width} rise={rise} tread={tread} steps={steps} landing={landing_depth} blondel={} compliant={} total_rise={} total_run={} with {tris} triangle(s)",
                    result.blondel, result.compliant, result.total_rise, result.total_run
                ))
            }
            "sunposition" | "sun_position" => {
                // `SunPosition [Lat=.. Month=.. Day=.. Hour=.. North=..]`
                // (positional lat month day hour north also accepted);
                // defaults are Beijing summer-solstice noon.
                let finite_or = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
                let latitude =
                    finite_or(parsed.num(0, &["lat", "latitude"], 39.9)?, 39.9);
                let month_raw =
                    finite_or(parsed.num(1, &["month"], 6.0)?, 6.0);
                let month = month_raw.round().clamp(1.0, 12.0) as u32;
                let day_raw = finite_or(parsed.num(2, &["day"], 21.0)?, 21.0);
                let day = day_raw.round().clamp(1.0, 31.0) as u32;
                let hour = finite_or(parsed.num(3, &["hour"], 12.0)?, 12.0);
                let north_angle = finite_or(
                    parsed.num(4, &["north", "north_angle", "northangle"], 0.0)?,
                    0.0,
                );
                let pos =
                    compute_solar_position(latitude, month, day, hour, north_angle);
                Ok(format!(
                    "SunPosition lat={latitude} month={month} day={day} hour={hour} north={north_angle} azimuth={} altitude={} daylight_hours={} sunrise={} sunset={} sun_dir=({},{},{})",
                    pos.azimuth_deg,
                    pos.altitude_deg,
                    pos.daylight_hours,
                    pos.sunrise_hour,
                    pos.sunset_hour,
                    pos.sun_dir.x,
                    pos.sun_dir.y,
                    pos.sun_dir.z
                ))
            }
            "minimalsurface" | "minimal_surface" | "tpms" => {
                // `MinimalSurface [kind] [size] [periods] [resolution] [iso_level]`
                // (kind may also be `Kind=gyroid|schwarz_p|schwarz_d`).
                let mut kind_text = parsed
                    .kv
                    .get("kind")
                    .cloned()
                    .unwrap_or_else(|| "gyroid".to_string());
                let mut base = 0usize;
                if !parsed.kv.contains_key("kind") {
                    if let Some(first) = parsed.pos.get(0) {
                        if first.chars().any(|c| c.is_ascii_alphabetic())
                            && !first.contains(',')
                        {
                            kind_text = first.clone();
                            base = 1;
                        }
                    }
                }
                let kind_lower = kind_text.to_ascii_lowercase();
                let kind = if kind_lower.contains("schwarz") && kind_lower.contains('d')
                    || kind_lower.contains("diamond")
                {
                    TpmsKind::SchwarzD
                } else if kind_lower.contains("schwarz") {
                    TpmsKind::SchwarzP
                } else {
                    TpmsKind::Gyroid
                };
                let size = parsed.num(base, &["size", "s"], 8.0)?;
                let periods = parsed.num(base + 1, &["periods", "period"], 1.5)?;
                let resolution =
                    arch_count(&parsed, base + 2, &["resolution", "res"], 10)?;
                let iso_level = parsed.num(base + 3, &["iso", "iso_level", "level"], 0.0)?;
                require_positive("MinimalSurface size", size)?;
                require_positive("MinimalSurface periods", periods)?;
                if !iso_level.is_finite() {
                    return Err(format!(
                        "MinimalSurface iso_level must be a finite number, got {iso_level}"
                    ));
                }
                let mesh =
                    tpms_minimal_surface_mesh(kind, size, periods, resolution, iso_level);
                let tris = mesh.triangle_count();
                let mesh_name = mesh.name.clone();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created MinimalSurface kind={kind_lower} mesh={mesh_name} size={size} periods={periods} resolution={resolution} iso_level={iso_level} with {tris} triangle(s)"
                ))
            }
            "tensilecanopy" | "tensile_canopy" | "tensilemembrane" => {
                // `TensileCanopy [width] [depth] [nx] [ny] [high_z] [low_z] [load_z] [iterations]`
                let finite_or = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
                let width = parsed.num(0, &["width", "w"], 12.0)?;
                let depth = parsed.num(1, &["depth", "d"], 10.0)?;
                let nx = arch_count(&parsed, 2, &["nx"], 12)?;
                let ny = arch_count(&parsed, 3, &["ny"], 10)?;
                let high_z = finite_or(parsed.num(4, &["high_z", "high"], 5.0)?, 5.0);
                let low_z = finite_or(parsed.num(5, &["low_z", "low"], 1.0)?, 1.0);
                let load_z = finite_or(parsed.num(6, &["load_z", "load"], -0.08)?, -0.08);
                let iterations =
                    arch_count(&parsed, 7, &["iterations", "iters"], 40)?;
                require_positive("TensileCanopy width", width)?;
                require_positive("TensileCanopy depth", depth)?;
                let mesh = tensile_membrane_relax(
                    width,
                    depth,
                    nx,
                    ny,
                    [high_z, high_z, low_z, low_z],
                    load_z,
                    iterations,
                );
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created TensileCanopy width={width} depth={depth} nx={nx} ny={ny} high_z={high_z} low_z={low_z} load_z={load_z} iterations={iterations} with {tris} triangle(s)"
                ))
            }
            "spaceframe" | "space_frame" => {
                // `SpaceFrame [width] [depth] [depth_z] [nx] [ny] [member_radius]`
                let width = parsed.num(0, &["width", "w"], 16.0)?;
                let depth = parsed.num(1, &["depth", "d"], 12.0)?;
                let depth_z = parsed.num(2, &["depth_z", "height"], 1.8)?;
                let nx = arch_count(&parsed, 3, &["nx"], 6)?;
                let ny = arch_count(&parsed, 4, &["ny"], 4)?;
                let member_radius =
                    parsed.num(5, &["member_radius", "radius", "r"], 0.1)?;
                require_positive("SpaceFrame width", width)?;
                require_positive("SpaceFrame depth", depth)?;
                require_positive("SpaceFrame depth_z", depth_z)?;
                require_positive("SpaceFrame member_radius", member_radius)?;
                let mesh =
                    space_frame_truss_mesh(width, depth, depth_z, nx, ny, member_radius);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created SpaceFrame width={width} depth={depth} depth_z={depth_z} nx={nx} ny={ny} member_radius={member_radius} with {tris} triangle(s)"
                ))
            }
            "isovist" | "viewshed" => {
                // `Isovist [x,y,z] [max_radius] [rays]` — existing document
                // curves act as obstacles; the visibility polygon is appended.
                let first_is_vec = parsed
                    .pos
                    .get(0)
                    .map(|t| t.contains(',') || t.starts_with('[') || t.starts_with('('))
                    .unwrap_or(false);
                let observer = parsed
                    .vec_arg(Some(0), &["observer", "at", "center", "point"])?
                    .unwrap_or(Vec3::zero());
                let radius_index = if first_is_vec { 1 } else { 0 };
                let max_radius =
                    parsed.num(radius_index, &["max_radius", "radius", "r"], 15.0)?;
                let rays = arch_count(
                    &parsed,
                    radius_index + 1,
                    &["rays", "ray_count"],
                    72,
                )?;
                require_positive("Isovist max_radius", max_radius)?;
                let obstacles = self.curves.clone();
                let obstacle_count = obstacles.len();
                let result =
                    viewshed_isovist_2d(observer, &obstacles, max_radius, rays);
                self.curves.push(result.polygon);
                Ok(format!(
                    "Created Isovist observer=({},{},{}) max_radius={max_radius} rays={rays} obstacles={obstacle_count} area={} perimeter={} compactness={}",
                    observer.x,
                    observer.y,
                    observer.z,
                    result.area,
                    result.perimeter,
                    result.compactness
                ))
            }
            "daylightfactor" | "daylight_factor" | "skyviewfactor" => {
                // `DaylightFactor [x,y,z] [sky_rays]` — evaluates the point
                // (default origin) against existing meshes, or a default
                // canopy slab when the document has no meshes.
                let first_is_vec = parsed
                    .pos
                    .get(0)
                    .map(|t| t.contains(',') || t.starts_with('[') || t.starts_with('('))
                    .unwrap_or(false);
                let point = parsed
                    .vec_arg(Some(0), &["point", "at", "center", "observer"])?
                    .unwrap_or(Vec3::zero());
                let rays_index = if first_is_vec { 1 } else { 0 };
                let sky_rays =
                    arch_count(&parsed, rays_index, &["sky_rays", "rays"], 32)?;
                let (meshes, context_label) = if self.meshes.is_empty() {
                    (
                        vec![make_box(4000.0, 4000.0, 0.5, Vec3::new(0.0, 0.0, 4.0))],
                        "canopy",
                    )
                } else {
                    (self.meshes.clone(), "document")
                };
                let mesh_count = meshes.len();
                let values =
                    daylight_sky_view_factor(&[point], &meshes, sky_rays);
                let average = if values.is_empty() {
                    0.0
                } else {
                    values.iter().sum::<f64>() / values.len() as f64
                };
                let (point_x, point_y, point_z) = (point.x, point.y, point.z);
                Ok(format!(
                    "DaylightFactor point=({point_x},{point_y},{point_z}) sky_rays={sky_rays} context={context_label} meshes={mesh_count} values={values:?} average={average}"
                ))
            }

            "importgh" | "import_gh" | "ghimport" => {
                let path_token = parsed
                    .kv
                    .get("path")
                    .or_else(|| parsed.kv.get("file"))
                    .or_else(|| parsed.kv.get("src"))
                    .or_else(|| parsed.pos.first())
                    .cloned()
                    .ok_or_else(|| {
                        "ImportGH usage: ImportGH <path.gh|.ghx>".to_string()
                    })?;
                let report = import_gh_file(std::path::Path::new(&path_token))?;
                let slider_count = report
                    .graph
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.kind == "input.float_slider" || n.kind == "input.int_slider"
                    })
                    .count();
                let wire_count = report.graph.wires.len();
                let evaluated = evaluate_graph(&report.graph);
                let meshes_added = evaluated.meshes.len();
                let curves_added = evaluated.curves.len();
                self.meshes.extend(evaluated.meshes);
                self.curves.extend(evaluated.curves);
                self.nurbs_solids.extend(evaluated.nurbs_solids);
                self.nurbs_curves.extend(evaluated.nurbs_curves);
                Ok(format!(
                    "ImportGH: imported '{path_token}' format={} components={} mapped={} fallback={} groups={} wires={} sliders={} meshes_added={} curves_added={} warnings={}",
                    report.source_format,
                    report.total_components,
                    report.mapped_components,
                    report.fallback_components,
                    report.groups_imported,
                    wire_count,
                    slider_count,
                    meshes_added,
                    curves_added,
                    report.warnings.len()
                ))
            }
            "scale1d" | "scale_1d" => {
                let mut axis = Vec3::unit_x();
                if let Some(value) = parsed.kv.get("axis") {
                    axis = axis_from_word(value).ok_or_else(|| {
                        format!("Scale1D axis must be x/y/z, got '{value}'")
                    })?;
                }
                let mut factor: Option<f64> = None;
                if let Some(value) = parsed
                    .kv
                    .get("factor")
                    .or_else(|| parsed.kv.get("scale"))
                {
                    factor = Some(parse_f64(value, "Scale1D factor")?);
                }
                for token in &parsed.pos {
                    if let Some(found) = axis_from_word(token) {
                        axis = found;
                    } else if factor.is_none() {
                        if let Ok(value) = token.parse::<f64>() {
                            factor = Some(value);
                        }
                    }
                }
                let factor = factor.unwrap_or(2.0);
                let center = parsed.center(usize::MAX)?;
                let factor_vec = if axis == Vec3::unit_y() {
                    Vec3::new(1.0, factor, 1.0)
                } else if axis == Vec3::unit_z() {
                    Vec3::new(1.0, 1.0, factor)
                } else {
                    Vec3::new(factor, 1.0, 1.0)
                };
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        mesh.scale(factor_vec, center);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let scaled = solid.scale(factor_vec, center);
                        *solid = scaled;
                    }
                    self.map_last_subd_if_display_is_last(|pt| {
                        let d = pt - center;
                        center
                            + Vec3::new(
                                d.x * factor_vec.x,
                                d.y * factor_vec.y,
                                d.z * factor_vec.z,
                            )
                    });
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = curve.scale(factor_vec, center);
                } else {
                    return Err("Scale1D: nothing to scale (document is empty)".to_string());
                }
                Ok(format!(
                    "Scale1D: scaled last object by ({}, {}, {}) about ({}, {}, {})",
                    factor_vec.x, factor_vec.y, factor_vec.z, center.x, center.y, center.z
                ))
            }
            "planarsrf" | "planar_srf" => {
                let width = parsed.num(0, &["width", "w"], 10.0)?;
                let depth = parsed.num(1, &["depth", "d"], 10.0)?;
                let center = parsed.center(2)?;
                require_positive("PlanarSrf width", width)?;
                require_positive("PlanarSrf depth", depth)?;
                self.meshes.push(make_plane_surface(width, depth, center));
                self.nurbs_solids.push(BrepSolid::from_surface(
                    NurbsSurface::plane(
                        Plane::from_origin_normal(center, Vec3::unit_z()),
                        width,
                        depth,
                    ),
                    "PlanarSrf",
                ));
                Ok(format!("Created PlanarSrf {width} x {depth}"))
            }
            "sellast" | "sel_last" | "selectlast" => {
                let reference = if let Some(mesh) = self.meshes.last() {
                    mesh.id.clone()
                } else if !self.curves.is_empty() {
                    format!("curve:{}", self.curves.len() - 1)
                } else {
                    return Err("SelLast: nothing to select (document is empty)".to_string());
                };
                self.selection = vec![reference.clone()];
                Ok(format!("SelLast: selected '{reference}'"))
            }
            "undo" => {
                if let Some(mesh) = self.meshes.pop() {
                    let name = mesh.name.clone();
                    if !self.nurbs_solids.is_empty() {
                        self.nurbs_solids.pop();
                    }
                    Ok(format!("Undo: removed last mesh '{name}'"))
                } else if self.curves.pop().is_some() {
                    if !self.nurbs_curves.is_empty() {
                        self.nurbs_curves.pop();
                    }
                    Ok("Undo: removed last curve".to_string())
                } else if self.subd_meshes.pop().is_some() {
                    Ok("Undo: removed last SubD cage".to_string())
                } else {
                    Ok("Undo: nothing to undo".to_string())
                }
            }
            "extend" | "extendcrv" | "extend_curve" => {
                let distance = parsed.num(0, &["distance", "dist", "by", "amount"], 1.0)?;
                let curve = self.curves.last_mut().ok_or_else(|| {
                    "Extend needs a curve; create one with Line/Circle first".to_string()
                })?;
                if curve.points.len() < 2 {
                    return Err("Extend: last curve has fewer than two points".to_string());
                }
                let end = *curve.points.last().unwrap();
                let prev = curve.points[curve.points.len() - 2];
                let d = end - prev;
                let len = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
                if len <= 0.0 || !len.is_finite() {
                    return Err("Extend: last curve segment has zero length".to_string());
                }
                let new_point = end + d * (distance / len);
                curve.points.push(new_point);
                Ok(format!(
                    "Extend: extended last curve by {distance} to ({}, {}, {})",
                    new_point.x, new_point.y, new_point.z
                ))
            }
            "arraycrv" | "array_crv" | "arraycurve" | "array_curve" => {
                let count_value = parsed.num(0, &["count", "n"], f64::NAN)?;
                if !count_value.is_finite() || count_value < 1.0 {
                    return Err("ArrayCrv usage: ArrayCrv <count> (along the last curve)".to_string());
                }
                let count = count_value as usize;
                let mut points = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| {
                        "ArrayCrv needs a curve; create one with Line/Circle/Rectangle first"
                            .to_string()
                    })?
                    .points;
                let curve_closed = self.curves.last().map(|c| c.closed).unwrap_or(false);
                if curve_closed && points.len() > 1 {
                    let first = points[0];
                    let last = points[points.len() - 1];
                    if (first - last).x.abs() < 1e-9
                        && (first - last).y.abs() < 1e-9
                        && (first - last).z.abs() < 1e-9
                    {
                        points.pop();
                    }
                }
                if points.len() < 2 {
                    return Err("ArrayCrv: last curve has fewer than two points".to_string());
                }
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "ArrayCrv needs a mesh; create one first".to_string())?;
                let mut segment_lengths = Vec::with_capacity(points.len() - 1);
                let mut total_length = 0.0f64;
                for pair in points.windows(2) {
                    let d = pair[1] - pair[0];
                    let len = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
                    segment_lengths.push(len);
                    total_length += len;
                }
                let start_point = points[0];
                let point_at = |dist: f64| -> Vec3 {
                    let mut remaining = dist;
                    for (i, len) in segment_lengths.iter().enumerate() {
                        if remaining <= *len || i + 1 == segment_lengths.len() {
                            let t = if *len > 0.0 {
                                (remaining / len).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            return points[i] + (points[i + 1] - points[i]) * t;
                        }
                        remaining -= len;
                    }
                    *points.last().unwrap()
                };
                let mut merged = source.clone();
                for index in 1..count {
                    let t = if count == 1 {
                        0.0
                    } else {
                        index as f64 / (count - 1) as f64
                    };
                    let offset = point_at(total_length * t) - start_point;
                    let base = merged.positions.len() as u32;
                    for pos in &source.positions {
                        merged.positions.push([
                            pos[0] + offset.x as f32,
                            pos[1] + offset.y as f32,
                            pos[2] + offset.z as f32,
                        ]);
                    }
                    merged.normals.extend(source.normals.iter().copied());
                    if source.edges.is_empty() {
                        // No wireframe edges to translate.
                    } else {
                        for e in &source.edges {
                            merged.edges.push([
                                e[0] + offset.x as f32,
                                e[1] + offset.y as f32,
                                e[2] + offset.z as f32,
                            ]);
                        }
                    }
                    merged.indices.extend(source.indices.iter().map(|i| i + base));
                }
                if let Some(last) = self.meshes.last_mut() {
                    *last = merged;
                }
                Ok(format!(
                    "ArrayCrv: created {count} copies along last curve (length {total_length})"
                ))
            }
            "setpt" | "set_pt" => {
                let mut vecs: Vec<Vec3> = Vec::new();
                for token in &parsed.pos {
                    if token.contains(',')
                        || token.starts_with('[')
                        || token.starts_with('(')
                    {
                        vecs.push(parse_vec3(token, "SetPt point")?);
                    }
                }
                if vecs.is_empty() {
                    if let (Some(x), Some(y), Some(z)) = (
                        parsed.kv.get("x"),
                        parsed.kv.get("y"),
                        parsed.kv.get("z"),
                    ) {
                        vecs.push(Vec3::new(
                            parse_f64(x, "SetPt x")?,
                            parse_f64(y, "SetPt y")?,
                            parse_f64(z, "SetPt z")?,
                        ));
                    }
                }
                if vecs.is_empty() {
                    return Err("SetPt usage: SetPt x,y,z [x,y,z ...]".to_string());
                }
                if !self.curves.is_empty() {
                    let curve = self.curves.last_mut().unwrap();
                    let count = curve.points.len();
                    for (i, point) in curve.points.iter_mut().enumerate() {
                        *point = vecs[i.min(vecs.len() - 1)];
                    }
                    Ok(format!(
                        "SetPt: set {count} curve point(s) from {} supplied point(s)",
                        vecs.len()
                    ))
                } else if let Some(mesh) = self.meshes.last_mut() {
                    let count = mesh.positions.len();
                    for (i, pos) in mesh.positions.iter_mut().enumerate() {
                        let v = vecs[if vecs.len() == 1 {
                            0
                        } else {
                            i % vecs.len()
                        }];
                        *pos = [v.x as f32, v.y as f32, v.z as f32];
                    }
                    Ok(format!(
                        "SetPt: set {count} mesh vertex(es) from {} supplied point(s)",
                        vecs.len()
                    ))
                } else {
                    Err("SetPt: nothing to set (document is empty)".to_string())
                }
            }
            "zoomextents"
            | "zoomextentsall"
            | "zoomextents_all"
            | "zoomselectedall"
            | "zoomselected"
            | "zoomtarget"
            | "zoom" => {
                let label = match parsed.verb.as_str() {
                    "zoomextentsall" | "zoomextents_all" => "ZoomExtentsAll",
                    "zoomselectedall" | "zoomselected" => "ZoomSelectedAll",
                    "zoomtarget" => "ZoomTarget",
                    "zoom" => "Zoom",
                    _ => "ZoomExtents",
                };
                let objects = self.meshes.len() + self.curves.len();
                match self.bounding_box() {
                    Some(bbox) => Ok(format!(
                        "{label}: bbox min=({},{},{}) max=({},{},{}) objects={objects} selection={}",
                        bbox.min.x,
                        bbox.min.y,
                        bbox.min.z,
                        bbox.max.x,
                        bbox.max.y,
                        bbox.max.z,
                        self.selection.len()
                    )),
                    None => Ok(format!(
                        "{label}: empty document (nothing to zoom) objects={objects} selection={}",
                        self.selection.len()
                    )),
                }
            }
            other => Err(format!(
                "unknown command '{other}'; supported: Box, Cylinder, Sphere, Cone, Torus, \
                 Plane, Rectangle, Circle, Line, ExtrudeCrv, Pipe, Beam, ArcPlane, SweepRect, \
                 ArrayPolar, ArrayLinear, Copy, Move, Rotate, Scale, \
                 Mirror, PushPull, Inset, BooleanUnion, BooleanDifference, BooleanIntersection, \
                 SlicePlane, SetMaterial, What, Clear, \
                 SelAll, SelCrv, SelLayer, SelName, Group, Ungroup, Block, Insert, ExplodeBlock, \
                 CPlane, Hide, Show, Isolate, Lock, Unlock, Layer, \
                 SubDBox, SubDSphere, SubDCylinder, SubDTorus, SubDPlane, SubDSubdivide, \
                 SubDExtrude, SubDInset, SubDCrease, SubDRemoveCrease, SubDScaleFace, \
                 SubDDeleteFace, SubDReflect, SubDTab, ToggleSubD, ToNURBS, \
                 FilletEdge, ChamferEdge, Shell, WireCut, BooleanSplit, Cap, MergeCoplanar, \
                 ShrinkWrap, QuadRemesh, MultiPipe, Knife, SoftTransform, Elmo, InflateCrv, \
                 StretchCrv, GlobalEdgeContinuity, Clash, Hydrostatics, Maelstrom, \
                 MeshBooleanUnion, MeshBooleanDifference, MeshBooleanIntersection, ClippingDrawing, \
                 Catenary, Parabola, Hyperbola, Drape, DevLoft, Paraboloid, TruncatedPyramid, \
                 SubDEllipsoid, SubDTruncatedCone, Sweep2SubD, Radiate, TweenSurfaces, VariableFilletSrf, \
                 Project, Pull, ExtractIsoCurve, IntersectSrf, UnrollSrf, ContourNurbs, \
                 Voronoi2D, DelaunayMesh, ConvexHull, Diagrid, Waffle, GeodesicDome, HexGrid, \
                 SpiralStair, VoxelMassing, SolarAnalysis, ShortPath, Isolines, AttractorField, \
                 Nest2D, CheckMesh, FillMeshHoles, TaubinSmooth, OffsetMeshSolid, \
                 CurveBoolean2D, OffsetMiter2D, SectionProps2D, ShadowStudy, CodeStairRun, SunPosition, \
                 MinimalSurface, TensileCanopy, SpaceFrame, Isovist, DaylightFactor, \
                 UnaAnalyze, CommercialCluster, OptimizeCluster, SpaceSyntaxVGA, \
                 CommercialFloorplan, SolarRadiation, WindCanyon, SolarCourtyard, \
                 EgressAnalyze, DaylightDepth, TowerCorePlan, ParkingLayout, \
                 AdaptiveShading, RoboticToolpath, KineticOrigamiFacade, RoboticTimberPavilion, \
                 SocialForceCrowd, FruinLosAudit, TransitConcourse, StadiumVomitory, \
                 ImportGH, Scale1D, PlanarSrf, SelLast, Undo, Explode, Extend, ArrayCrv, \
                 Rotate3D, SetPt, ZoomExtents"
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Command-string parsing
// ---------------------------------------------------------------------------

struct Parsed {
    verb: String,
    pos: Vec<String>,
    kv: HashMap<String, String>,
}

/// Map a user's Rhino command alias to its canonical verb, when one
/// is registered.  Unknown verbs pass through unchanged.
pub fn rhino_alias_target(verb: &str) -> Option<&'static str> {
    match verb.to_ascii_lowercase().as_str() {
        "m" => Some("move"),
        "c" => Some("copy"),
        "g" | "gg" => Some("group"),
        "qq" => Some("pushpull"),
        "sc" => Some("scale1d"),
        "sc3" => Some("scale"),
        "sr" => Some("plane"),
        "srf" => Some("planarsrf"),
        "ss" => Some("sellast"),
        "u" => Some("undo"),
        "ex" => Some("explode"),
        "et" => Some("extend"),
        "arr" => Some("arraycrv"),
        "ro3" => Some("rotate3d"),
        "mi3" => Some("mirror"),
        "xyz" => Some("setpt"),
        "ze" => Some("zoomextents"),
        "zea" => Some("zoomextentsall"),
        "zsa" => Some("zoomselectedall"),
        "zt" => Some("zoomtarget"),
        "zz" => Some("zoom"),
        _ => None,
    }
}

fn expand_rhino_alias(verb: &str) -> String {
    rhino_alias_target(verb).map_or_else(|| verb.to_string(), str::to_string)
}

fn parse_command(raw: &str) -> CliResult<Parsed> {
    let mut tokens = raw.split_whitespace();
    let raw_verb = tokens
        .next()
        .ok_or_else(|| "empty command".to_string())?
        .trim_matches(|c| c == '"' || c == '\'')
        .to_ascii_lowercase();
    let verb = expand_rhino_alias(&raw_verb);
    let mut pos = Vec::new();
    let mut kv = HashMap::new();
    for token in tokens {
        let token = token.trim_matches(|c| c == '"' || c == '\'');
        if token.is_empty() {
            continue;
        }
        if let Some(eq) = token.find('=') {
            let key = &token[..eq];
            if !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphabetic() || c == '_' || c == '-')
            {
                let key = key.to_ascii_lowercase().replace('-', "_");
                if kv.contains_key(&key) {
                    if verb == "inset" {
                        return Err(format!("Inset: duplicate argument {key}"));
                    }
                    if matches!(verb.as_str(), "booleansplit" | "boolean_split") {
                        return Err(format!("BooleanSplit: duplicate argument {key}; no geometry changed"));
                    }
                }
                kv.insert(key, token[eq + 1..].to_string());
                continue;
            }
        }
        pos.push(token.to_string());
    }
    Ok(Parsed { verb, pos, kv })
}

impl Parsed {
    fn num(&self, index: usize, aliases: &[&str], default: f64) -> CliResult<f64> {
        for alias in aliases {
            if let Some(value) = self.kv.get(*alias) {
                return parse_f64(value, alias);
            }
        }
        match self.pos.get(index) {
            Some(token) => parse_f64(token, "argument"),
            None => Ok(default),
        }
    }

    fn segments(&self, index: usize, aliases: &[&str], default: usize) -> usize {
        match self.num(index, aliases, default as f64) {
            Ok(v) if v.is_finite() && v > 0.0 => (v as usize).clamp(3, 256),
            _ => default,
        }
    }

    // Inset alone accepts a single positional ratio. A named ratio makes
    // the remaining positional argument an explicit triangle, never a ratio.
    fn inset_args(&self) -> CliResult<(usize, f64)> {
        let usage = "Inset usage: Inset [tri_idx] <ratio>";
        let mut index = None;
        let mut ratio = None;
        for (key, value) in &self.kv {
            match key.as_str() {
                "tri" | "triangle" | "triangle_index" | "index" | "face" if index.is_none() => {
                    index = Some(value.as_str());
                }
                "ratio" | "amount" | "inset" if ratio.is_none() => ratio = Some(value.as_str()),
                _ => return Err(usage.into()),
            }
        }
        let (index, ratio) = match (index, ratio, self.pos.as_slice()) {
            (None, None, [r]) => ("0", r.as_str()),
            (None, None, [i, r]) => (i.as_str(), r.as_str()),
            (None, Some(r), [i]) => (i.as_str(), r),
            (Some(i), None, [r]) => (i, r.as_str()),
            (Some(i), Some(r), []) => (i, r),
            _ => return Err(usage.into()),
        };
        let tri = index.parse::<usize>().map_err(|_| {
            format!("Inset: expected a nonnegative triangle index, got '{index}'")
        })?;
        let raw = parse_f64(ratio, "Inset ratio")?;
        let ratio = if raw > 1.0 { raw / 100.0 } else { raw };
        if !(0.05..=0.85).contains(&ratio) {
            return Err("Inset: ratio must be 0.05–0.85 or 5–85 percent".into());
        }
        Ok((tri, ratio))
    }

    fn tri_index(&self, index: usize) -> CliResult<usize> {
        for alias in ["tri", "triangle", "triangle_index", "index", "face"] {
            if let Some(value) = self.kv.get(alias) {
                let v = parse_f64(value, alias)?;
                if v < 0.0 {
                    return Err(format!("triangle index must not be negative: {v}"));
                }
                return Ok(v as usize);
            }
        }
        let token = self
            .pos
            .get(index)
            .ok_or_else(|| "missing triangle index".to_string())?;
        let v = parse_f64(token, "triangle index")?;
        if v < 0.0 {
            return Err(format!("triangle index must not be negative: {v}"));
        }
        Ok(v as usize)
    }

    fn has_token(&self, words: &[&str]) -> bool {
        self.pos
            .iter()
            .any(|t| words.iter().any(|w| t.eq_ignore_ascii_case(w)))
            || self.kv.values().any(|v| {
                v.split(',')
                    .any(|part| words.iter().any(|w| part.trim().eq_ignore_ascii_case(w)))
            })
    }

    /// Vector from a `key=x,y,z` alias or a positional `x,y,z` token.
    fn vec_arg(&self, pos_index: Option<usize>, aliases: &[&str]) -> CliResult<Option<Vec3>> {
        for alias in aliases {
            if let Some(value) = self.kv.get(*alias) {
                return parse_vec3(value, alias).map(Some);
            }
        }
        if let Some(index) = pos_index {
            if let Some(token) = self.pos.get(index) {
                if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
                    return parse_vec3(token, "vector argument").map(Some);
                }
            }
        }
        Ok(None)
    }

    fn vec_at(&self, index: usize, what: &str) -> CliResult<Vec3> {
        let token = self
            .pos
            .get(index)
            .ok_or_else(|| format!("{what}: missing vector"))?;
        parse_vec3(token, what)
    }

    fn center(&self, pos_index: usize) -> CliResult<Vec3> {
        Ok(self
            .vec_arg(
                Some(pos_index),
                &["center", "centre", "c", "at", "origin", "base"],
            )?
            .unwrap_or(Vec3::zero()))
    }
}

/// Strip empty lines and `#`/`//` comments (whole-line or trailing)
/// from script text, joining the remaining command lines with newlines.
fn clean_script(script: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in script.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let mut end = trimmed.len();
        if let Some(index) = trimmed.find('#') {
            end = end.min(index);
        }
        if let Some(index) = trimmed.find("//") {
            end = end.min(index);
        }
        let cleaned = trimmed[..end].trim();
        if !cleaned.is_empty() {
            lines.push(cleaned);
        }
    }
    lines.join("\n")
}

fn parse_f64(token: &str, what: &str) -> CliResult<f64> {
    token
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("expected a number for {what}, got '{token}'"))
}

fn parse_vec3(token: &str, what: &str) -> CliResult<Vec3> {
    let cleaned = token.trim().trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    let parts: Vec<&str> = cleaned.split(',').collect();
    if parts.len() != 3 {
        return Err(format!(
            "expected a vector 'x,y,z' for {what}, got '{token}'"
        ));
    }
    Ok(Vec3::new(
        parse_f64(parts[0].trim(), what)?,
        parse_f64(parts[1].trim(), what)?,
        parse_f64(parts[2].trim(), what)?,
    ))
}

/// SubD cage segment count: like `Parsed::segments` but allows 1..32
/// (a single-quad cage face is normal for SubD boxes/planes).
fn subd_seg(parsed: &Parsed, index: usize, aliases: &[&str], default: usize) -> CliResult<usize> {
    let value = parsed.num(index, aliases, default as f64)?;
    if !value.is_finite() || value < 1.0 {
        return Ok(default);
    }
    Ok((value as usize).clamp(1, 32))
}

/// Numeric `key=value` argument by alias, when present.
fn kv_num(parsed: &Parsed, aliases: &[&str]) -> CliResult<Option<f64>> {
    for alias in aliases {
        if let Some(value) = parsed.kv.get(*alias) {
            return parse_f64(value, alias).map(Some);
        }
    }
    Ok(None)
}

/// One `x,y` or `x,y,z` point token; `None` when malformed or non-finite.
fn parse_point_token(token: &str) -> Option<Vec3> {
    let cleaned = token
        .trim()
        .trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    if cleaned.is_empty() || cleaned.contains('=') {
        return None;
    }
    let parts: Vec<&str> = cleaned.split(',').collect();
    if parts.len() != 2 && parts.len() != 3 {
        return None;
    }
    let x = parts[0].trim().parse::<f64>().ok()?;
    let y = parts[1].trim().parse::<f64>().ok()?;
    let z = if parts.len() == 3 {
        parts[2].trim().parse::<f64>().ok()?
    } else {
        0.0
    };
    if x.is_finite() && y.is_finite() && z.is_finite() {
        Some(Vec3::new(x, y, z))
    } else {
        None
    }
}

/// Explicit point list for the computational-architecture commands:
/// `sites=`/`points=`/`vertices=`/`attractors=` key values (`a|b|c` items)
/// plus every positional `x,y[,z]` token, in order.
fn arch_site_points(parsed: &Parsed) -> CliResult<Vec<Vec3>> {
    let mut points = Vec::new();
    for key in ["sites", "site", "points", "point", "vertices", "attractors", "attractor"] {
        if let Some(value) = parsed.kv.get(key) {
            for part in value.split(['|', ';']) {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                match parse_point_token(part) {
                    Some(point) => points.push(point),
                    None => {
                        return Err(format!(
                            "expected a point 'x,y[,z]' for {key}, got '{part}'"
                        ))
                    }
                }
            }
        }
    }
    for token in &parsed.pos {
        if token.contains(',') {
            if let Some(point) = parse_point_token(token) {
                points.push(point);
            }
        }
    }
    Ok(points)
}

/// Finite positional tokens that are plain numbers, in order.
fn arch_number_tokens(parsed: &Parsed) -> Vec<f64> {
    parsed
        .pos
        .iter()
        .filter_map(|token| token.parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .collect()
}

/// Finite vertices of a mesh as `Vec3`s.
fn arch_mesh_points(mesh: &TriMesh) -> Vec<Vec3> {
    mesh.positions
        .iter()
        .map(|p| Vec3::from_f32(*p))
        .filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
        .collect()
}

/// `[x,y]` bounds from `bounds=x0,y0,x1,y1`, `bounds_min=`+`bounds_max=`,
/// or `min=`+`max=` keys, when present.
fn arch_bounds(parsed: &Parsed) -> CliResult<Option<([f64; 2], [f64; 2])>> {
    if let Some(value) = parsed.kv.get("bounds") {
        let parts: Vec<&str> = value.split(',').collect();
        if parts.len() != 4 {
            return Err(format!(
                "expected bounds 'x0,y0,x1,y1' for bounds, got '{value}'"
            ));
        }
        let mut nums = [0.0; 4];
        for (index, part) in parts.iter().enumerate() {
            nums[index] = parse_f64(part.trim(), "bounds")?;
        }
        return Ok(Some(([nums[0], nums[1]], [nums[2], nums[3]])));
    }
    let kv_point = |aliases: &[&str]| -> CliResult<Option<Vec3>> {
        for alias in aliases {
            if let Some(value) = parsed.kv.get(*alias) {
                return match parse_point_token(value) {
                    Some(point) => Ok(Some(point)),
                    None => Err(format!(
                        "expected a point 'x,y[,z]' for {alias}, got '{value}'"
                    )),
                };
            }
        }
        Ok(None)
    };
    let min = kv_point(&["bounds_min", "boundsmin", "min", "minimum", "lo"])?;
    let max = kv_point(&["bounds_max", "boundsmax", "max", "maximum", "hi"])?;
    match (min, max) {
        (Some(min), Some(max)) => Ok(Some(([min.x, min.y], [max.x, max.y]))),
        _ => Ok(None),
    }
}

/// Padded XY bounds around a point set (at least 1 unit of padding).
fn arch_padded_bounds(points: &[Vec3]) -> ([f64; 2], [f64; 2]) {
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for point in points {
        x0 = x0.min(point.x);
        x1 = x1.max(point.x);
        y0 = y0.min(point.y);
        y1 = y1.max(point.y);
    }
    if !x0.is_finite() {
        return ([0.0, 0.0], [10.0, 10.0]);
    }
    let pad_x = ((x1 - x0) * 0.25).max(1.0);
    let pad_y = ((y1 - y0) * 0.25).max(1.0);
    ([x0 - pad_x, y0 - pad_y], [x1 + pad_x, y1 + pad_y])
}

/// Count argument for the computational-architecture commands: an explicit
/// value must be a finite number >= 1 (clamped to 4096); absent means default.
fn arch_count(
    parsed: &Parsed,
    index: usize,
    aliases: &[&str],
    default: usize,
) -> CliResult<usize> {
    let value = parsed.num(index, aliases, default as f64)?;
    if !value.is_finite() || value < 1.0 {
        return Err(format!(
            "count must be a positive number >= 1, got {value}"
        ));
    }
    Ok((value as usize).clamp(1, 4096))
}

/// Non-negative vertex-index argument (`ShortPath` endpoints).
fn arch_index(
    parsed: &Parsed,
    index: usize,
    aliases: &[&str],
    default: usize,
) -> CliResult<usize> {
    let value = parsed.num(index, aliases, default as f64)?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!(
            "vertex index must be a non-negative number, got {value}"
        ));
    }
    Ok(value as usize)
}

/// `(mean, min, max)` of finite metric values; `(0, 0, 0)` when empty.
fn arch_metrics(values: &[f64]) -> (f64, f64, f64) {
    let mut mean = 0.0;
    let mut min_value = f64::INFINITY;
    let mut max_value = f64::NEG_INFINITY;
    let mut count = 0usize;
    for value in values {
        if value.is_finite() {
            mean += *value;
            min_value = min_value.min(*value);
            max_value = max_value.max(*value);
            count += 1;
        }
    }
    if count == 0 {
        (0.0, 0.0, 0.0)
    } else {
        (mean / count as f64, min_value, max_value)
    }
}

/// Sun direction for `SolarAnalysis`: `sun=`/`direction=` key, azimuth +
/// elevation keys, the first 3-component positional vector, three plain
/// numbers, two plain numbers as azimuth/elevation degrees, else a default.
fn arch_sun_dir(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(value) = parsed.vec_arg(None, &["sun", "sun_dir", "sun_direction", "direction", "dir"])? {
        return Ok(value);
    }
    let azimuth = kv_num(parsed, &["azimuth", "azimuth_deg", "az"])?;
    let elevation = kv_num(parsed, &["elevation", "elevation_deg", "el"])?;
    let az_el = |az_deg: f64, el_deg: f64| {
        let az = az_deg.to_radians();
        let el = el_deg.to_radians();
        Vec3::new(el.cos() * az.sin(), el.cos() * az.cos(), el.sin())
    };
    if azimuth.is_some() || elevation.is_some() {
        return Ok(az_el(azimuth.unwrap_or(45.0), elevation.unwrap_or(45.0)));
    }
    for token in &parsed.pos {
        if token.contains(',') {
            if let Some(point) = parse_point_token(token) {
                if token.trim().trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')').split(',').count() == 3 {
                    return Ok(point);
                }
            }
        }
    }
    let numbers = arch_number_tokens(parsed);
    if numbers.len() >= 3 {
        return Ok(Vec3::new(numbers[0], numbers[1], numbers[2]));
    }
    if numbers.len() == 2 {
        return Ok(az_el(numbers[0], numbers[1]));
    }
    Ok(Vec3::new(0.5, -0.5, 1.0))
}

/// `values=a|b|c` scalar-field key for `Isolines`, when present.
fn arch_kv_values(parsed: &Parsed) -> CliResult<Option<Vec<f64>>> {
    for key in ["values", "field_values", "data"] {
        if let Some(value) = parsed.kv.get(key) {
            let mut values = Vec::new();
            for part in value.split(['|', ';']) {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                values.push(parse_f64(part, key)?);
            }
            return Ok(Some(values));
        }
    }
    Ok(None)
}

/// Deterministic demo scalar fields for `Isolines` (row-major, row 0 at ymin).
fn arch_isoline_field(kind: &str, cols: usize, rows: usize) -> Vec<f64> {
    let kind = kind.to_ascii_lowercase();
    let mut values = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let u = if cols > 1 { col as f64 / (cols - 1) as f64 } else { 0.0 };
            let v = if rows > 1 { row as f64 / (rows - 1) as f64 } else { 0.0 };
            let value = match kind.as_str() {
                "sine" | "sin" | "wave" => {
                    0.5 + 0.5 * (2.0 * std::f64::consts::PI * u).sin() * (2.0 * std::f64::consts::PI * v).cos()
                }
                "radial" | "distance" | "cone" => {
                    let d = ((u - 0.5) * (u - 0.5) + (v - 0.5) * (v - 0.5)).sqrt();
                    (1.0 - d / std::f64::consts::FRAC_1_SQRT_2).clamp(0.0, 1.0)
                }
                _ => {
                    let d2 = (u - 0.5) * (u - 0.5) + (v - 0.5) * (v - 0.5);
                    let bump2 = (u - 0.8) * (u - 0.8) + (v - 0.2) * (v - 0.2);
                    (-d2 / 0.08).exp() + 0.5 * (-bump2 / 0.02).exp()
                }
            };
            values.push(value);
        }
    }
    values
}

/// A validated non-negative SubD vertex/face index parsed from a number.
fn subd_index(value: f64, what: &str) -> CliResult<usize> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!(
            "{what} must be a non-negative number, got {value}"
        ));
    }
    Ok(value as usize)
}

/// SubD face argument: a `face=`/`face_idx=`/`tri=`/`index=` key, else the
/// first positional token, else face 0 (so `SubDScaleFace` /
/// `SubDDeleteFace` work with no arguments).
fn subd_face_arg(parsed: &Parsed) -> CliResult<usize> {
    if let Some(value) = kv_num(
        parsed,
        &["face", "face_idx", "tri", "triangle", "triangle_index", "index"],
    )? {
        return subd_index(value, "face index");
    }
    match parsed.pos.first() {
        Some(token) => {
            let value = parse_f64(token, "face index")?;
            subd_index(value, "face index")
        }
        None => Ok(0),
    }
}

/// One `<a>,<b>` SubD vertex-pair token (used by `SubDCrease a,b`).
fn parse_vertex_pair(token: &str, usage: &str) -> CliResult<(usize, usize)> {
    let parts: Vec<&str> = token.split(',').collect();
    if parts.len() != 2 {
        return Err(usage.to_string());
    }
    let a = parse_f64(parts[0].trim(), "SubDCrease v0")?;
    let b = parse_f64(parts[1].trim(), "SubDCrease v1")?;
    Ok((
        subd_index(a, "SubDCrease v0")?,
        subd_index(b, "SubDCrease v1")?,
    ))
}

fn require_positive(what: &str, value: f64) -> CliResult<()> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{what} must be a positive number, got {value}"));
    }
    Ok(())
}

/// Polygons `Nest2D` nests: the XY outlines of closed curves when the
/// document has any, else each mesh's XY convex hull, else one default
/// 10x10 part so the command still reports on an empty document.
fn fab_nest_polygons(doc: &SceneDoc) -> Vec<Vec<[f64; 2]>> {
    let mut polygons: Vec<Vec<[f64; 2]>> = doc
        .curves
        .iter()
        .filter(|curve| curve.closed && curve.points.len() >= 3)
        .map(|curve| curve.points.iter().map(|p| [p.x, p.y]).collect())
        .collect();
    if !polygons.is_empty() {
        return polygons;
    }
    for mesh in &doc.meshes {
        let hull = fab_convex_hull_xy(mesh);
        if hull.len() >= 3 {
            polygons.push(hull);
        }
    }
    if !polygons.is_empty() {
        return polygons;
    }
    vec![vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]]
}

/// XY convex hull (monotone chain, counter-clockwise, no repeated
/// closing point) of a mesh's vertices; empty for degenerate inputs.
fn fab_convex_hull_xy(mesh: &TriMesh) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = mesh
        .positions
        .iter()
        .map(|p| [f64::from(p[0]), f64::from(p[1])])
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect();
    points.sort_by(|a, b| {
        a[0].partial_cmp(&b[0])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal))
    });
    points.dedup();
    if points.len() < 3 {
        return Vec::new();
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut lower: Vec<[f64; 2]> = Vec::new();
    for &point in &points {
        while lower.len() >= 2
            && cross(lower[lower.len() - 2], lower[lower.len() - 1], point) <= 0.0
        {
            lower.pop();
        }
        lower.push(point);
    }
    let mut upper: Vec<[f64; 2]> = Vec::new();
    for &point in points.iter().rev() {
        while upper.len() >= 2
            && cross(upper[upper.len() - 2], upper[upper.len() - 1], point) <= 0.0
        {
            upper.pop();
        }
        upper.push(point);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Case-insensitive glob matching supporting `*` and `?`. Without a
/// wildcard the pattern matches an exact value or a substring, so
/// `SelName box` finds `Box` and `Box 2`.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let text: Vec<char> = text.to_ascii_lowercase().chars().collect();
    if !pattern.contains(&'*') && !pattern.contains(&'?') {
        let pattern: String = pattern.iter().collect();
        let text: String = text.iter().collect();
        return text == pattern || text.contains(&pattern);
    }
    let (n, m) = (pattern.len(), text.len());
    let mut dp = vec![vec![false; m + 1]; n + 1];
    dp[0][0] = true;
    for i in 1..=n {
        if pattern[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
        for j in 1..=m {
            dp[i][j] = match pattern[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                c => dp[i - 1][j - 1] && c == text[j - 1],
            };
        }
    }
    dp[n][m]
}

/// Id matching: an explicit wildcard matches as a glob, otherwise the id
/// must match exactly (UUID ids would otherwise match short patterns by
/// substring by accident).
fn id_matches(pattern: &str, id: &str) -> bool {
    if pattern.contains('*') || pattern.contains('?') {
        wildcard_match(pattern, id)
    } else {
        id.eq_ignore_ascii_case(pattern)
    }
}

fn next_group_name(groups: &BTreeMap<String, Vec<String>>) -> String {
    let mut n = groups.len() + 1;
    loop {
        let name = format!("Group {n}");
        if !groups.contains_key(&name) {
            return name;
        }
        n += 1;
    }
}

fn next_block_name(blocks: &BTreeMap<String, BlockDef>) -> String {
    let mut n = blocks.len() + 1;
    loop {
        let name = format!("Block {n}");
        if !blocks.contains_key(&name) {
            return name;
        }
        n += 1;
    }
}

fn axis_from_word(word: &str) -> Option<Vec3> {
    match word.trim().to_ascii_lowercase().as_str() {
        "x" => Some(Vec3::unit_x()),
        "y" => Some(Vec3::unit_y()),
        "z" => Some(Vec3::unit_z()),
        _ => None,
    }
}

fn parse_line(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    if let (Some(start), Some(end)) = (
        parsed.vec_arg(None, &["start", "from", "p1"])?,
        parsed.vec_arg(None, &["end", "to", "p2"])?,
    ) {
        return Ok((start, end));
    }
    if parsed.pos.len() >= 2
        && parsed.pos[0].contains(',')
        && parsed.pos[1].contains(',')
    {
        return Ok((
            parse_vec3(&parsed.pos[0], "Line start")?,
            parse_vec3(&parsed.pos[1], "Line end")?,
        ));
    }
    if parsed.pos.len() >= 6 {
        let nums: CliResult<Vec<f64>> = parsed.pos[..6]
            .iter()
            .map(|t| parse_f64(t, "Line point"))
            .collect();
        let nums = nums?;
        return Ok((
            Vec3::new(nums[0], nums[1], nums[2]),
            Vec3::new(nums[3], nums[4], nums[5]),
        ));
    }
    Err("Line usage: Line x1,y1,z1 x2,y2,z2".to_string())
}

fn parse_extrude_direction(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(dir) = parsed.vec_arg(None, &["direction", "dir", "vector", "along"])? {
        return Ok(dir);
    }
    if let Some(dir) = parsed.vec_arg(Some(0), &[])? {
        return Ok(dir);
    }
    if parsed.pos.len() >= 3 {
        let parts: CliResult<Vec<f64>> =
            parsed.pos[..3].iter().map(|t| parse_f64(t, "ExtrudeCrv direction")).collect();
        let parts = parts?;
        return Ok(Vec3::new(parts[0], parts[1], parts[2]));
    }
    if let Some(token) = parsed.pos.first() {
        // `ExtrudeCrv <height>` extrudes along +Z.
        if let Ok(height) = token.parse::<f64>() {
            return Ok(Vec3::new(0.0, 0.0, height));
        }
    }
    if let Some(value) = parsed.kv.get("height").or_else(|| parsed.kv.get("length")) {
        let height = parse_f64(value, "height")?;
        return Ok(Vec3::new(0.0, 0.0, height));
    }
    Ok(Vec3::unit_z())
}

fn parse_cap(parsed: &Parsed) -> bool {
    if parsed.has_token(&["nocap", "no_cap", "open", "uncapped"]) {
        return false;
    }
    if let Some(value) = parsed.kv.get("cap") {
        return !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        );
    }
    true
}

/// Find a mesh by exact id, exact name, case-insensitive id/name, or
/// (fallback) a positional index token. `exclude` keeps the second
/// operand from resolving to the first when both share a name.
fn find_mesh_index(
    meshes: &[TriMesh],
    token: &str,
    exclude: Option<usize>,
) -> Option<usize> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    // Pass 0: exact id/name; pass 1: case-insensitive id/name.
    for exact in [true, false] {
        for (index, mesh) in meshes.iter().enumerate() {
            if Some(index) == exclude {
                continue;
            }
            let matched = if exact {
                mesh.id == token || mesh.name == token
            } else {
                mesh.id.eq_ignore_ascii_case(token) || mesh.name.eq_ignore_ascii_case(token)
            };
            if matched {
                return Some(index);
            }
        }
    }
    if let Ok(index) = token.parse::<usize>() {
        if index < meshes.len() && Some(index) != exclude {
            return Some(index);
        }
    }
    None
}

fn split_curve_reference(value: &str) -> bool {
    // The common selection resolver always interprets curve:<index> as a
    // curve, even when a stored mesh has that ID or the index is not live.
    value.get(..6).is_some_and(|prefix| prefix.eq_ignore_ascii_case("curve:"))
}

fn explicit_split_operands(meshes: &[TriMesh], parsed: &Parsed) -> CliResult<(usize, usize)> {
    let usage = || "BooleanSplit: specify two explicit, distinct operands: BooleanSplit A B or BooleanSplit a=A b=B; no geometry changed".to_string();
    let (a, b) = match (parsed.pos.as_slice(), parsed.kv.is_empty()) {
        ([a, b], true) => (a.as_str(), b.as_str()),
        ([], false) => {
            let mut slots = [None; 2];
            for (key, value) in &parsed.kv {
                let k = match key.as_str() {
                    "a" | "first" | "mesh1" => 0,
                    "b" | "second" | "mesh2" => 1,
                    _ => return Err(usage()),
                };
                if slots[k].replace(value.as_str()).is_some() {
                    return Err(usage());
                }
            }
            (slots[0].ok_or_else(usage)?, slots[1].ok_or_else(usage)?)
        }
        _ => return Err(usage()),
    };
    let lookup = |token: &str| -> Option<usize> {
        if token.is_empty() || split_curve_reference(token) {
            return None;
        }
        // Refuse every conflicting interpretation: a numeric name must not
        // silently turn an index into a different destructive target.
        let mut found = token.parse::<usize>().ok().filter(|&i| i < meshes.len());
        for (i, mesh) in meshes.iter().enumerate() {
            if mesh.id.eq_ignore_ascii_case(token) || mesh.name.eq_ignore_ascii_case(token) {
                if found.is_some_and(|previous| previous != i) {
                    return None;
                }
                found = Some(i);
            }
        }
        found
    };
    let a = lookup(a).ok_or_else(usage)?;
    let b = lookup(b).ok_or_else(usage)?;
    if a == b || [a, b].iter().any(|&i| meshes[i].id.is_empty()
        || split_curve_reference(&meshes[i].id)
        || meshes.iter().filter(|m| m.id == meshes[i].id).count() != 1) {
        return Err(usage());
    }
    Ok((a, b))
}

/// Resolve the two CSG operands: explicit `[a] [b]` tokens (matched by
/// id or name, or `a=`/`b=` keys) win; with no tokens the last two
/// meshes are used (there is no selection list on `SceneDoc`). With a
/// single token the other operand is the last mesh distinct from it.
fn resolve_csg_pair(
    meshes: &[TriMesh],
    parsed: &Parsed,
    label: &str,
) -> CliResult<(usize, usize)> {
    let usage = format!("{label} needs 2 meshes: {label} [a] [b] or create two meshes first");
    if meshes.len() < 2 {
        return Err(usage);
    }
    let token_a = parsed
        .kv
        .get("a")
        .or_else(|| parsed.kv.get("first"))
        .or_else(|| parsed.kv.get("mesh1"))
        .or_else(|| parsed.pos.first());
    let token_b = parsed
        .kv
        .get("b")
        .or_else(|| parsed.kv.get("second"))
        .or_else(|| parsed.kv.get("mesh2"))
        .or_else(|| parsed.pos.get(1));
    let index_a = match token_a {
        Some(token) => find_mesh_index(meshes, token, None)
            .ok_or_else(|| format!("{label}: no mesh matches '{token}' (id or name)"))?,
        None => meshes.len() - 2,
    };
    let index_b = match token_b {
        Some(token) => find_mesh_index(meshes, token, Some(index_a))
            .ok_or_else(|| format!("{label}: no mesh matches '{token}' (id or name)"))?,
        // Default second operand: the last mesh other than `a`.
        None if index_a == meshes.len() - 1 => meshes.len() - 2,
        None => meshes.len() - 1,
    };
    if index_a == index_b {
        return Err(format!("{label}: operands must be two different meshes"));
    }
    Ok((index_a, index_b))
}

/// Parse `SlicePlane [ox oy oz nx ny nz [cap]]`, the vector form
/// `SlicePlane ox,oy,oz nx,ny,nz [cap]`, or `origin=`/`normal=` keys.
/// Defaults: origin `(0,0,0)`, normal `(0,0,1)`, `cap = true`.
fn parse_slice_plane(parsed: &Parsed) -> CliResult<(Vec3, Vec3, bool)> {
    let usage = "SlicePlane usage: SlicePlane [ox oy oz nx ny nz [cap]]".to_string();
    let mut origin = parsed
        .vec_arg(None, &["origin", "at", "o"])?
        .unwrap_or(Vec3::zero());
    let mut normal = parsed
        .vec_arg(None, &["normal", "n", "axis"])?
        .unwrap_or(Vec3::unit_z());
    let mut cap = parse_cap(parsed);

    let mut vectors: Vec<Vec3> = Vec::new();
    let mut numbers: Vec<f64> = Vec::new();
    for token in &parsed.pos {
        let word = token.trim().to_ascii_lowercase();
        match word.as_str() {
            "nocap" | "no_cap" | "uncapped" | "open" | "false" | "no" | "off" => {
                cap = false;
                continue;
            }
            "cap" | "capped" | "true" | "yes" | "on" => {
                cap = true;
                continue;
            }
            _ => {}
        }
        if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            vectors.push(parse_vec3(token, "SlicePlane vector")?);
        } else {
            numbers.push(parse_f64(token, "SlicePlane argument")?);
        }
    }
    if let Some(value) = parsed.kv.get("cap") {
        cap = !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        );
    }
    match vectors.len() {
        0 => {}
        1 => {
            if parsed.kv.contains_key("origin")
                || parsed.kv.contains_key("at")
                || parsed.kv.contains_key("o")
            {
                normal = vectors[0];
            } else if parsed.kv.contains_key("normal")
                || parsed.kv.contains_key("n")
                || parsed.kv.contains_key("axis")
            {
                origin = vectors[0];
            } else {
                origin = vectors[0];
            }
        }
        2 => {
            origin = vectors[0];
            normal = vectors[1];
        }
        _ => return Err(usage),
    }
    if vectors.is_empty() {
        match numbers.len() {
            0 => {}
            6 | 7 => {
                origin = Vec3::new(numbers[0], numbers[1], numbers[2]);
                normal = Vec3::new(numbers[3], numbers[4], numbers[5]);
                if numbers.len() == 7 {
                    cap = numbers[6] != 0.0;
                }
            }
            _ => return Err(usage),
        }
    } else if numbers.len() == 1 {
        // `SlicePlane ox,oy,oz nx,ny,nz <cap>`: a lone trailing number.
        cap = numbers[0] != 0.0;
    } else if !numbers.is_empty() {
        return Err(usage);
    }
    if normal == Vec3::zero() {
        return Err("SlicePlane normal must be a non-zero vector".to_string());
    }
    Ok((origin, normal, cap))
}

fn parse_move_delta(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(delta) = parsed.vec_arg(None, &["offset", "delta", "move", "by"])? {
        return Ok(delta);
    }
    if let Some(delta) = parsed.vec_arg(Some(0), &[])? {
        return Ok(delta);
    }
    if parsed.pos.len() >= 3 {
        let parts: CliResult<Vec<f64>> =
            parsed.pos[..3].iter().map(|t| parse_f64(t, "Move delta")).collect();
        let parts = parts?;
        return Ok(Vec3::new(parts[0], parts[1], parts[2]));
    }
    if let Some(token) = parsed.pos.first() {
        let value = parse_f64(token, "Move delta")?;
        return Ok(Vec3::new(value, 0.0, 0.0));
    }
    Err("Move usage: Move dx,dy,dz".to_string())
}

fn parse_rotate(parsed: &Parsed) -> CliResult<(Vec3, f64, Vec3)> {
    let mut axis: Option<Vec3> = None;
    let mut center: Option<Vec3> = None;
    let mut degrees: Option<f64> = None;
    let mut extra_numbers: Vec<f64> = Vec::new();

    if let Some(value) = parsed.kv.get("axis") {
        axis = Some(
            axis_from_word(value)
                .ok_or_else(|| format!("Rotate axis must be x/y/z or x,y,z, got '{value}'"))?,
        );
        // `axis=1,0,0` reaches here only via word parse failure above; handle below.
    }
    if axis.is_none() {
        if let Some(v) = parsed.vec_arg(None, &["axis"])? {
            axis = Some(v);
        }
    }
    if let Some(v) = parsed.vec_arg(
        None,
        &["center", "centre", "c", "at", "origin", "pivot"],
    )? {
        center = Some(v);
    }
    if let Some(value) = parsed
        .kv
        .get("angle")
        .or_else(|| parsed.kv.get("degrees"))
        .or_else(|| parsed.kv.get("deg"))
    {
        degrees = Some(parse_f64(value, "angle")?);
    }

    for token in &parsed.pos {
        if let Some(found) = axis_from_word(token) {
            axis = Some(found);
            continue;
        }
        if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            let vec = parse_vec3(token, "Rotate vector")?;
            if degrees.is_none() && axis.is_none() {
                axis = Some(vec);
            } else if center.is_none() {
                center = Some(vec);
            } else {
                axis = Some(vec);
            }
            continue;
        }
        let number = parse_f64(token, "Rotate angle")?;
        if degrees.is_none() {
            degrees = Some(number);
        } else {
            extra_numbers.push(number);
        }
    }
    if center.is_none() && extra_numbers.len() == 3 {
        center = Some(Vec3::new(
            extra_numbers[0],
            extra_numbers[1],
            extra_numbers[2],
        ));
    } else if !extra_numbers.is_empty() && center.is_none() {
        return Err("Rotate usage: Rotate <deg> [x|y|z] [cx,cy,cz]".to_string());
    }
    let degrees = degrees.ok_or_else(|| {
        "Rotate usage: Rotate <deg> [x|y|z] [cx,cy,cz]".to_string()
    })?;
    Ok((axis.unwrap_or(Vec3::unit_z()), degrees, center.unwrap_or(Vec3::zero())))
}

fn parse_scale(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    if let Some(factor) = parsed.vec_arg(None, &["factor", "factors", "scale"])? {
        let center = parsed.center(usize::MAX)?;
        return Ok((factor, center));
    }
    if let Some(factor) = parsed.vec_arg(Some(0), &[])? {
        let center = parsed.center(1)?;
        return Ok((factor, center));
    }
    let numbers: Vec<f64> = parsed
        .pos
        .iter()
        .filter(|t| !t.contains(','))
        .map(|t| parse_f64(t, "Scale factor"))
        .collect::<Result<_, _>>()?;
    if numbers.len() >= 3 {
        let center = parsed.center(3)?;
        return Ok((
            Vec3::new(numbers[0], numbers[1], numbers[2]),
            center,
        ));
    }
    if numbers.len() == 1 {
        let s = numbers[0];
        return Ok((Vec3::new(s, s, s), parsed.center(1)?));
    }
    if let Some(value) = parsed.kv.get("factor").or_else(|| parsed.kv.get("s")) {
        let s = parse_f64(value, "Scale factor")?;
        return Ok((Vec3::new(s, s, s), parsed.center(usize::MAX)?));
    }
    Err("Scale usage: Scale sx,sy,sz | Scale s".to_string())
}

fn parse_mirror(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    let mut origin = Vec3::zero();
    let mut normal = Vec3::unit_x();
    if let Some(v) = parsed.vec_arg(None, &["origin", "at", "center"])? {
        origin = v;
    }
    if let Some(v) = parsed.vec_arg(None, &["normal"])? {
        normal = v;
    } else if let Some(value) = parsed.kv.get("axis") {
        normal = axis_from_word(value)
            .ok_or_else(|| format!("Mirror axis must be x/y/z, got '{value}'"))?;
    }
    let mut vecs: Vec<Vec3> = Vec::new();
    for token in &parsed.pos {
        if let Some(found) = axis_from_word(token) {
            normal = found;
        } else if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            vecs.push(parse_vec3(token, "Mirror vector")?);
        } else {
            return Err("Mirror usage: Mirror [x|y|z|nx,ny,nz]".to_string());
        }
    }
    match vecs.len() {
        0 => {}
        1 => {
            // A single vector is the plane normal through the origin,
            // unless the normal already came from key=value.
            if !parsed.kv.contains_key("normal") && !parsed.kv.contains_key("axis") {
                normal = vecs[0];
            } else {
                origin = vecs[0];
            }
        }
        _ => {
            origin = vecs[0];
            normal = vecs[1];
        }
    }
    Ok((origin, normal))
}

fn rotate_mesh(mesh: &mut TriMesh, axis: Vec3, degrees: f64, center: Vec3) {
    if axis == Vec3::unit_z() {
        mesh.rotate_z_deg(degrees, center);
        return;
    }
    let radians = degrees.to_radians();
    for p in mesh.positions.iter_mut() {
        let point = Vec3::from_f32(*p);
        *p = ((point - center).rotate_axis(axis, radians) + center).to_f32();
    }
    for p in mesh.edges.iter_mut() {
        let point = Vec3::from_f32(*p);
        *p = ((point - center).rotate_axis(axis, radians) + center).to_f32();
    }
    if mesh.normals.len() == mesh.positions.len() {
        for n in mesh.normals.iter_mut() {
            let vector = Vec3::from_f32(*n);
            if vector != Vec3::zero() {
                *n = vector.rotate_axis(axis, radians).to_f32();
            }
        }
    }
}

fn rotate_curve(curve: &Curve, axis: Vec3, degrees: f64, center: Vec3) -> Curve {
    if axis == Vec3::unit_z() {
        return curve.rotate_z_deg(degrees, center);
    }
    let radians = degrees.to_radians();
    Curve {
        points: curve
            .points
            .iter()
            .map(|p| (*p - center).rotate_axis(axis, radians) + center)
            .collect(),
        closed: curve.closed,
        kind: curve.kind,
    }
}

fn mirror_curve(curve: &Curve, origin: Vec3, normal: Vec3) -> Curve {
    let n = normal.normalize();
    let n = if n == Vec3::zero() { Vec3::unit_z() } else { n };
    Curve {
        points: curve
            .points
            .iter()
            .map(|p| *p - n.scale(2.0 * (*p - origin).dot(n)))
            .collect(),
        closed: curve.closed,
        kind: curve.kind,
    }
}

fn mirror_point(point: Vec3, origin: Vec3, normal: Vec3) -> Vec3 {
    let n = normal.normalize();
    let n = if n == Vec3::zero() { Vec3::unit_z() } else { n };
    point - n.scale(2.0 * (point - origin).dot(n))
}

fn mirror_nurbs_curve(curve: &NurbsCurve, origin: Vec3, normal: Vec3) -> NurbsCurve {
    NurbsCurve {
        degree: curve.degree,
        knots: curve.knots.clone(),
        control_points: curve
            .control_points
            .iter()
            .map(|cp| ControlPoint::new(mirror_point(cp.pos, origin, normal), cp.weight))
            .collect(),
        closed: curve.closed,
    }
}

fn mirror_brep_solid(solid: &BrepSolid, origin: Vec3, normal: Vec3) -> BrepSolid {
    let faces = solid
        .faces
        .iter()
        .map(|face| {
            let mut surface = face.surface.clone();
            for cp in surface.control_points.iter_mut() {
                cp.pos = mirror_point(cp.pos, origin, normal);
            }
            BrepFace::new(surface.flip_normal())
        })
        .collect();
    BrepSolid {
        name: solid.name.clone(),
        faces,
        closed: solid.closed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::mesh_volume_and_area;

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        mesh_volume_and_area(mesh).0.abs()
    }

    fn approx_tol(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() < tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn box_doc() -> SceneDoc {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc
    }

    #[test]
    fn cli_fillet_and_chamfer_edge_keep_volume() {
        let mut doc = box_doc();
        let message = doc.apply_command("FilletEdge 0.5 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Filleted"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        // Rounding convex edges trims a little material; the result
        // stays a beveled box with (almost) the same volume.
        assert!(doc.volume() > 0.85 * 64.0 && doc.volume() <= 64.0 + 1e-2,
            "fillet volume {}", doc.volume());

        let mut doc = box_doc();
        doc.apply_command("ChamferEdge 0.5").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.volume() > 0.85 * 64.0 && doc.volume() <= 64.0 + 1e-2,
            "chamfer volume {}", doc.volume());

        // A non-convex pass on an already-beveled mesh still succeeds.
        doc.apply_command("Fillet 0.25").unwrap();
        doc.apply_command("Chamfer").unwrap();

        // Invalid parameters and a missing mesh are errors.
        assert!(box_doc().apply_command("FilletEdge -1").is_err());
        assert!(box_doc().apply_command("ChamferEdge 0").is_err());
        assert!(SceneDoc::default().apply_command("FilletEdge 1").is_err());
        assert!(SceneDoc::default().apply_command("ChamferEdge 1").is_err());
    }

    #[test]
    fn cli_shell_hollows_a_box() {
        let mut doc = box_doc();
        doc.apply_command("Shell 0.5").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        // The enclosed volume is the wall material: the 4x4x4 outer box
        // minus the 3x3x3 inner cavity = 37, with the rim walls closing it.
        assert!(doc.meshes[0].triangle_count() > 12);
        approx_tol(doc.volume(), 64.0 - 27.0, 0.5);

        // A flat 10x10 sheet becomes a 0.5-thick slab.
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        doc.apply_command("Shell 0.5").unwrap();
        approx_tol(doc.volume(), 50.0, 0.5);

        assert!(box_doc().apply_command("Shell 0").is_err());
        assert!(SceneDoc::default().apply_command("Shell 1").is_err());
    }

    #[test]
    fn cli_wirecut_splits_with_last_curve() {
        let mut doc = box_doc();
        // A 2x2 wire in the z=0 plane through an 4x4x4 box: the prism
        // cuts a 2x2 column (height 4 -> 16) out of the box (48 left).
        doc.apply_command("Rectangle 2 2").unwrap();
        doc.apply_command("WireCut").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        assert_eq!(doc.meshes[0].name, "Box_outside");
        assert_eq!(doc.meshes[1].name, "Box_inside");
        approx_tol(mesh_volume(&doc.meshes[0]), 48.0, 0.5);
        approx_tol(mesh_volume(&doc.meshes[1]), 16.0, 0.5);
        approx_tol(doc.volume(), 64.0, 0.5);

        // Needs both a curve and a mesh.
        assert!(box_doc().apply_command("WireCut").is_err());
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 2 2").unwrap();
        assert!(doc.apply_command("WireCut").is_err());
    }

    fn split_boxes(tool: &str) -> SceneDoc {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command(tool).unwrap();
        doc.meshes[0].name = "Target".into();
        doc.meshes[1].name = "Cutter".into();
        doc
    }

    #[test]
    fn cli_booleansplit_preserves_parallel_exact_authority_without_guessing_ownership() {
        let mut doc = split_boxes("Box 4 4 4 2,0,0");
        doc.apply_command("Box 2 2 2 20,0,0").unwrap();
        let before = doc.clone();
        let error = doc.apply_command("BooleanSplit a=Target b=Cutter").unwrap_err();
        assert!(error.contains("exact or SubD authority"), "{error}");
        assert_eq!(doc, before);
        assert_eq!(doc.nurbs_solids.len(), 3);
    }

    #[test]
    fn cli_booleansplit_never_infers_or_shifts_operands() {
        let mut doc = split_boxes("Box 4 4 4 2,0,0");
        for command in ["BooleanSplit","BooleanSplit 0","BooleanSplit a=Target",
            "BooleanSplit 0 0","BooleanSplit a=Target b=Target",
            "BooleanSplit a=Target a=Cutter b=Target","BooleanSplit 0 1 2"] {
            let before = doc.clone();
            assert!(doc.apply_command(command).is_err(), "{command}");
            assert_eq!(doc, before, "{command}");
        }
        doc.meshes[0].name = "Same".into();
        doc.meshes[1].name = "Same".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit Same Same").is_err());
        assert_eq!(doc, before);
        doc.nurbs_solids.clear();
        doc.meshes[0].name = "Cutter".into();
        doc.meshes[1].name = "0".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit 0 1").is_err());
        assert_eq!(doc, before);
    }

    #[test]
    fn cli_booleansplit_does_not_discard_per_vertex_or_legend_data_on_either_operand() {
        for operand in [0, 1] {
            for colors in [false, true] {
                let mut doc = split_boxes("Box 4 4 4 2,0,0");
                doc.nurbs_solids.clear();
                let mesh = &mut doc.meshes[operand];
                if colors {
                    mesh.vertex_colors = vec![[10, 20, 30]; mesh.positions.len()];
                } else {
                    mesh.heatmap_meta = Some(openrhino_geom::HeatmapMetadata {
                        title: "fixture".into(), unit: "units".into(), min_value: 0., max_value: 1.,
                        palette: "viridis".into(),
                    });
                }
                let before = doc.clone();
                let err = doc.apply_command("BooleanSplit 0 1").unwrap_err();
                assert!(err.contains("per-vertex colors or heatmap data"), "{err}");
                assert_eq!(doc, before);
            }
        }
    }

    #[test]
    fn cli_booleansplit_respects_curve_and_block_reference_namespace() {
        let mut doc = split_boxes("Box 4 4 4 2,0,0");
        doc.nurbs_solids.clear();
        doc.apply_command("Line 0,0,0 1,0,0").unwrap();
        doc.selection = vec!["curve:0".into()];
        doc.meshes[0].id = "curve:0".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit 0 1").is_err());
        assert_eq!(doc, before);

        doc.meshes[0].id = "subject".into();
        doc.meshes[0].name = "curve:0".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit curve:0 1").is_err());
        assert_eq!(doc, before);

        doc.block_instances.push(BlockInstance {
            name: "Definition".into(), members: vec!["future-id".into(), "subject".into()],
        });
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit 0 1").is_err());
        assert_eq!(doc, before);
        assert!(doc.split_output_id_reserved("curve:0"));
        assert!(doc.split_output_id_reserved("curve:99"));
        assert!(doc.split_output_id_reserved("future-id"));
        assert!(!doc.split_output_id_reserved("free-id"));
    }

    #[test]
    fn cli_booleansplit_refuses_no_two_closed_results_or_lost_exact_pairing() {
        for tool in ["Box 4 4 4 8,0,0","Box 4 4 4 4,0,0","Box 6 6 6",
            "Box 2 2 2","Box 2 4 4","Box 4 4 4 2,2,2"] {
            let mut doc = split_boxes(tool);
            doc.nurbs_solids.clear(); // Test refusal in the ordinary mesh lane independently of B-Rep.
            let before = doc.clone();
            assert!(doc.apply_command("BooleanSplit 0 1").is_err(), "{tool}");
            assert_eq!(doc, before, "{tool}");
        }
        for invalid in ["open input","lost exact authority","locked","grouped"] {
            let mut doc = split_boxes("Box 4 4 4 2,0,0");
            match invalid {
                "open input" => doc.meshes[0].indices.drain(0..3).for_each(drop),
                "lost exact authority" => {doc.nurbs_solids.pop();},
                "locked" => doc.locked.push(doc.meshes[0].id.clone()),
                "grouped" => {doc.groups.insert("Group".into(), vec![doc.meshes[0].id.clone()]);},
                _ => unreachable!(),
            }
            if invalid != "lost exact authority" { doc.nurbs_solids.clear(); }
            let before = doc.clone();
            assert!(doc.apply_command("BooleanSplit 0 1").is_err(), "{invalid}");
            assert_eq!(doc, before, "{invalid}");
        }
    }

    #[test]
    fn cli_booleansplit_certifies_independent_mesh_inputs_without_new_brep_authority() {
        let mut doc = split_boxes("Box 2 4 4 1.5,0,0");
        doc.apply_command("Box 2 2 2 20,0,0").unwrap();
        let unrelated = doc.meshes[2].clone();
        doc.nurbs_solids.clear();
        let a = &mut doc.meshes[0];
        a.color = [12, 34, 56];
        a.opacity = 0.72;
        a.roughness = 0.31;
        a.metalness = 0.23;
        let result = doc.apply_command("BooleanSplit a=Target b=Cutter").unwrap();
        assert!(result["message"].as_str().unwrap().contains("two verified closed pieces"));
        assert!(doc.nurbs_solids.is_empty());
        assert_eq!(doc.meshes.len(), 3);
        assert_eq!(doc.meshes[0], unrelated);
        assert!(doc.meshes.iter().all(|m| mesh_watertight_diagnostics(m).is_watertight));
        for mesh in &doc.meshes[1..] {
            assert_eq!(mesh.color, [12, 34, 56]);
            assert_eq!((mesh.opacity, mesh.roughness, mesh.metalness), (0.72, 0.31, 0.23));
        }
        approx_tol(mesh_volume(&doc.meshes[1]), 40.0, 1e-10);
        approx_tol(mesh_volume(&doc.meshes[2]), 24.0, 1e-10);
    }

    #[test]
    fn cli_cap_closes_an_open_hole() {
        // A box with its top face removed is open; cap restores it.
        let mut doc = box_doc();
        let open = delete_coplanar_top(&doc.meshes[0]);
        let before = open.triangle_count();
        doc.meshes[0] = open;
        doc.apply_command("Cap").unwrap();
        let after = doc.meshes[0].triangle_count();
        assert!(after > before, "cap should add triangles: {before} -> {after}");
        approx_tol(doc.volume(), 64.0, 1e-2);

        // CapHoles alias; a closed mesh stays closed.
        doc.apply_command("CapHoles").unwrap();
        approx_tol(doc.volume(), 64.0, 1e-2);

        assert!(SceneDoc::default().apply_command("Cap").is_err());
    }

    /// Removes every triangle of the box's top face (normal +z at z=2).
    fn delete_coplanar_top(mesh: &TriMesh) -> TriMesh {
        let mut result = TriMesh::new(&mesh.name);
        for i in 0..mesh.triangle_count() {
            let base = i * 3;
            let idx = [
                mesh.indices[base] as usize,
                mesh.indices[base + 1] as usize,
                mesh.indices[base + 2] as usize,
            ];
            let pts = idx.map(|k| Vec3::from_f32(mesh.positions[k]));
            let top = pts.iter().all(|p| (p.z - 2.0).abs() < 1e-6);
            if !top {
                result.add_triangle(pts[0], pts[1], pts[2]);
            }
        }
        result.compute_flat_normals();
        result
    }

    #[test]
    fn cli_merge_coplanar_faces_reduces_triangles() {
        // A 2x2 grid of quads in one plane: 8 coplanar triangles that
        // merge into a single face (2 triangles).
        let mut grid = TriMesh::new("Grid");
        for i in 0..2 {
            for j in 0..2 {
                let (x0, y0) = (i as f64, j as f64);
                let (x1, y1) = (x0 + 1.0, y0 + 1.0);
                grid.add_quad(
                    Vec3::new(x0, y0, 0.0),
                    Vec3::new(x1, y0, 0.0),
                    Vec3::new(x1, y1, 0.0),
                    Vec3::new(x0, y1, 0.0),
                );
            }
        }
        grid.compute_flat_normals();
        assert_eq!(grid.triangle_count(), 8);
        let mut doc = SceneDoc::default();
        doc.meshes.push(grid);
        doc.apply_command("MergeCoplanar").unwrap();
        // The coplanar group collapses to the outer boundary loop; the
        // exact count depends on the ear-clipping fallback, but it is
        // strictly fewer triangles and the area is preserved.
        let merged = doc.meshes[0].triangle_count();
        assert!(merged < 8, "merge should reduce triangles: 8 -> {merged}");
        approx_tol(doc.surface_area(), 4.0, 1e-6);

        // On a box every face is already 2 triangles: the command
        // succeeds and keeps the geometry intact.
        let mut doc = box_doc();
        doc.apply_command("MergeFaces").unwrap();
        approx_tol(doc.volume(), 64.0, 1e-2);

        // A missing mesh is an error.
        assert!(SceneDoc::default().apply_command("MergeCoplanar").is_err());
    }

    #[test]
    fn cli_selection_commands() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Box 1 1 1 5,0,0").unwrap();
        doc.apply_command("Circle 1").unwrap();

        doc.apply_command("SelAll").unwrap();
        assert_eq!(doc.selection.len(), 3);

        doc.apply_command("SelCrv").unwrap();
        assert_eq!(doc.selection, vec!["curve:0".to_string()]);

        doc.meshes[0].name = "Panel A".to_string();
        doc.meshes[1].name = "Panel B".to_string();
        doc.apply_command("SelName Panel*").unwrap();
        assert_eq!(doc.selection.len(), 2);
        doc.apply_command("SelName box").unwrap();
        assert!(doc.selection.is_empty());

        doc.meshes[0].layer = "Wood".to_string();
        doc.apply_command("SelLayer Wood").unwrap();
        assert_eq!(doc.selection, vec![doc.meshes[0].id.clone()]);

        assert!(doc.apply_command("SelLayer").is_err());
        assert!(doc.apply_command("SelName").is_err());
    }

    #[test]
    fn cli_group_and_ungroup() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Box 2 2 2 4,0,0").unwrap();
        doc.apply_command("SelAll").unwrap();
        doc.apply_command("Group").unwrap();
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.groups["Group 1"].len(), 2);

        doc.apply_command("Group Wooden").unwrap();
        assert_eq!(doc.groups["Wooden"].len(), 2);

        doc.apply_command("Ungroup Wooden").unwrap();
        assert!(!doc.groups.contains_key("Wooden"));

        // The selection still holds the group members.
        doc.apply_command("Ungroup").unwrap();
        assert!(doc.groups.is_empty());
        assert!(doc.apply_command("Ungroup").is_err());
        assert!(doc.apply_command("Ungroup Nope").is_err());
    }

    #[test]
    fn cli_block_insert_and_explode() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Block Widget").unwrap();
        assert!(doc.meshes.is_empty());
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks["Widget"].meshes.len(), 1);

        doc.apply_command("Insert Widget 10,0,0").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.block_instances.len(), 1);
        approx_tol(doc.bounding_box().unwrap().min.x, 9.0, 1e-6);

        doc.apply_command("Insert Widget").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        assert_eq!(doc.block_instances.len(), 2);
        // Distinct instance ids even though both copy the same definition.
        assert_ne!(doc.meshes[0].id, doc.meshes[1].id);

        doc.apply_command("ExplodeBlock Widget").unwrap();
        assert_eq!(doc.block_instances.len(), 1);
        assert_eq!(doc.meshes.len(), 2);
        doc.apply_command("ExplodeBlock").unwrap();
        assert!(doc.block_instances.is_empty());

        assert!(doc.apply_command("ExplodeBlock").is_err());
        assert!(doc.apply_command("Insert Nope").is_err());
        assert!(SceneDoc::default().apply_command("Block Empty").is_err());

        // Curves are blocked/inserted too, with references renumbered.
        let mut doc = SceneDoc::default();
        doc.apply_command("Circle 2").unwrap();
        doc.apply_command("Block Ring").unwrap();
        assert!(doc.curves.is_empty());
        assert_eq!(doc.blocks["Ring"].curves.len(), 1);
        doc.apply_command("Insert Ring 5,0,0").unwrap();
        assert_eq!(doc.curves.len(), 1);
        approx_tol(doc.curves[0].points[0].x, 7.0, 1e-9);
        assert_eq!(doc.block_instances[0].members, vec!["curve:0".to_string()]);
        doc.apply_command("ExplodeBlock Ring").unwrap();
        assert!(doc.block_instances.is_empty());
    }

    #[test]
    fn cli_cplane_sets_and_reports() {
        let mut doc = SceneDoc::default();
        assert_eq!(doc.cplane.normal, Vec3::unit_z());

        let message = doc.apply_command("CPlane front").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("CPlane set"), "{message}");
        assert_eq!(doc.cplane.normal, Vec3::unit_y());

        doc.apply_command("CPlane 1,2,3 0,1,0").unwrap();
        assert_eq!(doc.cplane.origin, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(doc.cplane.normal, Vec3::unit_y());

        doc.apply_command("CPlane origin=0,0,0 normal=0,0,2").unwrap();
        assert_eq!(doc.cplane.origin, Vec3::zero());
        assert_eq!(doc.cplane.normal, Vec3::unit_z());

        let report = doc.apply_command("CPlane").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(report.contains("origin"), "{report}");

        assert!(doc.apply_command("CPlane 0,0,0 0,0,0").is_err());
        assert!(doc.apply_command("CPlane sideways").is_err());
    }

    #[test]
    fn cli_hide_show_isolate_lock_unlock() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 1 1 1").unwrap();
        doc.apply_command("Box 1 1 1 3,0,0").unwrap();
        doc.apply_command("Box 1 1 1 6,0,0").unwrap();
        doc.meshes[0].name = "A".to_string();
        doc.meshes[1].name = "B".to_string();
        doc.meshes[2].name = "C".to_string();

        doc.apply_command("SelName A").unwrap();
        doc.apply_command("Hide").unwrap();
        assert_eq!(doc.hidden.len(), 1);
        doc.apply_command("Show").unwrap();
        assert!(doc.hidden.is_empty());

        doc.apply_command("SelName B").unwrap();
        doc.apply_command("Isolate").unwrap();
        assert_eq!(doc.hidden.len(), 2);
        doc.apply_command("Show all").unwrap();
        assert!(doc.hidden.is_empty());

        doc.apply_command("SelName C").unwrap();
        doc.apply_command("Lock").unwrap();
        assert_eq!(doc.locked.len(), 1);
        doc.apply_command("Unlock").unwrap();
        assert!(doc.locked.is_empty());

        assert!(SceneDoc::default().apply_command("Hide").is_err());
        assert!(SceneDoc::default().apply_command("Lock").is_err());
        assert!(SceneDoc::default().apply_command("Isolate").is_err());
    }

    #[test]
    fn cli_layer_assignment_and_state() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Box 2 2 2 4,0,0").unwrap();
        doc.apply_command("SelAll").unwrap();

        doc.apply_command("Layer Wooden").unwrap();
        assert!(doc.meshes.iter().all(|mesh| mesh.layer == "Wooden"));
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.layers[0].name, "Wooden");

        doc.apply_command("Layer Wooden hide").unwrap();
        assert!(!doc.layers[0].visible);
        assert_eq!(doc.hidden.len(), 2);
        doc.apply_command("Layer Wooden show").unwrap();
        assert!(doc.layers[0].visible);
        assert!(doc.hidden.is_empty());

        doc.apply_command("Layer Wooden color=255,0,0").unwrap();
        assert_eq!(doc.layers[0].color, Some([255, 0, 0]));
        assert!(doc.meshes.iter().all(|mesh| mesh.color == [255, 0, 0]));

        doc.apply_command("Layer Wooden lock").unwrap();
        assert!(doc.layers[0].locked);
        assert_eq!(doc.locked.len(), 2);
        doc.apply_command("Unlock").unwrap();
        assert!(doc.locked.is_empty());

        let report = doc.apply_command("Layer").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(report.contains("Wooden"), "{report}");

        doc.apply_command("Layer Wooden delete").unwrap();
        assert!(doc.layers.is_empty());
        assert!(doc.meshes.iter().all(|mesh| mesh.layer == "Default"));

        // A layer can be created without any object.
        doc.apply_command("Layer Empty show").unwrap();
        assert_eq!(doc.layers.len(), 1);
        assert!(doc.apply_command("Layer Empty sideways").is_err());
    }

    #[test]
    fn cli_contour_and_section_create_curves() {
        // `Contour 1` on a 4x4x4 box (z in -2..2) sections at the
        // interior levels z = -1, 0, 1.
        let mut doc = box_doc();
        let message = doc.apply_command("Contour 1").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("contour"), "{message}");
        assert_eq!(doc.curves.len(), 3, "contour curves: {message}");
        for curve in &doc.curves {
            assert!(curve.points.len() >= 4);
            let z = curve.points[0].z;
            assert!(
                curve.points.iter().all(|p| (p.z - z).abs() < 1e-9),
                "contour loop is not planar at one z"
            );
            assert!(z == -1.0 || z == 0.0 || z == 1.0, "unexpected level {z}");
        }

        // `Section 0,0,0` slices the box with the single z=0 plane.
        let mut doc = box_doc();
        let message = doc.apply_command("Section 0,0,0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("section"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert!(doc.curves[0].points.len() >= 4);
        assert!(
            doc.curves[0]
                .points
                .iter()
                .all(|p| p.z.abs() < 1e-9),
            "section loop must lie in the z=0 plane"
        );

        // Usage errors are errors, not empty results.
        assert!(box_doc().apply_command("Contour 0").is_err());
        assert!(box_doc().apply_command("Contour -1").is_err());
        assert!(box_doc().apply_command("Section").is_err());
    }

    #[test]
    fn cli_silhouette_creates_edge_curves() {
        let mut doc = box_doc();
        let message = doc.apply_command("Silhouette 0,0,1").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("silhouette"), "{message}");
        assert!(!doc.curves.is_empty(), "silhouette produced no curves");
        assert!(
            doc.curves.iter().all(|curve| curve.points.len() == 2),
            "silhouette edges are stored as two-point curves"
        );

        // The default view direction also works.
        let mut doc = box_doc();
        doc.apply_command("Silhouette").unwrap();
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_make2d_scene_command_exports_svg_and_dxf() {
        let svg_path = std::env::temp_dir().join(format!(
            "openrhino_cli_scene_make2d_{}.svg",
            std::process::id()
        ));
        let dxf_path = std::env::temp_dir().join(format!(
            "openrhino_cli_scene_make2d_{}.dxf",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&svg_path);
        let _ = std::fs::remove_file(&dxf_path);

        let mut doc = box_doc();
        let message =
            doc.apply_command(&format!("Make2D top {}", svg_path.display()))
                .unwrap()["message"]
                .as_str()
                .unwrap()
                .to_string();
        assert!(message.contains("Make2D top:"), "{message}");
        assert!(message.contains("exported to"), "{message}");
        let svg = std::fs::read_to_string(&svg_path).unwrap();
        assert!(svg.contains("<svg"), "missing svg root");
        assert!(svg.contains("Make2D-Visible"), "missing visible group");

        // The `hidden` token keeps occluded segments and DXF exports.
        let mut doc = box_doc();
        let message = doc
            .apply_command(&format!(
                "Make2D front {} hidden",
                dxf_path.display()
            ))
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Make2D front:"), "{message}");
        assert!(
            !message.contains(", 0 hidden"),
            "expected hidden segments in: {message}"
        );
        let dxf = std::fs::read_to_string(&dxf_path).unwrap();
        assert!(dxf.contains("ENTITIES"), "missing DXF entities section");
        assert!(dxf.contains("Make2D_Visible"), "missing visible layer");

        // No output path: 4view is the default and only reports counts.
        let mut doc = box_doc();
        let message = doc.apply_command("Make2D 4view").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Make2D 4view:"), "{message}");

        // Unsupported output extensions are errors.
        assert!(box_doc().apply_command("Make2D top out.png").is_err());

        let _ = std::fs::remove_file(&svg_path);
        let _ = std::fs::remove_file(&dxf_path);
    }

    #[test]
    fn cli_shrinkwrap_wraps_all_meshes_into_one() {
        let mut doc = box_doc();
        let message = doc.apply_command("ShrinkWrap 1 0.25 2").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ShrinkWrap"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        let volume = mesh_volume(&doc.meshes[0]);
        assert!(volume > 64.0 && volume < 95.0, "shrinkwrap volume {volume}");
        assert!(SceneDoc::default().apply_command("ShrinkWrap").is_err());
        assert!(box_doc().apply_command("ShrinkWrap 0").is_err());
    }

    #[test]
    fn cli_quadremesh_creates_subd_from_last_mesh() {
        let mut doc = box_doc();
        let message = doc.apply_command("QuadRemesh 6 0").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("QuadRemesh"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() >= 4);
        doc.subd_meshes[0].validate().unwrap();
        assert!(SceneDoc::default().apply_command("QuadRemesh").is_err());
    }

    #[test]
    fn cli_multipipe_builds_subd_tube_from_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 3,0,0").unwrap();
        doc.apply_command("Line 3,0,0 3,3,0").unwrap();
        let message = doc.apply_command("MultiPipe 0.5 6").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("MultiPipe"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert!(doc.subd_meshes[0].is_closed());
        doc.subd_meshes[0].validate().unwrap();
        assert!(SceneDoc::default().apply_command("MultiPipe").is_err());
    }

    #[test]
    fn cli_knife_cuts_last_subd_mesh() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 4 4 4").unwrap();
        let faces_before = doc.subd_meshes[0].face_count();
        let message = doc.apply_command("Knife 0,0,0 0,0,1").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Knife"), "{message}");
        assert!(doc.subd_meshes[0].face_count() > 0);
        assert_ne!(doc.subd_meshes[0].face_count(), faces_before);
        doc.subd_meshes[0].validate().unwrap();
        assert!(box_doc().apply_command("Knife").is_err());
    }

    #[test]
    fn cli_soft_transform_moves_subd_vertices_within_radius() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDPlane 4 4 3 3").unwrap();
        let message = doc.apply_command("SoftTransform 0,0,0 0,0,1 3").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("SoftTransform"), "{message}");
        let max_z = doc.subd_meshes[0].vertices.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        assert!(max_z > 0.01 && max_z <= 1.0, "soft transform max_z {max_z}");
        assert!(box_doc().apply_command("SoftTransform 0,0,0 0,0,1 2").is_err());
    }

    #[test]
    fn cli_elmo_rebuilds_last_nurbs_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        let message = doc.apply_command("Elmo 6 3 0").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Elmo"), "{message}");
        let rebuilt = &doc.nurbs_curves.last().unwrap();
        assert_eq!(rebuilt.control_points.len(), 6);
        assert_eq!(rebuilt.degree, 3);
        approx_tol(rebuilt.evaluate(0.0).distance(Vec3::zero()), 0.0, 1e-6);
        approx_tol(rebuilt.evaluate(1.0).x, 10.0, 1e-6);
        assert!(doc.apply_command("Elmo 1 3 0").is_err());
        assert!(SceneDoc::default().apply_command("Elmo").is_err());
    }

    #[test]
    fn cli_inflatecrv_offsets_last_nurbs_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Circle 2").unwrap();
        let message = doc.apply_command("InflateCrv 0.5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("InflateCrv"), "{message}");
        let inflated = doc.nurbs_curves.last().unwrap();
        approx_tol(inflated.evaluate(0.0).length(), 2.5, 0.02);
        approx_tol(inflated.evaluate(0.5).length(), 2.5, 0.02);
        assert!(SceneDoc::default().apply_command("InflateCrv").is_err());
    }

    #[test]
    fn cli_stretchcrv_stretches_last_nurbs_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        let message = doc.apply_command("StretchCrv 15 end").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("StretchCrv"), "{message}");
        let stretched = doc.nurbs_curves.last().unwrap();
        approx_tol(stretched.approximate_length(65), 15.0, 1e-6);
        approx_tol(stretched.evaluate(1.0).x, 15.0, 1e-6);

        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        doc.apply_command("StretchCrv 4 start").unwrap();
        let shrunk = doc.nurbs_curves.last().unwrap();
        approx_tol(shrunk.approximate_length(65), 4.0, 1e-6);
        approx_tol(shrunk.evaluate(1.0).x, 10.0, 1e-6);

        // Closed curves cannot be stretched.
        let mut doc = SceneDoc::default();
        doc.apply_command("Circle 2").unwrap();
        assert!(doc.apply_command("StretchCrv 20").is_err());
    }

    #[test]
    fn cli_project_pull_and_isocurve_add_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        doc.apply_command("Line -2,0,2 2,0,2").unwrap();

        let before = doc.curves.len();
        let message = doc.apply_command("Project 0,0,-1 24").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Project created"), "{message}");
        assert!(doc.curves.len() > before);
        let projected = doc.curves.last().unwrap();
        assert!(
            projected.points.iter().all(|p| p.z.abs() < 1e-6),
            "projected curve must land on the z=0 plane"
        );

        let message = doc.apply_command("Pull 24").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Pull created"), "{message}");
        let pulled = doc.curves.last().unwrap();
        assert!(pulled.points.iter().all(|p| p.z.abs() < 1e-6));

        let message = doc.apply_command("ExtractIsoCurve u 0.5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ExtractIsoCurve u=0.5"), "{message}");
        assert!(doc.curves.last().unwrap().points.len() >= 2);
        doc.apply_command("ExtractIsoCurve v 0.25").unwrap();

        // Project/Pull need a curve first.
        assert!(SceneDoc::default().apply_command("Project").is_err());
        assert!(SceneDoc::default().apply_command("Pull").is_err());
    }

    #[test]
    fn cli_global_edge_continuity_reports_box_edges() {
        let mut doc = box_doc();
        let message = doc.apply_command("GlobalEdgeContinuity 0.01 95 9").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("GlobalEdgeContinuity"), "{message}");
        assert!(message.contains("shared edge"), "{message}");
        assert!(message.contains("G0 pass"), "{message}");
        assert!(SceneDoc::default().apply_command("GlobalEdgeContinuity").is_err());
        assert!(box_doc().apply_command("GlobalEdgeContinuity -1").is_err());
    }

    #[test]
    fn cli_clash_detects_overlap_and_misses_far_meshes() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command("Box 4 4 4 1,0,0").unwrap();
        let message = doc.apply_command("Clash").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Clash detected"), "{message}");

        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command("Box 4 4 4 20,0,0").unwrap();
        let message = doc.apply_command("Clash").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("No clash"), "{message}");

        assert!(box_doc().apply_command("Clash").is_err());
    }

    #[test]
    fn cli_hydrostatics_reports_submerged_volume() {
        let mut doc = box_doc();
        let message = doc.apply_command("Hydrostatics 0").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Hydrostatics"), "{message}");
        assert!(message.contains("volume 32."), "{message}");

        let message = doc.apply_command("Hydrostatics 5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("volume 64."), "{message}");
        let message = doc.apply_command("Hydrostatics -5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("volume 0."), "{message}");
        assert!(SceneDoc::default().apply_command("Hydrostatics").is_err());
    }

    #[test]
    fn cli_maelstrom_twists_last_mesh() {
        let mut doc = box_doc();
        let before: Vec<Vec3> = doc.meshes[0].positions.iter().map(|p| Vec3::from_f32(*p)).collect();
        let message = doc.apply_command("Maelstrom 90 10").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Maelstrom"), "{message}");
        assert_eq!(doc.meshes[0].triangle_count(), 12);
        let moved = doc.meshes[0].positions.iter().map(|p| Vec3::from_f32(*p)).zip(before.iter())
            .any(|(a, b)| a.distance(*b) > 0.1);
        assert!(moved, "maelstrom should move vertices");
        assert!(box_doc().apply_command("Maelstrom 90 -1").is_err());
        assert!(SceneDoc::default().apply_command("Maelstrom").is_err());
    }

    #[test]
    fn cli_mesh_boolean_commands_union_difference_intersection() {
        for (command, expected) in [
            ("MeshBooleanUnion", 96.0),
            ("MeshBooleanDifference", 32.0),
            ("MeshBooleanIntersection", 32.0),
        ] {
            let mut doc = SceneDoc::default();
            doc.apply_command("Box 4 4 4").unwrap();
            doc.apply_command("Box 4 4 4 2,0,0").unwrap();
            let message = doc.apply_command(command).unwrap()["message"]
                .as_str().unwrap().to_string();
            assert!(message.contains("Boolean"), "{command}: {message}");
            assert_eq!(doc.meshes.len(), 1, "{command}");
            approx_tol(mesh_volume(&doc.meshes[0]), expected, 0.5);
        }
    }

    #[test]
    fn cli_clipping_drawing_cuts_and_exports_svg() {
        let svg_path = std::env::temp_dir().join(format!(
            "openrhino_cli_scene_clipping_{}.svg",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&svg_path);

        let mut doc = box_doc();
        let curves_before = doc.curves.len();
        let message = doc
            .apply_command(&format!("ClippingDrawing 0,0,0 0,0,1 5 {}", svg_path.display()))
            .unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ClippingDrawing"), "{message}");
        assert!(message.contains("cut curve"), "{message}");
        assert!(doc.curves.len() > curves_before, "cut curves should be added: {message}");
        let svg = std::fs::read_to_string(&svg_path).unwrap();
        assert!(svg.contains("<svg"), "missing svg root");

        // Defaults (xy plane through origin) also cut the box.
        let mut doc = box_doc();
        let message = doc.apply_command("ClippingDrawing").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ClippingDrawing"), "{message}");
        assert!(!doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("ClippingDrawing").is_err());
        assert!(box_doc().apply_command("ClippingDrawing 0,0,0 0,0,1 5 out.png").is_err());

        let _ = std::fs::remove_file(&svg_path);
    }

    #[test]
    fn cli_catenary_creates_sagging_curve() {
        let mut doc = SceneDoc::default();
        let message = doc
            .apply_command("Catenary -5,0,0 5,0,0 16 24")
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Catenary"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert_eq!(doc.nurbs_curves.len(), 1);
        let pts = &doc.curves[0].points;
        assert!(pts.len() >= 24);
        assert!((pts[0].z).abs() < 1e-6 && (pts[pts.len() - 1].z).abs() < 1e-6);
        let min_z = pts.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        assert!(min_z < -0.5, "catenary should sag below its chord, min_z={min_z}");
        assert!(SceneDoc::default().apply_command("Catenary -5,0,0 5,0,0 0").is_err());
    }

    #[test]
    fn cli_parabola_creates_curve() {
        let mut doc = SceneDoc::default();
        let message = doc
            .apply_command("Parabola 0,0,0 0,0,2 6 24")
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Parabola"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert_eq!(doc.nurbs_curves.len(), 1);
        assert!(doc.curves[0].points.len() >= 24);
        assert!(SceneDoc::default().apply_command("Parabola 0,0,0 0,0,0").is_err());
    }

    #[test]
    fn cli_hyperbola_creates_curve() {
        let mut doc = SceneDoc::default();
        let message = doc
            .apply_command("Hyperbola 0,0,0 4 2 1.2 24")
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Hyperbola"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert_eq!(doc.nurbs_curves.len(), 1);
        let min_x = doc.curves[0].points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        assert!((min_x - 4.0).abs() < 0.05, "hyperbola vertex x should be ~a=4, got {min_x}");
        assert!(SceneDoc::default().apply_command("Hyperbola 0,0,0 0 2 1.2").is_err());
    }

    #[test]
    fn cli_drape_creates_surface_mesh_over_last_mesh() {
        let mut doc = box_doc();
        let (meshes_before, solids_before) = (doc.meshes.len(), doc.nurbs_solids.len());
        let message = doc.apply_command("Drape 6 6 5").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Drape"), "{message}");
        assert_eq!(doc.meshes.len(), meshes_before + 1);
        assert_eq!(doc.nurbs_solids.len(), solids_before + 1);
        assert!(doc.meshes.last().unwrap().triangle_count() > 0);
        assert!(SceneDoc::default().apply_command("Drape").is_err());
        assert!(box_doc().apply_command("Drape 1 6 5").is_err());
    }

    #[test]
    fn cli_devloft_lofts_between_last_two_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        doc.apply_command("Line 0,0,3 10,0,3").unwrap();
        assert_eq!(doc.nurbs_curves.len(), 2);
        let message = doc.apply_command("DevLoft 12").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("DevLoft"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        let mut single = SceneDoc::default();
        single.apply_command("Line 0,0,0 10,0,0").unwrap();
        assert!(single.apply_command("DevLoft").is_err());
    }

    #[test]
    fn cli_paraboloid_creates_solid_and_mesh() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("Paraboloid 2 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Paraboloid"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(SceneDoc::default().apply_command("Paraboloid 0 3").is_err());
    }

    #[test]
    fn cli_truncated_pyramid_creates_solid_and_mesh() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("TruncatedPyramid 4 3 1.5 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("TruncatedPyramid"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(SceneDoc::default().apply_command("TruncatedPyramid 2 3 1.5 3").is_err());
    }

    #[test]
    fn cli_subd_ellipsoid_creates_scaled_subd() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("SubDEllipsoid 3 2 1.5").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("SubDEllipsoid"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() > 0);
        let max_x = doc.subd_meshes[0].vertices.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        assert!(max_x > 2.6 && max_x <= 3.0, "ellipsoid rx extent should approach 3, got {max_x}");
        assert!(SceneDoc::default().apply_command("SubDEllipsoid 3 2 0").is_err());
    }

    #[test]
    fn cli_subd_truncated_cone_creates_subd() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("SubDTruncatedCone 3 1.5 3 12 2").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("SubDTruncatedCone"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() > 0);
        let max_z = doc.subd_meshes[0].vertices.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        let min_z = doc.subd_meshes[0].vertices.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        assert!(max_z > 2.9 && min_z > -0.05, "cone z range should be ~0..3, got {min_z}..{max_z}");
        assert!(SceneDoc::default().apply_command("SubDTruncatedCone 3 1.5 0").is_err());
    }

    #[test]
    fn cli_sweep2_subd_sweeps_profile_along_rail() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        doc.apply_command("Line 0,2,0 10,2,0").unwrap();
        doc.apply_command("Rectangle 1 1").unwrap();
        let message = doc.apply_command("Sweep2SubD").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Sweep2SubD"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() > 0);
        assert!(!doc.meshes.is_empty());
        // Synthetic fallback also executes on an empty document.
        let mut empty = SceneDoc::default();
        empty.apply_command("Sweep2SubD").unwrap();
        assert_eq!(empty.subd_meshes.len(), 1);
    }

    #[test]
    fn cli_radiate_fans_subd_copies() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 2 2 2").unwrap();
        let before = doc.subd_meshes[0].vertices.len();
        let message = doc.apply_command("Radiate 4 360").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Radiate"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 2);
        assert_eq!(doc.subd_meshes[1].vertices.len(), before * 4);
        assert!(SceneDoc::default().apply_command("Radiate").is_err());
        let mut doc2 = SceneDoc::default();
        doc2.apply_command("SubDBox 2 2 2").unwrap();
        assert!(doc2.apply_command("Radiate 0").is_err());
    }

    #[test]
    fn cli_tween_surfaces_creates_interpolated_meshes() {
        let mut doc = box_doc();
        let (meshes_before, solids_before) = (doc.meshes.len(), doc.nurbs_solids.len());
        let message = doc.apply_command("TweenSurfaces 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("TweenSurfaces"), "{message}");
        assert_eq!(doc.meshes.len(), meshes_before + 3);
        assert_eq!(doc.nurbs_solids.len(), solids_before + 3);
        assert!(doc.meshes[meshes_before..].iter().all(|m| m.triangle_count() > 0));
        assert!(box_doc().apply_command("TweenSurfaces 0").is_err());
    }

    #[test]
    fn cli_variable_fillet_srf_creates_fillet_surface() {
        let mut doc = box_doc();
        let (meshes_before, solids_before) = (doc.meshes.len(), doc.nurbs_solids.len());
        let message = doc.apply_command("VariableFilletSrf 0.5 12 0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("VariableFilletSrf"), "{message}");
        assert_eq!(doc.meshes.len(), meshes_before + 1);
        assert_eq!(doc.nurbs_solids.len(), solids_before + 1);
        assert!(doc.meshes.last().unwrap().triangle_count() > 0);
        assert!(box_doc().apply_command("VariableFilletSrf 0").is_err());
    }

    #[test]
    fn cli_intersect_srf_creates_intersection_curves() {
        let mut doc = SceneDoc::default();
        doc.nurbs_solids.push(BrepSolid::from_surface(
            NurbsSurface::plane(
                Plane::from_origin_normal(Vec3::zero(), Vec3::unit_z()),
                8.0,
                8.0,
            ),
            "PlaneA",
        ));
        doc.nurbs_solids.push(BrepSolid::from_surface(
            NurbsSurface::plane(
                Plane::from_origin_normal(Vec3::zero(), Vec3::unit_x()),
                8.0,
                8.0,
            ),
            "PlaneB",
        ));
        let curves_before = doc.curves.len();
        let message = doc.apply_command("IntersectSrf 0.01").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("IntersectSrf"), "{message}");
        assert!(doc.curves.len() > curves_before, "expected intersection curves");
        for point in doc.curves[curves_before..]
            .iter()
            .flat_map(|curve| curve.points.iter())
        {
            assert!(point.z.abs() < 1e-3, "off first plane: {point:?}");
            assert!(point.x.abs() < 1e-3, "off second plane: {point:?}");
        }
        assert!(box_doc().apply_command("IntersectSrf 0").is_err());
    }

    #[test]
    fn cli_unroll_srf_flattens_last_surface() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        let solids_before = doc.nurbs_solids.len();
        let message = doc.apply_command("UnrollSrf 8 8").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("UnrollSrf"), "{message}");
        assert!(message.contains("distortion"), "{message}");
        assert_eq!(doc.nurbs_solids.len(), solids_before + 1);
        let flat = &doc.nurbs_solids.last().unwrap().faces[0].surface;
        let (u0, u1) = flat.domain_u();
        let (v0, v1) = flat.domain_v();
        for i in 0..=4 {
            for j in 0..=4 {
                let p = flat.evaluate(
                    u0 + (u1 - u0) * i as f64 / 4.0,
                    v0 + (v1 - v0) * j as f64 / 4.0,
                );
                assert!(p.z.abs() < 1e-9, "unrolled point off z=0: {p:?}");
            }
        }
        assert!(box_doc().apply_command("UnrollSrf 0 8").is_err());
    }

    #[test]
    fn cli_contour_nurbs_creates_level_curves() {
        let mut doc = SceneDoc::default();
        let profile = NurbsCurve::line(
            Vec3::new(2.0, 0.0, -2.0),
            Vec3::new(2.0, 0.0, 2.0),
        );
        let cylinder = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        doc.nurbs_solids
            .push(BrepSolid::from_surface(cylinder, "CylPatch"));
        let curves_before = doc.curves.len();
        let message = doc.apply_command("ContourNurbs 1.0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("ContourNurbs"), "{message}");
        assert!(doc.curves.len() > curves_before, "expected contour curves");
        for point in doc.curves[curves_before..]
            .iter()
            .flat_map(|curve| curve.points.iter())
        {
            let rho = (point.x * point.x + point.y * point.y).sqrt();
            assert!((rho - 2.0).abs() < 1e-3, "off cylinder rho={rho}: {point:?}");
        }
        assert!(box_doc().apply_command("ContourNurbs 0").is_err());
    }

    #[test]
    fn cli_nest2d_nests_rectangle_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 4 4").unwrap();
        doc.apply_command("Rectangle 4 4").unwrap();
        let message = doc.apply_command("Nest2D 10 10 0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Nest2D placed 2/2"), "{message}");
        assert!(message.contains("utilization=0.32"), "{message}");
        assert!(message.contains("unplaced=0"), "{message}");

        // Empty document: one default part on the requested sheet.
        let mut empty = SceneDoc::default();
        let message = empty.apply_command("Nest2D 20 20 1").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Nest2D placed 1/1"), "{message}");

        // A part larger than the usable sheet stays unplaced.
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 20 20").unwrap();
        let message = doc.apply_command("Nest2D 10 10").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("placed 0/1"), "{message}");
        assert!(message.contains("unplaced=1"), "{message}");

        assert!(box_doc().apply_command("Nest2D 0 10").is_err());
        assert!(box_doc().apply_command("Nest2D 10 10 -1").is_err());
        assert!(box_doc().apply_command("Nest2D 10 10 5").is_err());
    }

    #[test]
    fn cli_nest2d_uses_mesh_hulls_without_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        let message = doc.apply_command("Nest2D 10 20 0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Nest2D placed 1/1"), "{message}");
        assert!(message.contains("utilization=0.08"), "{message}");
    }

    #[test]
    fn cli_checkmesh_reports_watertight_box_and_open_plane() {
        let mut doc = box_doc();
        let message = doc.apply_command("CheckMesh").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("CheckMesh"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert!(message.contains("boundary_edges=0"), "{message}");
        assert!(message.contains("triangles=12"), "{message}");

        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        let message = doc.apply_command("CheckMesh").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("watertight=false"), "{message}");
        assert!(message.contains("boundary_edges=4"), "{message}");
        assert!(message.contains("holes=1"), "{message}");

        assert!(SceneDoc::default().apply_command("CheckMesh").is_err());
    }

    #[test]
    fn cli_fillmesholes_closes_open_box() {
        let mut doc = box_doc();
        let open = delete_coplanar_top(&doc.meshes[0]);
        let before = open.triangle_count();
        doc.meshes[0] = open;
        let message = doc.apply_command("FillMeshHoles").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("FillMeshHoles"), "{message}");
        assert!(message.contains("holes 1 -> 0"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert!(doc.meshes[0].triangle_count() > before);
        approx_tol(doc.volume(), 64.0, 1e-2);

        // Already closed stays closed; empty document is an error.
        doc.apply_command("FillMeshHoles").unwrap();
        approx_tol(doc.volume(), 64.0, 1e-2);
        assert!(SceneDoc::default().apply_command("FillMeshHoles").is_err());
    }

    #[test]
    fn cli_taubinsmooth_smooths_last_mesh_in_place() {
        let mut doc = box_doc();
        let before: Vec<Vec3> = doc.meshes[0]
            .positions
            .iter()
            .map(|p| Vec3::from_f32(*p))
            .collect();
        let message = doc.apply_command("TaubinSmooth 1 0.5 -0.53").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("TaubinSmooth"), "{message}");
        assert!(message.contains("iterations=1"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.meshes[0].triangle_count(), 12);
        let moved = doc.meshes[0]
            .positions
            .iter()
            .map(|p| Vec3::from_f32(*p))
            .zip(&before)
            .any(|(a, b)| a.distance(*b) > 1e-4);
        assert!(moved, "taubin should move vertices: {message}");
        // The mu inflation pass retains far more volume than a plain
        // Laplacian step with the same lambda would (a sharp cube's
        // corners still pull inward on every iteration).
        assert!(doc.volume() > 25.0 && doc.volume() <= 64.0 + 1e-2,
            "taubin volume {}", doc.volume());

        // Defaults work; invalid parameters and empty docs are errors.
        let mut doc = box_doc();
        doc.apply_command("TaubinSmooth").unwrap();
        assert!(box_doc().apply_command("TaubinSmooth -1").is_err());
        assert!(box_doc().apply_command("TaubinSmooth 1 nan").is_err());
        assert!(SceneDoc::default().apply_command("TaubinSmooth").is_err());
    }

    #[test]
    fn cli_offsetmeshsolid_turns_plane_into_slab() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        let message = doc.apply_command("OffsetMeshSolid 0.5").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("OffsetMeshSolid"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        approx_tol(doc.volume(), 50.0, 0.5);

        let report = doc.apply_command("CheckMesh").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(report.contains("watertight=true"), "{report}");

        assert!(box_doc().apply_command("OffsetMeshSolid 0").is_err());
        assert!(SceneDoc::default().apply_command("OffsetMeshSolid 0.5").is_err());
    }

    #[test]
    fn cli_offsetmeshsolid_box_becomes_watertight_shell() {
        let mut doc = box_doc();
        let message = doc.apply_command("OffsetMeshSolid 0.25").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("OffsetMeshSolid"), "{message}");
        assert!(message.contains("triangles 12 -> 24"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.meshes[0].triangle_count(), 24);
        assert!(doc.volume() > 0.0);
    }

    // ---- Q-19A architectural engineering commands -----------------------

    fn cli_message(doc: &mut SceneDoc, command: &str) -> String {
        doc.apply_command(command).unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn rect_doc() -> SceneDoc {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 4 4").unwrap();
        doc.apply_command("Rectangle 4 4 2,2,0").unwrap();
        doc
    }

    #[test]
    fn cli_curveboolean2d_union_intersection_difference() {
        let mut doc = rect_doc();
        let message = cli_message(&mut doc, "CurveBoolean2D union");
        assert!(message.contains("operation=union"), "{message}");
        assert!(message.contains("area=28"), "{message}");
        assert_eq!(doc.curves.len(), 3);
        assert!(doc.curves[2].closed);

        let mut doc = rect_doc();
        let message = cli_message(&mut doc, "CurveBoolean2D intersection");
        assert!(message.contains("area=4"), "{message}");

        let mut doc = rect_doc();
        let message = cli_message(&mut doc, "CurveBoolean2D operation=difference");
        assert!(message.contains("operation=difference"), "{message}");
        assert!(message.contains("area=12"), "{message}");

        // Empty document falls back to the overlapping 4x4 squares.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "CurveBoolean2D");
        assert!(message.contains("area=28"), "{message}");
        assert_eq!(doc.curves.len(), 1);
    }

    #[test]
    fn cli_offsetmiter2d_expands_last_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 4 4").unwrap();
        let message = cli_message(&mut doc, "OffsetMiter2D 0.5");
        assert!(message.contains("distance=0.5"), "{message}");
        assert_eq!(doc.curves.len(), 2);
        let last = doc.curves.last().unwrap();
        let min_x = last.points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let max_x = last.points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        approx_tol(min_x, -2.5, 1e-9);
        approx_tol(max_x, 2.5, 1e-9);

        // Empty document offsets the fallback 4x4 square at the origin.
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "OffsetMiter2D -0.5 4");
        let last = doc.curves.last().unwrap();
        let min_x = last.points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        approx_tol(min_x, 0.5, 1e-9);
    }

    #[test]
    fn cli_sectionprops2d_reports_rectangle_properties() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 2 4").unwrap();
        let message = cli_message(&mut doc, "SectionProps2D");
        assert!(message.contains("area=8"), "{message}");
        assert!(message.contains("perimeter=12"), "{message}");
        assert!(message.contains("ixx=10.666"), "{message}");
        assert_eq!(doc.curves.len(), 1, "report-only command adds no curves");

        // Empty document falls back to a 2x4 rectangle.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SectionProps2D");
        assert!(message.contains("area=8"), "{message}");
    }

    #[test]
    fn cli_shadowstudy_casts_box_footprint() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 4 0,0,2").unwrap();
        let message = cli_message(&mut doc, "ShadowStudy 0,0,1 0");
        assert!(message.contains("area=4"), "{message}");
        assert!(message.contains("ground_z=0"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert!(doc.curves[0].closed);
        assert!(doc.curves[0].points.iter().all(|p| p.z.abs() < 1e-9));

        // Key-value form with a raised ground plane.
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 4 0,0,2").unwrap();
        let message = cli_message(&mut doc, "ShadowStudy sun=0,0,1 ground_z=1");
        assert!(message.contains("area=4"), "{message}");
        assert!(doc.curves[0].points.iter().all(|p| (p.z - 1.0).abs() < 1e-9));

        // Empty document still produces the fallback box footprint.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "ShadowStudy");
        assert!(message.contains("area=4"), "{message}");
    }

    #[test]
    fn cli_codestairrun_builds_compliant_stair() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "CodeStairRun");
        assert!(message.contains("blondel=0.63"), "{message}");
        assert!(message.contains("compliant=true"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        let bbox = doc.meshes[0].bounding_box();
        approx_tol(bbox.max.x, 4.98, 1e-4);
        approx_tol(bbox.max.z, 2.04, 1e-4);
        assert!(doc.volume() > 0.0);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "CodeStairRun 1 0.25 0.2 5 0");
        assert!(message.contains("compliant=false"), "{message}");
        assert!(message.contains("total_run=1"), "{message}");
        approx_tol(doc.meshes[0].bounding_box().max.x, 1.0, 1e-9);

        assert!(SceneDoc::default().apply_command("CodeStairRun 0").is_err());
        assert!(SceneDoc::default().apply_command("CodeStairRun 1 0.17 0.29 12 -1").is_err());
    }

    #[test]
    fn cli_sunposition_defaults_to_beijing_summer_noon() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SunPosition");
        assert!(message.contains("lat=39.9"), "{message}");
        assert!(message.contains("month=6"), "{message}");
        assert!(message.contains("day=21"), "{message}");
        assert!(message.contains("azimuth=180"), "{message}");
        assert!(message.contains("daylight_hours=14."), "{message}");
        assert!(message.contains("sun_dir="), "{message}");
        assert!(doc.meshes.is_empty() && doc.curves.is_empty(), "report-only command");
    }

    #[test]
    fn cli_sunposition_key_value_and_positional_forms() {
        let mut doc = SceneDoc::default();
        let message = cli_message(
            &mut doc,
            "SunPosition Lat=0 Month=3 Day=22 Hour=12 North=0",
        );
        assert!(message.contains("lat=0"), "{message}");
        assert!(message.contains("altitude=90"), "{message}");
        assert!(message.contains("daylight_hours=12"), "{message}");
        assert!(message.contains("sunrise=6"), "{message}");
        assert!(message.contains("sunset=18"), "{message}");

        // Positional form and a north rotation change sun_dir only.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SunPosition 39.9 6 21 12 90");
        assert!(message.contains("north=90"), "{message}");
        assert!(message.contains("azimuth=180"), "{message}");
        assert!(message.contains("sun_dir=(-0."), "{message}");

        assert!(SceneDoc::default()
            .apply_command("SunPosition Lat=abc")
            .is_err());
    }

    #[test]
    fn cli_minimalsurface_defaults_and_kinds() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "MinimalSurface");
        assert!(message.contains("kind=gyroid"), "{message}");
        assert!(message.contains("mesh=TPMS Gyroid"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "MinimalSurface schwarz_p 8 1.5 8 0");
        assert!(message.contains("kind=schwarz_p"), "{message}");
        assert_eq!(doc.meshes[0].name, "TPMS SchwarzP");

        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "MinimalSurface Kind=diamond Size=8 Resolution=8");
        assert_eq!(doc.meshes[0].name, "TPMS SchwarzD");

        assert!(SceneDoc::default()
            .apply_command("MinimalSurface 0")
            .is_err());
    }

    #[test]
    fn cli_tensilecanopy_and_spaceframe_build_meshes() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TensileCanopy");
        assert!(message.contains("nx=12"), "{message}");
        // 12 x 10 grid cells, two triangles each.
        assert!(message.contains("198"), "{message}");
        assert_eq!(doc.meshes[0].triangle_count(), 198);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TensileCanopy 12 10 4 4 5 1 -0.08 1");
        assert!(message.contains("iterations=1"), "{message}");
        assert_eq!(doc.meshes[0].triangle_count(), 18);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SpaceFrame");
        assert!(message.contains("nx=6"), "{message}");
        assert!(message.contains("triangle"), "{message}");
        assert!(doc.meshes[0].triangle_count() > 0);

        assert!(SceneDoc::default().apply_command("SpaceFrame 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TensileCanopy Width=abc")
            .is_err());
    }

    #[test]
    fn cli_isovist_and_daylightfactor_report() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "Isovist 0,0,0 15 72");
        assert!(message.contains("rays=72"), "{message}");
        assert!(message.contains("obstacles=0"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert!(doc.curves[0].closed);
        assert_eq!(doc.curves[0].points.len(), 72);
        // Open-disc area is pi * 15^2 = 706.858...
        assert!(message.contains("area=705.9") || message.contains("area=706."), "{message}");

        // A line east of the observer becomes an obstacle on the next cast.
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Line 3,-5,0 3,5,0");
        let message = cli_message(&mut doc, "Isovist");
        assert!(message.contains("obstacles=1"), "{message}");
        assert!(!message.contains("area=705.9") && !message.contains("area=706."), "{message}");

        // Fresh document: default canopy blocks the whole sky.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "DaylightFactor");
        assert!(message.contains("context=canopy"), "{message}");
        assert!(message.contains("average=0"), "{message}");

        // Context below the ground point leaves the sky fully open.
        let mut doc = SceneDoc::default();
        doc.meshes
            .push(make_box(12.0, 12.0, 0.5, Vec3::new(0.0, 0.0, -5.0)));
        let message = cli_message(&mut doc, "DaylightFactor SkyRays=32");
        assert!(message.contains("context=document"), "{message}");
        assert!(message.contains("average=1"), "{message}");
    }

    #[test]
    fn rhino_alias_table_expands_all_user_aliases() {
        let cases = [
            ("m 1,0,0", "move"),
            ("c", "copy"),
            ("g", "group"),
            ("gg", "group"),
            ("qq 0 1", "pushpull"),
            ("sc x 2", "scale1d"),
            ("sc3 2", "scale"),
            ("sr 6 4", "plane"),
            ("srf 6 4", "planarsrf"),
            ("ss", "sellast"),
            ("u", "undo"),
            ("ex", "explode"),
            ("et 2", "extend"),
            ("arr 3", "arraycrv"),
            ("ro3 90", "rotate3d"),
            ("mi3 x", "mirror"),
            ("xyz 1,2,3", "setpt"),
            ("ze", "zoomextents"),
            ("zea", "zoomextentsall"),
            ("zsa", "zoomselectedall"),
            ("zt", "zoomtarget"),
            ("zz", "zoom"),
        ];
        for (raw, expected) in cases {
            let parsed = parse_command(raw).unwrap();
            assert_eq!(parsed.verb, expected, "alias for '{raw}'");
        }
        // Canonical long forms also land on the same handlers.
        for (raw, expected) in [
            ("Scale1D x 2", "scale1d"),
            ("PlanarSrf", "planarsrf"),
            ("SelLast", "sellast"),
            ("ArrayCrv 3", "arraycrv"),
            ("Rotate3D 90", "rotate3d"),
            ("SetPt 1,2,3", "setpt"),
            ("ImportGH x.ghx", "importgh"),
        ] {
            assert_eq!(parse_command(raw).unwrap().verb, expected);
        }
    }

    #[test]
    fn alias_m_moves_last_mesh() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let before = doc.bounding_box().unwrap().center();
        let message = cli_message(&mut doc, "m 5,0,0");
        assert!(message.contains("Moved"), "{message}");
        let after = doc.bounding_box().unwrap().center();
        assert!((after.x - before.x - 5.0).abs() < 1e-6, "{before:?} -> {after:?}");
    }

    #[test]
    fn alias_c_copies_last_mesh() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "c");
        assert!(message.contains("Duplicated"), "{message}");
        assert_eq!(doc.meshes.len(), 2);
    }

    #[test]
    fn alias_g_and_gg_group_last_object() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "g");
        assert!(message.contains("Group"), "{message}");
        assert_eq!(doc.groups.len(), 1);
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        cli_message(&mut doc, "gg");
        assert_eq!(doc.groups.len(), 1);
    }

    #[test]
    fn alias_qq_pushpulls_a_face() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "qq 0 2");
        assert!(message.contains("PushPull"), "{message}");
    }

    #[test]
    fn alias_sc_scales_along_one_axis() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "sc x 2");
        assert!(message.contains("Scale1D"), "{message}");
        let size = doc.bounding_box().unwrap().size();
        assert!((size.x - 20.0).abs() < 1e-4, "size={size:?}");
        assert!((size.y - 10.0).abs() < 1e-4, "size={size:?}");
        assert!((size.z - 10.0).abs() < 1e-4, "size={size:?}");
    }

    #[test]
    fn alias_sc3_uniform_scale() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "sc3 2");
        assert!(message.contains("Scaled"), "{message}");
        let size = doc.bounding_box().unwrap().size();
        assert!((size.x - 20.0).abs() < 1e-4, "size={size:?}");
    }

    #[test]
    fn alias_sr_creates_plane() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "sr 6 4");
        assert!(message.contains("Created Plane"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
    }

    #[test]
    fn alias_srf_creates_planar_surface() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "srf 6 4");
        assert!(message.contains("PlanarSrf"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
    }

    #[test]
    fn alias_ss_selects_last_object() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let last_id = doc.meshes.last().unwrap().id.clone();
        let message = cli_message(&mut doc, "ss");
        assert!(message.contains("SelLast"), "{message}");
        assert_eq!(doc.selection, vec![last_id]);
    }

    #[test]
    fn alias_u_undoes_last_creation() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        assert_eq!(doc.meshes.len(), 1);
        let message = cli_message(&mut doc, "u");
        assert!(message.contains("Undo"), "{message}");
        assert!(doc.meshes.is_empty());
        // Undo on an empty document is a harmless no-op.
        let message = cli_message(&mut doc, "u");
        assert!(message.contains("nothing to undo"), "{message}");
    }

    #[test]
    fn alias_ex_explodes_block_instance() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        cli_message(&mut doc, "Block Widget");
        cli_message(&mut doc, "Insert Widget");
        assert_eq!(doc.block_instances.len(), 1);
        let message = cli_message(&mut doc, "ex");
        assert!(message.contains("Exploded"), "{message}");
        assert!(doc.block_instances.is_empty());
    }

    #[test]
    fn alias_et_extends_last_curve() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Line 0,0,0 10,0,0");
        let message = cli_message(&mut doc, "et 5");
        assert!(message.contains("Extend"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        let pts = &doc.curves[0].points;
        assert_eq!(pts.len(), 3);
        assert!((pts[2].x - 15.0).abs() < 1e-9, "end={:?}", pts[2]);
    }

    #[test]
    fn alias_arr_arrays_along_curve() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 2 2 2");
        let tris_before = doc.meshes[0].triangle_count();
        cli_message(&mut doc, "Line 0,0,0 10,0,0");
        let message = cli_message(&mut doc, "arr 3");
        assert!(message.contains("ArrayCrv"), "{message}");
        assert!(message.contains("3 copies"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.meshes[0].triangle_count(), tris_before * 3);
    }

    #[test]
    fn alias_ro3_rotates_in_3d() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 2 2");
        let message = cli_message(&mut doc, "ro3 90");
        assert!(message.contains("Rotated 90"), "{message}");
        let size = doc.bounding_box().unwrap().size();
        assert!((size.x - 2.0).abs() < 1e-3, "size={size:?}");
        assert!((size.y - 10.0).abs() < 1e-3, "size={size:?}");
    }

    #[test]
    fn alias_mi3_mirrors_last_object() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "mi3 x");
        assert!(message.contains("Mirrored"), "{message}");
    }

    #[test]
    fn alias_xyz_sets_points() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Line 0,0,0 10,0,0");
        let message = cli_message(&mut doc, "xyz 5,5,5");
        assert!(message.contains("SetPt"), "{message}");
        for pt in &doc.curves[0].points {
            assert!((pt.x - 5.0).abs() < 1e-9 && (pt.y - 5.0).abs() < 1e-9 && (pt.z - 5.0).abs() < 1e-9);
        }
    }

    #[test]
    fn zoom_aliases_report_bbox() {
        for alias in ["ze", "zea", "zsa", "zt", "zz"] {
            let mut doc = SceneDoc::default();
            cli_message(&mut doc, "Box 10 10 10");
            let message = cli_message(&mut doc, alias);
            assert!(message.contains("Zoom"), "{alias}: {message}");
            assert!(message.contains("objects=1"), "{alias}: {message}");
            assert!(message.contains("bbox"), "{alias}: {message}");
        }
        // Empty document zooms are harmless.
        let mut doc = SceneDoc::default();
        assert!(cli_message(&mut doc, "ze").contains("empty"));
    }

    fn importgh_ghx_text() -> String {
        "<Archive><chunk name=\"Definition\"><chunk name=\"DefinitionObjects\">\
         <chunk name=\"Object\" index=\"0\">\
         <item name=\"InstanceGuid\">11111111-1111-1111-1111-111111111111</item>\
         <chunk name=\"Container\"><item name=\"Name\">Number Slider</item>\
         <item name=\"NickName\">H</item>\
         <chunk name=\"Slider\"><item name=\"Value\">8</item>\
         <item name=\"MinValue\">1</item><item name=\"MaxValue\">20</item>\
         <item name=\"Decimals\">0</item></chunk></chunk></chunk>\
         <chunk name=\"Object\" index=\"1\">\
         <item name=\"InstanceGuid\">22222222-2222-2222-2222-222222222222</item>\
         <chunk name=\"Container\"><item name=\"Name\">Box</item>\
         <chunk name=\"Inputs\"><chunk name=\"Param\" index=\"2\">\
         <item name=\"Name\">Height</item>\
         <item name=\"Source\" index=\"0\">11111111-1111-1111-1111-111111111111</item>\
         <item name=\"SourceIndex\" index=\"0\">0</item></chunk></chunk>\
         <chunk name=\"Outputs\"><chunk name=\"Param\" index=\"0\">\
         <item name=\"Name\">Geometry</item></chunk></chunk>\
         </chunk></chunk>\
         </chunk></chunk></Archive>"
            .to_string()
    }

    fn gzip_store_cli(data: &[u8]) -> Vec<u8> {
        fn crc32(data: &[u8]) -> u32 {
            let mut crc: u32 = 0xffff_ffff;
            for &b in data {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    let mask = (crc & 1).wrapping_neg();
                    crc = (crc >> 1) ^ (0xedb8_8320 & mask);
                }
            }
            !crc
        }
        let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
        let mut chunks: Vec<&[u8]> = data.chunks(65535).collect();
        if chunks.is_empty() {
            chunks.push(&[]);
        }
        let last = chunks.len() - 1;
        for (i, chunk) in chunks.iter().enumerate() {
            out.push(if i == last { 1 } else { 0 });
            let len = chunk.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
        out.extend_from_slice(&crc32(data).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out
    }

    #[test]
    fn importgh_imports_ghx_and_evaluates_geometry() {
        let path = std::env::temp_dir().join(format!(
            "openrhino_cli_importgh_test_{}.ghx",
            std::process::id()
        ));
        std::fs::write(&path, importgh_ghx_text()).unwrap();
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, &format!("ImportGH {}", path.display()));
        let _ = std::fs::remove_file(&path);
        assert!(message.contains("ImportGH"), "{message}");
        assert!(message.contains("format=ghx"), "{message}");
        assert!(message.contains("components=2"), "{message}");
        assert!(message.contains("sliders=1"), "{message}");
        assert!(message.contains("wires="), "{message}");
        assert!(message.contains("meshes_added=1"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
    }

    #[test]
    fn importgh_imports_gzipped_gh() {
        let path = std::env::temp_dir().join(format!(
            "openrhino_cli_importgh_test_{}.gh",
            std::process::id()
        ));
        std::fs::write(&path, gzip_store_cli(importgh_ghx_text().as_bytes())).unwrap();
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, &format!("ImportGH {}", path.display()));
        let _ = std::fs::remove_file(&path);
        assert!(message.contains("format=gh"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
    }

    #[test]
    fn importgh_missing_argument_or_file_errors() {
        let mut doc = SceneDoc::default();
        assert!(doc.apply_command("ImportGH").is_err());
        assert!(doc
            .apply_command("ImportGH definitely_missing_openrhino_importgh_test.ghx")
            .is_err());
    }

    #[test]
    fn cli_unaanalyze_reports_metrics_and_adds_streets() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "UnaAnalyze");
        assert!(message.contains("UnaAnalyze"), "{message}");
        assert!(message.contains("nodes=64"), "{message}");
        assert!(message.contains("edges="), "{message}");
        assert!(message.contains("max_reach_node="), "{message}");
        assert!(message.contains("max_gravity="), "{message}");
        assert!(message.contains("max_betweenness="), "{message}");
        assert!(message.contains("closeness="), "{message}");
        assert!(message.contains("straightness="), "{message}");
        assert!(!doc.curves.is_empty(), "street curves should be added");
        assert!(doc.meshes.is_empty());
    }

    #[test]
    fn cli_unaanalyze_custom_and_invalid_arguments() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "UnaAnalyze 120 90 5 4 150 1.5");
        assert!(message.contains("nodes=20"), "{message}");
        assert!(message.contains("radius=150"), "{message}");
        assert!(message.contains("beta=1.5"), "{message}");
        assert!(SceneDoc::default().apply_command("UnaAnalyze 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("UnaAnalyze 100 100 8 8 100 -1")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("UnaAnalyze 100 100 8 8 -5")
            .is_err());
    }

    #[test]
    fn cli_commercialcluster_builds_mesh_and_streets() {
        let mut doc = SceneDoc::default();
        let message = cli_message(
            &mut doc,
            "CommercialCluster 240 200 9 8 4 2.5 1.0",
        );
        assert!(message.contains("Created CommercialCluster"), "{message}");
        assert!(message.contains("anchors=4"), "{message}");
        assert!(message.contains("buildings="), "{message}");
        assert!(message.contains("achieved_far="), "{message}");
        assert!(message.contains("target_far=2.5"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_commercialcluster_invalid_far_errors() {
        assert!(SceneDoc::default()
            .apply_command("CommercialCluster 240 200 9 8 4 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialCluster 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialCluster 240 200 9 8 4 2.5 -1")
            .is_err());
    }

    #[test]
    fn cli_optimizecluster_defaults_build_best_cluster_and_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "OptimizeCluster");
        assert!(message.contains("OptimizeCluster"), "{message}");
        assert!(message.contains("candidates=8"), "{message}");
        assert!(message.contains("pareto="), "{message}");
        assert!(message.contains("recommended="), "{message}");
        assert!(message.contains("far="), "{message}");
        assert!(message.contains("gravity="), "{message}");
        assert!(message.contains("svf="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(doc.meshes[1].heatmap_meta.is_some());
        assert_eq!(doc.meshes[1].vertex_colors.len(), doc.meshes[1].positions.len());
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_optimizecluster_custom_arguments_and_alias() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "OptimizeCluster 120 100 2.0 4 1.2");
        assert!(message.contains("Created OptimizeCluster"), "{message}");
        assert!(message.contains("candidates=4"), "{message}");
        assert!(message.contains("target_far=2"), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(!doc.curves.is_empty());
        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "optimize_cluster 120 100 2.0 3 1.0");
        assert!(alias_message.contains("candidates=3"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
    }

    #[test]
    fn cli_optimizecluster_invalid_arguments_error() {
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 120 100 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 120 100 2.0 4 -1")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 120 100 2.0 0")
            .is_err());
    }

    #[test]
    fn cli_spacesyntaxvga_reports_empty_plan() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SpaceSyntaxVGA");
        assert!(message.contains("SpaceSyntaxVGA"), "{message}");
        assert!(message.contains("cells=432"), "{message}");
        assert!(message.contains("free_cells="), "{message}");
        assert!(message.contains("mean_connectivity="), "{message}");
        assert!(message.contains("mean_integration="), "{message}");
        assert!(message.contains("vga_mean_integration="), "{message}");
        assert!(message.contains("intelligibility_r2="), "{message}");
        assert!(doc.meshes.is_empty());
    }

    #[test]
    fn cli_spacesyntaxvga_uses_document_curves_as_walls() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 40 30").unwrap();
        let curves_before = doc.curves.len();
        let message = cli_message(&mut doc, "SpaceSyntaxVGA 80 60 20 15");
        assert!(message.contains("cells=300"), "{message}");
        assert!(message.contains("obstacles="), "{message}");
        assert_eq!(doc.curves.len(), curves_before);
        assert!(SceneDoc::default()
            .apply_command("SpaceSyntaxVGA 0")
            .is_err());
    }

    #[test]
    fn cli_commercialfloorplan_builds_walls_floor_and_curves() {
        let mut doc = SceneDoc::default();
        let message = cli_message(
            &mut doc,
            "CommercialFloorplan 100 70 3 0.18 24",
        );
        assert!(message.contains("Created CommercialFloorplan"), "{message}");
        assert!(message.contains("anchors=3"), "{message}");
        assert!(message.contains("shops=24"), "{message}");
        assert!(message.contains("vga_mean_integration="), "{message}");
        assert!(message.contains("vga_intelligibility_r2="), "{message}");
        assert!(message.contains("wall_curves="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_commercialfloorplan_invalid_arguments_error() {
        assert!(SceneDoc::default()
            .apply_command("CommercialFloorplan 100 70 3 0.9 24")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialFloorplan 100 70 3 -0.1 24")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialFloorplan 0")
            .is_err());
    }

    #[test]
    fn cli_solarradiation_defaults_and_alias_add_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SolarRadiation");
        assert!(message.contains("SolarRadiation"), "{message}");
        assert!(message.contains("mean_kwh="), "{message}");
        assert!(message.contains("max_kwh="), "{message}");
        assert!(message.contains("shaded_ratio="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "solar_radiation 60 40 8 6 30");
        assert!(alias_message.contains("SolarRadiation"), "{alias_message}");
        assert!(alias_message.contains("cols=8"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
    }

    #[test]
    fn cli_windcanyon_defaults_and_custom_add_heatmap_ribbons_and_curves() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "WindCanyon");
        assert!(message.contains("WindCanyon"), "{message}");
        assert!(message.contains("mean_speed="), "{message}");
        assert!(message.contains("venturi_peak="), "{message}");
        assert!(message.contains("comfort_ratio="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "wind_canyon 60 40 8 6 3.5 90");
        assert!(alias_message.contains("WindCanyon"), "{alias_message}");
        assert!(alias_message.contains("cols=8"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());
    }

    #[test]
    fn cli_wind_canyon_reports_no_exterior_as_unavailable() {
        let mut doc = SceneDoc::default();
        doc.meshes.push(make_box(80.0, 80.0, 20.0, Vec3::new(40.0, 40.0, 10.0)));
        let message = cli_message(&mut doc, "WindCanyon 80 80 16 16 6 90");
        for term in [
            "eligible_cells=0 ", "excluded_cells=256 ", "qualifying_cells=0 ",
            "mean_speed_ms=unavailable ", "venturi_peak_ms=unavailable ", "comfort_ratio=unavailable ",
        ] {
            assert!(message.contains(term), "missing {term}: {message}");
        }
    }

    #[test]
    fn cli_solarcourtyard_builds_mesh_and_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SolarCourtyard");
        assert!(message.contains("SolarCourtyard"), "{message}");
        assert!(message.contains("far="), "{message}");
        assert!(message.contains("sun_hours="), "{message}");
        assert!(message.contains("pv_mwh="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(doc.meshes[1].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "solar_courtyard 80 60 2.0 39.9 0.4");
        assert!(alias_message.contains("SolarCourtyard"), "{alias_message}");
        assert!(alias_message.contains("target_far=2"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
    }

    #[test]
    fn cli_microclimate_invalid_arguments_error() {
        assert!(SceneDoc::default()
            .apply_command("SolarRadiation 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SolarRadiation 80 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("WindCanyon 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("WindCanyon 80 60 12 10 -1")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SolarCourtyard 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SolarCourtyard 100 80 0")
            .is_err());
    }

    #[test]
    fn cli_egressanalyze_builds_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "EgressAnalyze");
        assert!(message.contains("EgressAnalyze"), "{message}");
        assert!(message.contains("max_travel_m="), "{message}");
        assert!(message.contains("ibc_compliant="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "egress_analyze 44 32 16 12 0");
        assert!(alias_message.contains("EgressAnalyze"), "{alias_message}");
        assert!(alias_message.contains("sprinklered=0"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
    }

    #[test]
    fn cli_daylightdepth_builds_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "DaylightDepth");
        assert!(message.contains("DaylightDepth"), "{message}");
        assert!(message.contains("mean_depth_m="), "{message}");
        assert!(message.contains("daylit_ratio="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "daylight_depth 48 36 16 12 4.0");
        assert!(alias_message.contains("DaylightDepth"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
    }

    #[test]
    fn cli_towercoreplan_builds_mesh_heatmap_and_corridors() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TowerCorePlan");
        assert!(message.contains("TowerCorePlan"), "{message}");
        assert!(message.contains("efficiency="), "{message}");
        assert!(message.contains("max_egress_m="), "{message}");
        assert!(message.contains("daylit_ratio="), "{message}");
        assert!(message.contains("ibc_compliant="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "corefloorplan 60 40 30 4.5 10");
        assert!(alias_message.contains("TowerCorePlan"), "{alias_message}");
        assert!(alias_message.contains("floors=30"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());
    }

    #[test]
    fn cli_parkinglayout_builds_mesh_and_aisles() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "ParkingLayout");
        assert!(message.contains("ParkingLayout"), "{message}");
        assert!(message.contains("stalls="), "{message}");
        assert!(message.contains("ada="), "{message}");
        assert!(message.contains("area_per_stall="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "parking_layout 96 72 2.5 5.2 6.0");
        assert!(alias_message.contains("ParkingLayout"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert!(!alias_doc.curves.is_empty());
    }

    #[test]
    fn cli_building_code_invalid_arguments_error() {
        for command in [
            "EgressAnalyze 0",
            "EgressAnalyze 48 0",
            "DaylightDepth 0",
            "DaylightDepth 48 36 16 12 0",
            "TowerCorePlan 0",
            "TowerCorePlan 48 36 24 0",
            "ParkingLayout 0",
            "ParkingLayout 72 54 0",
            "ParkingLayout 72 54 2.5 5.2 0",
        ] {
            assert!(
                SceneDoc::default().apply_command(command).is_err(),
                "expected error for {command}"
            );
        }
    }

    #[test]
    fn cli_sabinert60_reports_rt60() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SabineRT60");
        assert!(message.contains("SabineRT60"), "{message}");
        assert!(message.contains("rt60_sabine_s="), "{message}");
        assert!(message.contains("rt60_eyring_s="), "{message}");
        assert!(message.contains("band_rt60_s=["), "{message}");
        assert!(message.contains("iso3382_compliant="), "{message}");
        assert!(doc.meshes.is_empty());
        assert!(doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "sabine_rt60 18000 4800 0.18 1500 1");
        assert!(alias_message.contains("SabineRT60"), "{alias_message}");
        assert!(alias_message.contains("hall_type_code=1"), "{alias_message}");

        assert!(SceneDoc::default().apply_command("SabineRT60 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("SabineRT60 15000 4200 1.5")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SabineRT60 15000 4200 0.2 1200 3")
            .is_err());
    }

    #[test]
    fn cli_auditoriumraytrace_builds_heatmap_and_rays() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "AuditoriumRaytrace");
        assert!(message.contains("AuditoriumRaytrace"), "{message}");
        assert!(message.contains("mean_c80_db="), "{message}");
        assert!(message.contains("mean_sti="), "{message}");
        assert!(message.contains("receivers="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "auditorium_raytrace 48 30 18 10 8 6");
        assert!(alias_message.contains("AuditoriumRaytrace"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default()
            .apply_command("AuditoriumRaytrace 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("AuditoriumRaytrace 42 26 16 14 10 40")
            .is_err());
    }

    #[test]
    fn cli_concerthall_builds_shell_and_seats() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "ConcertHall");
        assert!(message.contains("ConcertHall"), "{message}");
        assert!(message.contains("seats="), "{message}");
        assert!(message.contains("rt60_eyring_s="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "concert_hall 50 30 18 12 5 8");
        assert!(alias_message.contains("ConcertHall"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("ConcertHall 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("ConcertHall 44 26 16 40")
            .is_err());
    }

    #[test]
    fn cli_acousticcanopy_builds_panels() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "AcousticCanopy");
        assert!(message.contains("AcousticCanopy"), "{message}");
        assert!(message.contains("coverage_uniformity="), "{message}");
        assert!(message.contains("mean_gain_db="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "acoustic_canopy 24 20 12 4 3 8");
        assert!(alias_message.contains("AcousticCanopy"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("AcousticCanopy 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("AcousticCanopy 22 18 0")
            .is_err());
    }

    #[test]
    fn cli_walkshedisochrone_builds_heatmap_and_contours() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "WalkshedIsochrone");
        assert!(message.contains("WalkshedIsochrone"), "{message}");
        assert!(message.contains("pct_within_5min="), "{message}");
        assert!(message.contains("pct_within_10min="), "{message}");
        assert!(message.contains("pct_within_15min="), "{message}");
        assert!(message.contains("mean_walk_min="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "walkshed_isochrone 800 600 20 16 1.2 3");
        assert!(alias_message.contains("WalkshedIsochrone"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("WalkshedIsochrone 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("WalkshedIsochrone 600 480 16 12 0")
            .is_err());
    }

    #[test]
    fn cli_landuseentropy_reports_city15_score() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "LandUseEntropy");
        assert!(message.contains("LandUseEntropy"), "{message}");
        assert!(message.contains("shannon_entropy="), "{message}");
        assert!(message.contains("jobs_housing_ratio="), "{message}");
        assert!(message.contains("net_far="), "{message}");
        assert!(message.contains("green_per_capita_m2="), "{message}");
        assert!(message.contains("city15_score="), "{message}");
        assert_eq!(doc.meshes.len(), 0);
        assert_eq!(doc.curves.len(), 0);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "land_use_entropy 60000 20000 30000 12000 20000 150000");
        assert!(alias_message.contains("LandUseEntropy"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 0);

        assert!(SceneDoc::default()
            .apply_command("LandUseEntropy 45000 18000 24000 9000 16000 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("LandUseEntropy -100")
            .is_err());
    }

    #[test]
    fn cli_todmasterplan_builds_district_and_greenways() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TodMasterplan");
        assert!(message.contains("TodMasterplan"), "{message}");
        assert!(message.contains("achieved_far="), "{message}");
        assert!(message.contains("city15_score="), "{message}");
        assert!(message.contains("pct_within_10min="), "{message}");
        assert!(message.contains("total_gfa_m2="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "tod_masterplan 480 360 3.5 8 6 0.25");
        assert!(alias_message.contains("TodMasterplan"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("TodMasterplan 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TodMasterplan 360 280 3.2 6 4 0.9")
            .is_err());
    }

    #[test]
    fn cli_transitcorridor_builds_blocks_and_stations() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TransitCorridor");
        assert!(message.contains("TransitCorridor"), "{message}");
        assert!(message.contains("station_count="), "{message}");
        assert!(message.contains("mean_walk_min="), "{message}");
        assert!(message.contains("total_gfa_m2="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "transit_corridor 480 200 120 22 28");
        assert!(alias_message.contains("TransitCorridor"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("TransitCorridor 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TransitCorridor 320 140 0")
            .is_err());
    }

    #[test]
    fn cli_adaptiveshading_builds_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "AdaptiveShading");
        assert!(message.contains("AdaptiveShading"), "{message}");
        assert!(message.contains("louvers="), "{message}");
        assert!(message.contains("unshaded_shgc_kw="), "{message}");
        assert!(message.contains("shaded_shgc_kw="), "{message}");
        assert!(message.contains("cooling_savings_pct="), "{message}");
        assert!(message.contains("daylight_autonomy_pct="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());
        assert_eq!(doc.curves.len(), 0);

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "adaptive_shading 60 40 14 10 45 160 600");
        assert!(alias_message.contains("AdaptiveShading"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);

        assert!(SceneDoc::default().apply_command("AdaptiveShading 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("AdaptiveShading 48 36 12 9 0")
            .is_err());
    }

    #[test]
    fn cli_robotictoolpath_builds_toolpaths() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "RoboticToolpath");
        assert!(message.contains("RoboticToolpath"), "{message}");
        assert!(message.contains("joint_count="), "{message}");
        assert!(message.contains("total_cut_length_m="), "{message}");
        assert!(message.contains("cycle_time_min="), "{message}");
        assert!(message.contains("waste_ratio_pct="), "{message}");
        assert!(message.contains("toolpaths="), "{message}");
        assert_eq!(doc.meshes.len(), 0);
        assert_eq!(doc.curves.len(), 16);
        assert!(doc.curves.iter().all(|c| c.points.len() >= 2));

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "robotic_toolpath 24 10 0.4 5 80");
        assert!(alias_message.contains("RoboticToolpath"), "{alias_message}");
        assert_eq!(alias_doc.curves.len(), 20);

        assert!(SceneDoc::default().apply_command("RoboticToolpath 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("RoboticToolpath 18 8 0.32 4.5 0")
            .is_err());
    }

    #[test]
    fn cli_kineticorigamifacade_builds_facade_and_rays() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "KineticOrigamiFacade");
        assert!(message.contains("KineticOrigamiFacade"), "{message}");
        assert!(message.contains("panel_count="), "{message}");
        assert!(message.contains("cooling_savings_pct="), "{message}");
        assert!(message.contains("mean_aperture_ratio="), "{message}");
        assert!(message.contains("sun_rays="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "kinetic_origami_facade 50 32 12 8 40 160");
        assert!(alias_message.contains("KineticOrigamiFacade"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("KineticOrigamiFacade 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("KineticOrigamiFacade 42 28 10 7 0")
            .is_err());
    }

    #[test]
    fn cli_robotictimberpavilion_builds_shell_and_toolpaths() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "RoboticTimberPavilion");
        assert!(message.contains("RoboticTimberPavilion"), "{message}");
        assert!(message.contains("cassette_count="), "{message}");
        assert!(message.contains("total_cut_length_m="), "{message}");
        assert!(message.contains("timber_volume_m3="), "{message}");
        assert!(message.contains("toolpaths="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 48);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "robotic_timber_pavilion 26 18 6.5 5 14");
        assert!(alias_message.contains("RoboticTimberPavilion"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert_eq!(alias_doc.curves.len(), 70);

        assert!(SceneDoc::default().apply_command("RoboticTimberPavilion 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("RoboticTimberPavilion 22 16 0")
            .is_err());
    }

    #[test]
    fn cli_unknown_command_lists_research_commands() {
        let err = SceneDoc::default()
            .apply_command("BogusResearchCommand")
            .unwrap_err();
        assert!(err.contains("UnaAnalyze"), "{err}");
        assert!(err.contains("CommercialCluster"), "{err}");
        assert!(err.contains("OptimizeCluster"), "{err}");
        assert!(err.contains("SpaceSyntaxVGA"), "{err}");
        assert!(err.contains("CommercialFloorplan"), "{err}");
        assert!(err.contains("SolarRadiation"), "{err}");
        assert!(err.contains("WindCanyon"), "{err}");
        assert!(err.contains("SolarCourtyard"), "{err}");
        assert!(err.contains("EgressAnalyze"), "{err}");
        assert!(err.contains("DaylightDepth"), "{err}");
        assert!(err.contains("TowerCorePlan"), "{err}");
        assert!(err.contains("ParkingLayout"), "{err}");
        assert!(err.contains("AdaptiveShading"), "{err}");
        assert!(err.contains("RoboticToolpath"), "{err}");
        assert!(err.contains("KineticOrigamiFacade"), "{err}");
        assert!(err.contains("RoboticTimberPavilion"), "{err}");
        assert!(err.contains("SocialForceCrowd"), "{err}");
        assert!(err.contains("FruinLosAudit"), "{err}");
        assert!(err.contains("TransitConcourse"), "{err}");
        assert!(err.contains("StadiumVomitory"), "{err}");
    }

    #[test]
    fn cli_socialforcecrowd_builds_heatmap_and_trajectories() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SocialForceCrowd");
        assert!(message.contains("SocialForceCrowd"), "{message}");
        assert!(message.contains("peak_density_p_m2="), "{message}");
        assert!(message.contains("mean_speed_mps="), "{message}");
        assert!(message.contains("evacuation_time_s="), "{message}");
        assert!(message.contains("fruin_los_grade="), "{message}");
        assert!(message.contains("trajectories="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 12);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "social_force_crowd 48 30 80 5 60");
        assert!(alias_message.contains("SocialForceCrowd"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert_eq!(alias_doc.curves.len(), 12);

        assert!(SceneDoc::default().apply_command("SocialForceCrowd 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("SocialForceCrowd 40 24 60 4 0")
            .is_err());
    }

    #[test]
    fn cli_fruinlosaudit_reports_density_and_clearance() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "FruinLosAudit");
        assert!(message.contains("FruinLosAudit"), "{message}");
        assert!(message.contains("density_p_m2="), "{message}");
        assert!(message.contains("specific_flow_p_m_min="), "{message}");
        assert!(message.contains("clearance_time_min="), "{message}");
        assert!(message.contains("fruin_los_code="), "{message}");
        assert!(message.contains("nfpa130_compliant="), "{message}");
        assert_eq!(doc.meshes.len(), 0);
        assert_eq!(doc.curves.len(), 0);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "fruin_los_audit 2000 8 5 2.4 3000");
        assert!(alias_message.contains("FruinLosAudit"), "{alias_message}");
        assert!(alias_message.contains("occupants=2000"), "{alias_message}");

        assert!(SceneDoc::default().apply_command("FruinLosAudit 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("FruinLosAudit 1800 0")
            .is_err());
    }

    #[test]
    fn cli_transitconcourse_builds_hub_and_trajectories() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TransitConcourse");
        assert!(message.contains("TransitConcourse"), "{message}");
        assert!(message.contains("peak_density_p_m2="), "{message}");
        assert!(message.contains("evacuation_time_s="), "{message}");
        assert!(message.contains("fruin_los_grade="), "{message}");
        assert!(message.contains("trajectories="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 12);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "transit_concourse 80 40 14 8 90");
        assert!(alias_message.contains("TransitConcourse"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert_eq!(alias_doc.curves.len(), 12);

        assert!(SceneDoc::default().apply_command("TransitConcourse 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TransitConcourse 64 32 0")
            .is_err());
    }

    #[test]
    fn cli_stadiumvomitory_builds_bowl_and_flow_paths() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "StadiumVomitory");
        assert!(message.contains("StadiumVomitory"), "{message}");
        assert!(message.contains("clearance_time_min="), "{message}");
        assert!(message.contains("peak_density_p_m2="), "{message}");
        assert!(message.contains("seat_count="), "{message}");
        assert!(message.contains("flow_paths="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 8);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "stadium_vomitory 60 30 6 10 8000");
        assert!(alias_message.contains("StadiumVomitory"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert_eq!(alias_doc.curves.len(), 10);

        assert!(SceneDoc::default().apply_command("StadiumVomitory 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("StadiumVomitory 48 24 10 8 0")
            .is_err());
    }

}

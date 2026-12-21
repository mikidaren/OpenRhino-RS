//! Rhino text command parsing and execution for `SceneDoc`.

use std::collections::{BTreeMap, HashMap};

use tomo_geom::{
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
use tomo_geom::arch_engineering_v9::{
    code_stair_run_mesh, cross_section_properties_2d, curve_boolean_2d, curve_offset_2d_miter,
    shadow_cast_polygons, CurveBool2DOp,
};
use tomo_geom::microclimate_v9::{
    compute_solar_radiation_grid, compute_wind_canyon, generate_solar_courtyard,
    generate_wind_streamlines,
};
use tomo_geom::building_code_v9::{
    compute_daylight_depth, compute_egress_dijkstra, generate_core_floorplan,
    generate_parking_layout,
};
use tomo_geom::structural_v9::{
    compute_embodied_carbon_lca, compute_truss_fea_3d,
    generate_funicular_vault_shell, generate_timber_gridshell, generate_topo_opt_cantilever,
};
use tomo_geom::acoustics_v9::{
    compute_auditorium_raytrace, compute_sabine_eyring_rt60, generate_acoustic_canopy_array,
    generate_concert_hall_shell,
};
use tomo_geom::urban_15min_v9::{
    compute_isochrone_walkshed, compute_land_use_entropy, generate_tod_district_masterplan,
    generate_transit_corridor_blocks,
};
use tomo_geom::adaptive_facade_v9::{
    compute_adaptive_shading_solar, compute_robotic_timber_toolpath, generate_kinetic_origami_facade,
    generate_robotic_timber_pavilion,
};
use tomo_geom::crowd_pedsim_v9::{
    compute_fruin_los_audit, compute_social_force_crowd, generate_stadium_vomitory_bowl,
    generate_transit_concourse_hub,
};
use tomo_geom::solar_and_data_v9::compute_solar_position;
use tomo_geom::space_syntax_v9::{compute_vga_analysis, generate_commercial_floorplan};
use tomo_geom::una_urban_v9::{
    generate_commercial_cluster, optimize_commercial_cluster_pareto, una_betweenness,
    una_closeness_and_straightness, una_gravity_all, una_reach_all, UnaNetwork,
};
use tomo_geom::form_finding_v9::{
    daylight_sky_view_factor, space_frame_truss_mesh, tensile_membrane_relax,
    tpms_minimal_surface_mesh, viewshed_isovist_2d, TpmsKind,
};
use tomo_geom::parametric_arch_v9::{
    attractor_field_weights, convex_hull_3d, delaunay_triangulation_2d, diagrid_frame_mesh,
    geodesic_dome_mesh, hex_grid_curves, marching_squares_isolines, mesh_voxel_remesh,
    shortest_path_on_mesh, solar_incidence_analysis, spiral_stair_mesh, voronoi_cells_2d,
    waffle_ribs_from_mesh,
};
use tomo_geom::drafting_r6::{
    contour_meshes, export_make2d_dxf, export_make2d_svg, make_2d_projection, section_meshes,
    silhouette_edges, Make2DView,
};
use tomo_geom::solid_edit_r6::*;
use tomo_nurbs::{
    elmo_rebuild_curve, global_edge_continuity, inflate_curve_2d, nurbs_catenary, nurbs_dev_loft,
    nurbs_drape_surface, nurbs_extract_isocurve, nurbs_hyperbola, nurbs_parabola, nurbs_paraboloid,
    nurbs_contour_surface, nurbs_project_curve_to_surface, nurbs_pull_curve_to_surface,
    nurbs_surface_surface_intersect, nurbs_truncated_pyramid,
    nurbs_tween_surfaces, nurbs_variable_fillet_srf, stretch_curve, BrepFace, BrepSolid,
    ControlPoint, NurbsCurve, NurbsSurface, TweenSurfaces, VariableFilletSrf,
};
use tomo_nurbs::ssi_unroll::nurbs_unroll_developable as nurbs_unroll_developable_ssi;
use tomo_subd::{
    crease_edges, delete_face, quad_remesh_trimesh, remove_all_creases, scale_face, subd_ellipsoid,
    subd_knife_cut, subd_multipipe, subd_radiate, subd_soft_transform, subd_sweep2,
    subd_truncated_cone, subdivide_cage, SubDMesh,
};
use serde_json::{json, Value};

use tomo_blueprint::{evaluate_graph, import_gh_file};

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
            "box" => self.apply_primitives(parsed),
            "cylinder" | "cyl" => self.apply_primitives(parsed),
            "sphere" => self.apply_primitives(parsed),
            "cone" => self.apply_primitives(parsed),
            "torus" => self.apply_primitives(parsed),
            "plane" => self.apply_primitives(parsed),
            "rectangle" | "rect" => self.apply_curves(parsed),
            "circle" => self.apply_curves(parsed),
            "line" => self.apply_curves(parsed),
            "extrudecrv" | "extrudecurve" | "extrude_crv" | "extrude" => self.apply_surfaces(parsed),
            "pipe" => self.apply_surfaces(parsed),
            "beam" => self.apply_primitives(parsed),
            "arcplane" | "arc_plane" => self.apply_curves(parsed),
            "sweeprect" | "sweep_rect" => self.apply_surfaces(parsed),
            "arraypolar" | "array_polar" => self.apply_transforms(parsed),
            "arraylinear" | "array_linear" => self.apply_transforms(parsed),
            "duplicate" | "copy" => self.apply_transforms(parsed),
            "move" | "translate" => self.apply_transforms(parsed),
            "rotate" | "rot" | "rotate3d" => self.apply_transforms(parsed),
            "scale" => self.apply_transforms(parsed),
            "mirror" | "flip" => self.apply_transforms(parsed),
            "pushpull" | "push_pull" => self.apply_surfaces(parsed),
            "inset" => self.apply_surfaces(parsed),
            "subdbox" | "subd_box" => self.apply_subd(parsed),
            "subdsphere" | "subd_sphere" => self.apply_subd(parsed),
            "subdcylinder" | "subd_cylinder" | "subdcyl" => self.apply_subd(parsed),
            "subdtorus" | "subd_torus" => self.apply_subd(parsed),
            "subdplane" | "subd_plane" => self.apply_subd(parsed),
            "subdsubdivide" | "subd_subdivide" => self.apply_subd(parsed),
            "subdextrude" | "subd_extrude" => self.apply_subd(parsed),
            "subdinset" | "subd_inset" => self.apply_subd(parsed),
            "subdcrease" | "subd_crease" | "crease" => self.apply_subd(parsed),
            "subdremovecrease" | "subd_remove_crease" | "removecrease" | "remove_crease" => self.apply_subd(parsed),
            "subdscaleface" | "subd_scale_face" | "scaleface" | "scale_face" => self.apply_subd(parsed),
            "subddeleteface" | "subd_delete_face" | "deleteface" | "delete_face" => self.apply_subd(parsed),
            "subdreflect" | "subd_reflect" => self.apply_subd(parsed),
            "subdtab" | "subd_tab" | "togglesubd" | "toggle_subd" => self.apply_subd(parsed),
            "tonurbs" | "to_nurbs" | "subdtonurbs" => self.apply_subd(parsed),
            "booleanunion" | "union" | "csgunion" | "meshbooleanunion" | "mesh_boolean_union" => self.apply_solids_booleans(parsed),
            "booleandifference" | "diff" | "subtract" | "csgdiff" | "meshbooleandifference"
            | "mesh_boolean_difference" => self.apply_solids_booleans(parsed),
            "booleanintersection" | "intersect" | "csgintersect" | "meshbooleanintersection"
            | "mesh_boolean_intersection" => self.apply_solids_booleans(parsed),
            "filletedge" | "fillet_edge" | "fillet" => self.apply_solids_booleans(parsed),
            "chamferedge" | "chamfer_edge" | "chamfer" => self.apply_solids_booleans(parsed),
            "shell" | "shellsolid" | "shell_solid" => self.apply_solids_booleans(parsed),
            "wirecut" | "wire_cut" => self.apply_solids_booleans(parsed),
            "booleansplit" | "boolean_split" => self.apply_solids_booleans(parsed),
            "cap" | "capholes" | "cap_holes" => self.apply_solids_booleans(parsed),
            "mergecoplanar" | "merge_coplanar" | "mergeallcoplanarfaces" | "mergefaces"
            | "merge_faces" => self.apply_solids_booleans(parsed),
            "sliceplane" | "splitplane" | "clipplane" => self.apply_solids_booleans(parsed),
            "setmaterial" | "material" | "pbr" => self.apply_document_selection(parsed),
            "selall" | "sel_all" | "selectall" | "select_all" => self.apply_document_selection(parsed),
            "selcrv" | "sel_crv" | "selcurves" | "sel_curves" => self.apply_document_selection(parsed),
            "sellayer" | "sel_layer" => self.apply_document_selection(parsed),
            "selname" | "sel_name" => self.apply_document_selection(parsed),
            "group" => self.apply_document_selection(parsed),
            "ungroup" => self.apply_document_selection(parsed),
            "block" => self.apply_exchange_bim(parsed),
            "insert" | "insertblock" | "insert_block" => self.apply_exchange_bim(parsed),
            "explodeblock" | "explode_block" | "explode" => self.apply_exchange_bim(parsed),
            "cplane" | "c_plane" => self.apply_document_selection(parsed),
            "hide" => self.apply_document_selection(parsed),
            "show" => self.apply_document_selection(parsed),
            "isolate" => self.apply_document_selection(parsed),
            "lock" => self.apply_document_selection(parsed),
            "unlock" => self.apply_document_selection(parsed),
            "layer" | "layers" => self.apply_document_selection(parsed),
            "what" | "info" => self.apply_document_selection(parsed),
            "clear" => self.apply_document_selection(parsed),
            "contour" => self.apply_drafting_section(parsed),
            "section" => self.apply_drafting_section(parsed),
            "silhouette" => self.apply_drafting_section(parsed),
            "shrinkwrap" | "shrink_wrap" => self.apply_solids_booleans(parsed),
            "quadremesh" | "quad_remesh" => self.apply_subd(parsed),
            "multipipe" | "multi_pipe" | "subdmultipipe" | "subd_multipipe" => self.apply_subd(parsed),
            "knife" | "knifecut" | "knife_cut" | "subdknife" | "subd_knife" | "subdknifecut" | "subd_knife_cut" => self.apply_subd(parsed),
            "softtransform" | "soft_transform" | "subdsofttransform" | "subd_soft_transform" => self.apply_subd(parsed),
            "elmo" => self.apply_curves(parsed),
            "inflatecrv" | "inflate_crv" | "inflatecurve" | "inflate_curve" => self.apply_curves(parsed),
            "stretchcrv" | "stretch_crv" | "stretchcurve" | "stretch_curve" => self.apply_curves(parsed),
            "project" | "projecttosrf" | "project_to_srf" => self.apply_surfaces(parsed),
            "pull" | "pulltosrf" | "pull_to_srf" => self.apply_surfaces(parsed),
            "extractisocurve" | "extract_isocurve" | "isocurve" => self.apply_surfaces(parsed),
            "globaledgecontinuity" | "global_edge_continuity" => self.apply_surfaces(parsed),
            "clash" => self.apply_analysis_geometry(parsed),
            "hydrostatics" => self.apply_analysis_geometry(parsed),
            "maelstrom" => self.apply_transforms(parsed),
            "catenary" => self.apply_curves(parsed),
            "parabola" => self.apply_curves(parsed),
            "hyperbola" => self.apply_curves(parsed),
            "drape" => self.apply_surfaces(parsed),
            "devloft" | "dev_loft" => self.apply_surfaces(parsed),
            "paraboloid" => self.apply_primitives(parsed),
            "truncatedpyramid" | "truncated_pyramid" => self.apply_primitives(parsed),
            "subdellipsoid" | "subd_ellipsoid" => self.apply_subd(parsed),
            "subdtruncatedcone" | "subd_truncated_cone" => self.apply_subd(parsed),
            "sweep2subd" | "sweep2_subd" | "sweep2" => self.apply_subd(parsed),
            "radiate" | "subdradiate" | "subd_radiate" => self.apply_subd(parsed),
            "tweensurfaces" | "tween_surfaces" | "tween" => self.apply_surfaces(parsed),
            "variablefillet" | "variable_fillet" | "variablefilletsrf" | "variable_fillet_srf" => self.apply_surfaces(parsed),
            "intersectsrf" | "intersect_srf" => self.apply_surfaces(parsed),
            "unrollsrf" | "unroll_srf" => self.apply_surfaces(parsed),
            "contournurbs" | "contour_nurbs" => self.apply_surfaces(parsed),
            "clippingdrawing" | "clipping_drawing" => self.apply_drafting_section(parsed),
            "make2d" => self.apply_drafting_section(parsed),
            "voronoi2d" | "voronoi_2d" | "voronoi-2d" | "voronoi" => self.apply_analysis_geometry(parsed),
            "delaunaymesh" | "delaunay_mesh" | "delaunay" => self.apply_analysis_geometry(parsed),
            "convexhull" | "convex_hull" | "convexhull3d" | "convex_hull_3d" => self.apply_analysis_geometry(parsed),
            "unaanalyze" | "una_analyze" | "una" => self.apply_analysis_urban(parsed),
            "commercialcluster" | "commercial_cluster" => self.apply_analysis_urban(parsed),
            "optimizecluster" | "optimize_cluster" => self.apply_analysis_urban(parsed),
            "spacesyntaxvga" | "space_syntax_vga" | "spacesyntax" | "vga" => self.apply_analysis_urban(parsed),
            "commercialfloorplan" | "commercial_floorplan" => self.apply_analysis_urban(parsed),
            "solarradiation" | "solar_radiation" => self.apply_analysis_environment(parsed),
            "windcanyon" | "wind_canyon" => self.apply_analysis_environment(parsed),
            "solarcourtyard" | "solar_courtyard" => self.apply_analysis_environment(parsed),
            "egressanalyze" | "egress_analyze" => self.apply_analysis_environment(parsed),
            "daylightdepth" | "daylight_depth" => self.apply_analysis_environment(parsed),
            "towercoreplan" | "tower_core_plan" | "corefloorplan" => self.apply_analysis_environment(parsed),
            "parkinglayout" | "parking_layout" => self.apply_analysis_environment(parsed),
            "trussfea" | "truss_fea" => self.apply_analysis_structural(parsed),
            "funicularvault" | "funicular_vault" => self.apply_analysis_structural(parsed),
            "timbergridshell" | "timber_gridshell" => self.apply_analysis_structural(parsed),
            "topooptcantilever" | "topo_opt_cantilever" => self.apply_analysis_structural(parsed),
            "embodiedcarbon" | "embodied_carbon" => self.apply_analysis_structural(parsed),
            "sabinert60" | "sabine_rt60" => self.apply_analysis_structural(parsed),
            "auditoriumraytrace" | "auditorium_raytrace" => self.apply_analysis_structural(parsed),
            "concerthall" | "concert_hall" => self.apply_analysis_structural(parsed),
            "acousticcanopy" | "acoustic_canopy" => self.apply_analysis_structural(parsed),
            "walkshedisochrone" | "walkshed_isochrone" => self.apply_analysis_urban(parsed),
            "landuseentropy" | "land_use_entropy" => self.apply_analysis_urban(parsed),
            "todmasterplan" | "tod_masterplan" => self.apply_analysis_urban(parsed),
            "transitcorridor" | "transit_corridor" => self.apply_analysis_urban(parsed),
            "adaptiveshading" | "adaptive_shading" => self.apply_architecture_fabrication(parsed),
            "robotictoolpath" | "robotic_toolpath" => self.apply_architecture_fabrication(parsed),
            "kineticorigamifacade" | "kinetic_origami_facade" => self.apply_architecture_fabrication(parsed),
            "robotictimberpavilion" | "robotic_timber_pavilion" => self.apply_architecture_fabrication(parsed),
            "socialforcecrowd" | "social_force_crowd" => self.apply_architecture_fabrication(parsed),
            "fruinlosaudit" | "fruin_los_audit" => self.apply_architecture_fabrication(parsed),
            "transitconcourse" | "transit_concourse" | "transitconcoursehub"
            | "transit_concourse_hub" => self.apply_architecture_fabrication(parsed),
            "stadiumvomitory" | "stadium_vomitory" | "stadiumvomitorybowl"
            | "stadium_vomitory_bowl" => self.apply_architecture_fabrication(parsed),
            "diagrid" => self.apply_architecture_fabrication(parsed),
            "waffle" => self.apply_architecture_fabrication(parsed),
            "geodesicdome" | "geodesic_dome" => self.apply_architecture_fabrication(parsed),
            "hexgrid" | "hex_grid" => self.apply_architecture_fabrication(parsed),
            "spiralstair" | "spiral_stair" => self.apply_architecture_fabrication(parsed),
            "nest2d" | "nest_2d" | "nest" => self.apply_architecture_fabrication(parsed),
            "checkmesh" | "check_mesh" => self.apply_solids_booleans(parsed),
            "fillmeshholes" | "fill_mesh_holes" | "fillholes" | "fill_holes" => self.apply_solids_booleans(parsed),
            "taubinsmooth" | "taubin_smooth" | "taubin" => self.apply_solids_booleans(parsed),
            "offsetmeshsolid" | "offset_mesh_solid" | "offsetmesh" | "offset_mesh" => self.apply_solids_booleans(parsed),
            "voxelmassing" | "voxel_massing" | "voxelremesh" | "voxel_remesh" => self.apply_solids_booleans(parsed),
            "solaranalysis" | "solar_analysis" | "solar" => self.apply_analysis_environment(parsed),
            "shortpath" | "short_path" | "shortestpath" | "shortest_path" => self.apply_analysis_geometry(parsed),
            "isolines" | "isoline" | "marching_squares" | "marchingsquares" => self.apply_analysis_geometry(parsed),
            "attractorfield" | "attractor_field" => self.apply_analysis_geometry(parsed),
            "curveboolean2d" | "curve_boolean_2d" | "curveboolean" => self.apply_curves(parsed),
            "offsetmiter2d" | "offset_miter_2d" | "offset2dmiter" => self.apply_curves(parsed),
            "sectionprops2d" | "section_props_2d" | "sectionprops" => self.apply_drafting_section(parsed),
            "shadowstudy" | "shadow_study" => self.apply_analysis_environment(parsed),
            "codestairrun" | "code_stair_run" | "codestair" => self.apply_architecture_fabrication(parsed),
            "sunposition" | "sun_position" => self.apply_analysis_environment(parsed),
            "minimalsurface" | "minimal_surface" | "tpms" => self.apply_surfaces(parsed),
            "tensilecanopy" | "tensile_canopy" | "tensilemembrane" => self.apply_surfaces(parsed),
            "spaceframe" | "space_frame" => self.apply_architecture_fabrication(parsed),
            "isovist" | "viewshed" => self.apply_analysis_environment(parsed),
            "daylightfactor" | "daylight_factor" | "skyviewfactor" => self.apply_analysis_environment(parsed),
            "importgh" | "import_gh" | "ghimport" => self.apply_exchange_bim(parsed),
            "scale1d" | "scale_1d" => self.apply_transforms(parsed),
            "planarsrf" | "planar_srf" => self.apply_surfaces(parsed),
            "sellast" | "sel_last" | "selectlast" => self.apply_document_selection(parsed),
            "undo" => self.apply_document_selection(parsed),
            "extend" | "extendcrv" | "extend_curve" => self.apply_curves(parsed),
            "arraycrv" | "array_crv" | "arraycurve" | "array_curve" => self.apply_transforms(parsed),
            "setpt" | "set_pt" => self.apply_transforms(parsed),
            "zoomextents"
            | "zoomextentsall"
            | "zoomextents_all"
            | "zoomselectedall"
            | "zoomselected"
            | "zoomtarget"
            | "zoom" => self.apply_document_selection(parsed),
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

mod primitives;
mod curves;
mod surfaces;
mod solids_booleans;
mod transforms;
mod subd;
mod drafting_section;
mod exchange_bim;
mod document_selection;
mod analysis_urban;
mod analysis_environment;
mod analysis_structural;
mod architecture_fabrication;
mod analysis_geometry;
mod parsing;
mod architecture_parameters;
mod solid_arguments;
mod transform_arguments;
use parsing::*;
use architecture_parameters::*;
use solid_arguments::*;
use transform_arguments::*;
// Preserve the original command module path for callers.
#[allow(unused_imports)]
pub use parsing::rhino_alias_target;

#[cfg(test)]
mod tests;

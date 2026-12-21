//! Solids booleans command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_solids_booleans(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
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
                let (outside, inside) = super::super::boolean_split::certified_box_split(mesh_a, mesh_b)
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

            _ => unreachable!("internal command route mismatch"),
        }
    }
}

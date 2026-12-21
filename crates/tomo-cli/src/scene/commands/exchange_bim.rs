//! Exchange bim command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_exchange_bim(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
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

            _ => unreachable!("internal command route mismatch"),
        }
    }
}

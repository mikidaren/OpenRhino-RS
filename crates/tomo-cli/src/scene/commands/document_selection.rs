//! Document selection command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_document_selection(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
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

            _ => unreachable!("internal command route mismatch"),
        }
    }
}

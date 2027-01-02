//! Graph execution and control-flow dispatch.
use super::*;

impl<'a> Evaluator<'a> {
    fn append_exec_targets(&self, from_node: &str, from_pin: &str, targets: &mut Vec<String>) {
        let key = (from_node.to_string(), from_pin.to_string());
        if let Some(children) = self.outgoing.get(&key) {
            targets.extend(children.iter().cloned());
        }
    }

    /// Execute the same depth-first order as the original recursive dispatch,
    /// without a global step quota or the native/WASM call stack as a graph-size limit.
    /// Only revisiting a node on the *active* path is a cycle; revisiting a completed
    /// node via another branch is valid exec fan-in and must execute it again.
    fn exec_node(&mut self, root: &str) {
        enum Frame {
            Enter(String),
            Leave { node: String, started: Option<Instant> },
        }
        let mut pending = vec![Frame::Enter(root.to_owned())];
        let mut active = HashSet::new();
        while let Some(frame) = pending.pop() {
            match frame {
                Frame::Enter(node) => {
                    if !active.insert(node.clone()) {
                        self.diagnose(
                            Some(&node),
                            "error",
                            format!("Exec cycle detected at node '{node}'."),
                        );
                        continue;
                    }
                    let (targets, started) = self.dispatch_exec_node(&node);
                    pending.push(Frame::Leave { node, started });
                    pending.extend(targets.into_iter().rev().map(Frame::Enter));
                }
                Frame::Leave { node, started } => {
                    active.remove(&node);
                    if let Some(started) = started {
                        self.timings.push(NodeTiming {
                            node_id: node,
                            duration_us: u64::try_from(started.elapsed().as_micros())
                                .unwrap_or(u64::MAX),
                        });
                    }
                }
            }
        }
    }

    // Return children in the saved wire order. The explicit stack performs all
    // further dispatch; timings are finalized on leave to preserve postorder.
    fn dispatch_exec_node(&mut self, node_id: &str) -> (Vec<String>, Option<Instant>) {
        let mut targets = Vec::new();
        let node = match self.node_clone(node_id) {
            Some(n) => n,
            None => {
                self.diagnose(
                    Some(node_id),
                    "error",
                    format!("Exec wire references missing node '{node_id}'."),
                );
                return (targets, None);
            }
        };

        if self.unavailable_expression_dependencies.contains(node_id) {
            self.diagnose(Some(node_id), "error", "A Scalar Expression dependency is unavailable; this operation was skipped.".into());
            // Output operations normally continue their exec chain. An
            // independent later output must not be dropped along with this one.
            if matches!(node.kind.as_str(), "output.viewport" | "output.nurbs_brep" | "output.curve_preview" | "output.export_step") {
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            return (targets, None);
        }

        let started = Instant::now();
        match node.kind.as_str() {
            "event.on_build" => {
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            "flow.sequence" => {
                for pin in ["then_0", "then_1", "then_2"] {
                    self.append_exec_targets(&node.id, pin, &mut targets);
                }
            }
            "flow.branch" => {
                let condition = self.in_bool(&node, "condition");
                if condition {
                    self.append_exec_targets(&node.id, "true_exec", &mut targets);
                } else {
                    self.append_exec_targets(&node.id, "false_exec", &mut targets);
                }
            }
            "output.viewport" => {
                self.execute_viewport_dispatch(&node);
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            "output.nurbs_brep" => {
                self.execute_nurbs_brep(&node);
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            "output.curve_preview" => {
                let value = self.resolve_input(&node, "curve");
                let entries: Vec<PinValue> = match value {
                    PinValue::Curve(curve) => vec![PinValue::Curve(curve)],
                    PinValue::CurveList(list) => list.into_iter().map(PinValue::Curve).collect(),
                    PinValue::NurbsCurve(curve) => vec![PinValue::NurbsCurve(curve)],
                    _ => Vec::new(),
                };
                let mut pushed = false;
                for entry in entries {
                    match entry {
                        PinValue::Curve(curve) => {
                            if !curve.points.is_empty() {
                                // First-class passthrough: the preview also
                                // carries the exact NURBS representation.
                                if let Some(nurbs) =
                                    pin_as_nurbs_curve(&PinValue::Curve(curve.clone()))
                                {
                                    self.nurbs_curves.push(nurbs);
                                }
                                self.curves.push(curve);
                                pushed = true;
                            }
                        }
                        PinValue::NurbsCurve(curve) => {
                            if curve.control_points.is_empty() {
                                continue;
                            }
                            self.curves.push(nurbs_curve_to_curve(&curve, 64));
                            self.nurbs_curves.push(curve);
                            pushed = true;
                        }
                        _ => {}
                    }
                }
                if !pushed {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "output.curve_preview expected a non-empty Curve input.".to_string(),
                    );
                }
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            "output.export_step" => {
                let path = self.in_string(&node, "path");
                if path.trim().is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "output.export_step received an empty path.".to_string(),
                    );
                } else {
                    self.step_export_path = Some(path);
                }
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            // Retired legacy node (removed from the visible catalog):
            // no-op passthrough for old graphs — downstream exec still
            // runs, but no sync is ever requested.
            "freecad.sync" => {
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            "input.float_slider"
            | "input.int_slider"
            | "input.bool_toggle"
            | "input.gh_boolean_relay"
            | "input.vec3"
            | "input.plane"
            | "math.add"
            | "math.sub"
            | "math.mul"
            | "math.div"
            | "math.pow"
            | "math.lerp"
            | "math.clamp"
            | "math.remap"
            | "math.sin_cos"
            | "math.make_vec3"
            | "math.break_vec3"
            | "math.construct_domain"
            | "math.deconstruct_domain"
            | "math.graph_mapper"
            | "curve.line"
            | "curve.circle"
            | "curve.rectangle"
            | "curve.polygon"
            | "curve.arc"
            | "curve.helix"
            | "curve.nurbs_wave"
            | "curve.arc_plane"
            | "curve.circle_plane"
            | "curve.rectangle_plane"
            | "curve.polyline"
            | "curve.nurbs_points"
            | "curve.rotate_axis"
            | "solid.box"
            | "solid.cylinder"
            | "solid.sphere"
            | "solid.cone"
            | "solid.torus"
            | "solid.plane"
            | "solid.extrude"
            | "solid.revolve"
            | "solid.pipe"
            | "solid.loft_tower"
            | "solid.beam"
            | "solid.sweep_rect"
            | "solid.loft_sections"
            | "transform.move"
            | "transform.rotate_z"
            | "transform.rotate_axis"
            | "transform.scale"
            | "transform.twist"
            | "transform.bend"
            | "transform.taper"
            | "transform.stretch"
            | "transform.shear"
            | "transform.cage_edit"
            | "transform.linear_array"
            | "transform.polar_array"
            | "transform.mirror"
            | "transform.merge"
            | "list.range"
            | "list.domain_range"
            | "list.series"
            | "list.reverse_float"
            | "list.length"
            | "list.get_float"
            | "list.remap"
            | "list.eval_expr"
            | "list.make_vec3"
            | "list.move_points"
            | "list.cull_bool_points"
            | "list.curve_divide"
            | "list.beams_between"
            | "list.copy_to_points"
            | "list.loft_curve_list"
            | "list.polyline_from_points"
            | "list.nurbs_from_points"
            | "nurbs.cylinder"
            | "nurbs.sphere"
            | "nurbs.torus"
            | "nurbs.revolve"
            | "nurbs.loft"
            | "nurbs.sweep1"
            | "nurbs.extrude"
            | "nurbs.curve_high_degree"
            | "nurbs.crv_2view"
            | "nurbs.blend_curves"
            | "nurbs.rebuild_curve"
            | "nurbs.perp_frames"
            | "nurbs.sweep2"
            | "nurbs.network_srf"
            | "nurbs.blend_srf"
            | "nurbs.planar_trimmed"
            | "nurbs.trim_srf"
            | "nurbs.project_curve"
            | "nurbs.offset_shell"
            | "subd.box"
            | "subd.sphere"
            | "subd.cylinder"
            | "subd.torus"
            | "subd.extrude_box"
            | "subd.to_nurbs_box"
            | "transform.set_color"
            | "panel.shell"
            | "panel.quad_grid"
            | "panel.diagrid"
            | "panel.diagrid_brep"
            | "panel.hex_grid"
            | "panel.louvers"
            | "arch.box_frame"
            | "arch.window_bay"
            | "arch.fluted_pier"
            | "arch.tapered_piloti"
            | "arch.wall_openings"
            | "arch.stair_flight"
            | "arch.extrude_profile"
            | "list.array_2d"
            | "list.collect_curves"
            | "list.collect_curves_dynamic"
            | "list.collect_geometry"
            | "transform.scale_xyz"
            | "solid.chamfer_box"
            | "arch.level_stack"
            | "transform.color_pattern"
            | "material.pbr"
            | "solid.boolean_union"
            | "solid.boolean_difference"
            | "solid.boolean_intersection"
            | "solid.slice_plane"
            | "solid.fillet_edge"
            | "solid.chamfer_edge"
            | "solid.shell"
            | "solid.boolean_split"
            | "solid.ellipsoid"
            | "solid.tcone"
            | "solid.pyramid"
            | "solid.tube"
            | "arch.sweep_profile"
            | "arch.glass_curtain"
            | "block.instance_array"
            | "nurbs.fillet_corner"
            | "nurbs.offset_curve"
            | "nurbs.iso_curve"
            | "nurbs.curvature_sample"
            | "transform.orient"
            | "curve.boolean_2d"
            | "curve.offset_2d_miter"
            | "math.section_props_2d"
            | "curve.shadow_footprint"
            | "solid.code_stair_run"
            | "list.cull_pattern"
            | "list.dispatch"
            | "list.shift"
            | "list.weave"
            | "list.jitter"
            | "list.sub_list"
            | "math.sun_position"
            | "solid.minimal_surface"
            | "solid.tensile_membrane"
            | "solid.space_frame"
            | "solid.louvre_facade"
            | "curve.streamlines_2d"
            | "curve.medial_axis_2d"
            | "math.viewshed_isovist"
            | "math.daylight_factor"
            | "math.una_reach_gravity"
            | "math.una_betweenness"
            | "math.una_closeness_straightness"
            | "math.una_huff_patronage"
            | "solid.commercial_cluster"
            | "math.vga_analysis"
            | "math.axial_analysis"
            | "curve.syntax_agents"
            | "solid.commercial_floorplan"
            | "solid.heatmap_grid" => {
                self.diagnose(
                    Some(&node.id),
                    "warning",
                    format!(
                        "Pure node '{}' ({}) was reached via an exec wire; pure nodes evaluate lazily on demand.",
                        node.id, node.kind
                    ),
                );
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
            other => {
                self.diagnose(
                    Some(&node.id),
                    "error",
                    format!("Unknown node kind '{other}'."),
                );
                self.append_exec_targets(&node.id, "exec", &mut targets);
            }
        }

        (targets, Some(started))
    }

    pub(super) fn run(&mut self) {
        let events: Vec<String> = self
            .graph
            .nodes
            .iter()
            .filter(|n| n.kind == "event.on_build")
            .map(|n| n.id.clone())
            .collect();

        if !events.is_empty() {
            for id in &events {
                self.exec_node(id);
            }
            return;
        }

        // Fallback: execute viewport outputs directly.
        let viewports: Vec<String> = self
            .graph
            .nodes
            .iter()
            .filter(|n| n.kind == "output.viewport" || n.kind == "output.nurbs_brep")
            .map(|n| n.id.clone())
            .collect();
        if !viewports.is_empty() {
            for id in &viewports {
                self.exec_node(id);
            }
            return;
        }

        self.diagnose(
            None,
            "warning",
            "No 'event.on_build' or 'output.viewport' node found; nothing to execute.".to_string(),
        );
    }

}

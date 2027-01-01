//! Native arrays and unary edits. The temporary session is never the document.
use super::*;
use tomo_nurbs::brep::v2::command::EntityIdV2;
use tomo_nurbs::brep::v2::session::session_batch_types::{
    BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2, MAX_BATCH_OUTPUTS,
    MAX_BATCH_TARGETS, MAX_BATCH_WORK,
};

pub(super) struct Produced {
    pub(super) bodies: Vec<BrepBodyV2>,
    pub(super) branches: Option<Vec<ExactPreviewBranch>>,
}

pub(super) fn source(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<Produced> {
    let matched = matched_operand(r, n)?;
    let mut bodies = Vec::new();
    let mut branches = None;
    if let Some(matched) = matched {
        if matched.len() > MAX_EXACT_BLUEPRINT_BODIES {
            return Err(bad(&n.id, "native geometry input exceeds document import capacity"));
        }
        branches = matched.tree_branches();
        for i in 0..matched.len() {
            bodies.push(matched.body(r, i, BodyId(format!("array:source:{i}")))?);
        }
    } else {
        bodies.push(r.operand_body(n, "geometry")?);
        bodies[0].id = BodyId("array:source:0".into());
    }
    Ok(Produced { bodies, branches })
}

fn count(r: &mut Resolution<'_>, n: &NodeInstance, pin: &str) -> Result<usize> {
    r.input(n, pin, PinType::Int)?
        .as_i64()
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&v| v > 0)
        .ok_or_else(|| bad(&n.id, format!("{pin} must be a positive count")))
}

fn checked_size(n: &NodeInstance, source: usize, stations: usize) -> Result<usize> {
    source
        .checked_mul(stations)
        .filter(|&v| v <= MAX_EXACT_BLUEPRINT_BODIES)
        .ok_or_else(|| bad(&n.id, "native array exceeds document import capacity"))
}

fn check_station_schedule(n: &NodeInstance, stations: usize) -> Result<()> {
    if stations.saturating_sub(1) > MAX_BATCH_OUTPUTS {
        return Err(bad(&n.id, "array requires more stations than one native station schedule"));
    }
    Ok(())
}

fn source_copy_work(n: &NodeInstance, body: &BrepBodyV2, copies: usize) -> Result<usize> {
    // Existing mixed-batch cost of body-qualified topology allocations.
    [1, body.shells.len(), body.faces.len(), body.loops.len(),
        body.coedges.len(), body.edges.len(), body.vertices.len()]
        .into_iter().try_fold(0usize, |sum, count| sum.checked_add(count))
        .and_then(|count| count.checked_mul(copies))
        .ok_or_else(|| bad(&n.id, "native array work overflow"))
}

fn repeated_branches(
    branches: Option<Vec<ExactPreviewBranch>>,
    stations: usize,
    source_len: usize,
) -> Option<Vec<ExactPreviewBranch>> {
    let branches = branches?;
    Some(
        (0..stations)
            .flat_map(|s| {
                branches.iter().map(move |b| {
                    let mut path = vec![s as i32];
                    path.extend(&b.path);
                    ExactPreviewBranch {
                        path,
                        start: s * source_len + b.start,
                        count: b.count,
                    }
                })
            })
            .collect(),
    )
}

/// Blueprint parameters are ordinary finite model-space numbers. The grid
/// evaluates each station directly from the same authored steps, rather than
/// accumulating moves; the native Translations pattern owns placement and
/// validation of every explicit displacement. This avoids using the strict
/// Dyadic Rectangular intermediate which refuses normal non-dyadic indexed
/// products before the native engineering Move path can certify the bodies.
fn rectangular_displacements(
    n: &NodeInstance,
    counts: [usize; 3],
    steps: [Vec3; 3],
) -> Result<Vec<Vec3>> {
    let mut axes = [Vec3::zero(); 3];
    for i in 0..3 {
        if counts[i] == 1 {
            continue;
        }
        let len = steps[i].length();
        if !len.is_finite() || len <= 0. {
            return Err(bad(&n.id, "active grid step must be finite and nonzero"));
        }
        axes[i] = steps[i] * (1. / len);
        for j in 0..i {
            if counts[j] > 1 && axes[i].dot(axes[j]).abs() > 1e-9 {
                return Err(bad(
                    &n.id,
                    "active rectangular grid steps must be perpendicular",
                ));
            }
        }
    }
    let mut offsets = Vec::with_capacity(counts.iter().product::<usize>() - 1);
    for z in 0..counts[2] {
        for y in 0..counts[1] {
            for x in 0..counts[0] {
                if x == 0 && y == 0 && z == 0 {
                    continue;
                }
                let d = steps[0] * x as f64 + steps[1] * y as f64 + steps[2] * z as f64;
                offsets.push(d);
            }
        }
    }
    Ok(offsets)
}

/// The historic two-axis list uses ordinary model coordinates (X fastest;
/// Y and Z share the row index), and zero counts and coincident stations
/// are meaningful. Use the same exact native Move as Copy To Points rather
/// than the rectangular-pattern restrictions on distinct nonzero stations.
pub(super) fn array2d_merge(r:&mut Resolution<'_>,n:&NodeInstance)->Result<bool>{
    r.input(n,"merge",PinType::Bool)?.as_bool().ok_or_else(||bad(&n.id,"invalid merge flag"))
}
pub(super) fn array2d_output(r:&mut Resolution<'_>,n:&NodeInstance,port:&str)->Result<Produced>{
    if port=="geometry" && !array2d_merge(r,n)?{
        return Ok(Produced{bodies:Vec::new(),branches:None});
    }
    let count=|r:&mut Resolution<'_>,pin:&str|->Result<usize>{
        r.input(n,pin,PinType::Int)?.as_i64().map(|v|v.clamp(0,128) as usize)
            .ok_or_else(||bad(&n.id,format!("invalid {pin}")))
    };
    let nx=count(r,"count_x")?;let ny=count(r,"count_y")?;
    if nx==0||ny==0{return Ok(Produced{bodies:Vec::new(),branches:None});}
    let steps=Vec3::new(r.finite_scalar(n,"step_x")?,r.finite_scalar(n,"step_y")?,r.finite_scalar(n,"step_z")?);
    let input=source(r,n)?;
    let source_len=input.bodies.len();
    let stations=nx*ny;
    let total=checked_size(n,source_len,stations)?;
    let mut bodies=Vec::with_capacity(total);
    for iy in 0..ny{
        for ix in 0..nx{
            // Always evaluate each station directly from the authored steps.
            // Distinct station identities are preserved even at zero offsets.
            let d=Vec3::new(ix as f64*steps.x,iy as f64*steps.y,iy as f64*steps.z);
            for b in &input.bodies{bodies.push(b.moved_in_world(d)?);}
        }
    }
    Ok(Produced{bodies,branches:repeated_branches(input.branches,stations,source_len)})
}

pub(super) fn array(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<Produced> {
    let input = source(r, n)?;
    let source_len = input.bodies.len();
    if n.kind == "list.copy_to_points" {
        let offsets = r.point_column(n, "points")?;
        let total = checked_size(n, source_len, offsets.len())?;
        let mut bodies = Vec::with_capacity(total);
        for station in 0..offsets.len() {
            let offset = offsets
                .item(station)
                .ok_or_else(|| bad(&n.id, "missing offset"))?;
            for body in &input.bodies {
                bodies.push(body.moved_in_world(offset)?);
            }
        }
        return Ok(Produced {
            bodies,
            branches: repeated_branches(input.branches, offsets.len(), source_len),
        });
    }
    let (stations, pattern, identity) = match n.kind.as_str() {
        "transform.linear_array" => {
            let stations = count(r, n, "count")?;
            check_station_schedule(n, stations)?;
            let step = r.point(n, "step")?;
            (
                stations,
                BatchArrayPatternV2::Linear {
                    world_step: step,
                    copies: (stations - 1) as u32,
                },
                step == Vec3::zero(),
            )
        }
        "transform.polar_array" => {
            let stations = count(r, n, "count")?;
            check_station_schedule(n, stations)?;
            let total = r.finite_scalar(n, "total_angle_deg")?;
            let denom = if total.abs() >= 360. - 1e-9 {
                stations
            } else {
                stations.saturating_sub(1).max(1)
            };
            (
                stations,
                BatchArrayPatternV2::PolarAngle {
                    world_pivot: r.point(n, "center")?,
                    world_axis: r.point(n, "axis")?,
                    radians_step: (total / denom as f64).to_radians(),
                    copies: (stations - 1) as u32,
                },
                // Compare the authored angle, not a converted step that
                // could be rounded to zero from a nonzero parameter.
                total == 0.,
            )
        }
        "transform.rectangular_array" => {
            let counts = [
                count(r, n, "count_x")?,
                count(r, n, "count_y")?,
                count(r, n, "count_z")?,
            ];
            let stations = counts.iter().try_fold(1usize, |total, &count| total.checked_mul(count))
                .ok_or_else(|| bad(&n.id, "rectangular station count overflow"))?;
            check_station_schedule(n, stations)?;
            let steps = [
                r.point(n, "step_x")?,
                r.point(n, "step_y")?,
                r.point(n, "step_z")?,
            ];
            let size = checked_size(n, source_len, stations)?;
            let world_displacements = if size == 0 || stations == 1 {
                Vec::new()
            } else {
                rectangular_displacements(n, counts, steps)?
            };
            (
                stations,
                BatchArrayPatternV2::Translations {
                    world_displacements,
                },
                false,
            )
        }
        _ => return Err(bad(&n.id, "unknown native array")),
    };
    let total = checked_size(n, source_len, stations)?;
    let branches = repeated_branches(input.branches, stations, source_len);
    let mut bodies = input.bodies;
    if total == 0 || stations == 1 {
        return Ok(Produced { bodies, branches });
    }
    if identity {
        if let BatchArrayPatternV2::PolarAngle { world_axis, .. } = pattern {
            // Match the existing native polar axis contract. The pivot and
            // axis are already typed finite points from the graph.
            let length = world_axis.length();
            if !length.is_finite() || length <= 1e-12 {
                return Err(bad(&n.id, "polar angle requires a finite pivot and nonzero rotation axis"));
            }
        }
        for body in &bodies {
            if source_copy_work(n, body, stations - 1)? > MAX_BATCH_WORK {
                return Err(bad(&n.id, "one source exceeds native array work for the full station schedule"));
            }
        }
        // These are distinct Blueprint occurrences, not movements in a CAD
        // ArrayBatch. The publishing path assigns each its own BodyId.
        bodies.try_reserve_exact(total - source_len)
            .map_err(|_| bad(&n.id, "array output cannot be allocated"))?;
        for _ in 1..stations {
            bodies.extend_from_within(..source_len);
        }
        return Ok(Produced { bodies, branches });
    }
    // A graph output is an ordered list, not a single kernel command.
    // Partition the source targets, never the authored station schedule.
    // This preserves native direct-linear rounding and polar angles against
    // the original source at every station, including across target groups.
    let copies = stations - 1;
    let max_targets = MAX_BATCH_TARGETS.min(MAX_BATCH_OUTPUTS / copies);
    let mut copied: Vec<Option<BrepBodyV2>> = Vec::new();
    copied.try_reserve_exact(total - source_len)
        .map_err(|_| bad(&n.id, "array output cannot be allocated"))?;
    copied.resize_with(total - source_len, || None);
    let mut start = 0;
    while start < source_len {
        let mut end = start;
        let mut work = 0usize;
        while end < source_len && end - start < max_targets {
            let source_work = source_copy_work(n, &bodies[end], copies)?;
            let next = work.checked_add(source_work)
                .ok_or_else(|| bad(&n.id, "native array work overflow"))?;
            if next > MAX_BATCH_WORK {
                break;
            }
            work = next;
            end += 1;
        }
        if start == end {
            return Err(bad(&n.id, "one source exceeds native array work for the full station schedule"));
        }
        let mut session = KernelSessionV2::new("blueprint:array")?;
        session.import_bodies_atomic_at(0, bodies[start..end].to_vec())?;
        let targets = bodies[start..end].iter()
            .map(|body| BatchTargetV2::Entity { id: EntityIdV2::from(&body.id) })
            .collect();
        let indices = (1..stations).flat_map(|station| {
            (start..end).map(move |source| station * source_len + source)
        });
        let output_ids: Vec<_> = indices.clone()
            .map(|i| EntityIdV2(format!("array:leaf:{i}")))
            .collect();
        let outputs = output_ids.iter().map(|id| BatchDestinationV2::Entity {
            entity_id: id.clone(), object_id: None,
        }).collect();
        session.execute(KernelCommandV2::ArrayBatch {
            targets,
            pattern: pattern.clone(),
            outputs,
        })?;
        for (index, id) in indices.zip(output_ids) {
            copied[index - source_len] = Some(session.body(&id)?.clone());
        }
        start = end;
    }
    for body in copied {
        bodies.push(body.ok_or_else(|| bad(&n.id, "native array omitted a station member"))?);
    }
    Ok(Produced { bodies, branches })
}

pub(super) fn edit(
    r: &mut Resolution<'_>,
    n: &NodeInstance,
    body: BrepBodyV2,
) -> Result<BrepBodyV2> {
    use tomo_nurbs::brep::v2::{
        fillet::shell_offset::{offset_solid, shell_solid},
        ShellId,
    };
    Ok(match n.kind.as_str() {
        "solid.offset" => {
            let d = r.finite_scalar(n, "signed_distance")?;
            if d == 0. {
                body
            } else {
                offset_solid(&body, d, 1e-9)?.body
            }
        }
        "solid.shell" => {
            let t = r.finite_scalar(n, "thickness")?;
            if t <= 0. {
                body
            } else {
                shell_solid(&body, ShellId("blueprint:inner".into()), t, 1e-9)?.body
            }
        }
        "solid.cap_holes" => {
            if body.shells.iter().any(|s| s.kind == ShellKind::Open) {
                tomo_nurbs::brep::v2::edit::cap_all_planar_openings(&body, "blueprint", 1e-9)?.body
            } else {
                body
            }
        }
        _ => return Err(bad(&n.id, "unknown native geometry edit")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Wire;

    fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
        NodeInstance {
            id: id.into(), kind: kind.into(), position: [0.; 2], label: None,
            params: params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        }
    }

    fn graph(sources: usize, stations: usize, step: Vec3) -> BlueprintGraph {
        let link = |a: &str, b: &str| Wire {
            id: format!("{a}/{b}"), from_node: a.into(), to_node: b.into(),
            from_pin: "geometry".into(), to_pin: "geometry".into(),
        };
        BlueprintGraph {
            version: "1".into(), name: "native-array-stations".into(), description: String::new(),
            nodes: vec![
                node("box", "solid.box", &[]),
                node("sources", "transform.linear_array", &[
                    ("count", PinValue::Int(sources as i64)),
                    ("step", PinValue::Vec3(Vec3::new(0., 6., 0.))),
                ]),
                node("array", "transform.linear_array", &[
                    ("count", PinValue::Int(stations as i64)), ("step", PinValue::Vec3(step)),
                ]),
            ],
            wires: vec![link("box", "sources"), link("sources", "array")],
        }
    }

    // An independent native call with explicit global station-major IDs.
    // Different target partition boundaries must not change any exact body.
    fn reference_group(
        bodies: &[BrepBodyV2], stations: usize, pattern: BatchArrayPatternV2,
        start: usize, end: usize,
    ) -> Vec<(usize, BrepBodyV2)> {
        let mut s = KernelSessionV2::new("reference").unwrap();
        s.import_bodies_atomic_at(0, bodies[start..end].to_vec()).unwrap();
        let targets = bodies[start..end].iter().map(|body| BatchTargetV2::Entity {
            id: EntityIdV2::from(&body.id),
        }).collect();
        let ids: Vec<_> = (1..stations).flat_map(|station|
            (start..end).map(move |source| station * bodies.len() + source)
        ).map(|i| (i, EntityIdV2(format!("array:leaf:{i}")))).collect();
        let outputs = ids.iter().map(|(_, id)| BatchDestinationV2::Entity {
            entity_id: id.clone(), object_id: None,
        }).collect();
        s.execute(KernelCommandV2::ArrayBatch {
            targets, pattern, outputs,
        }).unwrap();
        ids.into_iter().map(|(i, id)| (i, s.body(&id).unwrap().clone())).collect()
    }

    #[test]
    fn exact_native_array_above_256_matches_full_station_schedule() {
        let step = Vec3::new(4.2, 0.15, 0.23);
        for (sources, stations, reference_chunk) in [(1,257,1), (1,1000,1), (2,257,1), (257,2,129)] {
            let g = graph(sources, stations, step);
            let mut r = resolution(&g).unwrap();
            let original = source(&mut r, &g.nodes[2]).unwrap().bodies;
            let actual = array(&mut r, &g.nodes[2]).unwrap().bodies;
            assert_eq!(actual.len(), sources * stations);
            assert_eq!(&actual[..sources], &original);
            for start in (0..sources).step_by(reference_chunk) {
                let end = (start + reference_chunk).min(sources);
                let pattern = BatchArrayPatternV2::Linear {
                    world_step: step, copies: (stations - 1) as u32,
                };
                for (i, expected) in reference_group(&original, stations, pattern, start, end) {
                    assert_eq!(actual[i], expected, "station/source index {i}");
                }
            }
            let p = evaluate_exact_preview_batch(&g, &[ExactOutputPin {
                node: "array".into(), port: "geometry".into(), body: BodyId("preview".into()),
            }]).unwrap();
            assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
            assert_eq!(p.bodies.len(), actual.len());
            assert_eq!(p.groups[0].members.len(), actual.len());
            for (i, mut expected) in actual.into_iter().enumerate() {
                expected.id = p.groups[0].members[i].clone();
                assert_eq!(p.bodies[i], expected);
            }
        }
    }

    #[test]
    fn exact_native_array_large_polar_and_rectangular_keep_station_order() {
        let mut polar = graph(2, 257, Vec3::zero());
        let pivot = Vec3::new(10., 0., 0.);
        let axis = Vec3::new(0., 0., 1.);
        polar.nodes[2] = node("array", "transform.polar_array", &[
            ("count", PinValue::Int(257)), ("center", PinValue::Vec3(pivot)),
            ("axis", PinValue::Vec3(axis)), ("total_angle_deg", PinValue::Float(360.)),
        ]);
        let mut grid = graph(2, 272, Vec3::zero());
        grid.nodes[2] = node("array", "transform.rectangular_array", &[
            ("count_x", PinValue::Int(17)), ("count_y", PinValue::Int(16)),
            ("count_z", PinValue::Int(1)),
            ("step_x", PinValue::Vec3(Vec3::new(4.2, 0., 0.))),
            ("step_y", PinValue::Vec3(Vec3::new(0., 6.15, 0.))),
        ]);
        let offsets: Vec<_> = (0..16).flat_map(|y| (0..17).map(move |x|
            Vec3::new(4.2 * x as f64, 6.15 * y as f64, 0.))).skip(1).collect();
        for (g, stations, pattern) in [
            (polar, 257, BatchArrayPatternV2::PolarAngle {
                world_pivot: pivot, world_axis: axis,
                radians_step: (360.0_f64/257.).to_radians(), copies: 256,
            }),
            (grid, 272, BatchArrayPatternV2::Translations { world_displacements: offsets }),
        ] {
            let mut r = resolution(&g).unwrap();
            let original = source(&mut r, &g.nodes[2]).unwrap().bodies;
            let actual = array(&mut r, &g.nodes[2]).unwrap().bodies;
            assert_eq!(&actual[..2], &original);
            assert_eq!(actual.len(), 2 * stations);
            for (i, expected) in reference_group(&original, stations, pattern, 0, 2) {
                assert_eq!(actual[i], expected);
            }
        }
    }

    #[test]
    fn exact_native_array_shared_capacity_keeps_tree_branches_and_array2d_aliases() {
        let mut g = graph(1, 129, Vec3::new(4.2, 0., 0.));
        g.nodes[0] = node("box", "tree.sphere", &[
            ("centers", PinValue::Vec3Tree(vec![
                TreeBranch {path: vec![2], items: vec![Vec3::zero(), Vec3::new(0., 10., 0.)]},
                TreeBranch {path: vec![7], items: vec![]},
            ])),
        ]);
        let p = evaluate_exact_preview_batch(&g, &[ExactOutputPin {
            node: "array".into(), port: "geometry".into(), body: BodyId("tree".into()),
        }]).unwrap();
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        assert_eq!(p.bodies.len(), 258);
        let branches = p.groups[0].branches.as_ref().unwrap();
        for station in 0..129 {
            assert_eq!(branches[2*station].path, vec![station as i32, 0, 2]);
            assert_eq!(branches[2*station].start, 2*station);
            assert_eq!(branches[2*station].count, 2);
            assert_eq!(branches[2*station+1].path, vec![station as i32, 0, 7]);
            assert_eq!(branches[2*station+1].start, 2*station+2);
            assert_eq!(branches[2*station+1].count, 0);
        }

        let mut copy = graph(1, 1, Vec3::zero());
        let offsets: Vec<_> = (0..300).map(|i| Vec3::new(i as f64*3.5, 0., 0.)).collect();
        copy.nodes[2] = node("array", "list.copy_to_points", &[
            ("points", PinValue::Vec3List(offsets.clone())),
        ]);
        let mut r = resolution(&copy).unwrap();
        let original = source(&mut r, &copy.nodes[2]).unwrap().bodies;
        let actual = array(&mut r, &copy.nodes[2]).unwrap().bodies;
        assert_eq!(actual.len(), 300);
        for (body, offset) in actual.iter().zip(offsets) {
            assert_eq!(*body, original[0].moved_in_world(offset).unwrap());
        }

        let mut g = graph(1,1,Vec3::zero());
        g.nodes[2] = node("array", "list.array_2d", &[
            ("count_x", PinValue::Int(17)), ("count_y", PinValue::Int(16)),
            ("merge", PinValue::Bool(true)),
        ]);
        let p = evaluate_exact_preview_batch(&g, &[
            ExactOutputPin {node: "array".into(), port: "list".into(), body: BodyId("list".into())},
            ExactOutputPin {node: "array".into(), port: "geometry".into(), body: BodyId("alias".into())},
        ]).unwrap();
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        assert_eq!(p.bodies.len(), 272);
        assert_eq!(p.groups[0].members.len(), 272);
        assert_eq!(p.groups[1].alias_of, Some(BodyId("list".into())));
    }

    #[test]
    fn exact_native_array_preserves_no_copy_and_atomic_bake() {
        let g = graph(2, 1, Vec3::zero());
        let mut r = resolution(&g).unwrap();
        let original = source(&mut r, &g.nodes[2]).unwrap().bodies;
        assert_eq!(array(&mut r, &g.nodes[2]).unwrap().bodies, original);

        let g = graph(2, 257, Vec3::new(4.2, 0.15, 0.23));
        let ids: Vec<_> = (0..514).map(|i| BodyId(format!("bake:{i}"))).collect();
        let pins: Vec<_> = ids.iter().enumerate().map(|(i, id)| ExactBakePin {
            node: "array", port: "geometry", body: id, item: Some(i),
        }).collect();
        let out = evaluate_exact_bake_pins(&g, &pins).unwrap();
        let mut doc = KernelSessionV2::new("array-bake").unwrap();
        doc.import_bodies_atomic_at(0, out.clone()).unwrap();
        assert_eq!(doc.entities().count(), 514);
        for b in &out { assert_eq!(doc.body(&EntityIdV2::from(&b.id)).unwrap(), b); }
        doc.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(doc.entities().count(), 0);
        doc.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(doc.entities().count(), 514);
        let invalid = graph(2, 0, Vec3::zero());
        assert!(evaluate_exact_bake_pins(&invalid, &pins).is_err());
        assert_eq!(doc.entities().count(), 514);
    }

    #[test]
    fn exact_blueprint_array_live_zero_preserves_native_occurrences_trees_and_cold_bake() {
        use std::collections::BTreeSet;
        let p = Vec3::new(4.,0.,0.);
        let q = Vec3::new(8.,0.,0.);
        let centers = [p,q];
        for polar in [false,true] {
            let mut g = graph(1,3,Vec3::zero());
            g.nodes[0] = node("box","tree.sphere",&[
                ("centers",PinValue::Vec3Tree(vec![
                    TreeBranch {path:vec![2],items:centers.to_vec()},
                    TreeBranch {path:vec![7],items:vec![]},
                ])),
            ]);
            let slider_index = g.nodes.len();
            g.nodes.push(node("slider","input.float_slider",&[]));
            let wire = |a:&str,b:&str,c:&str,d:&str| Wire {
                id:format!("{a}:{b}:{c}:{d}"),from_node:a.into(),from_pin:b.into(),to_node:c.into(),to_pin:d.into(),
            };
            if polar {
                g.nodes[2] = node("array","transform.polar_array",&[("count",PinValue::Int(3))]);
                g.wires.push(wire("slider","value","array","total_angle_deg"));
            } else {
                g.nodes.push(node("step","input.vec3",&[]));
                g.wires.push(wire("slider","value","step","x"));
                g.wires.push(wire("step","vec","array","step"));
            }
            let request = ExactOutputPin {node:"array".into(),port:"geometry".into(),body:BodyId("station".into())};
            for sign in [-1.,0.,1.] {
                g.nodes[slider_index].params.insert("value".into(),PinValue::Float(sign*if polar {90.} else {2.}));
                let g: BlueprintGraph = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                let preview = evaluate_exact_preview_batch(&g,&[request.clone()]).unwrap();
                assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
                let group = &preview.groups[0];
                assert_eq!(preview.bodies.len(),6);
                assert_eq!(group.members.iter().collect::<BTreeSet<_>>().len(),6);
                let branches = group.branches.as_ref().unwrap();
                for station in 0..3 {
                    assert_eq!((branches[2*station].path.clone(),branches[2*station].start,branches[2*station].count),
                        (vec![station as i32,0,2],2*station,2));
                    assert_eq!((branches[2*station+1].path.clone(),branches[2*station+1].start,branches[2*station+1].count),
                        (vec![station as i32,0,7],2*station+2,0));
                    for (i, center) in centers.iter().enumerate() {
                        let body = &preview.bodies[2*station+i];
                        let expected = if polar {
                            let angle = sign * station as f64 * std::f64::consts::FRAC_PI_4;
                            Vec3::new(center.x*angle.cos(),center.x*angle.sin(),0.)
                        } else { *center + Vec3::new(sign * station as f64 * 2.,0.,0.) };
                        assert!(body.placement.frame().origin.distance(expected) < 1e-12);
                        if sign == 0. {
                            let mut exact = preview.bodies[i].clone();
                            exact.id = body.id.clone();
                            assert_eq!(*body,exact);
                        }
                    }
                }
                if sign != 0. {continue;}
                let pins = group.members.iter().enumerate().map(|(i,id)| ExactBakePin {
                    node:"array",port:"geometry",body:id,item:Some(i),
                }).collect::<Vec<_>>();
                let evaluated = evaluate_exact_bake_pins(&g,&pins).unwrap();
                assert_eq!(evaluated,preview.bodies);
                let mut doc = KernelSessionV2::new("zero-array").unwrap();
                assert_eq!(doc.import_bodies_atomic_at(0,evaluated).unwrap().revision,1);
                assert_eq!(doc.history_depths(),(1,0));
                let archive = doc.export_checkpoint_json().unwrap();
                let mut cold = KernelSessionV2::import_checkpoint_json("cold-array",&archive).unwrap();
                assert_eq!(cold.export_checkpoint_json().unwrap(),archive);
                cold.execute(KernelCommandV2::Undo {}).unwrap();
                assert_eq!(cold.entities().count(),0);
                cold.execute(KernelCommandV2::Redo {}).unwrap();
                for body in &preview.bodies {
                    assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(),body);
                }
            }
        }
    }

    #[test]
    fn exact_blueprint_zero_array_does_not_expand_invalid_polar_inputs_or_rounded_steps() {
        for (angle,axis) in [(0.,Vec3::zero()),(f64::from_bits(1),Vec3::unit_z())] {
            let mut g = graph(1,3,Vec3::zero());
            g.nodes[2] = node("array","transform.polar_array",&[
                ("count",PinValue::Int(3)),("total_angle_deg",PinValue::Float(angle)),("axis",PinValue::Vec3(axis)),
            ]);
            let preview = evaluate_exact_preview_batch(&g,&[ExactOutputPin {
                node:"array".into(),port:"geometry".into(),body:BodyId("polar-bad".into()),
            }]).unwrap();
            assert!(preview.bodies.is_empty() && !preview.diagnostics.is_empty());
        }
    }

}

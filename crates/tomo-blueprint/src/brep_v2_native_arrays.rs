//! Native arrays and unary edits. The temporary session is never the document.
use super::*;
use tomo_nurbs::brep::v2::command::EntityIdV2;
use tomo_nurbs::brep::v2::session::session_batch_types::{
    BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2,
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
        if matched.len() > 256 {
            return Err(bad(&n.id, "native geometry input exceeds 256 bodies"));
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
        .filter(|&v| (1..=256).contains(&v))
        .ok_or_else(|| bad(&n.id, format!("{pin} must be a positive count up to 256")))
}

fn checked_size(n: &NodeInstance, source: usize, stations: usize) -> Result<usize> {
    source
        .checked_mul(stations)
        .filter(|&v| v <= 256)
        .ok_or_else(|| bad(&n.id, "native array exceeds 256 bodies"))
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
    let (stations, pattern) = match n.kind.as_str() {
        "transform.linear_array" => {
            let stations = count(r, n, "count")?;
            let step = r.point(n, "step")?;
            (
                stations,
                BatchArrayPatternV2::Linear {
                    world_step: step,
                    copies: (stations - 1) as u32,
                },
            )
        }
        "transform.polar_array" => {
            let stations = count(r, n, "count")?;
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
            )
        }
        "transform.rectangular_array" => {
            let counts = [
                count(r, n, "count_x")?,
                count(r, n, "count_y")?,
                count(r, n, "count_z")?,
            ];
            let stations = counts.iter().product();
            (
                stations,
                BatchArrayPatternV2::Rectangular {
                    counts: counts.map(|v| v as u32),
                    world_steps: [
                        r.point(n, "step_x")?,
                        r.point(n, "step_y")?,
                        r.point(n, "step_z")?,
                    ],
                },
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
    let mut session = KernelSessionV2::new("blueprint:array")?;
    session.import_bodies_atomic_at(0, bodies.clone())?;
    let targets = bodies
        .iter()
        .map(|body| BatchTargetV2::Entity {
            id: EntityIdV2::from(&body.id),
        })
        .collect();
    let output_ids: Vec<_> = (source_len..total)
        .map(|i| EntityIdV2(format!("array:leaf:{i}")))
        .collect();
    let outputs = output_ids
        .iter()
        .map(|id| BatchDestinationV2::Entity {
            entity_id: id.clone(),
            object_id: None,
        })
        .collect();
    session.execute(KernelCommandV2::ArrayBatch {
        targets,
        pattern,
        outputs,
    })?;
    for id in output_ids {
        bodies.push(session.body(&id)?.clone());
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

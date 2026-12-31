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

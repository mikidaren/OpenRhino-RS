//! Atomic exact body arrays. Count is source plus the explicit fresh IDs;
//! authored source remains unchanged. No sampled rails or approximate angle.
use super::super::projection::Dyadic;
use super::*;

const MAX_COPIES: usize = 256;
const MAX_ARRAY_TOPOLOGY: usize = 262_144;

fn refuse(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "scene array",
        reason: reason.into(),
    }
    .into()
}

fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn vector(a: [f64; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}
fn finite(v: Vec3) -> bool {
    xyz(v).iter().all(|x| x.is_finite())
}
fn exact_scaled(value: Vec3, n: usize) -> Result<Vec3> {
    let factor = Dyadic::from_f64(n as f64)?;
    let mut result = [0.; 3];
    for (i, coord) in xyz(value).into_iter().enumerate() {
        result[i] = Dyadic::from_f64(coord)?.mul(factor)?.to_f64()?;
    }
    Ok(vector(result))
}
fn exact_line_step(start: Vec3, end: Vec3, count: usize) -> Result<Vec3> {
    let denominator = Dyadic::from_f64(count as f64)?;
    let mut result = [0.; 3];
    for (i, (a, b)) in xyz(start).into_iter().zip(xyz(end)).enumerate() {
        result[i] = Dyadic::from_f64(b)?
            .sub(Dyadic::from_f64(a)?)?
            .div_exact(denominator)?
            .to_f64()?;
    }
    Ok(vector(result))
}

impl KernelSessionV2 {
    fn prepare_array_copies(
        &self,
        body: BodyId,
        new_bodies: Vec<BodyId>,
        mut place: impl FnMut(&BrepBodyV2, usize) -> Result<BrepBodyV2>,
    ) -> Result<Option<EntityEdit>> {
        if new_bodies.is_empty() || new_bodies.len() > MAX_COPIES {
            return Err(refuse("requires 1–256 explicit fresh body IDs"));
        }
        let source = self.body(&EntityIdV2::from(&body))?;
        if topology_refs(source)
            .len()
            .checked_mul(new_bodies.len())
            .is_none_or(|n| n > MAX_ARRAY_TOPOLOGY)
        {
            return Err(refuse("array topology budget exceeded"));
        }
        let mut ids = BTreeSet::new();
        for id in &new_bodies {
            let id = EntityIdV2::from(id);
            valid_id(&id.0, "entity")?;
            if self.allocated.contains(&id) || !ids.insert(id.clone()) {
                return Err(KernelSessionErrorV2::DuplicateEntity(id));
            }
        }
        let mut records = Vec::with_capacity(new_bodies.len());
        let mut placements = vec![source.placement];
        for (i, new_body) in new_bodies.into_iter().enumerate() {
            let id = EntityIdV2::from(&new_body);
            let copy = transform::copy_body(source, new_body, GEOMETRY_TOLERANCE)?.body;
            let placed = place(&copy, i + 1)?;
            if placements.contains(&placed.placement) {
                return Err(refuse("duplicate array occurrence placement"));
            }
            placements.push(placed.placement);
            records.push(RecordDelta {
                id,
                before: None,
                after: Some(Arc::new(KernelEntityV2::Body { body: placed })),
            });
        }
        // Source is unchanged. Report all copies as newly created topology,
        // with no fabricated one-to-many lineage in legacy checkpoint format.
        Ok(Some(EntityEdit {
            records,
            authored_evolution: None,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }))
    }

    pub(super) fn prepare_array_linear(
        &self,
        body: BodyId,
        new_bodies: Vec<BodyId>,
        world_step: Vec3,
    ) -> Result<Option<EntityEdit>> {
        if !finite(world_step) || world_step == Vec3::zero() {
            return Err(refuse("linear step must be finite and nonzero"));
        }
        self.prepare_array_copies(body, new_bodies, |copy, i| {
            Ok(transform::move_body(copy, exact_scaled(world_step, i)?, GEOMETRY_TOLERANCE)?.body)
        })
    }

    pub(super) fn prepare_array_polar(
        &self,
        body: BodyId,
        new_bodies: Vec<BodyId>,
        world_pivot: Vec3,
        world_axis: Vec3,
        quarter_turn_step: i32,
    ) -> Result<Option<EntityEdit>> {
        let axis = xyz(world_axis);
        if !finite(world_pivot)
            || !finite(world_axis)
            || axis.iter().filter(|x| **x != 0.).count() != 1
            || !matches!(quarter_turn_step, -3..=-1 | 1..=3)
            || new_bodies.len() > 3
            || (quarter_turn_step.abs() == 2 && new_bodies.len() > 1)
        {
            return Err(refuse(
                "polar requires unique cardinal quarter-turn positions and finite cardinal axis",
            ));
        }
        self.prepare_array_copies(body, new_bodies, |copy, i| {
            let turns = (quarter_turn_step * i as i32).rem_euclid(4);
            let radians = f64::from(turns) * std::f64::consts::FRAC_PI_2;
            Ok(
                transform::rotate_body(copy, world_pivot, world_axis, radians, GEOMETRY_TOLERANCE)?
                    .body,
            )
        })
    }

    pub(super) fn prepare_array_crv(
        &self,
        body: BodyId,
        new_bodies: Vec<BodyId>,
        rail: EntityIdV2,
    ) -> Result<Option<EntityEdit>> {
        if new_bodies.is_empty() || new_bodies.len() > MAX_COPIES {
            return Err(refuse("requires 1–256 explicit fresh body IDs"));
        }
        let source = self.body(&EntityIdV2::from(&body))?;
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::Line { start, end },
            ..
        }) = self.entity(&rail)
        else {
            return Err(refuse(
                "array curve requires an existing standalone exact line",
            ));
        };
        if *start != source.placement.frame().origin {
            return Err(refuse("source placement origin must equal line start"));
        }
        let step = exact_line_step(*start, *end, new_bodies.len())?;
        self.prepare_array_linear(body, new_bodies, step)
    }
}

#[cfg(test)]
#[path = "session_array_v2_tests.rs"]
mod tests;

//! Explicit authored rectangular column-grid relation: complete geometry and
//! persistent owner IDs, not a best-fit recognition or name-based grouping.
use super::{invalid, Result};
use crate::brep::v2::{
    command::{EntityIdV2, KernelEntityV2, KernelOutputV2, KernelReplyV2},
    measure::measure,
    session::{
        host_context::ContextEntityKind,
        session_batch_types::{BatchTargetV2, BatchTransformV2},
        session_document::{
            DocumentGeometryV2, DocumentGraphV2, DocumentIdV2, DocumentObjectModeV2,
            DocumentOwnerV2,
        },
        KernelSessionV2,
    },
    transform::copy_body,
    BodyId, BrepBodyV2, RigidPlacement,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use tomo_geom::Vec3;
const MAX_MM: i64 = 1 << 26;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridCellV1 {
    pub owner: DocumentIdV2,
    pub body: BodyId,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnGridBindingV1 {
    pub relation: DocumentIdV2,
    /// cells in row-major order, starting at the authored anchor.
    pub cells: Vec<GridCellV1>,
    pub counts: [u32; 2],
    pub axes: [[i8; 3]; 2],
    pub pitch_mm: [u32; 2],
}
fn mm(x: f64) -> Result<i64> {
    let n = (x * 1000.).round();
    if n.is_finite() && n.abs() <= MAX_MM as f64 && (n / 1000.).to_bits() == x.to_bits() {
        Ok(n as i64)
    } else {
        Err(invalid("grid station is not exact whole millimetres"))
    }
}
fn origin(p: Vec3) -> Result<[i64; 3]> {
    Ok([mm(p.x)?, mm(p.y)?, mm(p.z)?])
}
fn axes(a: [[i8; 3]; 2]) -> bool {
    a.iter().all(|v| {
        v[2] == 0
            && v.iter().all(|&x| (-1..=1).contains(&x))
            && v.iter().map(|x| i32::from(*x).abs()).sum::<i32>() == 1
    }) && a[0]
        .iter()
        .zip(a[1])
        .map(|(x, y)| i32::from(*x) * i32::from(y))
        .sum::<i32>()
        == 0
}
pub(super) fn verify_grid(k: &KernelSessionV2, g: &ColumnGridBindingV1) -> Result<()> {
    let [cols, rows] = g.counts;
    if !axes(g.axes)
        || cols == 0
        || rows == 0
        || cols > 16
        || rows > 16
        || cols * rows < 2
        || cols * rows > 64
        || g.cells.len() != (cols * rows) as usize
        || g.pitch_mm.iter().any(|p| *p == 0 || i64::from(*p) > MAX_MM)
    {
        return Err(invalid("bounded rectangular column grid required"));
    }
    let graph = k
        .document_graph()
        .ok_or_else(|| invalid("authored grid document missing"))?;
    let mut seen = BTreeSet::new();
    let mut body_ids = BTreeSet::new();
    let anchor = &g.cells[0];
    let anchor_body = k.body(&EntityIdV2::from(&anchor.body))?;
    if !(measure(anchor_body)?.volume > 0.) {
        return Err(invalid("grid requires positive-volume bodies"));
    }
    let anchor_frame = anchor_body.placement.frame();
    let anchor_mm = origin(anchor_frame.origin)?;
    let anchor_object = graph
        .objects
        .iter()
        .find(|o| o.id == anchor.owner)
        .ok_or_else(|| invalid("grid anchor owner missing"))?;
    for (ordinal, cell) in g.cells.iter().enumerate() {
        let entity = EntityIdV2::from(&cell.body);
        if !seen.insert(&cell.owner) || !body_ids.insert(&cell.body) {
            return Err(invalid("duplicate grid cell"));
        }
        let object = graph
            .objects
            .iter()
            .find(|o| o.id == cell.owner)
            .ok_or_else(|| invalid("grid cell owner missing"))?;
        if object.owner != DocumentOwnerV2::Model
            || object.mode != DocumentObjectModeV2::Normal
            || !matches!(&object.geometry,DocumentGeometryV2::SessionEntity{id} if id==&entity)
            || object.layer != anchor_object.layer
            || object.material != anchor_object.material
            || object.material_source != anchor_object.material_source
        {
            return Err(invalid("grid cell authored owner or material differs"));
        }
        let q = k.query_host_context(k.revision(), &[entity.clone()])?;
        let c = &q.requested_entities[0];
        if c.kind != ContextEntityKind::Body
            || c.document_object_id.as_ref() != Some(&cell.owner)
            || c.kernel_geometry_locked
            || c.document_visibility != Some(true)
        {
            return Err(invalid("grid cell hidden, locked or foreign"));
        }
        let b = k.body(&entity)?;
        let frame = b.placement.frame();
        if frame.x_axis != anchor_frame.x_axis
            || frame.y_axis != anchor_frame.y_axis
            || frame.normal != anchor_frame.normal
        {
            return Err(invalid("grid cell orientation differs"));
        }
        let i = ordinal as i64 % i64::from(cols);
        let j = ordinal as i64 / i64::from(cols);
        let expected = std::array::from_fn::<i64, 3, _>(|a| {
            anchor_mm[a]
                + i * i64::from(g.pitch_mm[0]) * i64::from(g.axes[0][a])
                + j * i64::from(g.pitch_mm[1]) * i64::from(g.axes[1][a])
        });
        if origin(frame.origin)? != expected {
            return Err(invalid("grid cell station differs"));
        }
        // Local geometry including complete topology and parametric supports
        // must be identical. An equal bbox, label or volume is insufficient.
        let mut expected = if ordinal == 0 {
            anchor_body.clone()
        } else {
            copy_body(anchor_body, cell.body.clone(), 1e-9)?.body
        };
        expected.placement = b.placement;
        if expected != *b {
            return Err(invalid("grid cell exact local geometry differs"));
        }
    }
    Ok(())
}
pub(super) fn move_grid(
    g: &ColumnGridBindingV1,
    delta: [i64; 3],
) -> Result<(Vec<BatchTargetV2>, BatchTransformV2)> {
    if delta == [0, 0, 0] || delta.iter().any(|v| v.unsigned_abs() > MAX_MM as u64) {
        return Err(invalid("bounded nonzero grid movement required"));
    }
    let [x, y, z] = delta.map(|n| n as f64 / 1000.);
    Ok((
        g.cells
            .iter()
            .map(|c| BatchTargetV2::Entity {
                id: EntityIdV2::from(&c.body),
            })
            .collect(),
        BatchTransformV2::Move {
            world_displacement: Vec3::new(x, y, z),
        },
    ))
}

pub(super) struct GridWitness {
    moved: Vec<BrepBodyV2>,
    protected: Vec<(EntityIdV2, KernelEntityV2)>,
}
pub(super) fn expected_grid_move(
    k: &KernelSessionV2,
    g: &ColumnGridBindingV1,
    delta: [i64; 3],
) -> Result<GridWitness> {
    let mut expected = Vec::with_capacity(g.cells.len());
    for c in &g.cells {
        let mut body = k.body(&EntityIdV2::from(&c.body))?.clone();
        let mut frame = body.placement.frame();
        let old = origin(frame.origin)?;
        let mut new = [0i64; 3];
        for a in 0..3 {
            new[a] = old[a]
                .checked_add(delta[a])
                .filter(|n| n.unsigned_abs() <= MAX_MM as u64)
                .ok_or_else(|| invalid("grid translation outside exact millimetre range"))?;
        }
        frame.origin = Vec3::new(
            new[0] as f64 / 1000.,
            new[1] as f64 / 1000.,
            new[2] as f64 / 1000.,
        );
        body.placement =
            RigidPlacement::try_from(frame).map_err(|_| invalid("grid translation placement"))?;
        expected.push(body);
    }
    let ids = expected
        .iter()
        .map(|b| EntityIdV2::from(&b.id))
        .collect::<BTreeSet<_>>();
    let protected = k
        .entities()
        .filter(|(id, _)| !ids.contains(id))
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect();
    Ok(GridWitness {
        moved: expected,
        protected,
    })
}
pub(super) fn verify_grid_move(
    k: &KernelSessionV2,
    reply: &KernelReplyV2,
    witness: GridWitness,
    graph: Option<&DocumentGraphV2>,
) -> Result<()> {
    let KernelOutputV2::Edited { change } = &reply.output else {
        return Err(invalid("grid movement not one native edit"));
    };
    let expected = witness.moved;
    if k.entities().count() != expected.len() + witness.protected.len()
        || witness
            .protected
            .iter()
            .any(|(id, e)| k.entity(id) != Some(e))
    {
        return Err(invalid("grid movement changed protected native entity"));
    }
    let ids = expected
        .iter()
        .map(|b| EntityIdV2::from(&b.id))
        .collect::<BTreeSet<_>>();
    if change.upserted.len() != ids.len()
        || change.upserted.iter().cloned().collect::<BTreeSet<_>>() != ids
        || !change.removed.is_empty()
        || !change.topology.created.is_empty()
        || !change.topology.deleted.is_empty()
        || k.document_graph() != graph
    {
        return Err(invalid("grid movement receipt or authored graph differs"));
    }
    for b in expected {
        if k.body(&EntityIdV2::from(&b.id))? != &b {
            return Err(invalid(
                "grid cell absolute displacement or exact body differs",
            ));
        }
    }
    Ok(())
}

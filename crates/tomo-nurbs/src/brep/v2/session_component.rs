//! Bounded isolated native component session. An opening relation and the
//! original geometry/history are persisted in ONE versioned archive. This
//! is not a live desktop document format, selection proof or write grant.
use super::{
    host_context::ContextEntityKind,
    session_document::{
        good_uuid, DocumentGeometryV2, DocumentIdV2, DocumentObjectModeV2, DocumentOwnerV2,
    },
    BrepV2Error, EntityIdV2, KernelCommandV2, KernelSessionV2, Result, GEOMETRY_TOLERANCE,
};
use crate::brep::v2::{
    fillet::planar_wall_opening::move_planar_wall_opening_mm, BodyId, FaceId, LoopId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[path = "session_component_grid.rs"]
mod grid;
pub use grid::{ColumnGridBindingV1, GridCellV1};
const SCHEMA: &str = "tomo.component-session/1";
const MAX_EVENTS: usize = 64;
const MAX_BINDINGS: usize = 32;
const MAX_MEMBERS: usize = 64;
const MAX_COEDGES: usize = 8192;
const MAX_NATIVE: usize = 4 * 1024 * 1024;
const MAX_ARCHIVE: usize = 12 * 1024 * 1024;
fn invalid(reason: &str) -> super::KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "component session",
        reason: reason.into(),
    }
    .into()
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningBindingV1 {
    pub relation: DocumentIdV2,
    pub owner: DocumentIdV2,
    pub body: BodyId,
    pub entry_face: FaceId,
    pub exit_face: FaceId,
    pub entry_rim: LoopId,
    pub exit_rim: LoopId,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentEditV1 {
    MoveOpening {
        relation: DocumentIdV2,
        displacement_mm: [i64; 2],
    },
    MoveGrid {
        relation: DocumentIdV2,
        displacement_mm: [i64; 3],
    },
    Undo {},
    Redo {},
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentRequestV1 {
    pub document: DocumentIdV2,
    pub expected_epoch: u64,
    pub expected_revision: u64,
    /// Exact predecessor bytes captured at review; counters alone cannot
    /// differentiate two legitimate branches of an isolated archive.
    pub expected_archive: String,
    pub edit: ComponentEditV1,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    schema: String,
    document: DocumentIdV2,
    seed_native: String,
    bindings: Vec<OpeningBindingV1>,
    grids: Vec<ColumnGridBindingV1>,
    events: Vec<ComponentEditV1>,
    current_native: String,
}
pub struct ComponentSessionV1 {
    archive: Archive,
    kernel: KernelSessionV2,
    /// These only count wrapper-owned moves. Old seed history cannot be
    /// undone through the wrapper, even though native history is retained.
    applied: usize,
    redo: usize,
}
fn cold(native: &str) -> Result<KernelSessionV2> {
    if native.is_empty() || native.len() > MAX_NATIVE {
        return Err(invalid("native checkpoint byte budget"));
    }
    let k = KernelSessionV2::import_checkpoint_json("component-isolated", native)?;
    if k.export_checkpoint_json()? != native {
        return Err(invalid("native checkpoint must be canonical"));
    }
    Ok(k)
}
fn verify_binding(k: &KernelSessionV2, b: &OpeningBindingV1) -> Result<()> {
    if !good_uuid(&b.relation)
        || !good_uuid(&b.owner)
        || b.relation == b.owner
        || b.entry_face == b.exit_face
        || b.entry_rim == b.exit_rim
    {
        return Err(invalid("opening identity or paired topology invalid"));
    }
    let id = EntityIdV2::from(&b.body);
    let graph = k
        .document_graph()
        .ok_or_else(|| invalid("authored document graph required"))?;
    let owner = graph
        .objects
        .iter()
        .find(|r| r.id == b.owner)
        .ok_or_else(|| invalid("authored wall object missing"))?;
    if owner.owner != DocumentOwnerV2::Model
        || owner.mode != DocumentObjectModeV2::Normal
        || !matches!(&owner.geometry,DocumentGeometryV2::SessionEntity{id:linked} if linked==&id)
    {
        return Err(invalid("expected explicit authored model wall"));
    }
    let context = k.query_host_context(k.revision(), &[id.clone()])?;
    let row = &context.requested_entities[0];
    if row.kind != ContextEntityKind::Body
        || row.document_object_id.as_ref() != Some(&b.owner)
        || row.kernel_geometry_locked
        || row.document_visibility != Some(true)
    {
        return Err(invalid("bound wall is hidden, locked or foreign"));
    }
    let body = k.body(&id)?;
    let entry = body
        .faces
        .iter()
        .find(|f| f.id == b.entry_face)
        .ok_or_else(|| invalid("entry face missing"))?;
    let exit = body
        .faces
        .iter()
        .find(|f| f.id == b.exit_face)
        .ok_or_else(|| invalid("exit face missing"))?;
    if entry.inner_loops.as_slice() != [b.entry_rim.clone()]
        || exit.inner_loops.as_slice() != [b.exit_rim.clone()]
    {
        return Err(invalid(
            "opening requires exactly one actual paired rim per cap",
        ));
    }
    let witness = move_planar_wall_opening_mm(
        body,
        &b.entry_face,
        &b.exit_face,
        &b.entry_rim,
        [0, 0],
        GEOMETRY_TOLERANCE,
    )?;
    if witness.body != *body {
        return Err(invalid(
            "native cutter replay does not preserve original wall",
        ));
    }
    Ok(())
}
impl ComponentSessionV1 {
    /// Establish immutable, explicit relation identities against an authored
    /// native graph, not guesses from geometric similarity or display names.
    pub fn from_seed(
        document: DocumentIdV2,
        native: &str,
        bindings: Vec<OpeningBindingV1>,
    ) -> Result<Self> {
        Self::from_seed_with_grids(document, native, bindings, Vec::new())
    }
    pub fn from_seed_with_grids(
        document: DocumentIdV2,
        native: &str,
        bindings: Vec<OpeningBindingV1>,
        grids: Vec<ColumnGridBindingV1>,
    ) -> Result<Self> {
        if !good_uuid(&document)
            || (bindings.is_empty() && grids.is_empty())
            || bindings.len().saturating_add(grids.len()) > MAX_BINDINGS
        {
            return Err(invalid("document identity or relation budget"));
        }
        let k = cold(native)?;
        if k.history_depths().1 != 0 {
            return Err(invalid("seed must have no pending native redo"));
        }
        let graph = k
            .document_graph()
            .ok_or_else(|| invalid("document graph required"))?;
        let mut relation_ids = BTreeSet::new();
        let mut owners = BTreeSet::new();
        for b in &bindings {
            if b.relation == document
                || graph.objects.iter().any(|o| o.id == b.relation)
                || graph.layers.iter().any(|l| l.id == b.relation)
                || graph.materials.iter().any(|x| x.id == b.relation)
                || graph.groups.iter().any(|x| x.id == b.relation)
                || graph.definitions.iter().any(|x| x.id == b.relation)
                || graph.instances.iter().any(|x| x.id == b.relation)
                || k.allocated_document.contains(&b.relation)
                || !relation_ids.insert(&b.relation)
                || !owners.insert(&b.owner)
            {
                return Err(invalid("relation UUID conflicts or owner duplicated"));
            }
            verify_binding(&k, b)?;
        }
        for g in &grids {
            if !good_uuid(&g.relation)
                || g.relation == document
                || k.allocated_document.contains(&g.relation)
                || !relation_ids.insert(&g.relation)
            {
                return Err(invalid("grid relation ID conflicts"));
            }
            for cell in &g.cells {
                if !owners.insert(&cell.owner) {
                    return Err(invalid("component ownership overlaps"));
                }
            }
            grid::verify_grid(&k, g)?;
        }
        // Bound aggregate certificate work for the full cold event replay.
        // Each admitted edit preserves component topology/rim identities.
        if owners.len() > MAX_MEMBERS {
            return Err(invalid("aggregate component member budget"));
        }
        let mut coedges = 0usize;
        for obj in graph.objects.iter().filter(|o| owners.contains(&o.id)) {
            let DocumentGeometryV2::SessionEntity { id } = &obj.geometry else {
                return Err(invalid("component owner not native root"));
            };
            coedges = coedges
                .checked_add(k.body(id)?.coedges.len())
                .filter(|n| *n <= MAX_COEDGES)
                .ok_or_else(|| invalid("component certificate work budget"))?;
        }
        let archive = Archive {
            schema: SCHEMA.into(),
            document,
            seed_native: native.into(),
            bindings,
            grids,
            events: Vec::new(),
            current_native: native.into(),
        };
        let s = Self {
            archive,
            kernel: k,
            applied: 0,
            redo: 0,
        };
        s.export()?;
        Ok(s)
    }
    pub fn document(&self) -> &DocumentIdV2 {
        &self.archive.document
    }
    pub fn epoch(&self) -> u64 {
        self.archive.events.len() as u64
    }
    pub fn revision(&self) -> u64 {
        self.kernel.revision()
    }
    pub fn bindings(&self) -> &[OpeningBindingV1] {
        &self.archive.bindings
    }
    pub fn grids(&self) -> &[ColumnGridBindingV1] {
        &self.archive.grids
    }
    pub fn remaining_events(&self) -> usize {
        MAX_EVENTS - self.archive.events.len()
    }
    pub fn native_checkpoint(&self) -> &str {
        &self.archive.current_native
    }
    pub fn export(&self) -> Result<String> {
        let raw = serde_json::to_string(&self.archive).map_err(|_| invalid("archive encoding"))?;
        if raw.len() > MAX_ARCHIVE {
            return Err(invalid("component archive byte budget"));
        }
        Ok(raw)
    }
    /// Replay only in a disposable unregistered kernel, verify the terminal
    /// canonical native bytes and never expose the mutable inner kernel.
    pub fn open(raw: &str) -> Result<Self> {
        if raw.is_empty() || raw.len() > MAX_ARCHIVE {
            return Err(invalid("component archive byte budget"));
        }
        let a: Archive =
            serde_json::from_str(raw).map_err(|_| invalid("component archive decoding"))?;
        if a.schema != SCHEMA || a.events.len() > MAX_EVENTS {
            return Err(invalid("schema or event budget"));
        }
        let mut s = Self::from_seed_with_grids(
            a.document.clone(),
            &a.seed_native,
            a.bindings.clone(),
            a.grids.clone(),
        )?;
        for e in a.events {
            s.apply_inner(e)?;
        }
        if s.archive.current_native != a.current_native || s.export()? != raw {
            return Err(invalid(
                "component event replay differs from canonical terminal",
            ));
        }
        Ok(s)
    }
    /// Stage a successor immutable archive. The native CLI/embedding owner
    /// must atomically publish it; this pure API neither overwrites the prior
    /// archive nor claims that publication has occurred.
    pub fn stage(&self, request: ComponentRequestV1) -> Result<Self> {
        if request.document != self.archive.document
            || request.expected_epoch != self.epoch()
            || request.expected_revision != self.revision()
            || request.expected_archive != self.export()?
        {
            return Err(invalid("stale or foreign component request"));
        }
        let mut candidate = Self::open(&self.export()?)?;
        candidate.apply_inner(request.edit)?;
        candidate.export()?;
        Ok(candidate)
    }
    fn apply_inner(&mut self, e: ComponentEditV1) -> Result<()> {
        if self.archive.events.len() >= MAX_EVENTS {
            return Err(invalid("component event budget"));
        }
        let before = self.kernel.revision();
        let command = match &e {
            ComponentEditV1::MoveOpening {
                relation,
                displacement_mm,
            } => {
                let b = self
                    .archive
                    .bindings
                    .iter()
                    .find(|b| &b.relation == relation)
                    .ok_or_else(|| invalid("unknown opening relation"))?;
                verify_binding(&self.kernel, b)?;
                if *displacement_mm == [0, 0] {
                    return Err(invalid("zero opening displacement"));
                }
                KernelCommandV2::MovePlanarWallOpeningMm {
                    body: b.body.clone(),
                    entry_face: b.entry_face.clone(),
                    exit_face: b.exit_face.clone(),
                    outer_rim: b.entry_rim.clone(),
                    displacement_mm: *displacement_mm,
                }
            }
            ComponentEditV1::MoveGrid {
                relation,
                displacement_mm,
            } => {
                let g = self
                    .archive
                    .grids
                    .iter()
                    .find(|g| &g.relation == relation)
                    .ok_or_else(|| invalid("unknown column grid relation"))?;
                grid::verify_grid(&self.kernel, g)?;
                let (targets, transform) = grid::move_grid(g, *displacement_mm)?;
                KernelCommandV2::TransformBatch { targets, transform }
            }
            ComponentEditV1::Undo {} => {
                if self.applied == 0 {
                    return Err(invalid("cannot undo seed history"));
                }
                KernelCommandV2::Undo {}
            }
            ComponentEditV1::Redo {} => {
                if self.redo == 0 {
                    return Err(invalid("no component redo"));
                }
                KernelCommandV2::Redo {}
            }
        };
        let expected_grid = if let ComponentEditV1::MoveGrid {
            relation,
            displacement_mm,
        } = &e
        {
            let g = self
                .archive
                .grids
                .iter()
                .find(|g| &g.relation == relation)
                .ok_or_else(|| invalid("unknown grid"))?;
            Some(grid::expected_grid_move(&self.kernel, g, *displacement_mm)?)
        } else {
            None
        };
        let prior_graph = self.kernel.document_graph().cloned();
        let reply = self.kernel.execute_at(before, command)?;
        if let Some(expected) = expected_grid {
            grid::verify_grid_move(&self.kernel, &reply, expected, prior_graph.as_ref())?;
        }
        if reply.revision != before + 1 {
            return Err(invalid("expected one native edit"));
        }
        for b in &self.archive.bindings {
            verify_binding(&self.kernel, b)?;
        }
        for g in &self.archive.grids {
            grid::verify_grid(&self.kernel, g)?;
        }
        match e {
            ComponentEditV1::MoveOpening { .. } | ComponentEditV1::MoveGrid { .. } => {
                self.applied += 1;
                self.redo = 0;
            }
            ComponentEditV1::Undo {} => {
                self.applied -= 1;
                self.redo += 1;
            }
            ComponentEditV1::Redo {} => {
                self.applied += 1;
                self.redo -= 1;
            }
        }
        let native = self.kernel.export_checkpoint_json()?;
        if native.len() > MAX_NATIVE {
            return Err(invalid("native checkpoint byte budget"));
        }
        self.archive.current_native = native;
        self.archive.events.push(e);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::session_document::*;
    use super::*;
    use crate::brep::v2::{
        command::KernelEntityV2, fillet::planar_wall_opening::cut_planar_wall_opening_mm,
        measure::measure, primitives::create_box, RigidPlacement,
    };
    use tomo_geom::{Plane, Vec3};
    fn uuid(n: u32) -> DocumentIdV2 {
        DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"))
    }
    fn fixture(locked: bool) -> (String, OpeningBindingV1, OpeningBindingV1) {
        let wall = |n: &str, y: f64| {
            let b = create_box(
                BodyId(n.into()),
                RigidPlacement::try_from(Plane {
                    origin: Vec3::new(0., y, 0.),
                    ..Plane::xy()
                })
                .unwrap(),
                8.,
                0.2,
                3.6,
            )
            .unwrap();
            cut_planar_wall_opening_mm(
                &b,
                &FaceId("f3".into()),
                &FaceId("f2".into()),
                &[[900, 1200], [2400, 1200], [2400, 2700], [900, 2700]],
                LoopId(format!("{n}-window")),
                GEOMETRY_TOLERANCE,
            )
            .unwrap()
            .body
        };
        let w0 = wall("W0", 0.);
        let w1 = wall("W1", 6.);
        let bind = |body: &str, owner: u32, rel: u32| OpeningBindingV1 {
            relation: uuid(rel),
            owner: uuid(owner),
            body: BodyId(body.into()),
            entry_face: FaceId("f3".into()),
            exit_face: FaceId("f2".into()),
            entry_rim: LoopId(format!("{body}-window")),
            exit_rim: LoopId(format!("wall-opening:9:{body}-window:exit")),
        };
        let b0 = bind("W0", 2, 101);
        let b1 = bind("W1", 3, 102);
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 2,
            metres_per_unit: 0.001,
            source_omissions: vec![],
            layers: vec![DocumentLayerV2 {
                id: uuid(1),
                name: "Walls".into(),
                parent: None,
                material: None,
                color: [0; 4],
                plot_color: [0; 4],
                plot_weight_mm: 0.25,
                visible: true,
                locked,
                expanded: true,
            }],
            materials: vec![],
            groups: vec![],
            definitions: vec![],
            instances: vec![],
            objects: [&b0, &b1]
                .into_iter()
                .map(|b| DocumentObjectV2 {
                    id: b.owner.clone(),
                    name: "Wall".into(),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    layer: uuid(1),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    geometry: DocumentGeometryV2::SessionEntity {
                        id: EntityIdV2::from(&b.body),
                    },
                })
                .collect(),
        };
        let mut native = KernelSessionV2::new("fixture").unwrap();
        native
            .import_document_atomic_at(
                0,
                graph,
                vec![
                    KernelEntityV2::Body { body: w0 },
                    KernelEntityV2::Body { body: w1 },
                ],
            )
            .unwrap();
        (native.export_checkpoint_json().unwrap(), b0, b1)
    }
    fn req(s: &ComponentSessionV1, edit: ComponentEditV1) -> ComponentRequestV1 {
        ComponentRequestV1 {
            document: uuid(100),
            expected_epoch: s.epoch(),
            expected_revision: s.revision(),
            expected_archive: s.export().unwrap(),
            edit,
        }
    }
    #[test]
    fn original_mm_opening_keeps_relation_and_exact_native_wall_across_cold_history() {
        let (raw, b0, b1) = fixture(false);
        let s =
            ComponentSessionV1::from_seed(uuid(100), &raw, vec![b0.clone(), b1.clone()]).unwrap();
        let first = s.export().unwrap();
        assert_eq!(s.revision(), 1);
        assert_eq!(s.epoch(), 0);
        let bad = s.stage(req(
            &s,
            ComponentEditV1::MoveOpening {
                relation: b0.relation.clone(),
                displacement_mm: [0, 6000],
            },
        ));
        assert!(bad.is_err());
        assert_eq!(s.export().unwrap(), first);
        let moved = s
            .stage(req(
                &s,
                ComponentEditV1::MoveOpening {
                    relation: b0.relation.clone(),
                    displacement_mm: [0, 600],
                },
            ))
            .unwrap();
        assert_eq!(moved.revision(), 2);
        assert_eq!(moved.epoch(), 1);
        assert_eq!(moved.bindings(), &[b0, b1]);
        let w = EntityIdV2("W0".into());
        let peer = EntityIdV2("W1".into());
        assert_eq!(moved.kernel.entity(&peer), s.kernel.entity(&peer));
        assert_eq!(moved.kernel.document_graph(), s.kernel.document_graph());
        let before = s.kernel.body(&w).unwrap();
        let after = moved.kernel.body(&w).unwrap();
        assert_ne!(before, after);
        for rid in [
            &moved.bindings()[0].entry_rim,
            &moved.bindings()[0].exit_rim,
        ] {
            let rim = after.loops.iter().find(|r| &r.id == rid).unwrap();
            let mut xs = BTreeSet::new();
            let mut zs = BTreeSet::new();
            for c in &rim.coedges {
                let co = after.coedges.iter().find(|row| &row.id == c).unwrap();
                let edge = after.edges.iter().find(|row| row.id == co.edge).unwrap();
                for v in [&edge.start, &edge.end] {
                    let xyz = after
                        .vertices
                        .iter()
                        .find(|row| &row.id == v)
                        .unwrap()
                        .position;
                    xs.insert((xyz.x * 1000.).round() as i64);
                    zs.insert((xyz.z * 1000.).round() as i64);
                }
            }
            assert_eq!(xs, BTreeSet::from([1800, 3300]));
            assert_eq!(zs, BTreeSet::from([900, 2400]));
        }
        assert!((measure(after).unwrap().volume - 5.31).abs() < 1e-9);
        assert_eq!(
            before.faces.iter().map(|f| &f.id).collect::<Vec<_>>(),
            after.faces.iter().map(|f| &f.id).collect::<Vec<_>>()
        );
        let out = moved.export().unwrap();
        let cold = ComponentSessionV1::open(&out).unwrap();
        assert_eq!(cold.export().unwrap(), out);
        let undone = cold.stage(req(&cold, ComponentEditV1::Undo {})).unwrap();
        assert_eq!(undone.kernel.body(&w).unwrap(), before);
        assert!(undone
            .stage(req(&undone, ComponentEditV1::Undo {}))
            .is_err());
        let redone = undone
            .stage(req(&undone, ComponentEditV1::Redo {}))
            .unwrap();
        assert_eq!(redone.kernel.body(&w).unwrap(), after);
        assert_eq!(redone.kernel.entity(&peer), s.kernel.entity(&peer));
        assert_eq!(
            ComponentSessionV1::open(&redone.export().unwrap())
                .unwrap()
                .export()
                .unwrap(),
            redone.export().unwrap()
        );
        let branch = undone
            .stage(req(
                &undone,
                ComponentEditV1::MoveOpening {
                    relation: uuid(101),
                    displacement_mm: [0, 100],
                },
            ))
            .unwrap();
        assert!(branch
            .stage(req(&branch, ComponentEditV1::Redo {}))
            .is_err());
        assert_eq!(branch.bindings(), moved.bindings());
        assert_eq!(s.export().unwrap(), first);
    }
    #[test]
    fn wrong_owner_rims_lock_stale_and_noncanonical_archive_refused() {
        let (raw, b0, b1) = fixture(false);
        let mut wrong = b0.clone();
        wrong.owner = b1.owner.clone();
        assert!(ComponentSessionV1::from_seed(uuid(100), &raw, vec![wrong]).is_err());
        let mut wrong = b0.clone();
        wrong.exit_rim = b1.exit_rim.clone();
        assert!(ComponentSessionV1::from_seed(uuid(100), &raw, vec![wrong]).is_err());
        assert!(
            ComponentSessionV1::from_seed(uuid(100), &raw, vec![b0.clone(), b0.clone()]).is_err()
        );
        let (locked, locked_binding, _) = fixture(true);
        assert!(ComponentSessionV1::from_seed(uuid(100), &locked, vec![locked_binding]).is_err());
        let mut seed_with_redo = cold(&raw).unwrap();
        seed_with_redo.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(ComponentSessionV1::from_seed(
            uuid(100),
            &seed_with_redo.export_checkpoint_json().unwrap(),
            vec![b0.clone()]
        )
        .is_err());
        let s = ComponentSessionV1::from_seed(uuid(100), &raw, vec![b0.clone()]).unwrap();
        let mut stale = req(
            &s,
            ComponentEditV1::MoveOpening {
                relation: b0.relation,
                displacement_mm: [0, 600],
            },
        );
        stale.expected_revision += 1;
        assert!(s.stage(stale).is_err());
        let moved = s
            .stage(req(
                &s,
                ComponentEditV1::MoveOpening {
                    relation: uuid(101),
                    displacement_mm: [0, 600],
                },
            ))
            .unwrap();
        let mut archive: Archive = serde_json::from_str(&moved.export().unwrap()).unwrap();
        archive.current_native = raw;
        assert!(ComponentSessionV1::open(&serde_json::to_string(&archive).unwrap()).is_err());
    }
    #[test]
    fn actual_fifteen_cell_native_array_grid_atomic_move_and_branch_identity() {
        use super::super::session_batch_types::{
            BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2,
        };
        let (raw, _, _) = fixture(false);
        let source = cold(&raw).unwrap();
        let mut graph = source.document_graph().unwrap().clone();
        graph.objects[0].geometry = DocumentGeometryV2::SessionEntity {
            id: EntityIdV2("C0".into()),
        };
        let anchor = create_box(
            BodyId("C0".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            0.5,
            0.5,
            3.6,
        )
        .unwrap();
        let peer = source.body(&EntityIdV2("W1".into())).unwrap().clone();
        let mut native = KernelSessionV2::new("actual-array").unwrap();
        native
            .import_document_atomic_at(
                0,
                graph,
                vec![
                    KernelEntityV2::Body { body: anchor },
                    KernelEntityV2::Body { body: peer },
                ],
            )
            .unwrap();
        let cells = (0..15)
            .map(|i| GridCellV1 {
                owner: if i == 0 { uuid(2) } else { uuid(20 + i) },
                body: BodyId(format!("C{i}")),
            })
            .collect::<Vec<_>>();
        native
            .execute(KernelCommandV2::ArrayBatch {
                targets: vec![BatchTargetV2::Entity {
                    id: EntityIdV2("C0".into()),
                }],
                pattern: BatchArrayPatternV2::Rectangular {
                    counts: [5, 3, 1],
                    world_steps: [Vec3::new(8., 0., 0.), Vec3::new(0., 6., 0.), Vec3::zero()],
                },
                outputs: cells
                    .iter()
                    .skip(1)
                    .map(|c| BatchDestinationV2::Entity {
                        entity_id: EntityIdV2::from(&c.body),
                        object_id: Some(c.owner.clone()),
                    })
                    .collect(),
            })
            .unwrap();
        let grid = ColumnGridBindingV1 {
            relation: uuid(150),
            cells,
            counts: [5, 3],
            axes: [[1, 0, 0], [0, 1, 0]],
            pitch_mm: [8000, 6000],
        };
        let seed = native.export_checkpoint_json().unwrap();
        let s =
            ComponentSessionV1::from_seed_with_grids(uuid(100), &seed, vec![], vec![grid.clone()])
                .unwrap();
        let mut invalid_grid = grid.clone();
        invalid_grid.pitch_mm[0] = 7800;
        assert!(ComponentSessionV1::from_seed_with_grids(
            uuid(100),
            &seed,
            vec![],
            vec![invalid_grid]
        )
        .is_err());
        let mut invalid_grid = grid.clone();
        invalid_grid.cells.swap(2, 3);
        assert!(ComponentSessionV1::from_seed_with_grids(
            uuid(100),
            &seed,
            vec![],
            vec![invalid_grid]
        )
        .is_err());
        let mut invalid_grid = grid.clone();
        invalid_grid.cells[3].owner = invalid_grid.cells[2].owner.clone();
        assert!(ComponentSessionV1::from_seed_with_grids(
            uuid(100),
            &seed,
            vec![],
            vec![invalid_grid]
        )
        .is_err());
        let first = s
            .stage(req(
                &s,
                ComponentEditV1::MoveGrid {
                    relation: grid.relation.clone(),
                    displacement_mm: [1000, 2000, 0],
                },
            ))
            .unwrap();
        let second = s
            .stage(req(
                &s,
                ComponentEditV1::MoveGrid {
                    relation: grid.relation.clone(),
                    displacement_mm: [2000, 1000, 0],
                },
            ))
            .unwrap();
        assert_eq!(first.revision(), s.revision() + 1);
        assert_eq!(first.revision(), second.revision());
        assert_eq!(first.epoch(), second.epoch());
        assert!(second.stage(req(&first, ComponentEditV1::Undo {})).is_err());
        assert_eq!(first.grids(), &[grid.clone()]);
        for c in &grid.cells {
            let id = EntityIdV2::from(&c.body);
            let before = s.kernel.body(&id).unwrap();
            let after = first.kernel.body(&id).unwrap();
            assert_eq!(
                after.placement.frame().origin,
                before.placement.frame().origin + Vec3::new(1., 2., 0.)
            );
            assert_eq!(after.faces, before.faces);
            assert_eq!(after.edges, before.edges);
        }
        assert_eq!(
            first.kernel.entity(&EntityIdV2("W1".into())),
            s.kernel.entity(&EntityIdV2("W1".into()))
        );
        let cold = ComponentSessionV1::open(&first.export().unwrap()).unwrap();
        let undone = cold.stage(req(&cold, ComponentEditV1::Undo {})).unwrap();
        assert!(undone.kernel.entities().eq(s.kernel.entities()));
        let redone = undone
            .stage(req(&undone, ComponentEditV1::Redo {}))
            .unwrap();
        assert!(redone.kernel.entities().eq(first.kernel.entities()));
        assert_eq!(redone.grids(), first.grids());
        assert_eq!(s.native_checkpoint(), seed);
    }
}

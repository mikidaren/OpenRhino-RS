//! Independent test-side oracle for the real native checkpoint and IFC carrier.
//! No geometry is authored or substituted by this module.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use tomo_cad::ifc4::{lint_ifc, read_ifc4_planar_exchange, Severity};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2, measure::measure, session::KernelSessionV2,
    session_document::DocumentGeometryV2, BrepBodyV2, ShellKind,
};

fn cold(name: &str, raw: &str) -> KernelSessionV2 {
    let session =
        KernelSessionV2::import_checkpoint_json(name, raw).expect("native cold checkpoint");
    let canonical = session.export_checkpoint_json().expect("cold export");
    let compact = session
        .export_checkpoint_json_compact()
        .expect("cold compact export");
    assert!(
        raw == canonical || raw == compact,
        "cold checkpoint changed original native records"
    );
    session
}

fn assert_closed(body: &BrepBodyV2) {
    assert!(
        !body.shells.is_empty() && body.shells.iter().all(|s| s.kind != ShellKind::Open),
        "material body {} contains an open shell",
        body.id.0
    );
    tomo_nurbs::brep::v2::validate::validate(body, 1e-9)
        .expect("independent native topology check");
    let props = measure(body).expect("native analytic volume/area");
    assert!(props.volume.is_finite() && props.volume > 0.);
    assert!(props.area.is_finite() && props.area > 0.);
}

fn assert_topology(before: &BrepBodyV2, after: &BrepBodyV2) {
    assert_eq!(before.id, after.id);
    assert_eq!(before.shells, after.shells);
    assert_eq!(before.loops, after.loops);
    assert_eq!(
        before.vertices.iter().map(|v| &v.id).collect::<Vec<_>>(),
        after.vertices.iter().map(|v| &v.id).collect::<Vec<_>>()
    );
    let edges = |b: &BrepBodyV2| {
        b.edges
            .iter()
            .map(|e| (e.id.clone(), e.start.clone(), e.end.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(edges(before), edges(after));
    let coedges = |b: &BrepBodyV2| {
        b.coedges
            .iter()
            .map(|e| (e.id.clone(), e.edge.clone(), e.twin.clone(), e.orientation))
            .collect::<Vec<_>>()
    };
    assert_eq!(coedges(before), coedges(after));
    let faces = |b: &BrepBodyV2| {
        b.faces
            .iter()
            .map(|f| {
                (
                    f.id.clone(),
                    f.outer_loop.clone(),
                    f.inner_loops.clone(),
                    f.orientation,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(faces(before), faces(after));
}

/// The input exclusions are the actual authorized entity IDs, not labels or
/// proximity guesses. Stable-topology assertions are explicit for edits that
/// promise identity preservation; rebuilding a topology must not use this list.
pub(super) fn assert_native_transition(
    before: &str,
    after: &str,
    changed_entity_ids: &[&str],
    stable_topology_ids: &[&str],
    added_entity_ids: &[&str],
) {
    let old = cold("oracle-before", before);
    let new = cold("oracle-after", after);
    assert!(new.revision() > old.revision());
    let changed: BTreeSet<_> = changed_entity_ids.iter().copied().collect();
    let added: BTreeSet<_> = added_entity_ids.iter().copied().collect();
    let old_ids = old
        .entities()
        .map(|(id, _)| id.0.as_str())
        .collect::<BTreeSet<_>>();
    let new_ids = new
        .entities()
        .map(|(id, _)| id.0.as_str())
        .collect::<BTreeSet<_>>();
    assert!(changed.is_subset(&old_ids));
    assert!(added.is_disjoint(&old_ids));
    assert_eq!(new_ids, old_ids.union(&added).copied().collect());
    for (id, entity) in old.entities() {
        let result = new.entity(id).expect("existing stable entity ID");
        if !changed.contains(id.0.as_str()) {
            assert_eq!(entity, result, "untouched native entity {} changed", id.0);
        }
    }
    for id in stable_topology_ids {
        let id = EntityIdV2((*id).into());
        assert_topology(
            old.body(&id).expect("old closed B-Rep"),
            new.body(&id).expect("new closed B-Rep"),
        );
    }
    for (_, entity) in new.entities() {
        if let Some(body) = entity.body() {
            assert_closed(body);
        }
    }
    let (a, b) = (old.document_graph(), new.document_graph());
    if let Some(a) = a {
        let b = b.expect("native object graph must survive");
        assert_eq!(a.unit_system, b.unit_system);
        assert_eq!(a.metres_per_unit, b.metres_per_unit);
        assert_eq!(a.source_omissions, b.source_omissions);
        // Material/layer/definition/group rows and all instances predating an
        // append must remain exact in this fixture. New rows may be appended.
        macro_rules! retained {
            ($table:ident) => {
                for row in &a.$table {
                    assert_eq!(Some(row), b.$table.iter().find(|r| r.id == row.id));
                }
            };
        }
        retained!(layers);
        retained!(materials);
        retained!(groups);
        retained!(definitions);
        retained!(instances);
        let mut modified_objects = BTreeSet::new();
        for row in &a.objects {
            let next = b
                .objects
                .iter()
                .find(|r| r.id == row.id)
                .expect("stable native object ID");
            match &row.geometry {
                DocumentGeometryV2::SessionEntity { id } if changed.contains(id.0.as_str()) => {
                    assert_eq!(row.geometry, next.geometry);
                    assert_eq!(row.owner, next.owner);
                    modified_objects.insert(row.id.clone());
                }
                _ => assert_eq!(row, next, "untouched native object {} changed", row.id.0),
            }
        }
        if let Some(assignments) = old.ifc_assignments() {
            let next = new.ifc_assignments().expect("retained IFC classifications");
            for (id, row) in assignments {
                let result = next.get(id).expect("retained IFC classification ID");
                if !modified_objects.contains(id) {
                    assert_eq!(row, result);
                }
            }
        }
    }
}

/// Verifies the actual IFC file exported by the host and exact persisted
/// attachment bytes. Imported IDs can differ in IFC's independent body chart;
/// original product and void-relationship GUIDs are mandatory.
pub(super) fn assert_ifc_source_roundtrip(
    attachment_json: &str,
    cold_attachment_json: &str,
    exported_ifc: &[u8],
    expected_bodies: usize,
) {
    assert_eq!(
        attachment_json, cold_attachment_json,
        "IFC source binding changed"
    );
    let attachments: Value = serde_json::from_str(attachment_json).expect("attachment JSON");
    let source_rows = attachments.as_array().expect("IFC source array");
    assert!(!source_rows.is_empty());
    let exported = std::str::from_utf8(exported_ifc).expect("real IFC UTF-8 exchange");
    let readback =
        read_ifc4_planar_exchange(exported).expect("independent physical IFC cold reader");
    assert_eq!(readback.bodies.len(), expected_bodies);
    let lint = lint_ifc(exported);
    assert!(
        lint.issues
            .iter()
            .all(|issue| issue.severity != Severity::Invalid),
        "{:?}",
        lint.issues
    );
    for body in &readback.bodies {
        assert_closed(body);
    }
    let occurrences = readback
        .model
        .occurrences
        .iter()
        .map(|r| (r.uuid.as_str(), r))
        .collect::<BTreeMap<_, _>>();
    let mut opening_count = 0;
    for row in source_rows {
        assert_eq!(row["schema"], "tomo3d.ifc-source/1");
        assert!(!row["rootIds"]
            .as_array()
            .expect("source root IDs")
            .is_empty());
        let text = row["sourceUtf8"].as_str().expect("retained actual IFC");
        let hash = Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert_eq!(row["sha256"], hash);
        let original = read_ifc4_planar_exchange(text).expect("original source opening topology");
        for product in &original.model.occurrences {
            let retained = occurrences
                .get(product.uuid.as_str())
                .expect("retained IFC product GlobalId");
            assert_eq!(retained.class, product.class);
        }
        for opening in &original.openings {
            let retained = readback
                .openings
                .iter()
                .find(|o| o.opening_uuid == opening.opening_uuid)
                .expect("retained authored opening");
            assert_eq!(retained.host_uuid, opening.host_uuid);
            assert_eq!(retained.relation_uuid, opening.relation_uuid);
            assert_eq!(retained.filling, opening.filling);
            assert!(retained.gross_volume_m3 > retained.net_volume_m3);
            assert!(retained.removed_volume_m3 > 0.);
            opening_count += 1;
        }
    }
    assert!(
        opening_count > 0,
        "the test must exercise actual IFC void relationships"
    );
    assert_eq!(readback.openings.len(), opening_count);
}

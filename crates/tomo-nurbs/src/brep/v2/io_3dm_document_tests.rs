//! Independent McNeel rhino3dm 9.2.0 writes and reopens both native fixtures.
//! Units: mm; V8 mixed file, V7 geometry-only holdout with the same authored UUIDs.
//! The perforated slab is ON_Extrusion.ToBrep(true), not a faceted mesh rewrap.
use super::*;
use crate::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2},
    measure,
    session::{KernelSessionErrorV2, KernelSessionV2},
    step_io::{read_step, write_step, StepSchema},
    Orientation,
};
const MIXED: &[u8] = include_bytes!("testdata/stage2_mixed_mm.3dm");
const EDITABLE: &[u8] = include_bytes!("testdata/stage2_editable_mm.3dm");
fn named<'a>(doc: &'a Native3dmGeometryFile, name: &str) -> &'a Native3dmObject {
    doc.objects
        .iter()
        .find(|o| o.attributes.name == name)
        .unwrap()
}
#[test]
fn io_3dm_v2_stage2_reads_native_mixed_mm_without_exploding_instances() {
    let file = read_native_3dm(MIXED).unwrap();
    assert_eq!(
        (
            file.version,
            file.unit_system,
            file.layers.len(),
            file.objects.len()
        ),
        (80, 2, 2, 7)
    );
    let child = &file.layers[1];
    assert_eq!(child.parent_id, file.layers[0].id);
    assert_eq!(
        (child.color, child.visible, child.locked),
        ([71, 174, 211, 0], true, true)
    );
    assert_eq!(file.layers[0].color, [33, 81, 164, 0]);
    let m = &file.metadata.materials[0];
    let group = &file.metadata.groups[0];
    let block = &file.metadata.blocks[0];
    assert_eq!((&*m.name, m.diffuse), ("Facade brick", [125, 77, 41, 0]));
    assert_eq!(&group.name, "Envelope assembly");
    assert_eq!(file.layers[0].material_index, Some(m.index));
    let arch = named(&file, "Arc");
    assert_eq!(arch.attributes.group_indices, [group.index]);
    assert_eq!(arch.attributes.material_index, Some(m.index));
    assert_eq!(
        arch.attributes.material_source,
        Native3dmMaterialSource::Object
    );
    let Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve }) = &arch.geometry else {
        panic!("native rational arc")
    };
    assert_eq!(curve.degree, 2);
    assert!((curve.control_points[1].weight - 0.5_f64.sqrt()).abs() < 1e-14);
    assert!(
        curve
            .evaluate(0.5 * (curve.knots[2] + curve.knots[3]))
            .distance(Vec3::new(0.5_f64.sqrt(), 0.5_f64.sqrt(), 0.))
            < 1e-14
    );
    let s = named(&file, "Weighted sheet");
    assert_eq!(s.session_kind(), Native3dmSessionKind::StandaloneSurface);
    let Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) = &s.geometry else {
        panic!("native rational sheet")
    };
    assert_eq!(surface.control_points[3].weight, 2.);
    assert!(
        surface
            .evaluate(0.5, 0.5)
            .distance(Vec3::new(1.8, 1.2, 0.4))
            < 1e-14
    );
    let part = named(&file, "Module member");
    assert_eq!(part.session_kind(), Native3dmSessionKind::BlockMember);
    assert_eq!(block.members, [part.id]);
    for (name, x) in [("Module 1", 1.25), ("Module 2", 3.75)] {
        let occurrence = named(&file, name);
        assert_eq!(
            occurrence.session_kind(),
            Native3dmSessionKind::BlockOccurrence
        );
        let Native3dmGeometry::Instance(inst) = &occurrence.geometry else {
            panic!("instance")
        };
        assert_eq!(inst.definition_id, block.id);
        assert_eq!(inst.transform[0][3], x);
        assert_eq!(inst.transform[2][3], 2.5);
        assert_eq!(inst.archive_transform[0][3], 1000. * x);
    }
    assert_ne!(named(&file, "Module 1").id, named(&file, "Module 2").id);
}
#[test]
fn io_3dm_v2_stage2_native_reversed_cap_hole_survives_both_step_profiles() {
    let file = read_native_3dm(MIXED).unwrap();
    let slab = named(&file, "Perforated slab");
    let Native3dmGeometry::Body(b) = &slab.geometry else {
        panic!("B-Rep")
    };
    let src = slab.source_brep.as_ref().unwrap();
    assert_eq!(
        (
            b.faces.len(),
            b.loops.len(),
            b.edges.len(),
            b.coedges.len(),
            b.vertices.len()
        ),
        (10, 12, 24, 48, 16)
    );
    assert_eq!(
        b.faces.iter().filter(|f| f.inner_loops.len() == 1).count(),
        2
    );
    assert_eq!(src.face_reversed.iter().filter(|x| **x).count(), 1);
    let i = src.face_reversed.iter().position(|b| *b).unwrap();
    assert_eq!(b.faces[i].orientation, Orientation::Reversed);
    for (k, t) in src.trims.iter().enumerate() {
        let c = &b.coedges[k];
        assert_eq!(
            c.orientation == Orientation::Reversed,
            t.reversed_edge ^ src.face_reversed[t.face_index]
        );
        assert!(c.twin.is_some());
    }
    let m = measure::measure(b).unwrap();
    assert_eq!((m.volume, m.area), (18., 66.)); // (6*4 − 3*2)*1.
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(b, schema).unwrap();
        let reopened = read_step(&text).unwrap();
        assert_eq!(reopened.faces.len(), 10);
        assert_eq!(
            reopened
                .faces
                .iter()
                .filter(|f| !f.inner_loops.is_empty())
                .count(),
            2
        );
        assert!((measure::measure(&reopened).unwrap().volume - 18.).abs() < 1e-12);
    }
}
#[test]
fn io_3dm_v2_stage2_official_v7_rewrite_commits_body_and_curve_once_and_cold_reopens() {
    let mut session = KernelSessionV2::new("native-import").unwrap();
    let source = read_native_3dm(MIXED).unwrap();
    let (doc, reply) = import_native_3dm_geometry_at(EDITABLE, &mut session, 0).unwrap();
    assert_eq!(
        (
            doc.version,
            doc.unit_system,
            reply.revision,
            session.history_depths()
        ),
        (70, 2, 1, (1, 0))
    );
    let edits = doc.prepare_session_geometry().unwrap();
    assert_eq!(edits.len(), 3);
    let sheet = named(&doc, "Weighted sheet");
    let sid =
        crate::brep::v2::command::EntityIdV2(sheet.id.iter().map(|b| format!("{b:02x}")).collect());
    let b = session.body(&sid).unwrap();
    assert_eq!(b.shells[0].kind, crate::brep::v2::ShellKind::Open);
    let Native3dmGeometry::Surface(original_sheet) = &sheet.geometry else {
        panic!("surface")
    };
    assert_eq!(&b.faces[0].surface, original_sheet);
    assert_eq!((b.faces.len(), b.edges.len(), b.coedges.len()), (1, 4, 4));
    assert!(b.coedges.iter().all(|c| c.twin.is_none()));
    assert!(b
        .edges
        .iter()
        .all(|e| matches!(e.curve, Curve3D::NurbsCurve { .. })));
    assert!(b.edges.iter().any(|e|matches!(&e.curve, Curve3D::NurbsCurve{curve} if curve.control_points.iter().any(|c|c.weight==2.))));
    assert!(edits.iter().any(|e| matches!(
        e,
        KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { .. },
            ..
        }
    )));
    for o in &doc.objects {
        let original = named(&source, &o.attributes.name);
        assert_eq!(o.id, original.id);
        assert_eq!(o.geometry, original.geometry);
        assert_eq!(o.source_brep, original.source_brep);
    }
    for e in &edits {
        assert_eq!(session.entity(&e.id()), Some(e));
    }
    let snapshot = session.export_checkpoint_json().unwrap();
    assert!(matches!(
        import_native_3dm_geometry_at(EDITABLE, &mut session, 0),
        Err(KernelSessionErrorV2::StaleRevision { .. })
    ));
    assert_eq!(session.export_checkpoint_json().unwrap(), snapshot);
    assert!(
        matches!(import_native_3dm_geometry_at(MIXED,&mut session,1),Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedInterchange(m))) if m.contains("BlockMember"))
    );
    assert_eq!(session.export_checkpoint_json().unwrap(), snapshot);
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.entities().count(), 0);
    let cold = session.export_checkpoint_json().unwrap();
    let mut reopened = KernelSessionV2::import_checkpoint_json("cold", &cold).unwrap();
    assert_eq!(reopened.history_depths(), (0, 1));
    reopened.execute(KernelCommandV2::Redo {}).unwrap();
    for e in &edits {
        assert_eq!(reopened.entity(&e.id()), Some(e));
    }
}
#[test]
fn io_3dm_v2_stage2_rejects_inconsistent_face_orientation_with_valid_native_crc() {
    let mut b = EDITABLE.to_vec();
    let k = b
        .windows(16)
        .position(|w| w == brep_import::CLASS_BREP)
        .unwrap()
        + 33;
    let mut r = Read(&b[k..]);
    let initial = r.0.len();
    for _ in 0..7 {
        r.expect(0x40008000).unwrap();
    }
    let pos = k + initial - r.0.len() + 12;
    let chunk = r.expect(0x40008000).unwrap();
    let n = chunk.data.len();
    let mut f = Read(chunk.data);
    f.take(5 + 4).unwrap();
    let loops = f.u32().unwrap() as usize;
    f.take(4 * loops + 4).unwrap();
    let flag = pos + n - f.0.len();
    assert_eq!(&b[flag..flag + 4], &[0; 4]);
    b[flag..flag + 4].copy_from_slice(&1i32.to_le_bytes());
    let crc = crc32(&[&b[pos..pos + n]]);
    b[pos + n..pos + n + 4].copy_from_slice(&crc.to_le_bytes());
    assert!(
        matches!(read_native_3dm(&b),Err(BrepV2Error::InvalidParameter{reason,..}) if reason.contains("twin traversal"))
    );
}

#[test]
fn io_3dm_v2_stage2_late_nonregular_surface_rejects_bytes_without_changing_saved_session() {
    // Corrupt only the last homogeneous control position of the LAST native
    // object; leave the weight positive and recompute the OpenNURBS leaf CRC.
    let mut input = EDITABLE.to_vec();
    let uuid = input.windows(16).rposition(|w| w == UUID_SURFACE).unwrap();
    let chunk = uuid + 16 + 4; // class UUID data and CRC before ON_CLASS_DATA
    let data = chunk + 12;
    let leaf = Read(&input[chunk..]).expect(CLASS_DATA).unwrap();
    let n = leaf.data.len();
    let original = [6000f64, 4000., 2000., 2.].map(f64::to_le_bytes).concat();
    assert_eq!(&leaf.data[n - 32..], &original[..]);
    input[data + n - 32..data + n - 8].fill(0);
    let crc = crc32(&[&input[data..data + n]]);
    input[data + n..data + n + 4].copy_from_slice(&crc.to_le_bytes());
    // The file still parses: this is not a truncated-file/CRC smoke test.
    let parsed = read_native_3dm(&input).unwrap();
    assert!(matches!(
        parsed.objects.last().unwrap().geometry,
        Native3dmGeometry::Surface(_)
    ));
    assert!(parsed.prepare_session_geometry().is_err());
    let mut session = KernelSessionV2::new("late-invalid").unwrap();
    session
        .execute(KernelCommandV2::Line {
            id: crate::brep::v2::command::EntityIdV2("previous-line".into()),
            start: Vec3::new(0., 0., 0.),
            end: Vec3::new(1., 0., 0.),
        })
        .unwrap();
    let old = session.export_checkpoint_json().unwrap();
    assert!(matches!(
        import_native_3dm_geometry_at(&input, &mut session, 1),
        Err(KernelSessionErrorV2::Geometry(_))
    ));
    assert_eq!(session.export_checkpoint_json().unwrap(), old);
}
#[test]
fn io_3dm_v2_stage2_second_outer_loop_cannot_hide_an_existing_hole() {
    let mut input = EDITABLE.to_vec();
    let k = input
        .windows(16)
        .position(|w| w == brep_import::CLASS_BREP)
        .unwrap()
        + 33;
    let mut cursor = Read(&input[k..]);
    let initial = cursor.0.len();
    for _ in 0..6 {
        cursor.expect(0x40008000).unwrap();
    }
    let pos = k + initial - cursor.0.len() + 12;
    let chunk = cursor.expect(0x40008000).unwrap();
    let n = chunk.data.len();
    let mut rows = Read(chunk.data);
    rows.byte().unwrap();
    let count = rows.u32().unwrap();
    let mut kind_at = None;
    for _ in 0..count {
        rows.i32().unwrap();
        let len = rows.u32().unwrap() as usize;
        rows.take(4 * len).unwrap();
        let off = pos + n - rows.0.len();
        if rows.u32().unwrap() == 2 {
            kind_at = Some(off);
            break;
        }
        rows.i32().unwrap();
    }
    let off = kind_at.expect("through aperture supplied an explicit inner loop");
    input[off..off + 4].copy_from_slice(&1u32.to_le_bytes());
    let crc = crc32(&[&input[pos..pos + n]]);
    input[pos + n..pos + n + 4].copy_from_slice(&crc.to_le_bytes());
    assert!(
        matches!(read_native_3dm(&input),Err(BrepV2Error::InvalidParameter{reason,..}) if reason.contains("multiple outer loops"))
    );
}

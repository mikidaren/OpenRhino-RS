use super::*;

const MIXED_SOURCE: &[u8] = include_bytes!("../brep/v2/testdata/stage2_mixed_mm.3dm");

fn raw_short(out: &mut Vec<u8>, tag: u32, value: u64) {
    out.extend(tag.to_le_bytes());
    out.extend(value.to_le_bytes());
}

/// Test fixture only: retain the actual McNeel geometry/metadata bytes and
/// strip unrelated plugin tables and recorded application properties. This
/// is not a parser recovery path, nor an assertion that the original is
/// round-trippable with its opaque data intact.
pub(super) fn fixture_without_opaque_source_tables() -> Vec<u8> {
    let mut source = Read(MIXED_SOURCE);
    let mut data = source.take(32).unwrap().to_vec();
    loop {
        let full = source.0;
        let chunk = source.chunk().unwrap();
        if chunk.tag == 0x7fff {
            source.done().unwrap();
            break;
        }
        match chunk.tag {
            0x10000014 => {
                assert_eq!(
                    Read(chunk.data).chunk().unwrap().tag,
                    write_container::OPENNURBS_VERSION
                );
                raw_short(&mut data, 0x10000014, 24);
                raw_short(
                    &mut data,
                    write_container::OPENNURBS_VERSION,
                    write_container::NATIVE_COMPAT_VERSION,
                );
                raw_short(&mut data, TABLE_END, 0);
            }
            1 | 0x10000015 | 0x10000010 | 0x10000011 | 0x10000018 | 0x10000021 | 0x10000013
            | 0x10000026 => {
                let size = full.len() - source.0.len();
                data.extend(&full[..size]);
            }
            _ => {}
        }
    }
    raw_short(&mut data, 0x7fff, 8);
    let size = data.len() as u64 + 8;
    data.extend(size.to_le_bytes());
    data
}

#[test]
fn native_document_writer_opaque_tables_refuse_without_changing_session() {
    let mut session = KernelSessionV2::new("wave-c-opaque-source").unwrap();
    assert!(write_native_3dm_document(&session, Native3dmWriteVersion::V8).is_err());
    let _ = import_native_3dm_document_at(MIXED_SOURCE, &mut session, 0).unwrap();
    let before = session.export_checkpoint_json().unwrap();
    assert!(matches!(
        write_native_3dm_document(&session, Native3dmWriteVersion::V7),
        Err(BrepV2Error::UnsupportedInterchange(why)) if why.contains("opaque")
    ));
    assert_eq!(before, session.export_checkpoint_json().unwrap());
}

#[test]
fn native_document_writer_authored_geometry_groups_and_instances_roundtrip_v7_v8() {
    let authored = fixture_without_opaque_source_tables();
    let mut original = KernelSessionV2::new("wave-c-authored-source").unwrap();
    let (source, _) = import_native_3dm_document_at(&authored, &mut original, 0).unwrap();
    assert_eq!(source.unit_system, 2);
    assert_eq!(source.layers.len(), 2);
    assert_eq!(source.metadata.materials.len(), 1);
    assert_eq!(source.metadata.blocks.len(), 1);
    assert_eq!(source.objects.len(), 7);
    let unchanged = original.export_checkpoint_json().unwrap();
    for (version, number) in [
        (Native3dmWriteVersion::V7, 70),
        (Native3dmWriteVersion::V8, 80),
    ] {
        let bytes = write_native_3dm_document(&original, version).unwrap();
        let mut cold = KernelSessionV2::new("wave-c-native-cold").unwrap();
        let (reopened, _) = import_native_3dm_document_at(&bytes, &mut cold, 0).unwrap();
        assert_eq!(reopened.version, number);
        assert_eq!(reopened.unit_system, source.unit_system);
        assert_eq!(reopened.layers, source.layers);
        assert_eq!(reopened.metadata, source.metadata);
        let mut source_geometry = source.objects.iter().collect::<Vec<_>>();
        let mut result_geometry = reopened.objects.iter().collect::<Vec<_>>();
        source_geometry.sort_by_key(|o| o.id);
        result_geometry.sort_by_key(|o| o.id);
        assert_eq!(source_geometry.len(), result_geometry.len());
        for (before, after) in source_geometry.iter().zip(result_geometry) {
            assert_eq!(before.id, after.id);
            assert_eq!(before.layer_index, after.layer_index);
            assert_eq!(before.attributes, after.attributes);
            assert_eq!(before.geometry, after.geometry);
        }
        // Exercise both standardized STEP schema exits from the actual body
        // cold-read from bytes just written by the native 3DM exporter.
        use crate::brep::v2::{measure, step_io};
        let slab = reopened
            .objects
            .iter()
            .find(|o| o.attributes.name == "Perforated slab")
            .unwrap();
        let Native3dmGeometry::Body(body) = &slab.geometry else {
            panic!("The perforated slab must remain an exact B-Rep body");
        };
        let before = measure::measure(body).unwrap();
        assert_eq!((before.volume, before.area), (18., 66.));
        for (label, schema) in [
            ("AP214", step_io::StepSchema::Ap214),
            ("AP242", step_io::StepSchema::Ap242),
        ] {
            let step = step_io::write_step(body, schema).unwrap();
            let reopened = step_io::read_step(&step).unwrap();
            let after = measure::measure(&reopened).unwrap();
            assert_eq!((after.volume, after.area), (18., 66.));
            assert_eq!(
                reopened
                    .faces
                    .iter()
                    .filter(|f| !f.inner_loops.is_empty())
                    .count(),
                2
            );
            if let Ok(dir) = std::env::var("TOMO_WAVE_C_GEOMETRY_OUT") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("3dm-v{number}-slab-{label}.step")),
                    step,
                )
                .unwrap();
            }
        }
        assert_eq!(write_native_3dm_document(&cold, version).unwrap(), bytes);
        assert_eq!(original.export_checkpoint_json().unwrap(), unchanged);
        if let Ok(dir) = std::env::var("TOMO_WAVE_C_GEOMETRY_OUT") {
            let path =
                std::path::Path::new(&dir).join(format!("document-mixed-native-{number}.3dm"));
            std::fs::write(path, &bytes).unwrap();
        }
    }
}

#[test]
fn native_v8_roundtrip_admits_object_rows_above_the_former_8192_limit() {
    // Real authored point objects make an inexpensive CI regression for the
    // shared row ceiling. The fixed architecture benchmark separately proves
    // the full 10,000-solid case and larger archive/identity byte budgets.
    let count = 8_193;
    let layer = DocumentIdV2("a1000000-0000-4000-8000-000000000001".into());
    let mut entities = Vec::with_capacity(count);
    let mut objects = Vec::with_capacity(count);
    for i in 0..count {
        let id = EntityIdV2(format!("survey-point-{i:05}"));
        entities.push(KernelEntityV2::Point {
            id: id.clone(),
            point: Vec3::new((i % 100) as f64, (i / 100) as f64, 0.125),
        });
        objects.push(DocumentObjectV2 {
            id: DocumentIdV2(format!("a2000000-0000-4000-8000-{i:012x}")),
            owner: DocumentOwnerV2::Model,
            layer: layer.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            mode: DocumentObjectModeV2::Normal,
            name: format!("Survey point {i}"),
            geometry: DocumentGeometryV2::SessionEntity { id },
        });
    }
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: layer,
            name: "Survey".into(),
            parent: None,
            material: None,
            color: [10, 20, 30, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects,
        instances: vec![],
    };
    let mut original = KernelSessionV2::new("large-native-v8").unwrap();
    original.import_document_atomic_at(0, graph, entities).unwrap();
    let bytes = write_native_3dm_document(&original, Native3dmWriteVersion::V8).unwrap();
    let mut cold = KernelSessionV2::new("large-native-v8-cold").unwrap();
    let (file, receipt) = import_native_3dm_document_at(&bytes, &mut cold, 0).unwrap();
    assert_eq!(file.version, 80);
    assert_eq!(file.objects.len(), count);
    assert_eq!(receipt.revision, 1);
    assert!(cold.entities().eq(original.entities()));
    let mut reopened_graph = cold.document_graph().unwrap().clone();
    assert_eq!(reopened_graph.source_omissions.len(), 1); // standard empty History framing
    reopened_graph.source_omissions.clear();
    assert_eq!(Some(&reopened_graph), original.document_graph());
    assert!(read_native_3dm(&bytes[..bytes.len() - 1]).is_err());
}

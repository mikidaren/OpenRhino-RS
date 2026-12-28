use super::super::{
    map_native_document, prepare_native_3dm_document, read_native_3dm,
    write_container::{
        ArchiveVersion, ArchiveWriter, NATIVE_COMPAT_VERSION, OPENNURBS_VERSION, PROPERTIES_TABLE,
        SETTINGS_TABLE, UNITS_AND_TOLERANCES,
    },
    Native3dmGeometryFile,
};
use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session_document::{DocumentDefinitionV2, DocumentGroupV2},
    Curve3D,
};
use tomo_geom::Vec3;

const NATIVE: &[u8] = include_bytes!("../brep/v2/testdata/p2b_native_metadata.3dm");
const LIMIT: usize = 4 * 1024 * 1024;

fn existing_parts() -> (DocumentGraphV2, Vec<KernelEntityV2>) {
    prepare_native_3dm_document(NATIVE).unwrap()
}
fn authored_parts() -> (DocumentGraphV2, Vec<KernelEntityV2>) {
    let (mut g, m) = existing_parts();
    // This is a newly authored test document. The strict public plan
    // must refuse the imported original's nonempty omitted source data.
    g.source_omissions.clear();
    (g, m)
}
fn session(g: DocumentGraphV2, m: Vec<KernelEntityV2>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("native-document-output").unwrap();
    s.import_document_atomic_at(0, g, m).unwrap();
    s
}
fn whole_file(s: &KernelSessionV2, version: ArchiveVersion) -> Vec<u8> {
    whole_file_from_plan(&prepare(s).unwrap(), version, None)
}
fn whole_file_from_plan(
    plan: &DocumentPlan<'_>,
    version: ArchiveVersion,
    source_group_indices: Option<[i32; 2]>,
) -> Vec<u8> {
    let unit = plan.unit_system();
    let mut archive = ArchiveWriter::new(version, "TOMO3D document test", LIMIT).unwrap();
    archive
        .table(PROPERTIES_TABLE, |w| {
            w.short(OPENNURBS_VERSION, NATIVE_COMPAT_VERSION)
        })
        .unwrap();
    archive
        .table(SETTINGS_TABLE, |w| {
            w.long(UNITS_AND_TOLERANCES, |row| {
                raw_i(row, 102)?;
                raw_u(row, unit)?;
                scalar(row, 0.001)?;
                scalar(row, std::f64::consts::PI / 180.)?;
                scalar(row, 0.01)?;
                raw_i(row, 0)?;
                raw_i(row, 3)?;
                scalar(row, native_document_unit_factor(unit).unwrap())?;
                string(row, "")
            })
        })
        .unwrap();
    for tag in [T_MATERIAL, T_LAYER, T_GROUP, T_DEFINITION, T_OBJECT] {
        archive
            .table(tag, |w| match (tag, source_group_indices) {
                (T_GROUP, Some(indices)) => {
                    assert_eq!(plan.graph.groups.len(), indices.len());
                    for (group, i) in plan.graph.groups.iter().zip(indices) {
                        w.long(0x20008073, |record| {
                            record.class(GROUP, |data| {
                                data.raw(&[0x11])?;
                                raw_i(data, i)?;
                                string(data, &group.name)?;
                                data.raw(&uuid(&group.id)?)
                            })
                        })?;
                    }
                    Ok(())
                }
                _ => plan.emit_table(tag, w),
            })
            .unwrap();
    }
    archive.finish().unwrap()
}
fn read_native_tables(s: &KernelSessionV2) -> Native3dmGeometryFile {
    let mut doc = read_native_3dm(&whole_file(s, ArchiveVersion::V8)).unwrap();
    // These are exactly our generated standard writer-version-only and
    // empty History wrappers, not retained opaque user provenance.
    assert!(doc
        .omitted_tables
        .iter()
        .all(|o| (o.type_code == PROPERTIES_TABLE && o.byte_length == 24)
            || (o.type_code == 0x10000026 && o.byte_length == 12)));
    doc.omitted_tables.clear();
    doc
}
#[test]
fn wave_c_document_native_tables_preserve_group_order_members_and_affine_occurrences() {
    let (mut graph, entities) = authored_parts();
    let model = graph.objects[0].id.clone();
    let member = graph.objects[1].id.clone();
    let occurrence = graph.instances[0].id.clone();
    let group = &mut graph.groups[0];
    group.members = vec![model, occurrence.clone(), member];
    graph.layers[0].name = "正立面".into();
    graph.materials[0].name = "土砖".into();
    // A second static definition contains a native reference to the first
    // rather than an expanded copy of that definition's geometry.
    let mut nested = graph.instances[0].clone();
    let second = DocumentIdV2("12345678-9abc-4def-8234-56789abcdeff".into());
    nested.id = DocumentIdV2("12345678-9abc-4def-8234-56789abcdefe".into());
    nested.name = "Nested affine reference".into();
    nested.owner = DocumentOwnerV2::Definition { id: second.clone() };
    nested.mode = DocumentObjectModeV2::DefinitionMember;
    nested.native_transform[0] = [-2., 0.25, 0., 1250.];
    nested.metre_transform = nested.native_transform;
    graph.definitions.push(DocumentDefinitionV2 {
        id: second,
        name: "outer definition".into(),
        description: "static".into(),
        url: String::new(),
        url_tag: String::new(),
        units: 0,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![nested.id.clone()],
    });
    graph.instances.push(nested);
    let s = session(graph.clone(), entities.clone());
    let parsed = read_native_tables(&s);
    assert_eq!(parsed.objects.len(), 4);
    assert_eq!(super::super::document_id(parsed.objects[1].id), occurrence);
    let (g, e) = map_native_document(&parsed).unwrap();
    assert_eq!(g, graph);
    assert_eq!(e, entities);
}

#[test]
fn wave_c_document_writer_refuses_opaque_unbound_foreign_or_unrepresentable_inputs() {
    let (g, m) = existing_parts();
    assert!(g
        .source_omissions
        .iter()
        .any(|r| !can_drop_empty_table(r.type_code, r.byte_length)));
    assert!(prepare(&session(g, m)).is_err());
    let (g, m) = authored_parts();
    let mut s = session(g.clone(), m.clone());
    s.import_entities_atomic_at(
        s.revision(),
        vec![KernelEntityV2::Curve {
            id: EntityIdV2("unbound".into()),
            curve: Curve3D::Line {
                start: Vec3::zero(),
                end: Vec3::unit_x(),
            },
        }],
    )
    .unwrap();
    assert!(prepare(&s).is_err());

    let mut incompatible = g.clone();
    let a = incompatible.objects[0].id.clone();
    let b = incompatible.objects[1].id.clone();
    incompatible.groups.push(DocumentGroupV2 {
        id: DocumentIdV2("12345678-9abc-4abc-8abc-aabbccddeeff".into()),
        name: "Impossible order".into(),
        members: vec![b, a],
    });
    assert!(prepare(&session(incompatible, m.clone())).is_err());

    let mut w = g.clone();
    w.materials[0].plugin_id = Some(DocumentIdV2("12345678-9abc-4abc-8abc-aabbccddeeff".into()));
    assert!(prepare(&session(w, m.clone())).is_err());
    let mut w = g.clone();
    w.definitions[0].members.clear();
    // Keep the graph validator authoritative for definition ownership;
    // mismatches cannot even become a session before export.
    let mut s = KernelSessionV2::new("bad-block-owner").unwrap();
    assert!(s.import_document_atomic_at(0, w, m.clone()).is_err());
    let mut unbound = g;
    let mut wrong = m;
    let foreign = EntityIdV2("changed-geometry-handle".into());
    let DocumentGeometryV2::SessionEntity { id } = &mut unbound.objects[0].geometry else {
        panic!("known model object")
    };
    *id = foreign.clone();
    let KernelEntityV2::Curve { id, .. } = &mut wrong[0] else {
        panic!("known curve object")
    };
    *id = foreign;
    use super::super::{write_native_3dm_document,Native3dmWriteVersion,import_native_3dm_document_at};
    let renamed=session(unbound,wrong);
    let out=write_native_3dm_document(&renamed,Native3dmWriteVersion::V8).unwrap();
    let mut cold=KernelSessionV2::new("stable-live-curve-id").unwrap();
    import_native_3dm_document_at(&out,&mut cold,0).unwrap();
    assert_eq!(cold.entity(&EntityIdV2("changed-geometry-handle".into())),renamed.entity(&EntityIdV2("changed-geometry-handle".into())));
}
#[test]
fn wave_c_document_archive_guid_endian_and_units_are_exact() {
    let a = DocumentIdV2("12345678-9abc-4def-8234-56789abcdeff".into());
    assert_eq!(
        uuid(&a).unwrap(),
        [
            0x78, 0x56, 0x34, 0x12, 0xbc, 0x9a, 0xef, 0x4d, 0x82, 0x34, 0x56, 0x78, 0x9a, 0xbc,
            0xde, 0xff
        ]
    );
    assert_eq!(super::super::document_id(uuid(&a).unwrap()), a);

    let (mut g, mut m) = authored_parts();
    g.unit_system = 2;
    g.metres_per_unit = 0.001;
    let mut a = g.instances[0].native_transform;
    a[0][3] = 1250.;
    a[1][3] = -2000.;
    a[2][3] = 0.;
    g.instances[0].native_transform = a;
    for r in &mut a[..3] {
        r[3] *= g.metres_per_unit
    }
    g.instances[0].metre_transform = a;
    // Positive fixture: authored metre dyadics and exact integer-mm CVs,
    // with document coordinates and instance translation in their own units.
    let exact = Curve3D::NurbsCurve {
        curve: crate::NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                crate::ControlPoint::unweighted(Vec3::zero()),
                crate::ControlPoint::unweighted(Vec3::new(0.25, 0.5, 0.)),
                crate::ControlPoint::unweighted(Vec3::new(0.75, 0.25, 0.)),
            ],
            false,
        )
        .unwrap(),
    };
    for v in &mut m {
        let KernelEntityV2::Curve { curve, .. } = v else {
            panic!("expected authored curve")
        };
        *curve = exact.clone();
    }
    for o in &mut g.objects {
        if let DocumentGeometryV2::DefinitionEntity { entity } = &mut o.geometry {
            let KernelEntityV2::Curve { curve, .. } = std::sync::Arc::make_mut(entity) else {
                panic!("expected authored definition curve")
            };
            *curve = exact.clone();
        }
    }
    let parsed = read_native_tables(&session(g.clone(), m.clone()));
    assert_eq!(parsed.unit_system, 2);
    let (again, vec) = map_native_document(&parsed).unwrap();
    assert_eq!(again, g);
    assert_eq!(vec, m);
}

#[test]
fn wave_c_document_public_archive_external_witnesses() {
    use super::super::{write_native_3dm_document, Native3dmWriteVersion};

    // Original official source carries opaque properties/user data. The
    // authored fixture below keeps every admitted typed record, but is a
    // deliberately new native graph; this is not lossy public re-export.
    let (source_graph, source_entities) = existing_parts();
    assert!(source_graph
        .source_omissions
        .iter()
        .any(|o| !can_drop_empty_table(o.type_code, o.byte_length)));
    assert!(write_native_3dm_document(
        &session(source_graph, source_entities),
        Native3dmWriteVersion::V8,
    )
    .is_err());
    let (graph, entities) = authored_parts();
    let s = session(graph.clone(), entities.clone());
    let before = s.export_checkpoint_json().unwrap();
    for (n, version) in [
        (70, Native3dmWriteVersion::V7),
        (80, Native3dmWriteVersion::V8),
    ] {
        let bytes = write_native_3dm_document(&s, version).unwrap();
        let doc = read_native_3dm(&bytes).unwrap();
        assert_eq!(doc.version, n);
        let (mut round, e) = map_native_document(&doc).unwrap();
        // OpenNURBS requires this otherwise empty compatibility table.
        assert_eq!(round.source_omissions.len(), 1);
        let h = &round.source_omissions[0];
        assert_eq!((h.type_code, h.byte_length), (0x10000026, 12));
        round.source_omissions.clear();
        assert_eq!(round, graph);
        assert_eq!(e, entities);
        if let Some(dir) = std::env::var_os("TOMO_WAVE_C_GEOMETRY_OUT") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("document-p2b-native-{n}.3dm")),
                bytes,
            )
            .unwrap();
        }
    }
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn wave_c_document_rejects_canonical_metre_coordinate_without_a_native_preimage() {
    use super::super::{write_native_3dm_document, Native3dmWriteVersion};
    use crate::brep::v2::BrepV2Error;
    let weighted = 0.75_f64;
    let missing = f64::from_bits(0x3fd0_0000_0000_0051);
    let lo = f64::from_bits(0x4067_7000_0000_0076);
    let hi = lo.next_up();
    let cold = |archive: f64| (archive / weighted) * 0.001;
    assert_eq!(cold(lo).to_bits(), missing.to_bits() - 1);
    assert_eq!(cold(hi).to_bits(), missing.to_bits() + 1);
    // Both forward operations are monotone with positive units/weight.
    // Since the two native inputs are adjacent, no archive number reads as
    // this exact canonical metre float; there is no toleranced acceptance.
    let (mut g, mut m) = authored_parts();
    g.unit_system = 2;
    g.metres_per_unit = 0.001;
    for a in &mut g.instances {
        a.metre_transform = a.native_transform;
        for row in &mut a.metre_transform[..3] {
            row[3] *= g.metres_per_unit;
        }
    }
    let curve = |x: f64, w: f64| Curve3D::NurbsCurve {
        curve: crate::NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                crate::ControlPoint::new(Vec3::new(x, 0., 0.), w),
                crate::ControlPoint::unweighted(Vec3::new(0.5, 0.5, 0.)),
                crate::ControlPoint::unweighted(Vec3::new(0.75, 0., 0.)),
            ],
            false,
        )
        .unwrap(),
    };
    for o in &mut g.objects {
        if let DocumentGeometryV2::DefinitionEntity { entity } = &mut o.geometry {
            if let KernelEntityV2::Curve { curve: arc, .. } = std::sync::Arc::make_mut(entity) {
                *arc = curve(0.25, 1.);
            }
        }
    }
    let KernelEntityV2::Curve { curve: c, .. } = &mut m[0] else {
        panic!("expected archived model curve")
    };
    *c = curve(0.25, 1.);
    write_native_3dm_document(&session(g.clone(), m.clone()), Native3dmWriteVersion::V8).unwrap();
    let KernelEntityV2::Curve { curve: c, .. } = &mut m[0] else {
        unreachable!()
    };
    *c = curve(missing, weighted);
    let negative = session(g, m);
    let before = negative.export_checkpoint_json().unwrap();
    assert!(matches!(
        write_native_3dm_document(&negative, Native3dmWriteVersion::V8),
        Err(BrepV2Error::UnsupportedInterchange(_))
    ));
    assert_eq!(before, negative.export_checkpoint_json().unwrap());
}

#[test]
fn wave_c_document_authored_native_topgroup_is_preserved_or_refused_atomically() {
    use super::super::{
        import_native_3dm_document_at, write_native_3dm_document, Native3dmWriteVersion,
    };
    use crate::brep::v2::{command::KernelCommandV2, session::KernelSessionErrorV2, BrepV2Error};

    let (mut graph, entities) = authored_parts();
    let model_id = graph.objects[0].id.clone();
    let instance_id = graph.instances[0].id.clone();
    graph.groups[0].members = vec![model_id.clone(), instance_id.clone()];
    graph.groups.push(DocumentGroupV2 {
        id: DocumentIdV2("12345678-9abc-4abc-8abc-aabbccddeeff".into()),
        name: "Second native group".into(),
        members: vec![model_id.clone(), instance_id.clone()],
    });
    let top_id = graph.groups[1].id.clone();
    let other_id = graph.groups[0].id.clone();
    let authored = session(graph, entities);

    // Use non-dense, descending *native indexes* to prove that the check
    // compares group-table ordinals, not the raw numeric indexes.
    let source_indices = [9, 4];
    let source_archive = |version, reversed: Option<&DocumentIdV2>| {
        let mut plan = prepare(&authored).unwrap();
        for record in &mut plan.records {
            if reversed == Some(record.id) {
                record.groups.reverse();
            }
            for i in &mut record.groups {
                *i = source_indices[*i as usize];
            }
        }
        whole_file_from_plan(&plan, version, Some(source_indices))
    };
    let stack = |file: &Native3dmGeometryFile, id: &DocumentIdV2| {
        let archive = uuid(id).unwrap();
        let tags = file
            .objects
            .iter()
            .find(|object| object.id == archive)
            .unwrap()
            .attributes
            .group_indices
            .clone();
        let top = file
            .metadata
            .groups
            .iter()
            .find(|group| Some(&group.index) == tags.last())
            .unwrap();
        // McNeel ON_3dmObjectAttributes::TopGroup uses the last group.
        (tags, super::super::document_id(top.id))
    };

    let mut recipient = KernelSessionV2::new("top-group-rejected").unwrap();
    let line = |id: &str| KernelEntityV2::Curve {
        id: EntityIdV2(id.into()),
        curve: Curve3D::Line {
            start: Vec3::zero(),
            end: Vec3::unit_x(),
        },
    };
    let resident_id = EntityIdV2("resident-line".into());
    recipient
        .import_entities_atomic_at(0, vec![line(&resident_id.0)])
        .unwrap();
    recipient
        .import_entities_atomic_at(1, vec![line("undone-line")])
        .unwrap();
    recipient.execute(KernelCommandV2::Undo {}).unwrap();
    let before = recipient.export_checkpoint_json().unwrap();
    let revision = recipient.revision();
    let history = recipient.history_depths();
    assert_eq!(history, (1, 1));

    for (version, export) in [
        (ArchiveVersion::V7, Native3dmWriteVersion::V7),
        (ArchiveVersion::V8, Native3dmWriteVersion::V8),
    ] {
        let normal = source_archive(version, None);
        let mut imported = KernelSessionV2::new("top-group-positive").unwrap();
        let (raw, _) = import_native_3dm_document_at(&normal, &mut imported, 0).unwrap();
        assert_eq!(raw.version, version.number());
        for target in [&model_id, &instance_id] {
            assert_eq!(stack(&raw, target), (vec![9, 4], top_id.clone()));
        }
        let exported = write_native_3dm_document(&imported, export).unwrap();
        let round = read_native_3dm(&exported).unwrap();
        for target in [&model_id, &instance_id] {
            assert_eq!(stack(&round, target), (vec![0, 1], top_id.clone()));
        }

        for target in [&model_id, &instance_id] {
            let reversed = source_archive(version, Some(target));
            let raw = read_native_3dm(&reversed).unwrap();
            assert_eq!(stack(&raw, target), (vec![4, 9], other_id.clone()));
            let failure =
                import_native_3dm_document_at(&reversed, &mut recipient, revision).unwrap_err();
            assert!(matches!(
                failure,
                KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedInterchange(why))
                    if why.contains("group stack order")
            ));
            assert_eq!(recipient.revision(), revision);
            assert_eq!(recipient.history_depths(), history);
            assert!(recipient.document_graph().is_none());
            assert_eq!(recipient.entity(&resident_id), Some(&line(&resident_id.0)));
            assert_eq!(recipient.entities().count(), 1);
            assert_eq!(recipient.export_checkpoint_json().unwrap(), before);
        }
    }
}

#[test]
fn authored_native_document_reopens_root_and_definition_points_as_points() {
    let (mut g,mut entities)=authored_parts();
    let pos=Vec3::new(20.25,-42.5,3.125);
    for e in &mut entities {*e=KernelEntityV2::Point{id:e.id(),point:pos};}
    for o in &mut g.objects {
        if let DocumentGeometryV2::DefinitionEntity{entity}=&mut o.geometry {
            *entity=KernelEntityV2::Point{id:entity.id(),point:pos}.into();
        }
    }
    let model=session(g,entities);
    for v in [super::super::Native3dmWriteVersion::V7,super::super::Native3dmWriteVersion::V8]{
        let bytes=super::super::write_native_3dm_document(&model,v).unwrap();
        let parsed=read_native_3dm(&bytes).unwrap();
        assert_eq!(parsed.objects.iter().filter(|o|matches!(o.geometry,Native3dmGeometry::Point(p) if p==pos)).count(),2);
    }
}

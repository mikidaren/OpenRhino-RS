use super::*;

const AUTHORED: &[u8] = include_bytes!("../brep/v2/testdata/stage2_mixed_mm.3dm");
// b31eafa7-6fcc-b441-bc80-9314e443ff3b, wire byte order.
const ARC: [u8; 16] = [
    0xa7, 0xaf, 0x1e, 0xb3, 0xcc, 0x6f, 0x41, 0xb4, 0xbc, 0x80, 0x93, 0x14, 0xe4, 0x43, 0xff,
    0x3b,
];

fn clean_authored() -> Vec<u8> {
    write_roundtrip_tests::fixture_without_opaque_source_tables()
}

fn values(bytes: &[u8], id: [u8; 16]) -> Vec<[f64; 4]> {
    let mut actual = None;
    visit_curves(bytes, |got, c| {
        if got == id {
            assert!(actual.is_none());
            actual = Some(wire_curve(c)?.poles().collect::<R<Vec<_>>>()?);
        }
        Ok(())
    })
    .unwrap();
    actual.unwrap()
}

fn start_offset(file: &[u8], span: &[u8]) -> usize {
    span.as_ptr() as usize - file.as_ptr() as usize
}

fn source_coordinates(bytes: &[u8]) -> (usize, usize, usize) {
    let mut found = None;
    visit_curves(bytes, |id, n| {
        if id == ARC {
            let data = n.data;
            let curve = wire_curve(n)?;
            assert!(curve.rational);
            assert_eq!(curve.degree, 2);
            assert_eq!(curve.poles().count(), 3);
            found = Some((
                start_offset(bytes, data),
                data.len(),
                start_offset(bytes, curve.values) + 32 * 2 + 8,
            ));
        }
        Ok(())
    })
    .unwrap();
    found.unwrap()
}

fn mutate_y(bytes: &[u8], new: f64, update_crc: bool) -> Vec<u8> {
    let (data, n, y) = source_coordinates(bytes);
    let mut out = bytes.to_vec();
    out[y..y + 8].copy_from_slice(&new.to_le_bytes());
    if update_crc {
        let crc = crc32(&[&out[data..data + n]]);
        out[data + n..data + n + 4].copy_from_slice(&crc.to_le_bytes());
    }
    out
}

fn change_uuid(bytes: &[u8], uuid: [u8; 16]) -> Vec<u8> {
    // Only the source curve's simple attributes UUID is changed. Its graph
    // membership still comes from its original attributes, not opaque bytes.
    let mut n = Read(bytes);
    n.take(32).unwrap();
    loop {
        let t = n.chunk().unwrap();
        assert_ne!(t.tag, 0x7fff);
        if t.tag != write_container::OBJECT_TABLE {
            continue;
        }
        let mut rows = Read(t.data);
        loop {
            let o = rows.expect(0x20008070).unwrap();
            let mut q = Read(o.data);
            q.expect(0x82000071).unwrap();
            q.expect(CLASS).unwrap();
            let a = q.expect(0x02008072).unwrap();
            if a.data[1..17] != ARC {
                continue;
            }
            let start = start_offset(bytes, a.data);
            let end = start + a.data.len();
            let mut rewritten = bytes.to_vec();
            rewritten[start + 1..start + 17].copy_from_slice(&uuid);
            let crc = crc32(&[&rewritten[start..end]]);
            rewritten[end..end + 4].copy_from_slice(&crc.to_le_bytes());
            return rewritten;
        }
    }
}

fn imported(bytes: &[u8]) -> KernelSessionV2 {
    let mut session = KernelSessionV2::new("wave-c-validated-author-poles").unwrap();
    import_native_3dm_document_at(bytes, &mut session, 0).unwrap();
    session
}

fn read_curve(session: &KernelSessionV2) -> &NurbsCurve {
    let KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. } = session
        .entity(&EntityIdV2("a7af1eb3cc6f41b4bc809314e443ff3b".into()))
        .unwrap()
    else {
        panic!("expected fixture NURBS curve");
    };
    curve
}

#[test]
fn authored_curve_hints_restore_both_native_preimages_in_new_v7_and_v8() {
    let source_a = clean_authored();
    let original = values(AUTHORED, ARC);
    let h0 = 1000.0_f64.next_up();
    let h1 = h0.next_up();
    assert_eq!(original[2][1].to_bits(), h0.to_bits());
    assert_ne!(h0.to_bits(), h1.to_bits());
    assert_eq!((h0 * 0.001).to_bits(), (h1 * 0.001).to_bits());
    let source_b = mutate_y(&source_a, h1, true);
    assert_eq!(values(&source_b, ARC)[2][1].to_bits(), h1.to_bits());

    let cold_a = imported(&source_a);
    let cold_b = imported(&source_b);
    assert_eq!(read_curve(&cold_a), read_curve(&cold_b));
    let pristine = cold_a.export_checkpoint_json().unwrap();
    let hints_a = read_native_3dm_source_curve_hints(AUTHORED).unwrap();
    let hints_b = read_native_3dm_source_curve_hints(&source_b).unwrap();

    for (version, number) in [(Native3dmWriteVersion::V7, 70), (Native3dmWriteVersion::V8, 80)] {
        for (label, session, hints, wanted) in
            [("source-a", &cold_a, &hints_a, h0), ("source-b", &cold_b, &hints_b, h1)]
        {
            let bytes = write_native_3dm_document_with_source_curves(session, version, hints).unwrap();
            assert_eq!(read_native_3dm(&bytes).unwrap().version, number);
            let mut wanted_rows = original.clone();
            wanted_rows[2][1] = wanted;
            for (x, y) in values(&bytes, ARC).iter().zip(wanted_rows) {
                assert!(same_bits(x, &y));
            }
            assert_eq!(read_curve(&imported(&bytes)), read_curve(session));
            if let Ok(dir) = std::env::var("TOMO_WAVE_C_GEOMETRY_OUT") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("authored-poles-{label}-{number}.3dm")),
                    bytes,
                )
                .unwrap();
            }
        }
        assert_eq!(
            write_native_3dm_document(&cold_a, version).unwrap(),
            write_native_3dm_document(&cold_b, version).unwrap(),
        );
    }
    assert_eq!(cold_a.export_checkpoint_json().unwrap(), pristine);
}

#[test]
fn authored_curve_hints_do_not_replace_edited_or_differently_owned_curves() {
    let source = clean_authored();
    let hints = read_native_3dm_source_curve_hints(&source).unwrap();
    let base = imported(&source);
    assert!(hints.matching(ARC, 2, read_curve(&base)).is_some());
    assert!(hints.matching(ARC, 4, read_curve(&base)).is_none());

    let mut another = ARC;
    another[0] ^= 1;
    let misbound = read_native_3dm_source_curve_hints(&change_uuid(&source, another)).unwrap();
    assert!(misbound.matching(another, 2, read_curve(&base)).is_some());
    assert!(misbound.matching(ARC, 2, read_curve(&base)).is_none());
    assert_eq!(
        write_native_3dm_document_with_source_curves(&base, Native3dmWriteVersion::V7, &misbound).unwrap(),
        write_native_3dm_document(&base, Native3dmWriteVersion::V7).unwrap()
    );

    let mut changed = read_curve(&base).clone();
    changed.control_points[2].pos.y = 2.;
    assert!(hints.matching(ARC, 2, &changed).is_none());
    let (graph, mut entities) = map_native_document(&read_native_3dm(&source).unwrap()).unwrap();
    let KernelEntityV2::Curve { curve, .. } = entities.iter_mut().find(|e| matches!(e, KernelEntityV2::Curve { .. })).unwrap()
        else { panic!("expected fixture curve"); };
    *curve = Curve3D::NurbsCurve { curve: changed };
    let mut edited = KernelSessionV2::new("wave-c-edited-curve").unwrap();
    edited.import_document_atomic_at(0, graph.clone(), entities.clone()).unwrap();
    assert_eq!(
        write_native_3dm_document_with_source_curves(&edited, Native3dmWriteVersion::V7, &hints).unwrap(),
        write_native_3dm_document(&edited, Native3dmWriteVersion::V7).unwrap()
    );
    assert_eq!(read_curve(&edited).control_points[2].pos.y, 2.);

    let KernelEntityV2::Curve { curve, .. } = entities.iter_mut().find(|e| matches!(e, KernelEntityV2::Curve { .. })).unwrap()
        else { panic!("expected fixture curve"); };
    *curve = Curve3D::Line { start: Vec3::new(0., 0., 0.), end: Vec3::new(1., 0., 0.) };
    let mut line = KernelSessionV2::new("wave-c-wrong-curve-class").unwrap();
    line.import_document_atomic_at(0, graph, entities).unwrap();
    let v8 = write_native_3dm_document(&line, Native3dmWriteVersion::V8).unwrap();
    let not_splines = read_native_3dm_source_curve_hints(&v8).unwrap();
    assert!(not_splines.matching(ARC, 2, read_curve(&base)).is_none());
    assert_eq!(
        write_native_3dm_document_with_source_curves(&line, Native3dmWriteVersion::V8, &hints).unwrap(),
        v8
    );
}

#[test]
fn authored_curve_hints_refuse_invalid_archive_and_geometry_without_session_change() {
    let source = clean_authored();
    let unchanged = imported(&source);
    let saved = unchanged.export_checkpoint_json().unwrap();
    let h1 = 1000_f64.next_up().next_up();
    assert!(matches!(
        read_native_3dm_source_curve_hints(&mutate_y(&source, h1, false)),
        Err(BrepV2Error::InvalidParameter { reason, .. }) if reason.contains("CRC")
    ));
    assert!(read_native_3dm_source_curve_hints(&mutate_y(&source, f64::INFINITY, true)).is_err());
    assert!(read_native_3dm_source_curve_hints(&source[..source.len() - 1]).is_err());
    assert_eq!(unchanged.export_checkpoint_json().unwrap(), saved);
}

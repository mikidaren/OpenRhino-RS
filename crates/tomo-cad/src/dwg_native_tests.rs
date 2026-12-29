use super::*;

// An independent plain-record encoder for deterministic, redistributable test
// inputs. No DWG container magic, locator, page or file header is generated.
#[derive(Default)]
struct Writer(Vec<u8>);
impl Writer {
    fn put(&mut self, n: usize, v: u64) {
        for i in (0..n).rev() {
            self.0.push(((v >> i) & 1) as u8)
        }
    }
    fn bytes(&mut self, b: &[u8]) {
        for v in b {
            self.put(8, *v as u64)
        }
    }
    fn bs(&mut self, v: u16) {
        if v == 0 {
            self.put(2, 2)
        } else if v <= 255 {
            self.put(2, 1);
            self.put(8, v as u64)
        } else {
            self.put(2, 0);
            self.bytes(&v.to_le_bytes())
        }
    }
    fn rd(&mut self, v: f64) {
        self.bytes(&v.to_le_bytes())
    }
    fn bd(&mut self, v: f64) {
        self.put(2, 0);
        self.rd(v)
    }
    fn hd(&mut self, c: u8, h: u8) {
        if h == 0 {
            self.put(8, (c << 4) as u64)
        } else {
            self.put(8, ((c << 4) | 1) as u64);
            self.put(8, h as u64)
        }
    }
    fn obj(&mut self, ot: u8, h: u8) {
        self.put(2, 0);
        self.put(8, ot as u64);
        self.hd(0, h);
        self.bs(0)
    }
    fn end(mut self, data: usize) -> Vec<u8> {
        while self.0.len() % 8 != 0 {
            self.0.push(0)
        }
        let hs = self.0.len() - data;
        assert!(hs < 128);
        let bytes: Vec<u8> = self
            .0
            .chunks(8)
            .map(|a| a.iter().fold(0, |u, v| 2 * u + v))
            .collect();
        let mut out = (bytes.len() as u16).to_le_bytes().to_vec();
        out.push(hs as u8);
        out.extend(bytes);
        let mut crc = 0xc0c1u16;
        for x in &out {
            crc ^= *x as u16;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xa001
                } else {
                    crc >> 1
                }
            }
        }
        out.extend(crc.to_le_bytes());
        out
    }
}
fn layer_record(version: DwgVersion, name: &str) -> Vec<u8> {
    layer_record_at(version, 16, name)
}
fn layer_record_at(version: DwgVersion, handle: u8, name: &str) -> Vec<u8> {
    let mut w = Writer::default();
    w.obj(51, handle);
    w.bs(0);
    w.put(1, 1);
    if version != DwgVersion::R2010 {
        w.put(1, 0)
    }
    w.bs(0);
    w.bs(1008);
    w.bs(0);
    w.put(2, 0);
    w.bytes(&0xc3000007u32.to_le_bytes());
    w.put(8, 0);
    let s = w.0.len();
    let u: Vec<_> = name.encode_utf16().collect();
    w.bs(u.len() as u16);
    for x in u {
        w.bytes(&x.to_le_bytes())
    }
    w.bytes(&((w.0.len() - s) as u16).to_le_bytes());
    w.put(1, 1);
    let pos = w.0.len();
    w.hd(4, 2);
    w.hd(5, 0);
    w.hd(5, 15);
    w.hd(5, 29);
    w.hd(5, 22);
    w.end(pos)
}
fn entity_record(version: DwgVersion, kind: u8, owner: u8, pt: u8) -> Vec<u8> {
    entity_record_on(version, kind, owner, pt, 16)
}
fn entity_record_on(version: DwgVersion, kind: u8, owner: u8, pt: u8, layer: u8) -> Vec<u8> {
    let mut w = Writer::default();
    w.obj(kind, pt);
    w.put(1, 0);
    w.put(2, owner as u64);
    w.bs(0);
    w.put(1, 1);
    if version != DwgVersion::R2010 {
        w.put(1, 0)
    }
    w.bs(256);
    w.bd(1.);
    w.put(17, 0);
    w.bs(0);
    w.put(8, 29);
    match kind {
        19 => {
            w.put(1, 1);
            w.rd(1000.);
            w.put(2, 3);
            w.rd(3000.);
            w.rd(0.);
            w.put(2, 0);
            w.put(1, 1);
            w.put(1, 1)
        }
        18 | 17 => {
            for d in [0., 1000., 0., 500.] {
                w.bd(d)
            }
            w.put(1, 1);
            w.put(1, 1);
            if kind == 17 {
                w.bd(0.);
                w.bd(std::f64::consts::FRAC_PI_2)
            }
        }
        77 => {
            w.bs(512 | 16 | 8);
            w.bd(100.);
            w.bs(3);
            w.bs(3);
            w.rd(0.);
            w.rd(0.);
            w.put(2, 3);
            w.rd(2000.);
            w.put(2, 0);
            w.put(2, 0);
            w.put(2, 3);
            w.rd(1000.);
            for b in [-1., 0., 0.] {
                w.bd(b)
            }
        }
        _ => panic!(),
    }
    w.put(1, 0);
    let pos = w.0.len();
    w.hd(5, layer);
    w.end(pos)
}
fn rec(handle: u64, bytes: &[u8]) -> PlainDwgRecord<'_> {
    PlainDwgRecord { handle, bytes }
}
#[test]
fn dwg_native_three_versions_plain_records_preserve_all_analytic_entity_kinds() {
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let l = layer_record(v, "结构-一层");
        let line = entity_record(v, 19, 2, 31);
        let circle = entity_record(v, 18, 2, 32);
        let arc = entity_record(v, 17, 2, 33);
        let pl = entity_record(v, 77, 2, 34);
        let doc = read_plain_dwg_records(
            v,
            DwgUnits::Millimetres,
            &[
                rec(31, &line),
                rec(32, &circle),
                rec(16, &l),
                rec(33, &arc),
                rec(34, &pl),
            ],
        )
        .unwrap();
        assert_eq!(doc.layers[&16].name, "结构-一层");
        assert_eq!(doc.layers[&16].layer_control, 2);
        assert_eq!(doc.entities.len(), 4);
        assert_eq!(
            doc.entities[0].curves,
            [Curve3D::Line {
                start: Vec3::new(1., 0., 0.),
                end: Vec3::new(3., 0., 0.)
            }]
        );
        assert!(
            matches!(&doc.entities[1].curves[0],Curve3D::Circle{frame,radius} if *radius==0.5 && frame.origin==Vec3::new(0.,1.,0.))
        );
        assert!(
            matches!(&doc.entities[2].curves[0],Curve3D::Arc{angles,..} if angles.max==std::f64::consts::FRAC_PI_2)
        );
        assert_eq!(doc.entities[3].curves.len(), 3);
        assert!(
            matches!(&doc.entities[3].curves[0],Curve3D::Arc{frame,angles,radius} if frame.origin==Vec3::new(1.,0.,0.1) && frame.normal.z<0. && angles.max==std::f64::consts::PI && *radius==1.)
        );
        assert!(
            matches!(&doc.entities[3].source.curve,DwgAnalyticCurve::LwPolyline(p) if p.closed && p.bulges[0]==-1.)
        );
    }
}
#[test]
fn dwg_native_invalid_late_member_unresolved_layer_handle_or_trailing_bytes_reject_atomically() {
    let v = DwgVersion::R2013;
    let l = layer_record(v, "0");
    let line = entity_record(v, 19, 2, 31);
    let mut bad = entity_record(v, 19, 2, 32);
    *bad.last_mut().unwrap() ^= 32;
    for records in [
        vec![rec(16, &l), rec(31, &line), rec(32, &bad)],
        vec![rec(31, &line)],
        vec![rec(16, &l), rec(16, &l)],
        vec![rec(16, &l), rec(30, &line)],
    ] {
        assert!(read_plain_dwg_records(v, DwgUnits::Metres, &records).is_err())
    }
    let mut tail = line.clone();
    tail.push(0);
    assert!(read_plain_dwg_records(v, DwgUnits::Metres, &[rec(31, &tail), rec(16, &l)]).is_err());
}
#[test]
fn dwg_native_selection_refuses_model_space_guesses_and_complete_containers() {
    let v = DwgVersion::R2018;
    let l = layer_record(v, "0");
    for mode in [0, 1, 3] {
        let line = entity_record(v, 19, mode, 31);
        assert!(
            read_plain_dwg_records(v, DwgUnits::Metres, &[rec(16, &l), rec(31, &line)]).is_err()
        )
    }
    for raw in [b"AC1024", b"AC1027", b"AC1032", b"AC1021", b"AC9999"] {
        assert!(matches!(
            read_plain_dwg_records(v, DwgUnits::Metres, &[rec(1, raw)]),
            Err(DwgNativeError::WholeFileNotSupported)
        ));
        assert!(matches!(
            inspect_plain_dwg_records(v, DwgUnits::Metres, &[rec(1, raw)]),
            Err(DwgNativeError::WholeFileNotSupported)
        ));
    }
}
#[test]
fn dwg_native_truncation_and_large_or_degenerate_coordinates_do_not_create_an_entity() {
    let v = DwgVersion::R2010;
    let l = layer_record(v, "A");
    let line = entity_record(v, 19, 2, 31);
    for n in 0..line.len() {
        assert!(
            read_plain_dwg_records(v, DwgUnits::Metres, &[rec(16, &l), rec(31, &line[..n])])
                .is_err()
        )
    }
    assert!(segment(Vec3::zero(), Vec3::zero(), 1.).is_err());
    assert!(segment(Vec3::zero(), Vec3::new(1., 0., 0.), f64::MAX).is_err());
    assert!(segment(Vec3::new(1e20, 0., 0.), Vec3::new(1e20, 1., 0.), 0.1).is_err());
}

#[test]
fn dwg_native_duplicate_handles_empty_layer_name_and_unbounded_input_rejected() {
    let v = DwgVersion::try_from(b"AC1027".as_slice()).unwrap();
    assert_eq!(v, DwgVersion::R2013);
    assert_eq!(
        DwgVersion::try_from(b"AC1034".as_slice()),
        Err(DwgNativeError::UnsupportedVersion)
    );
    let layer = layer_record(v, "");
    assert!(read_plain_dwg_records(v, DwgUnits::Metres, &[rec(16, &layer)]).is_err());
    let refs = (1..=MAX_LOGICAL_RECORDS as u64 + 1)
        .map(|h| rec(h, &[]))
        .collect::<Vec<_>>();
    assert_eq!(
        read_plain_dwg_records(v, DwgUnits::Metres, &refs),
        Err(DwgNativeError::ResourceLimit)
    );
}

#[test]
fn dwg_native_keeps_minor_major_arcs_and_reversed_bulges() {
    for bulge in [-2., -0.25, 0.25, 2.] {
        let p = segment(Vec3::new(0., 0., 2.), Vec3::new(4., 0., 2.), bulge).unwrap();
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = p
        else {
            panic!("bulged span became a line")
        };
        assert_eq!(frame.normal.z, bulge.signum());
        assert_eq!(angles.max > std::f64::consts::PI, bulge.abs() > 1.);
        assert_eq!(
            (frame.origin + frame.x_axis * radius) - Vec3::new(0., 0., 2.),
            Vec3::zero()
        );
        let (s, c) = angles.max.sin_cos();
        let end = frame.origin + frame.x_axis * (radius * c) + frame.y_axis * (radius * s);
        assert!((end.x - 4.).abs() < 1e-13 && end.y.abs() < 1e-13);
    }
}

#[test]
fn dwg_native_explicit_units_scaled_once_and_roundtrip_loss_refused() {
    let raw = |radius| DwgCurveEntity {
        handle: 9,
        layer_handle: 2,
        curve: DwgAnalyticCurve::Circle {
            center: [0., 0., 0.],
            radius,
        },
    };
    for (unit, r, expected) in [
        (DwgUnits::Inches, 12., 0.3048),
        (DwgUnits::Feet, 1., 0.3048),
        (DwgUnits::Millimetres, 1000., 1.),
        (DwgUnits::Metres, 1., 1.),
    ] {
        let e = exact(raw(r), unit).unwrap();
        assert!(matches!(&e.curves[..],[Curve3D::Circle{radius,..}] if *radius==expected));
        assert!(matches!(&e.source.curve,DwgAnalyticCurve::Circle{radius,..} if *radius==r));
    }
    assert!(exact(raw(f64::from_bits(1)), DwgUnits::Millimetres).is_err());
}

#[test]
fn dwg_native_survey_coordinates_preserve_small_circle_but_reject_unrepresentable_support() {
    let at = |center: [f64; 3], r| DwgCurveEntity {
        handle: 9,
        layer_handle: 2,
        curve: DwgAnalyticCurve::Circle { center, radius: r },
    };
    let e = exact(at([1e8, -1e8, 2.5], 0.005), DwgUnits::Metres).unwrap();
    assert!(
        matches!(&e.curves[..],[Curve3D::Circle{frame,radius}] if frame.origin==Vec3::new(1e8,-1e8,2.5) && *radius==0.005)
    );
    for (center, r) in [([1e20, 0., 0.], 0.005), ([f64::MAX, 0., 0.], f64::MAX / 4.)] {
        assert!(exact(at(center, r), DwgUnits::Metres).is_err());
    }
    assert!(segment(
        Vec3::new(-f64::MAX, 0., 0.),
        Vec3::new(f64::MAX, 0., 0.),
        0.
    )
    .is_err());
}

#[test]
fn dwg_native_consumes_complete_checked_transport_not_concatenated_records() {
    let v = DwgVersion::R2013;
    let layer = layer_record(v, "楼板");
    let a = entity_record(v, 18, 2, 31);
    let mut x = a.clone();
    x.extend(&a);
    assert!(matches!(
        read_plain_dwg_records(v, DwgUnits::Metres, &[rec(16, &layer), rec(31, &x)]),
        Err(DwgNativeError::Malformed(_))
    ));
    let mut p = entity_record(v, 19, 2, 33);
    p[2] = 255;
    assert!(read_plain_dwg_records(
        v,
        DwgUnits::Metres,
        &[rec(16, &layer), rec(31, &a), rec(33, &p)]
    )
    .is_err());
}

#[test]
fn dwg_native_inventory_identifies_specific_exclusions_without_weakening_strict_import() {
    let v = DwgVersion::R2018;
    let layer = layer_record(v, "板");
    let line = entity_record(v, 19, 2, 31);
    let deferred = entity_record(v, 17, 0, 32);
    let mut opaque = Writer::default();
    opaque.obj(1, 33);
    let end = opaque.0.len();
    let opaque = opaque.end(end);
    let records = [
        rec(31, &line),
        rec(32, &deferred),
        rec(33, &opaque),
        rec(16, &layer),
    ];
    assert!(read_plain_dwg_records(v, DwgUnits::Metres, &records).is_err());
    let a = inspect_plain_dwg_records(v, DwgUnits::Metres, &records).unwrap();
    assert_eq!(a.selected.entities.len(), 1);
    assert_eq!(
        (
            a.excluded[0].handle,
            a.excluded[0].object_type,
            a.excluded[0].reason
        ),
        (32, 17, "block or explicitly owned entity")
    );
    assert_eq!((a.excluded[1].handle, a.excluded[1].object_type), (33, 1));
    let bad_map = [rec(34, &opaque), rec(16, &layer)];
    assert!(matches!(
        inspect_plain_dwg_records(v, DwgUnits::Metres, &bad_map),
        Err(DwgNativeError::Malformed(_))
    ));
    let mut broken = opaque.clone();
    *broken.last_mut().unwrap() ^= 0x55;
    assert!(matches!(
        inspect_plain_dwg_records(
            v,
            DwgUnits::Metres,
            &[rec(31, &line), rec(16, &layer), rec(33, &broken)]
        ),
        Err(DwgNativeError::Checksum(_))
    ));
    assert!(matches!(
        inspect_plain_dwg_records(v, DwgUnits::Metres, &[rec(31, &line), rec(32, &deferred)]),
        Err(DwgNativeError::Malformed(_))
    ));
}

#[test]
fn dwg_native_inventory_preserves_layer_dependencies_and_unrelated_exact_geometry() {
    for version in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let layer = layer_record_at(version, 17, "结构");
        let mut opaque = Writer::default();
        opaque.obj(51, 16);
        opaque.bs(0);
        opaque.put(1, 1);
        if version != DwgVersion::R2010 {
            opaque.put(1, 0);
        }
        opaque.bs(3); // A nonzero xref association is outside the layer profile.
        let data_end = opaque.0.len();
        let opaque = opaque.end(data_end);
        let line = entity_record_on(version, 19, 2, 31, 16);
        let circle = entity_record_on(version, 18, 2, 32, 17);
        let arc = entity_record_on(version, 17, 2, 33, 16);
        let records = [
            rec(31, &line),
            rec(16, &opaque),
            rec(32, &circle),
            rec(17, &layer),
            rec(33, &arc),
        ];
        assert_eq!(
            read_plain_dwg_records(version, DwgUnits::Millimetres, &records),
            Err(Uns("external reference layer"))
        );
        let report = inspect_plain_dwg_records(version, DwgUnits::Millimetres, &records).unwrap();
        assert_eq!(
            report.selected.layers.keys().copied().collect::<Vec<_>>(),
            [17]
        );
        assert_eq!(report.selected.entities.len(), 1);
        assert_eq!(report.selected.entities[0].source.handle, 32);
        assert_eq!(report.selected.entities[0].source.layer_handle, 17);
        assert!(
            matches!(&report.selected.entities[0].curves[..], [Curve3D::Circle { radius, .. }] if *radius == 0.5)
        );
        assert_eq!(
            report
                .excluded
                .iter()
                .map(|e| (e.handle, e.object_type, e.related_layer_handle))
                .collect::<Vec<_>>(),
            [(31, 19, Some(16)), (16, 51, None), (33, 17, Some(16))]
        );
        assert_eq!(report.excluded[1].reason, "external reference layer");
        assert_eq!(
            report.excluded[2].reason,
            "entity references an explicitly excluded layer"
        );

        // A missing dependency is not proof of an unsupported native layer.
        assert_eq!(
            inspect_plain_dwg_records(
                version,
                DwgUnits::Millimetres,
                &[rec(31, &line), rec(17, &layer)]
            ),
            Err(Bad("missing referenced layer record"))
        );
        let mut corrupt_layer = opaque.clone();
        *corrupt_layer.last_mut().unwrap() ^= 1;
        assert!(matches!(
            inspect_plain_dwg_records(
                version,
                DwgUnits::Millimetres,
                &[rec(31, &line), rec(16, &corrupt_layer)]
            ),
            Err(DwgNativeError::Checksum(_))
        ));
    }
}

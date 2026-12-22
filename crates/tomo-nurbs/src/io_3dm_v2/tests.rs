    use super::*;
    // Written and reopened with McNeel rhino3dm 9.2.0, File3dm.ToByteArray(Version=8):
    // Unicode layer, quarter arc converted to rational ON_NurbsCurve, 2×2
    // bilinear saddle as a genuine ON_NurbsSurface. Both use mm, not m.
    const SAMPLE: &[u8] = include_bytes!("../brep/v2/testdata/w4_nurbs_native.3dm");
    #[test]
    fn io_3dm_v2_reads_mcneel_rational_curve_and_surface() {
        let file = read_native_3dm(SAMPLE).unwrap();
        assert_eq!((file.version, file.unit_system), (80, 2));
        assert_eq!(file.layers.len(), 1);
        assert_eq!(file.layers[0].name, "外墙–NURBS");
        assert_eq!(file.objects.len(), 2);
        assert_eq!(file.layers[0].index, file.objects[0].layer_index);
        assert_ne!(file.objects[0].id, file.objects[1].id);
        let Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve }) = &file.objects[0].geometry
        else {
            panic!("expected native curve")
        };
        assert_eq!(curve.degree, 2);
        assert!(!curve.closed);
        assert_eq!(curve.control_points.len(), 3);
        assert!((curve.control_points[1].weight - 0.5_f64.sqrt()).abs() < 1e-15);
        assert!(
            (curve.evaluate(curve.knots[3] / 2.)
                - Vec3::new(0.5_f64.sqrt() * 0.001, 0.5_f64.sqrt() * 0.001, 0.))
            .length()
                < 1e-14
        );
        let Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) =
            &file.objects[1].geometry
        else {
            panic!("expected native surface")
        };
        assert_eq!(
            (
                surface.degree_u,
                surface.degree_v,
                surface.num_u,
                surface.num_v
            ),
            (1, 1, 2, 2)
        );
        assert!(
            surface
                .evaluate(0.5, 0.5)
                .distance(Vec3::new(0.0025, 0.0015, 0.0005))
                < 1e-17
        );
    }
    #[test]
    fn io_3dm_v2_rejects_layer_cycle_and_missing_parent() {
        let file = read_native_3dm(SAMPLE).unwrap();
        let mut l = file.layers.clone();
        l[0].parent_id = [42; 16];
        assert!(validate_layer_hierarchy(&l).is_err());
        let mut child = l[0].clone();
        child.id = [42; 16];
        child.parent_id = l[0].id;
        l.push(child);
        assert!(validate_layer_hierarchy(&l).is_err());
        l[1].parent_id = [0; 16];
        validate_layer_hierarchy(&l).unwrap();
    }
    #[test]
    fn io_3dm_v2_declares_ancillary_tables_and_refuses_unknown_model_table() {
        let baseline = read_native_3dm(SAMPLE).unwrap();
        assert!(baseline
            .omitted_tables
            .iter()
            .any(|t| t.type_code == 0x10000017 && t.byte_length > 12));
        // A table-framed native archive containing an unknown, NONEMPTY table:
        // one short record followed by an end-of-table marker, intact EOF size.
        let end = SAMPLE.len() - 20;
        assert_eq!(&SAMPLE[end..end + 4], &0x7fffu32.to_le_bytes());
        // An empty application table is not a legitimate opaque plugin record.
        let mut empty_user = SAMPLE[..end].to_vec();
        empty_user.extend(0x10000017u32.to_le_bytes());
        empty_user.extend(12u64.to_le_bytes());
        empty_user.extend(u32::MAX.to_le_bytes());
        empty_user.extend(0u64.to_le_bytes());
        empty_user.extend(&SAMPLE[end..end + 12]);
        empty_user.extend(((SAMPLE.len() + 24) as u64).to_le_bytes());
        assert!(read_native_3dm(&empty_user).is_err());
        let mut b = SAMPLE[..end].to_vec();
        b.extend(0x10000eeeu32.to_le_bytes());
        b.extend(24u64.to_le_bytes());
        b.extend(0x82000011u32.to_le_bytes());
        b.extend(37u64.to_le_bytes());
        b.extend(u32::MAX.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend(&SAMPLE[end..end + 12]);
        b.extend(((SAMPLE.len() + 36) as u64).to_le_bytes());
        assert!(
            matches!(read_native_3dm(&b),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("unrecognized archive table"))
        );
    }
    #[test]
    fn io_3dm_v2_refuses_truncation_bad_crc_unrecognized_archive_and_trailing_bytes() {
        for cut in [0, 31, 32, SAMPLE.len() / 2, SAMPLE.len() - 1] {
            assert!(read_native_3dm(&SAMPLE[..cut]).is_err());
        }
        let mut b = SAMPLE.to_vec();
        b.push(0);
        assert!(read_native_3dm(&b).is_err());
        assert!(read_native_3dm(b"TOMO3DM\0private exchange").is_err());
        let mut b = SAMPLE.to_vec();
        let i = b.windows(16).position(|w| w == UUID_CURVE).unwrap();
        b[i + 16] ^= 1;
        assert!(matches!(
            read_native_3dm(&b),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
    #[test]
    fn io_3dm_v2_refuses_unknown_geometry_without_partial_result() {
        let mut b = SAMPLE.to_vec();
        let i = b.windows(16).position(|w| w == UUID_SURFACE).unwrap();
        b[i] ^= 0x40;
        let crc = crc32(&[&b[i..i + 16]]);
        b[i + 16..i + 20].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(
            read_native_3dm(&b),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }

    #[test]
    fn external_mcneel_point_enters_session_at_exact_si_coordinates() {
        // Created independently with rhino3dm 9.2.0, File3dm.ToByteArray(Version=8):
        // model units mm, layer Survey, AddPoint(1234567.25,-345.5,457.125).
        let bytes=include_bytes!("../brep/v2/testdata/m1_native_point_mm.3dm");
        let f=read_native_3dm(bytes).unwrap();
        assert_eq!(f.unit_system,2);
        assert_eq!(f.objects.len(),1);
        assert_eq!(f.objects[0].attributes.name,"survey-datum");
        let entities=f.prepare_session_geometry().unwrap();
        let [KernelEntityV2::Point{point,..}]=entities.as_slice() else{panic!("expected model point")};
        assert_eq!(*point,Vec3::new(1234567.25,-345.5,457.125)*0.001);
    }

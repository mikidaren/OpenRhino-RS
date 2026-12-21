    use super::*;
    use crate::brep::v2::{measure, validate};
    const FILE: &[u8] = include_bytes!("../brep/v2/testdata/w4_topology_native.3dm");
    // McNeel rhino3dm 9.2.0, Brep.CreateTrimmedPlane(plane, closed polygon),
    // ToByteArray(Version=8) and independent FromByteArray re-open; 1 face / 4
    // edges / 4 vertices, valid open B-Rep. The .3dm is sanitized native data.
    #[test]
    fn io_3dm_v2_trimmed_open_plane_has_four_free_edges() {
        use crate::brep::v2::{ShellKind, Surface3D};
        let file =
            read_native_3dm(include_bytes!("../brep/v2/testdata/p2b_trimmed_native.3dm")).unwrap();
        let Native3dmGeometry::Body(b) = &file.objects[0].geometry else {
            panic!("missing trimmed sheet")
        };
        validate::validate(b, 1e-9).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        assert_eq!((b.faces.len(), b.coedges.len(), b.edges.len()), (1, 4, 4));
        assert!(b.coedges.iter().all(|c| c.twin.is_none()));
        assert!(matches!(b.faces[0].surface, Surface3D::Plane { .. }));
        assert_eq!(b.vertices[0].position, Vec3::new(-0.5, 0.025, 0.));
        let original = file.objects[0].source_brep.as_ref().unwrap();
        assert!(matches!(
            original.supports[0],
            Native3dmFaceSupport::Plane { .. }
        ));
        assert_eq!(original.face_surface_indices, vec![0]);
        let crate::brep::v2::PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } = &original.trims[0].curve
        else {
            panic!("native two-pole trim was discarded")
        };
        assert_eq!(
            (*degree, knots.len(), control_points[0].position),
            (1, 4, [-500., 25.])
        );
        assert_eq!(control_points[1].position, [1700., 50.]);
        assert_eq!(knots[2], domain.max);
        assert!((domain.max - 2200.1420408691797).abs() < 1e-10);
    }
    #[test]
    fn io_3dm_v2_preserves_real_nonplanar_nurbs_face() {
        use crate::brep::v2::{PCurve2D, ShellKind, Surface3D};
        // Independent ON_Brep from native NurbsSurface.ToBrep, non-unit/wrapped
        // domains [-2,3] × [1,7], four separate authored trim/edge curves.
        let f = read_native_3dm(include_bytes!(
            "../brep/v2/testdata/p2b_saddle_sheet_native.3dm"
        ))
        .unwrap();
        let Native3dmGeometry::Body(b) = &f.objects[0].geometry else {
            panic!("lost face")
        };
        validate::validate(b, 1e-9).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
            panic!("saddle flattened")
        };
        assert_eq!(
            (surface.domain_u(), surface.domain_v()),
            ((-2., 3.), (1., 7.))
        );
        assert_eq!(surface.evaluate(0.5, 4.), Vec3::new(1.5, 2.5, 0.25));
        let src = f.objects[0].source_brep.as_ref().unwrap();
        assert_eq!(src.trims.len(), 4);
        assert!(src
            .trims
            .iter()
            .all(|t| matches!(t.curve, PCurve2D::NurbsCurve { .. })));
        assert_eq!(src.edges.len(), 4);
        assert!(src.edges.iter().all(|e|matches!(&e.curve,Curve3D::NurbsCurve{curve} if curve.degree==1 && curve.domain()==(e.domain.min,e.domain.max))));
        assert!(b.coedges.iter().all(|c| c.twin.is_none()));
        assert_eq!(b.coedges.len(), 4);
    }
    #[test]
    fn io_3dm_v2_shared_edges_real_on_brep() {
        let file = read_native_3dm(FILE).unwrap();
        let Native3dmGeometry::Body(b) = &file.objects[0].geometry else {
            panic!("expected exact solid")
        };
        assert_eq!(
            (
                b.shells.len(),
                b.faces.len(),
                b.loops.len(),
                b.coedges.len(),
                b.edges.len(),
                b.vertices.len()
            ),
            (1, 6, 6, 24, 12, 8)
        );
        let source = file.objects[0].source_brep.as_ref().unwrap();
        assert_eq!((source.trims.len(), source.supports.len()), (24, 6));
        assert!(source
            .supports
            .iter()
            .all(|s| matches!(s, Native3dmFaceSupport::Nurbs(_))));
        validate::validate(b, 1e-9).unwrap();
        let m = measure::measure(b).unwrap();
        assert!((m.volume - 60.).abs() < 1e-10);
        // Source vectors in m: (3,0,0), (4,4,0), (0,5,5). The public
        // fixture is an oblique solid in millimetres, not a canned axis box.
        let area = 2. * (12. + 15. * 2_f64.sqrt() + 20. * 3_f64.sqrt());
        assert!((m.area - area).abs() < 1e-10);
        assert!(m.centroid.distance(Vec3::new(4.5, 6.5, 5.5)) < 1e-10);
        assert_eq!(b.vertices[0].position, Vec3::new(1., 2., 3.));
        use crate::brep::v2::{
            command::{EntityIdV2, KernelCommandV2},
            session::KernelSessionV2,
        };
        let mut session = KernelSessionV2::new("native-3dm-read").unwrap();
        let eid = EntityIdV2(b.id.0.clone());
        session
            .execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            })
            .unwrap();
        assert_eq!(session.body(&eid).unwrap(), b);
        session.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(session.body(&eid).is_err());
        session.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(session.body(&eid).unwrap(), b);
        use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(b, schema).unwrap();
            assert!(text.contains("ADVANCED_FACE"));
            let re = read_step(&text).unwrap();
            let mass = measure::measure(&re).unwrap();
            assert!((mass.volume - m.volume).abs() < 1e-9);
            assert_eq!(re.edges.len(), 12);
        }
    }
    #[test]
    fn io_3dm_v2_rejects_unmapped_face_material_instead_of_dropping_it() {
        let mut bytes = FILE.to_vec();
        let k = bytes
            .windows(16)
            .position(|w| w == brep_import::CLASS_BREP)
            .unwrap()
            + 32;
        let base = k + 1;
        let mut r = Read(&bytes[base..]);
        let n = r.0.len();
        for _ in 0..7 {
            r.expect(0x40008000).unwrap();
        }
        let data = base + n - r.0.len() + 12;
        let ch = r.expect(0x40008000).unwrap();
        let size = ch.data.len();
        let mut faces = Read(ch.data);
        faces.take(5 + 4).unwrap();
        let loops = faces.u32().unwrap() as usize;
        faces.take(loops * 4 + 4 + 4).unwrap();
        let field = data + size - faces.0.len();
        bytes[field..field + 4].copy_from_slice(&2i32.to_le_bytes());
        let crc = crc32(&[&bytes[data..data + size]]);
        bytes[data + size..data + size + 4].copy_from_slice(&crc.to_le_bytes());
        assert!(
            matches!(read_native_3dm(&bytes),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("per-face render material"))
        );
    }
    #[test]
    fn io_3dm_v2_detects_real_trim_twin_corruption_even_with_valid_crc() {
        let mut file = FILE.to_vec();
        // Locate the native B-Rep class using its binary UUID, then traverse the
        // chunk structure rather than relying on a byte offset within the fixture.
        let u = file
            .windows(16)
            .position(|w| w == brep_import::CLASS_BREP)
            .unwrap();
        let start = u + 32;
        let original = &file[start..];
        let mut r = Read(&original[1..]);
        for _ in 0..5 {
            r.expect(0x40008000).unwrap();
        }
        let pos = start + original.len() - r.0.len();
        let child = r.expect(0x40008000).unwrap();
        let n = child.data.len();
        let data = pos + 12;
        // first trim: index, 2D curve id, domain, edge id, endpoints, reverse flag.
        file[data + 5 + 36..data + 5 + 40].copy_from_slice(&1u32.to_le_bytes());
        let crc = crc32(&[&file[data..data + n]]);
        file[data + n..data + n + 4].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(
            read_native_3dm(&file),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }

use super::*;
use crate::brep::v2::{
    primitives::{create_box, create_cylinder},
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, PCurve2D, ShellKind,
};

fn bytes(g: &Native3dmGeometry, unit: u32) -> (u64, Vec<u8>) {
    let row = encode_geometry(g, unit).unwrap();
    (row.object_type, row.class_record.into_bytes())
}
fn record(raw: &[u8]) -> ([u8; 16], Chunk<'_>) {
    let mut r = Read(raw);
    let out = class(r.expect(CLASS).unwrap()).unwrap();
    r.done().unwrap();
    out
}
fn curve(g: Curve3D, unit: u32) -> Curve3D {
    let (ty, b) = bytes(&Native3dmGeometry::Curve(g), unit);
    let (id, data) = record(&b);
    assert_eq!(
        id,
        if matches!(
            decode_analytic_curve(id, &data, ty, unit).unwrap(),
            Some(Native3dmGeometry::Curve(Curve3D::Line { .. }))
        ) {
            LINE_UUID
        } else {
            ARC_UUID
        }
    );
    let Some(Native3dmGeometry::Curve(curve)) = decode_analytic_curve(id, &data, ty, unit).unwrap()
    else {
        panic!("no native analytic curve")
    };
    curve
}

#[test]
fn native_iso_tags_classify_real_skew_plane_trims_without_changing_geometry(){
    use crate::brep::v2::SurfaceDomain;
    let skew=SurfaceDomain{u:ParameterRange{min:-0.8739937374806561,max:3.1657496811354244},
        v:ParameterRange{min:0.,max:4.681645887845223}};
    // Real Scale1D+ChamferEdge cap trace: one endpoint residual 3.47e-18.
    let a=Vec3::new(0.20000000000000004,3.469446951953614e-18,0.);
    let b=Vec3::new(3.004001404494074,0.,0.);
    assert_eq!(iso_tag(a,b,skew),4);
    assert_eq!(iso_tag(b,a,skew),4);
    let rim=SurfaceDomain{u:ParameterRange{min:0.20000000000000004,max:3.8},v:ParameterRange{min:0.2,max:2.8}};
    assert_eq!(iso_tag(Vec3::new(0.20000000000000018,2.8,0.),Vec3::new(0.20000000000000004,0.2,0.),rim),3);
    assert_eq!(iso_tag(Vec3::new(1.,1.,0.),Vec3::new(3.,1.+1e-16,0.),rim),2);
    assert_eq!(iso_tag(Vec3::new(1.,1.,0.),Vec3::new(3.,1.01,0.),rim),0);
}

#[test]
fn native_analytic_classes_preserve_line_arc_circle_without_refitting() {
    let f = Plane::xy();
    for native in [
        Curve3D::Line {
            start: Vec3::new(-2., 0.125, 3.),
            end: Vec3::new(1., 2., 4.),
        },
        Curve3D::Arc {
            frame: f,
            radius: 2.,
            angles: ParameterRange {
                min: -0.5,
                max: 1.25,
            },
        },
        Curve3D::Circle {
            frame: f,
            radius: 0.125,
        },
    ] {
        for unit in [2, 4] {
            assert_eq!(curve(native.clone(), unit), native);
        }
    }
    assert!(encode_geometry(
        &Native3dmGeometry::Curve(Curve3D::Ellipse {
            frame: f,
            radius_x: 2.,
            radius_y: 1.
        }),
        4
    )
    .is_err());
    assert!(encode_geometry(
        &Native3dmGeometry::Curve(Curve3D::Arc {
            frame: f,
            radius: 1.,
            angles: ParameterRange {
                min: 0.,
                max: TAU.next_down()
            },
        }),
        4
    )
    .is_err());
    let decimal_line = Curve3D::Line {
        start: Vec3::new(0.1, 0.3, -0.),
        end: Vec3::new(2., 0.375, 0.),
    };
    let Curve3D::Line { start, end } = curve(decimal_line, 2) else {
        panic!("native millimetre line changed class")
    };
    assert_eq!(start.x.to_bits(), 0.1f64.to_bits());
    assert_eq!(start.y.to_bits(), 0.3f64.to_bits());
    assert_eq!(start.z.to_bits(), (-0.0f64).to_bits());
    assert_eq!(end.y.to_bits(), 0.375f64.to_bits());
}

#[test]
fn native_unit_inverse_preserves_bits_and_refuses_a_missing_reader_image() {
    let mm = Units::new(2).unwrap();
    assert_eq!(mm.archive(0.3, 1.).unwrap(), 300.);
    // All algebraic proposals above produce 38.1 for this weighted
    // pole. Its immediate smaller neighbor does restore the input.
    let (position, weight) = (0.127f64, 0.3f64);
    let canonical = (position / mm.scale) * weight;
    assert_ne!(((canonical / weight) * mm.scale).to_bits(), position.to_bits());
    let encoded = mm.archive(position, weight).unwrap();
    assert_eq!(encoded.to_bits(), canonical.next_down().to_bits());
    assert_eq!(((encoded / weight) * mm.scale).to_bits(), position.to_bits());
    assert_eq!(mm.archive(position, weight).unwrap().to_bits(), encoded.to_bits());
    // 0.009 lies strictly in the gap between two adjacent native
    // millimetre floats' images. No other native f64 can recover it.
    let missing = 0.009;
    assert!(9.0f64.next_down() * mm.scale < missing && missing < 9. * mm.scale);
    assert!(mm.archive(missing, 1.).is_err());
    assert!(encode_geometry(
        &Native3dmGeometry::Curve(Curve3D::Line {
            start: Vec3::new(missing, 0., 0.),
            end: Vec3::new(1., 0., 0.),
        }),
        2,
    )
    .is_err());
    assert!(mm.archive(1., 0.).is_err());
    assert!(mm.archive(1., -1.).is_err());
}

#[test]
fn native_rational_splines_keep_all_cv_weights_and_independent_native_domains() {
    let c = NurbsCurve::new(
        2,
        vec![-2., -2., -2., 3., 3., 3.],
        vec![
            ControlPoint::new(Vec3::new(0., 1., 0.), 0.5),
            ControlPoint::new(Vec3::new(2., -0.5, 1.), 1.5),
            ControlPoint::new(Vec3::new(4., 2., 0.), 2.),
        ],
        false,
    )
    .unwrap();
    let kp = vec![2., 2., 2., 6., 6., 6.];
    let kv = vec![-2., -2., 5., 5.];
    let s = NurbsSurface::new(
        2,
        1,
        kp,
        kv,
        3,
        2,
        (0..3)
            .flat_map(|i| {
                (0..2).map(move |j| {
                    ControlPoint::new(
                        Vec3::new(i as f64, j as f64, 0.25 * f64::from(i * j)),
                        [0.5, 1.5, 2.][i as usize],
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    for g in [
        Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve: c.clone() }),
        Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface: s.clone() }),
    ] {
        let (ty, b) = bytes(&g, 4);
        let (id, data) = record(&b);
        assert_eq!(geom(id, data, ty).unwrap(), g);
    }

    let mut invalid = c.clone();
    invalid.closed = true;
    assert!(encode_geometry(
        &Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve: invalid }),
        4
    )
    .is_err());
    let mut invalid = c;
    invalid.control_points[1].pos.x = 0.003; // with weight 1.5, no native homogeneous float reads back to this value
    assert!(encode_geometry(
        &Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve: invalid }),
        4
    )
    .is_err());
}

fn compare_topology(a: &BrepBodyV2, b: &BrepBodyV2) {
    assert_eq!(a.placement, b.placement);
    let attach = |a: &BrepBodyV2| {
        let vi = indexes(&a.vertices, |x| &x.id).unwrap();
        let ei = indexes(&a.edges, |x| &x.id).unwrap();
        let ti = indexes(&a.coedges, |x| &x.id).unwrap();
        let li = indexes(&a.loops, |x| &x.id).unwrap();
        (
            a.vertices.iter().map(|p| p.position).collect::<Vec<_>>(),
            a.edges
                .iter()
                .map(|ex| {
                    (
                        ix(&vi, &ex.start).unwrap(),
                        ix(&vi, &ex.end).unwrap(),
                        ex.curve.clone(),
                        ex.domain,
                    )
                })
                .collect::<Vec<_>>(),
            a.coedges
                .iter()
                .map(|c| {
                    (
                        ix(&ei, &c.edge).unwrap(),
                        c.twin.as_ref().map(|t| ix(&ti, t).unwrap()),
                        c.orientation,
                        c.pcurve.clone(),
                    )
                })
                .collect::<Vec<_>>(),
            a.loops
                .iter()
                .map(|l| {
                    l.coedges
                        .iter()
                        .map(|i| ix(&ti, i).unwrap())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>(),
            a.faces
                .iter()
                .map(|f| {
                    (
                        f.surface.clone(),
                        f.domain,
                        f.orientation,
                        f.outer_loop.as_ref().map(|l| ix(&li, l).unwrap()),
                        f.inner_loops
                            .iter()
                            .map(|l| ix(&li, l).unwrap())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
            a.shells[0].kind,
        )
    };
    assert_eq!(attach(a), attach(b));
}
fn check_brep(b: BrepBodyV2, unit: u32) -> Native3dmBrepSource {
    let (ty, archive) = bytes(&Native3dmGeometry::Body(b.clone()), unit);
    let (id, c) = record(&archive);
    assert_eq!((ty, id), (16, brep_import::CLASS_BREP));
    let (out, src) = brep_import::body(c, [9; 16], unit).unwrap();
    validate(&out, 1e-9).unwrap();
    compare_topology(&b, &out);
    assert_eq!(src.trims.len(), b.coedges.len());
    assert_eq!(src.edges.len(), b.edges.len());
    src
}
fn stock_box() -> BrepBodyV2 {
    create_box(
        BodyId("native-export-box".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        3.,
        4.,
    )
    .unwrap()
}

#[test]
fn native_brep_box_complete_twin_graph_and_hole_preserve_plane_chart() {
    let b = stock_box();
    let s = check_brep(b.clone(), 4);
    assert_eq!(
        (s.supports.len(), s.edges.len(), s.trims.len()),
        (6, 12, 24)
    );
    check_brep(b, 2);
    let polygon = |p: [[_; 2]; 4]| {
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: p[i],
                end: p[(i + 1) % 4],
            })
            .collect::<Vec<_>>()
    };
    let sheet = create_planar_srf(
        BodyId("native-export-sheet".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: polygon([[0., 0.], [6., 0.], [6., 5.], [0., 5.]]),
            holes: vec![polygon([[1., 1.], [2., 1.], [2., 2.], [1., 2.]])],
        },
        1e-9,
    )
    .unwrap();
    assert_eq!(sheet.shells[0].kind, ShellKind::Open);
    assert_eq!(sheet.faces[0].inner_loops.len(), 1);
    let proof = check_brep(sheet, 4);
    assert_eq!(proof.trims.iter().filter(|t| t.loop_index == 1).count(), 4);
}

#[test]
fn native_brep_holds_real_bilinear_support_instead_of_flattening_it() {
    let source = read_native_3dm(include_bytes!(
        "../brep/v2/testdata/p2b_saddle_sheet_native.3dm"
    ))
    .unwrap();
    let Native3dmGeometry::Body(b) = &source.objects[0].geometry else {
        panic!("fixture is not a native BRep")
    };
    let s = check_brep(b.clone(), 4);
    assert!(matches!(
        s.supports.as_slice(),
        [Native3dmFaceSupport::Nurbs(_)]
    ));
    assert_eq!(s.trims.len(), 4);
}

#[test]
fn unsupported_curve_or_forged_trim_cannot_silently_produce_reduced_brep() {
    let b = create_cylinder(
        BodyId("native periodic cylinder".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        3.,
    )
    .unwrap();
    let native=check_brep(b,4);
    assert!(native.supports.iter().any(|s|matches!(s,Native3dmFaceSupport::Cylinder{..})));
    let mut b = stock_box();
    if let PCurve2D::Line { start, .. } = &mut b.coedges[0].pcurve {
        start[0] = start[0].next_up();
    }
    assert!(encode_geometry(&Native3dmGeometry::Body(b), 4).is_err());
}

#[test]
fn new_object_geometry_reopens_from_two_complete_native_archive_versions() {
    use super::super::write_container::{
        ArchiveVersion, ArchiveWriter, LAYER_TABLE, OBJECT_TABLE, OPENNURBS_VERSION,
        PROPERTIES_TABLE, SETTINGS_TABLE, UNITS_AND_TOLERANCES,
    };
    const BUDGET: usize = 4 * 1024 * 1024;
    fn table(raw: &[u8], tag: u32) -> Read<'_> {
        let mut c = Read(&raw[32..]);
        while !c.0.is_empty() {
            let p = c.chunk().unwrap();
            if p.tag == tag {
                return Read(p.data);
            }
        }
        panic!("missing fixture table for geometry witness")
    }
    for (version, reference) in [
        (
            ArchiveVersion::V7,
            include_bytes!("../brep/v2/testdata/stage2_editable_mm.3dm").as_slice(),
        ),
        (
            ArchiveVersion::V8,
            include_bytes!("../brep/v2/testdata/w4_nurbs_native.3dm").as_slice(),
        ),
    ] {
        // Only administrative properties/settings/layer/attribute fields
        // come from sanitized McNeel fixture envelopes. Every geometry
        // class below is newly produced by TOMO, never copied/reframed.
        let units = read_native_3dm(reference).unwrap().unit_system;
        let mut archive =
            ArchiveWriter::new(version, "TOMO3D native geometry witness\n", BUDGET).unwrap();
        let stamp = table(reference, PROPERTIES_TABLE)
            .expect(OPENNURBS_VERSION)
            .unwrap();
        archive
            .table(PROPERTIES_TABLE, |w| {
                w.short(OPENNURBS_VERSION, stamp.value)
            })
            .unwrap();
        let setting = table(reference, SETTINGS_TABLE)
            .expect(UNITS_AND_TOLERANCES)
            .unwrap();
        setting.check(&[setting.data]).unwrap();
        archive
            .table(SETTINGS_TABLE, |w| {
                w.long(UNITS_AND_TOLERANCES, |c| c.raw(setting.data))
            })
            .unwrap();
        let layer = table(reference, LAYER_TABLE).expect(0x2000_8050).unwrap();
        let (id, data) = class(Read(layer.data).expect(CLASS).unwrap()).unwrap();
        let mut ld = Read(data.data);
        ld.take(1 + 5 * 4 + 4 + 20).unwrap();
        let n = ld.u32().unwrap() as usize;
        ld.take(n * 2 + 1 + 4 + 4 + 8 + 1 + 16 + 16 + 1).unwrap();
        let split = data.data.len() - ld.0.len();
        let nested = ld.expect(ANON).unwrap();
        archive
            .table(LAYER_TABLE, |w| {
                w.long(0x2000_8050, |c| {
                    c.class(id, |d| {
                        d.raw(&data.data[..split])?;
                        d.long(ANON, |u| u.raw(nested.data))?;
                        d.raw(ld.0)
                    })
                })
            })
            .unwrap();
        let mut objects = table(reference, OBJECT_TABLE);
        let attributes = loop {
            let row = objects.expect(0x2000_8070).unwrap();
            let mut r = Read(row.data);
            let kind = r.expect(0x8200_0071).unwrap().value;
            r.expect(CLASS).unwrap();
            let a = r.expect(0x0200_8072).unwrap();
            if kind == 4 {
                break a;
            }
        };
        attributes.check(&[attributes.data]).unwrap();
        let f = Plane::xy();
        let curve = NurbsCurve::new(
            2,
            vec![2., 2., 2., 6., 6., 6.],
            vec![
                ControlPoint::new(Vec3::new(0., 0., 0.), 0.5),
                ControlPoint::new(Vec3::new(1., 2., 0.), 1.5),
                ControlPoint::new(Vec3::new(2., 0., 0.), 0.5),
            ],
            false,
        )
        .unwrap();
        let s = NurbsSurface::new(
            1,
            1,
            vec![-1., -1., 3., 3.],
            vec![0., 0., 2., 2.],
            2,
            2,
            vec![
                ControlPoint::new(Vec3::new(0., 0., 0.), 0.5),
                ControlPoint::new(Vec3::new(0., 1., 0.), 1.),
                ControlPoint::new(Vec3::new(2., 0., 0.), 1.5),
                ControlPoint::new(Vec3::new(2., 1., 1.), 2.),
            ],
        )
        .unwrap();
        let objects = vec![
            Native3dmGeometry::Curve(Curve3D::Line {
                start: Vec3::new(0.125, 0., 0.),
                end: Vec3::new(2., 1., 0.),
            }),
            Native3dmGeometry::Curve(Curve3D::Arc {
                frame: f,
                radius: 2.,
                angles: ParameterRange {
                    min: 0.25,
                    max: 1.5,
                },
            }),
            Native3dmGeometry::Curve(Curve3D::Circle {
                frame: f,
                radius: 1.,
            }),
            Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve }),
            Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface: s }),
            Native3dmGeometry::Body(stock_box()),
        ];
        archive
            .table(OBJECT_TABLE, |w| {
                for (i, g) in objects.iter().enumerate() {
                    let g = encode_geometry(g, units)?;
                    let mut attributes = attributes.data.to_vec();
                    attributes[1..17].fill(42 + i as u8);
                    w.long(0x2000_8070, |record| {
                        record.short(0x8200_0071, g.object_type)?;
                        record.child(&g.class_record)?;
                        record.long(0x0200_8072, |c| c.raw(&attributes))?;
                        record.short(0x8200_007f, 0)
                    })?;
                }
                Ok(())
            })
            .unwrap();
        let bytes = archive.finish().unwrap();
        let result = read_native_3dm(&bytes).unwrap();
        assert_eq!(result.version, version.number());
        assert_eq!(result.objects.len(), objects.len());
        for (x, y) in objects.iter().zip(&result.objects) {
            match (x, &y.geometry) {
                (Native3dmGeometry::Body(x), Native3dmGeometry::Body(y)) => compare_topology(x, y),
                (x, y) => assert_eq!(x, y),
            }
        }
        if let Ok(dir) = std::env::var("TOMO_WAVE_C_GEOMETRY_OUT") {
            std::fs::write(
                format!("{dir}/tomo-wave-c-geometry-v{}.3dm", version.number() / 10),
                bytes,
            )
            .unwrap();
        }
    }
}

#[test]
fn native_on_point_preserves_world_and_refuses_record_type_mismatch() {
    let pos=Vec3::new(40_000_000.125, -0.3, -0.0);
    for unit in [2,4] {
        let (ty, raw)=bytes(&Native3dmGeometry::Point(pos),unit);
        let (uuid,data)=record(&raw);
        assert_eq!((ty,uuid),(1,POINT_UUID));
        assert!(decode_analytic_curve(uuid,&data,4,unit).is_err());
        let Some(Native3dmGeometry::Point(out))=decode_analytic_curve(uuid,&data,ty,unit).unwrap() else{panic!("missing point")};
        assert_eq!([out.x,out.y,out.z].map(f64::to_bits),[pos.x,pos.y,pos.z].map(f64::to_bits));
    }
    assert!(encode_geometry(&Native3dmGeometry::Point(Vec3::new(f64::NAN,1.,2.)),4).is_err());
}

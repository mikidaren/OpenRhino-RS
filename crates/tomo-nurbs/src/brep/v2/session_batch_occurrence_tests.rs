use super::*;

fn id(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))
}
fn layer(n: u32, parent: Option<DocumentIdV2>) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(n),
        name: format!("Layer {n}"),
        parent,
        material: None,
        color: [0; 4],
        plot_color: [0; 4],
        plot_weight_mm: 0.,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn graph(mm: bool) -> DocumentGraphV2 {
    let (unit_system, metres_per_unit) = if mm { (2, 0.001) } else { (4, 1.) };
    let mut native_transform = [
        [-1., 0.5, 0., 2.],
        [0., 2., 0., 3.],
        [0., 0., 1., 4.],
        [0., 0., 0., 1.],
    ];
    let metre_transform = native_transform;
    for row in &mut native_transform[..3] {
        row[3] /= metres_per_unit;
    }
    DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system,
        metres_per_unit,
        source_omissions: vec![],
        layers: vec![layer(1, None), layer(2, Some(id(1)))],
        materials: vec![],
        groups: vec![],
        objects: vec![],
        definitions: vec![DocumentDefinitionV2 {
            id: id(3),
            name: "Shared".into(),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: 9,
            metres_per_unit: 0.3048,
            custom_unit_name: String::new(),
            members: vec![],
        }],
        instances: vec![DocumentInstanceV2 {
            id: id(4),
            name: "Reflected shear".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            definition: id(3),
            layer: id(2),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform,
            metre_transform,
        }],
    }
}
fn check(g: &DocumentGraphV2, expected: Matrix, op: BatchTransformV2) {
    let source = &g.instances[0];
    let actual = transform_batch_instance(g, source, &op).unwrap();
    assert_eq!(actual.metre_transform, expected);
    let mut want = expected;
    for row in &mut want[..3] {
        row[3] /= g.metres_per_unit;
    }
    assert_eq!(actual.native_transform, want);
    let mut expected_row = source.clone();
    expected_row.native_transform = want;
    expected_row.metre_transform = expected;
    assert_eq!(actual, expected_row);
    let mut candidate = g.clone();
    candidate.instances[0] = actual;
    ValidatedDocumentV2::build(candidate).unwrap();
}
#[test]
fn paired_world_affine_preserves_reflected_shear_and_definition_units() {
    for mm in [false, true] {
        let g = graph(mm);
        let before = g.clone();
        check(
            &g,
            [
                [-1., 0.5, 0., 4.],
                [0., 2., 0., 0.],
                [0., 0., 1., 8.],
                [0., 0., 0., 1.],
            ],
            BatchTransformV2::Move {
                world_displacement: Vec3::new(2., -3., 4.),
            },
        );
        check(
            &g,
            [
                [0., -2., 0., 27.],
                [-1., 0.5, 0., 12.],
                [0., 0., 1., 4.],
                [0., 0., 0., 1.],
            ],
            BatchTransformV2::Rotate {
                world_pivot: Vec3::new(10., 20., 1e100),
                world_axis: Vec3::new(0., 0., 1.),
                quarter_turns: 1,
            },
        );
        check(
            &g,
            [
                [1., -0.5, 0., 4.],
                [0., 2., 0., 3.],
                [0., 0., 1., 4.],
                [0., 0., 0., 1.],
            ],
            BatchTransformV2::Mirror {
                world_axis: KernelTransformAxisV2::X,
                world_coordinate: 3.,
            },
        );
        check(
            &g,
            [
                [-2., 1., 0., 3.],
                [0., 1., 0., 2.],
                [0., 0., 1., 4.],
                [0., 0., 0., 1.],
            ],
            BatchTransformV2::Scale {
                world_pivot: Vec3::new(1., 1., 1.),
                factors: Vec3::new(2., 0.5, 1.),
            },
        );
        check(
            &g,
            [
                [-2., 1., 0., 3.],
                [0., 2., 0., 3.],
                [0., 0., 2., 7.],
                [0., 0., 0., 1.],
            ],
            BatchTransformV2::ScaleReference {
                world_pivot: Vec3::new(1., 1., 1.),
                axes: [true, false, true],
                reference_length: 2.,
                target_length: 4.,
            },
        );
        let src = [
            Vec3::new(1., 1., 1.),
            Vec3::new(2., 1., 1.),
            Vec3::new(1., 2., 1.),
        ];
        let dst = [
            Vec3::new(10., 20., 30.),
            Vec3::new(10., 22., 30.),
            Vec3::new(8., 20., 30.),
        ];
        let expected = [
            [0., -2., 0., 8.],
            [-1., 0.5, 0., 21.],
            [0., 0., 1., 33.],
            [0., 0., 0., 1.],
        ];
        check(
            &g,
            expected,
            BatchTransformV2::Orient3Pt {
                source: src,
                target: dst,
            },
        );
        check(
            &g,
            expected,
            BatchTransformV2::Orient2Pt {
                source: [src[0], src[1]],
                target: [dst[0], dst[1]],
                normal: Vec3::new(0., 0., 1.),
            },
        );
        assert_eq!(g, before);
    }
}
#[test]
fn exact_pair_and_authorized_root_refusals() {
    let mut g = graph(true);
    let op = BatchTransformV2::Move {
        world_displacement: Vec3::new(1., 2., 3.),
    };
    g.layers[0].locked = true;
    assert!(transform_batch_instance(&g, &g.instances[0], &op).is_err());
    g.layers[0].locked = false;
    g.layers[0].visible = false;
    assert!(transform_batch_instance(&g, &g.instances[0], &op).is_err());
    g.layers[0].visible = true;
    let src = g.instances[0].clone();
    let cases = [
        BatchTransformV2::Move {
            world_displacement: Vec3::new(2f64.powi(-54), 0., 0.),
        },
        BatchTransformV2::Move {
            world_displacement: Vec3::new(f64::NAN, 0., 0.),
        },
        BatchTransformV2::Rotate {
            world_pivot: Vec3::zero(),
            world_axis: Vec3::new(1., 1., 0.),
            quarter_turns: 1,
        },
        BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(0., 1., 1.),
        },
        BatchTransformV2::ScaleReference {
            world_pivot: Vec3::zero(),
            axes: [true, false, false],
            reference_length: 3.,
            target_length: 0.,
        },
        BatchTransformV2::ScaleReference {
            world_pivot: Vec3::zero(),
            axes: [true, false, false],
            reference_length: f64::NAN,
            target_length: 1.,
        },
        BatchTransformV2::SetPt {
            axes: [true, false, false],
            world_point: Vec3::zero(),
        },
        BatchTransformV2::Align {
            world_axis: KernelTransformAxisV2::X,
            anchor: super::super::super::session_batch_types::BatchAlignAnchorV2::Min,
            world_coordinate: 1.,
        },
    ];
    for case in cases {
        assert!(
            transform_batch_instance(&g, &src, &case).is_err(),
            "{case:?}"
        );
    }
    let mut wrong = src.clone();
    wrong.native_transform[0][3] = f64::from_bits(wrong.native_transform[0][3].to_bits() + 1);
    assert!(transform_batch_instance(&g, &wrong, &op).is_err());
    // The separately exact additions can still break native/SI pairing.
    // 44 mm -> .044 m; shift 15.625 mm -> .015625 m; the normalized
    // 59.625 mm rounds to a different float than the exact SI sum.
    let mut incompatible = src.clone();
    incompatible.native_transform[0][3] = 44.;
    incompatible.metre_transform[0][3] = 44. * 0.001;
    check_transforms(&incompatible, g.metres_per_unit).unwrap();
    let shift = BatchTransformV2::Move {
        world_displacement: Vec3::new(0.015625, 0., 0.),
    };
    assert!(transform_batch_instance(&g, &incompatible, &shift).is_err());
    wrong = src.clone();
    wrong.owner = DocumentOwnerV2::Definition { id: id(3) };
    wrong.mode = DocumentObjectModeV2::DefinitionMember;
    assert!(transform_batch_instance(&g, &wrong, &op).is_err());
    assert_eq!(g.instances[0], src);

    let third = transform_batch_instance(
        &g,
        &src,
        &BatchTransformV2::ScaleReference {
            world_pivot: Vec3::zero(),
            axes: [true, false, false],
            reference_length: 3.,
            target_length: 1.,
        },
    )
    .unwrap();
    assert!((third.metre_transform[0][0] - (src.metre_transform[0][0] / 3.)).abs() < 1e-12);
    check_transforms(&third, g.metres_per_unit).unwrap();

    let non_dyadic = transform_batch_instance(
        &g,
        &src,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(1.79, 1., 1.),
        },
    )
    .unwrap();
    assert!((non_dyadic.metre_transform[0][0] - (src.metre_transform[0][0] * 1.79)).abs() < 1e-12);
    check_transforms(&non_dyadic, g.metres_per_unit).unwrap();
}

use super::*;

const ROOF_AP214: &str = include_str!("fixtures/unequal-rational-roof-214.stp");

fn replace_once(raw: &str, old: &str, new: &str) -> String {
    assert_eq!(raw.matches(old).count(), 1, "{old}");
    raw.replacen(old, new, 1)
}

fn raw_schemas() -> [(StepSchema, String); 2] {
    let ap242 = replace_once(
        ROOF_AP214,
        "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));",
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    [
        (StepSchema::Ap214, ROOF_AP214.to_owned()),
        (StepSchema::Ap242, ap242),
    ]
}

#[test]
fn mixed_roof_checks_ground_and_eave_line_loci_in_both_schemas() {
    for (schema, raw) in raw_schemas() {
        let b = read_step(&raw).unwrap();
        assert_eq!((b.shells.len(), b.faces.len(), b.edges.len()), (1, 6, 12));
        for (label, line, anchor, vector, z) in
            [("edge00", 55, 9, 54, 0), ("edge10", 59, 17, 58, 3000)]
        {
            assert!(b.edges.iter().any(|edge| edge.id.0 == label));
            let old = format!("#{line}=LINE('',#{anchor},#{vector});");
            assert!(!raw.contains("#154="));
            let tangent = replace_once(
                &raw,
                &old,
                &format!(
                    "#154=CARTESIAN_POINT('',(1000000000000000.,0.,{z}.));\n#{line}=LINE('',#154,#{vector});"
                ),
            );
            // Infinite LINE anchors can move along the authored direction;
            // the finite topological edge, both owners, and all trims are unchanged.
            let reopened = read_step(&tangent).unwrap();
            assert_eq!(reopened, b, "{schema:?} {label}");
            assert_eq!(
                read_step(&write_step(&reopened, schema).unwrap()).unwrap(),
                b
            );
            let off = replace_once(
                &tangent,
                &format!("#154=CARTESIAN_POINT('',(1000000000000000.,0.,{z}.));"),
                &format!("#154=CARTESIAN_POINT('',(1000000000000000.,10.,{z}.));"),
            );
            assert!(parse(&off).is_ok());
            // The 1e12 m along-line parameter used to permit ~28.4 mm
            // under the relative start check, including this 10 mm miss.
            let result = read_step(&off);
            assert!(
                matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                    if reason.contains("STEP line within 1 nm")),
                "{schema:?} {label}: {result:?}"
            );
        }
    }
}

#[test]
fn mixed_roof_wall_chart_allows_tangent_origin_but_not_normal_offset() {
    for (schema, raw) in raw_schemas() {
        let b = read_step(&raw).unwrap();
        assert!(!raw.contains("#154="));
        let tangent = replace_once(
            &raw,
            "#29=AXIS2_PLACEMENT_3D('',#9,#27,#28);",
            "#154=CARTESIAN_POINT('',(1250.,0.,500.));\n#29=AXIS2_PLACEMENT_3D('',#154,#27,#28);",
        );
        let moved = read_step(&tangent).unwrap();
        assert_eq!(moved.vertices, b.vertices);
        assert_eq!(moved.edges, b.edges);
        let wall = moved
            .faces
            .iter()
            .find(|face| face.id.0 == "wall0")
            .unwrap();
        let Surface3D::Plane { frame } = &wall.surface else {
            panic!("wall0 lost its planar support");
        };
        assert_eq!(frame.origin, Vec3::new(1.25, 0., 0.5));
        assert_eq!([wall.domain.u.min, wall.domain.u.max], [-1.25, 4.75]);
        assert_eq!([wall.domain.v.min, wall.domain.v.max], [-0.5, 2.5]);
        assert_eq!(
            read_step(&write_step(&moved, schema).unwrap()).unwrap(),
            moved
        );

        let off = replace_once(
            &tangent,
            "#154=CARTESIAN_POINT('',(1250.,0.,500.));",
            "#154=CARTESIAN_POINT('',(1250.,10.,500.));",
        );
        assert!(parse(&off).is_ok());
        let result = read_step(&off);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason.contains("trim endpoint off supporting plane")),
            "{schema:?}: {result:?}"
        );
    }
}

#[test]
fn mixed_roof_refuses_one_nonzero_direction_component_at_far_anchor() {
    for (schema, raw) in raw_schemas() {
        let b = read_step(&raw).unwrap();
        assert!(!raw.contains("#154="));
        let tangent = replace_once(
            &raw,
            "#55=LINE('',#9,#54);",
            "#154=CARTESIAN_POINT('',(1048576000.,0.,0.));\n#55=LINE('',#154,#54);",
        );
        assert_eq!(read_step(&tangent).unwrap(), b);
        // The only change is the raw y component of #53 (exact binary 2^-48).
        // At the start vertex, the 2^20 m lever arm gives a 2^-28 m
        // miss (about 3.725 nm), despite satisfying the old angle check.
        let off = replace_once(
            &tangent,
            "#53=DIRECTION('',(1.,0.,0.));",
            "#53=DIRECTION('',(1.,0.000000000000003552713678800500929355621337890625,0.));",
        );
        assert!(parse(&off).is_ok());
        let result = read_step(&off);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason.contains("STEP line within 1 nm")),
            "{schema:?} edge00: {result:?}"
        );
    }
}

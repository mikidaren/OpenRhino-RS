use super::*;

#[test]
fn step_mixed_line_seam_checks_3d_master_without_changing_the_two_cylinder_charts() {
    let raw214 = mm_model_with_two_chart_seam();
    let header214 = format!("FILE_SCHEMA(('{}'));", StepSchema::Ap214.name());
    assert_eq!(raw214.matches(&header214).count(), 1);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let raw = raw214.replacen(
            &header214,
            &format!("FILE_SCHEMA(('{}'));", schema.name()),
            1,
        );
        let baseline = read_step(&raw).unwrap();
        let d = parse(&raw).unwrap();
        let seam = d.unique("SEAM_CURVE").unwrap();
        let seam_args = d.args(seam, "SEAM_CURVE", 4).unwrap();
        assert_eq!(seam_args[2].refs().unwrap().len(), 2);
        assert_eq!(seam_args[3].atom().unwrap(), ".PCURVE_S1.");
        let line_id = seam_args[1].id().unwrap();
        let line = d.args(line_id, "LINE", 3).unwrap();
        let anchor = line[1].id().unwrap();
        let vector = line[2].id().unwrap();
        let dir = d.args(vector, "VECTOR", 3).unwrap()[1].id().unwrap();
        assert_eq!(
            d.triple(dir, "DIRECTION").unwrap().normalize(),
            Vec3::unit_z()
        );
        assert_eq!(
            d.triple(anchor, "CARTESIAN_POINT").unwrap(),
            Vec3::new(2., 0., 0.)
        );
        let original = format!("#{line_id}=LINE('',#{anchor},#{vector});");
        assert_eq!(raw.matches(&original).count(), 1);
        let new_anchor = *d.0.keys().next_back().unwrap() + 1;
        let mutate = |y_mm: &str| {
            let changed = raw.replacen(
                &original,
                &format!("#{new_anchor}=CARTESIAN_POINT('',(2.,{y_mm},1000000000000000.));\n#{line_id}=LINE('',#{new_anchor},#{vector});"),
                1,
            );
            parse(&changed).unwrap();
            changed
        };
        // 5e-7 mm is 0.5 nm. The actual 3D line and both charts survive.
        for y_mm in ["0.", "5.E-7"] {
            let reopened = read_step(&mutate(y_mm)).unwrap();
            assert_eq!(reopened, baseline);
            assert_eq!(
                read_step(&write_step(&reopened, schema).unwrap()).unwrap(),
                baseline
            );
        }
        for y_mm in ["5.E-6", "10."] {
            let result = read_step(&mutate(y_mm));
            assert!(
                matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("both rail vertices on the STEP line within 1 nm")),
                "{schema:?}, y={y_mm} mm: {result:?}"
            );
        }
    }
}

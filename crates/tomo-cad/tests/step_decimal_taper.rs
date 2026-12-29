//! A legal named STEP placement convention preserves direct-cross binary64
//! chart axes on a genuinely rotated, decimal, certified convex footing.
use tomo_cad::native_building_solid::{build_foundation, FoundationSpec};
use tomo_nurbs::brep::v2::{
    BodyId, measure::measure, step_io::{read_step, write_step, StepSchema},
};
const DIRECT: &str = "TOMO3D direct-cross planar UV";

#[test]
fn decimal_rotated_tapered_footing_keeps_the_native_chart_and_topology() {
    let body = build_foundation(BodyId("decimal-pad".into()), &FoundationSpec::Tapered {
        origin:[0.15,-0.23,-2.03], rotation_degrees:30.,
        lower:[2.4,1.8], upper:[1.5,1.1], height:0.6,
    }).unwrap();
    let actual = measure(&body).unwrap();
    assert_eq!(body.faces.len(),6);
    assert!((actual.volume-1.728).abs()<1e-9);
    for schema in [StepSchema::Ap214,StepSchema::Ap242] {
        let text = write_step(&body,schema).unwrap();
        assert!(text.contains(DIRECT), "decimal authored basis needs the opt-in chart route");
        let cold = read_step(&text).unwrap();
        assert_eq!(body,cold);
        assert_eq!(measure(&cold).unwrap(),actual);
        assert_eq!(write_step(&cold,schema).unwrap(),text);

        // Mark an ordinary axis lacking the distinguishing direct-cross
        // proof. Its geometry is otherwise untouched: the name alone
        // cannot authorize the new chart convention.
        let forged = text.replacen("AXIS2_PLACEMENT_3D('',",
            &format!("AXIS2_PLACEMENT_3D('{DIRECT}',"),1);
        assert_ne!(forged,text);
        assert!(read_step(&forged).is_err());

        // Follow an actual marked support's own UV association and move
        // one stored 2D endpoint by 1 pm (within ordinary geometric
        // tolerance). Exact direct projection, not display tolerance,
        // must be the admission test.
        let row = |id:&str| text.lines().find(|s| s.starts_with(&format!("{id}="))).unwrap();
        let axis = text.lines().find(|s| s.contains(DIRECT)).unwrap().split_once('=').unwrap().0;
        let support = text.lines().find(|s| s.contains("=PLANE(") && s.ends_with(&format!(",{axis});")))
            .unwrap().split_once('=').unwrap().0;
        let chart = text.lines().find(|s| s.contains(&format!("=PCURVE('',{support},"))).unwrap();
        let rep = chart.rsplit_once(',').unwrap().1.strip_suffix(");").unwrap();
        let spline = row(rep).split_once("('',(").unwrap().1.split_once(')').unwrap().0;
        let point = row(spline).split_once("('',1,(").unwrap().1.split_once(',').unwrap().0;
        let old = row(point);
        let prefix = format!("{point}=CARTESIAN_POINT('',(");
        let (x,y) = old.strip_prefix(&prefix).unwrap().strip_suffix("));").unwrap().split_once(',').unwrap();
        let moved_x = x.parse::<f64>().unwrap()+1e-12;
        let moved = text.replacen(old,&format!("{prefix}{moved_x:.16},{y}));"),1);
        assert_ne!(text,moved);
        assert!(read_step(&moved).is_err());
    }
}

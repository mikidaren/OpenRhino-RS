//! Compound sloped roofs retain an exact roof-local carrier and world placement.
use tomo_cad::native_building_solid::{build_roof_panel, RoofPanelSpec};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId, measure::measure, step_io::{write_step, read_step, StepSchema}};

#[test]
fn compound_slope_concave_roof_has_exact_native_step_carrier() {
    let spec=RoofPanelSpec {
        origin:[0.15,-0.23,3.001], rotation_degrees:30.,
        footprint:vec![[0.,0.],[3.,0.],[3.,1.],[1.,1.],[1.,2.],[0.,2.]],
        rise_per_x:0.35, rise_per_y:0.07, thickness:0.2,
    };
    let body=build_roof_panel(BodyId("compound-roof".into()), &spec).unwrap();
    let angle=spec.rotation_degrees.to_radians();
    let (s,c)=angle.sin_cos();
    let rotate=|v:Vec3| Vec3::new(c*v.x-s*v.y,s*v.x+c*v.y,v.z);
    let origin=Vec3::new(spec.origin[0],spec.origin[1],spec.origin[2]);
    let normal=rotate(Vec3::new(-spec.rise_per_x,-spec.rise_per_y,1.).normalize());
    let world=body.vertices.iter().map(|v|body.placement.world_point(v.position).unwrap()).collect::<Vec<_>>();
    assert_eq!(world.len(),spec.footprint.len()*2);
    for &[x,y] in &spec.footprint {
        let top=origin+rotate(Vec3::new(x,y,spec.rise_per_x*x+spec.rise_per_y*y));
        for expected in [top,top-normal*spec.thickness] {
            assert!(world.iter().any(|p|p.distance(expected)<1e-9),"missing authored corner {expected:?}");
        }
    }
    let expected=4.*(1.+spec.rise_per_x.powi(2)+spec.rise_per_y.powi(2)).sqrt()*spec.thickness;
    assert!((measure(&body).unwrap().volume-expected).abs()<1e-9);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let text=write_step(&body,schema).unwrap();
        let cold=read_step(&text).unwrap();
        assert_eq!(cold,body);
        assert_eq!(write_step(&cold,schema).unwrap(),text);
    }
}

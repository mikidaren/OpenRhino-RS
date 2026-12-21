use super::*;
fn move_by(x:f64,y:f64,z:f64)->BatchTransformV2 {
    BatchTransformV2::Move {world_displacement:Vec3::new(x,y,z)}
}
#[test]
fn batch_array_stations_exact_grid_rail_and_polar() {
    let mut s=KernelSessionV2::new("stations").unwrap();
    let rect=BatchArrayPatternV2::Rectangular {
        counts:[2,3,2],
        world_steps:[Vec3::new(4.,0.,0.),Vec3::new(0.,5.,0.),Vec3::new(0.,0.,6.)]
    };
    let mut expected=vec![];
    for z in 0..2 {for y in 0..3 {for x in 0..2 {
        if x+y+z>0 {expected.push(move_by(4.*x as f64,5.*y as f64,6.*z as f64));}
    }}}
    assert_eq!(array_stations(&s,&rect).unwrap(),expected);
    let rail=EntityIdV2("rail".into());
    s.execute(KernelCommandV2::Line{id:rail.clone(),start:Vec3::new(5.,2.,1.),end:Vec3::new(13.,6.,9.)}).unwrap();
    assert_eq!(array_stations(&s,&BatchArrayPatternV2::Curve{rail,copies:4}).unwrap(),
        (1..=4).map(|i|move_by(2.*i as f64,i as f64,2.*i as f64)).collect::<Vec<_>>());
    let r=BatchArrayPatternV2::Polar{world_pivot:Vec3::zero(),world_axis:-Vec3::unit_z(),quarter_turn_step:-1,copies:3};
    assert_eq!(array_stations(&s,&r).unwrap(),[3,2,1].into_iter().map(|quarter_turns|
        BatchTransformV2::Rotate{world_pivot:Vec3::zero(),world_axis:-Vec3::unit_z(),quarter_turns}).collect::<Vec<_>>());
}
#[test]
fn batch_array_stations_reject_bad_budget_steps_and_nonexact_division() {
    let mut s=KernelSessionV2::new("stations-negative").unwrap();
    let rail=EntityIdV2("rail".into());
    s.execute(KernelCommandV2::Line{id:rail.clone(),start:Vec3::zero(),end:Vec3::unit_x()}).unwrap();
    let before=s.export_checkpoint_json().unwrap();
    for p in [
        BatchArrayPatternV2::Curve{rail,copies:3},
        BatchArrayPatternV2::Linear{world_step:Vec3::zero(),copies:1},
        BatchArrayPatternV2::Linear{world_step:Vec3::unit_x(),copies:0},
        BatchArrayPatternV2::Rectangular{counts:[2,2,1],world_steps:[Vec3::unit_x(),Vec3::unit_x(),Vec3::zero()]},
        BatchArrayPatternV2::Rectangular{counts:[u32::MAX,u32::MAX,2],world_steps:[Vec3::unit_x(),Vec3::unit_y(),Vec3::unit_z()]},
        BatchArrayPatternV2::Rectangular{counts:[1,1,1],world_steps:[Vec3::unit_x(),Vec3::unit_y(),Vec3::unit_z()]},
        BatchArrayPatternV2::Polar{world_pivot:Vec3::zero(),world_axis:Vec3::unit_z(),quarter_turn_step:2,copies:2},
        BatchArrayPatternV2::Polar{world_pivot:Vec3::zero(),world_axis:Vec3::new(1.,1.,0.),quarter_turn_step:1,copies:1}
    ] {assert!(array_stations(&s,&p).is_err());}
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
}

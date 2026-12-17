use super::*;

fn standing_frame() -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(100., 200., 5.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    }).unwrap()
}

#[test]
fn box_side_four_offset_directions_preserve_graph_and_remote_support() {
    let base = BrepBody::create_box("box", [8., 6., 3.], standing_frame()).unwrap();
    let original = to_value(&base).unwrap();
    for (role, axis, support, distance, offset, volume, world_lo, world_hi) in [
        ("x+", 0, 4., 0.25, 0.25, 148.5, 196., 204.25),
        ("x-", 0, -4., -0.25, 0.25, 139.5, 196.25, 204.),
        ("y+", 1, 3., -0.25, -0.25, 138., 2., 7.75),
        ("y-", 1, -3., 0.25, -0.25, 150., 1.75, 8.),
    ] {
        let mut expected = base.0.clone();
        let mut moved = 0;
        for v in &mut expected.vertices {
            if v.point[axis] == support {
                v.point[axis] += offset;
                moved += 1;
            }
        }
        assert_eq!(moved, 4);
        let next = base.resize_face(&format!("box/face/{role}"), distance).unwrap();
        assert_eq!(json!(next), json!(expected), "only target support vertices move");
        let (lo, hi) = next.0.vertices.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            let [x,y,z] = v.point;
            let p = next.placement().world_point(Vec3::new(x,y,z)).unwrap();
            let actual = if axis == 0 { p.y } else { p.z };
            (lo.min(actual), hi.max(actual))
        });
        assert_eq!((lo, hi), (world_lo, world_hi));
        assert_eq!(next.volume().unwrap(), volume);
        let restored = BrepBody::from_archive_json(&serde_json::to_string(&next).unwrap()).unwrap();
        assert_eq!(json!(restored), json!(expected));
        assert_eq!(to_value(&base).unwrap(), original);
    }
}

#[test]
fn box_side_edit_uses_a_durable_renamed_face_and_repeated_moves_keep_frame() {
    let base = BrepBody::create_box("box", [8., 6., 3.], standing_frame()).unwrap();
    let mut graph = to_value(&base).unwrap();
    rename(&mut graph, &BTreeMap::from([("box/face/x+".into(), "panel-opaque".into())]));
    let renamed: BrepBody = from_value(graph).unwrap();
    let wider = renamed.resize_face("panel-opaque", 0.25).unwrap();
    let back = wider.resize_face("panel-opaque", -0.25).unwrap();
    assert_eq!(json!(back), json!(renamed));
    assert_eq!(wider.0.vertices.iter().filter(|v| v.point[0] == 4.25).count(), 4);
}

#[test]
fn box_side_refuses_collapse_unknown_faces_and_non_box_sections() {
    let base = BrepBody::create_box("box", [8., 6., 3.], frame()).unwrap();
    let original = json!(base);
    assert_eq!(base.resize_face("box/face/x-", -8.).unwrap_err(), PrismError::WouldCollapse);
    assert_eq!(base.resize_face("box/face/y+", 0.).unwrap_err(), PrismError::InvalidDistance);
    assert_eq!(base.resize_face("box/face/y+", f64::INFINITY).unwrap_err(), PrismError::InvalidDistance);
    assert_eq!(base.resize_face("box/face/no-shape", 0.25).unwrap_err(), PrismError::UnknownFace);
    assert_eq!(json!(base), original);

    // This prism also has six quads and eight vertices, but is not orthogonal.
    let trapezoid = BrepBody::create_profile(
        "slanted", &[[0.,0.],[8.,0.],[7.,6.],[0.,6.]], None, 3., frame()
    ).unwrap();
    assert_eq!(trapezoid.0.faces.len(), 6);
    assert_eq!(trapezoid.0.vertices.len(), 8);
    let trapezoid_side = &trapezoid.0.faces.iter().find(|f| f.id.contains("/wall/")).unwrap().id;
    assert_eq!(trapezoid.resize_face(trapezoid_side, 0.25).unwrap_err(), UnsupportedGeometry);
    let pierced = slab();
    let side = &pierced.0.faces.iter().find(|f| f.id.contains("/hole/face/wall/")).unwrap().id;
    assert_eq!(pierced.resize_face(side, 0.25).unwrap_err(), UnsupportedGeometry);
}

#[test]
fn pierced_rect_outer_wall_resize_preserves_hole_and_every_graph_id() {
    let original=slab();
    let face_id = original.trace().unwrap().simple_rings().find_map(|(id, ring)|
      ring.filter(|r|r.iter().all(|v|v[0]==6.)).map(|_|id.to_string())
    ).unwrap();
    let mut graph=json!(&original);
    rename(&mut graph,&BTreeMap::from([(face_id,"opaque-exterior".into())]));
    let base:BrepBody=from_value(graph).unwrap();
    let before=json!(&base);
    let mut expected=base.0.clone();
    for v in &mut expected.vertices {
        if v.point[0]==6. {v.point[0]=6.5;}
    }
    for distance in [-2., -2.125] {
        assert_eq!(base.resize_face("opaque-exterior",distance).unwrap_err(),PrismError::WouldCollapse);
    }
    let wider=base.resize_face("opaque-exterior",0.5).unwrap();
    assert_eq!(json!(&wider),json!(&expected));
    assert!((wider.volume().unwrap()-4.8).abs()<1e-10);
    let reopened=BrepBody::from_archive_json(&json!(&wider).to_string()).unwrap();
    assert_eq!(json!(reopened.resize_face("opaque-exterior",-0.5).unwrap()),before);
    assert_eq!(json!(&base),before);
}


mod box_side;
mod opening;
mod split_history;
use super::*;
use crate::brep::prism_command_json;
use tomo_geom::{Plane, Vec3};
use serde_json::{from_value, json, to_value, Value};

fn frame() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}

fn slab() -> BrepBody {
    let raw = prism_command_json(
        r#"{"version":4,"op":"createPiercedProfile","unit":"m","shellId":"s","outer":[[0,0],[6,0],[6,4],[0,4]],"inner":[[2,1],[4,1],[4,2],[2,2]],"height":0.2}"#,
    );
    let mut reply: Value = serde_json::from_str(&raw).unwrap();
    let legacy: PiercedPrism = from_value(reply["body"].take()).unwrap();
    let body = BrepBody::from_v4(&legacy, frame()).unwrap();
    let display = body.display().unwrap();
    assert_eq!(json!(display.triangle_face_ids), reply["triangleFaceIds"]);
    assert_eq!(
        serde_json::from_str::<Value>(&serde_json::to_string(&display.local_mesh).unwrap())
            .unwrap(),
        reply["mesh"]
    );
    body
}

fn rename(value: &mut Value, ids: &BTreeMap<String, String>) {
    match value {
        Value::String(s) => {
            if let Some(name) = ids.get(s) {
                s.clone_from(name);
            }
        }
        Value::Array(v) => {
            for item in v {
                rename(item, ids);
            }
        }
        Value::Object(m) => {
            for item in m.values_mut() {
                rename(item, ids);
            }
        }
        _ => {}
    }
}

#[test]
fn migration_reorder_rename_reopen_then_move_exactly_the_top_vertices() {
    let mut a = slab().0;
    assert_eq!(
        (
            a.vertices.len(),
            a.edges.len(),
            a.coedges.len(),
            a.loops.len(),
            a.faces.len()
        ),
        (16, 24, 48, 12, 10)
    );
    for rim in &mut a.loops {
        let successor = &a.coedges.iter().find(|c| c.id == rim.first).unwrap().next;
        rim.first.clone_from(successor);
    }
    for f in &mut a.faces {
        f.loops.reverse();
    }
    a.shell.faces.reverse();
    let mut raw = json!(a);
    for field in [
        "solid", "body", "mesh", "local", "ring", "height", "inner", "outer",
    ] {
        assert!(raw.get(field).is_none());
    }
    let mut ids = BTreeMap::new();
    for key in ["vertices", "edges", "coedges", "loops", "faces"] {
        let rows = raw[key].as_array_mut().unwrap();
        rows.reverse();
        rows.rotate_left(1);
        for row in rows {
            ids.insert(
                row["id"].as_str().unwrap().to_owned(),
                format!("handle:{}", ids.len() + 300),
            );
        }
    }
    let top = ids["s/face/z+"].clone();
    rename(&mut raw, &ids);
    let loaded: BrepBody = from_value(raw.clone()).unwrap();
    assert_eq!(loaded.top_face_id(), top);
    assert!((loaded.volume().unwrap() - 4.4).abs() < 1e-12);
    assert_eq!(
        loaded.resize_face("s/face/z+", -0.05).unwrap_err(),
        PrismError::UnknownFace
    );
    let edit = loaded.resize_face(&top, -0.05).unwrap();
    let resumed: BrepBody = from_value(json!(edit)).unwrap();
    let view = resumed.display().unwrap();
    assert!((view.volume - 3.3).abs() < 1e-12);
    assert_eq!(
        view.triangle_face_ids
            .iter()
            .filter(|id| **id == top)
            .count(),
        8
    );
    assert_eq!(view.triangle_face_ids.len(), 32);
    assert!(view
        .triangle_face_ids
        .iter()
        .all(|id| ids.values().any(|v| v == id)));
    assert_eq!(json!(loaded), raw);
    let mut moved = 0;
    for v in raw["vertices"].as_array_mut().unwrap() {
        if v["point"][2] == 0.2 {
            v["point"][2] = json!(0.2 - 0.05);
            moved += 1;
        }
    }
    assert_eq!(moved, 8);
    assert_eq!(json!(resumed), raw);
    assert_eq!(
        json!(resumed.resize_face(&top, 0.05).unwrap()),
        json!(loaded)
    );
}

#[test]
fn reject_damaged_graph_before_any_edit() {
    let original = slab();
    for i in 0..13 {
        let mut a = original.0.clone();
        match i {
            0 => a.edges[0].id = a.vertices[0].id.clone(),
            1 => a.coedges[0].reversed = !a.coedges[0].reversed,
            2 => a.coedges[0].twin = a.coedges[1].id.clone(),
            3 => a.coedges[0].next = a.coedges[0].id.clone(),
            4 => a.vertices[0].point[0] += 1e-12,
            5 => a.vertices.push(Vertex {
                id: "isolated".into(),
                point: [11., 0., 0.],
            }),
            6 => a.edges[0].start = "missing".into(),
            7 => a.loops[1].inner = false,
            8 => {
                a.shell.faces.pop();
            }
            9 => a.shell.top_face = a.faces[1].id.clone(),
            10 => {
                for v in &mut a.vertices {
                    if v.point[0] == 2. {
                        v.point[0] = 0.;
                    }
                }
            }
            11 => a.faces[0].loops[0] = a.faces[1].loops[0].clone(),
            _ => {
                a.loops.push(Loop {
                    id: "orphan".into(),
                    inner: true,
                    first: a.loops[0].first.clone(),
                });
            }
        }
        assert!(from_value::<BrepBody>(json!(a)).is_err(), "corruption {i}");
    }
    let mut poisoned = to_value(&original).unwrap();
    poisoned["mesh"] = json!({});
    assert!(from_value::<BrepBody>(poisoned).is_err());
    assert_eq!(
        original.resize_face("s/face/z+", -0.2).unwrap_err(),
        PrismError::WouldCollapse
    );
    assert_eq!(
        original.resize_face("s/hole/face/wall/0", 1.).unwrap_err(),
        UnsupportedGeometry
    );
}

#[test]
fn same_graph_owns_box_and_concave_profile_without_touching_the_neighbour() {
    let sibling =
        BrepBody::from_box(&Prism::create_box("box", [1., 2., 3.]).unwrap(), frame()).unwrap();
    let before = json!(sibling);
    let l = [[0., 0.], [10., 0.], [10., 3.], [4., 3.], [4., 8.], [0., 8.]];
    let profile =
        BrepBody::from_profile(&ProfilePrism::create("l", &l, 0.2).unwrap(), frame()).unwrap();
    assert_eq!(profile.volume().unwrap(), 10.);
    assert_eq!(
        profile
            .resize_face("l/face/z+", 0.1)
            .unwrap()
            .display()
            .unwrap()
            .triangle_face_ids
            .len(),
        20
    );
    assert_eq!(
        sibling
            .resize_face("box/face/z+", -1.)
            .unwrap()
            .volume()
            .unwrap(),
        4.
    );
    assert_eq!(json!(sibling), before);
    let wall = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e8, 0., 0.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    })
    .unwrap();
    let body = slab();
    let mut expected = json!(body);
    expected["placement"] = json!(wall);
    assert_eq!(json!(body.with_placement(wall).unwrap()), expected);
}

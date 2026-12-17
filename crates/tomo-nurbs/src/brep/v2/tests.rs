use super::*;
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};

fn frame() -> Plane {
    Plane {
        origin: Vec3::new(10., 20., 30.),
        x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 1., 0.),
        normal: Vec3::new(0., 0., 1.),
    }
}

#[test]
fn v2_contract_reopens_without_renumbering_or_baking_placement() {
    let raw = json!({
        "schema": BREP_V2_SCHEMA,
        "id": "body-A",
        "placement": frame(),
        "shells": [{"id":"s", "kind":"open", "faces":["f"]}],
        "faces": [{
            "id":"f", "surface":{"kind":"plane", "frame":frame()},
            "domain":{"u":{"min":0.0,"max":1.0},"v":{"min":0.0,"max":1.0}},
            "orientation":"forward", "outer_loop":null, "inner_loops":[]
        }],
        "loops":[], "coedges":[], "edges":[], "vertices":[]
    });
    let body: BrepBodyV2 = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(body.shells[0].faces[0], body.faces[0].id);
    assert_eq!(body.placement.frame(), frame());
    let encoded = serde_json::to_vec(&body).unwrap();
    assert_eq!(
        serde_json::from_slice::<BrepBodyV2>(&encoded).unwrap(),
        body
    );
    assert_eq!(serde_json::from_slice::<Value>(&encoded).unwrap(), raw);
    let mut bad = raw.clone();
    bad["schema"] = json!("tomo.brep/1");
    assert!(serde_json::from_value::<BrepBodyV2>(bad).is_err());
    let mut bad = raw.clone();
    bad["faces"][0]["surface"]["kind"] = json!("triangle_mesh");
    assert!(serde_json::from_value::<BrepBodyV2>(bad).is_err());
    let mut bad = raw;
    bad["faces"][0]["unknown"] = json!(true);
    assert!(serde_json::from_value::<BrepBodyV2>(bad).is_err());
}

#[test]
fn v2_contract_retains_seam_twins_and_lineage_between_distinct_bodies() {
    let link = |id: &str, twin: &str| Coedge {
        id: CoedgeId(id.into()),
        edge: EdgeId("periodic".into()),
        twin: Some(CoedgeId(twin.into())),
        orientation: if id == "one" {
            Orientation::Forward
        } else {
            Orientation::Reversed
        },
        pcurve: PCurve2D::Line {
            start: [0., 0.],
            end: [0., 1.],
            domain: ParameterRange { min: 0., max: 1. },
        },
    };
    let uses = [link("one", "two"), link("two", "one")];
    let encoded = serde_json::to_vec(&uses).unwrap();
    assert_eq!(
        serde_json::from_slice::<[Coedge; 2]>(&encoded).unwrap(),
        uses
    );
    let edge = |body: &str, id: &str| TopologyRef {
        body: BodyId(body.into()),
        entity: TopologyId::Edge(EdgeId(id.into())),
    };
    let map = TopologyEvolution {
        split: vec![SplitTopology {
            from: edge("source", "periodic"),
            into: vec![edge("destination", "e1"), edge("destination", "e2")],
        }],
        ..TopologyEvolution::default()
    };
    let encoded = serde_json::to_vec(&map).unwrap();
    assert_eq!(
        serde_json::from_slice::<TopologyEvolution>(&encoded).unwrap(),
        map
    );
}

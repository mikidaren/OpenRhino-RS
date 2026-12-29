//! Native architectural semantic inventory roundtrip. Optional external oracle runs against this exact CLI output.
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    primitives::create_box,
    session::KernelSessionV2,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, RigidPlacement,
};

fn uid(n: u64) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}
fn plane(pos: [f64; 3]) -> Plane {
    Plane {
        origin: Vec3::new(pos[0], pos[1], pos[2]),
        ..Plane::xy()
    }
}
fn cuboid(name: &str, lo: [f64; 3], hi: [f64; 3]) -> BrepBodyV2 {
    create_box(
        BodyId(name.into()),
        RigidPlacement::try_from(plane(lo)).unwrap(),
        hi[0] - lo[0],
        hi[1] - lo[1],
        hi[2] - lo[2],
    )
    .unwrap()
}
fn cross_section(name: &str, polygon: &[[f64; 2]], origin: [f64; 3], width: f64) -> BrepBodyV2 {
    // Native closed prism from an X/Z polygon swept along +Y.
    let frame = Plane {
        origin: Vec3::new(origin[0], origin[1], origin[2]),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    create_extrude_profile(
        BodyId(name.into()),
        &PlanarProfile {
            frame,
            outer: polygon
                .iter()
                .enumerate()
                .map(|(i, p)| ProfileSegment::Line {
                    start: *p,
                    end: polygon[(i + 1) % polygon.len()],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., width, 0.),
        1e-9,
    )
    .unwrap()
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-b1-mixed-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Value {
        let o = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn json(&self, name: &str, v: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec_pretty(v).unwrap()).unwrap();
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn mixed_architectural_native_products_and_assemblies_roundtrip() {
    let d = Scratch::new();
    let mut bodies = Vec::new();
    let mut occurrences = Vec::new();
    let mut profiles = Vec::new();
    let mut expected = Vec::new();
    let mut by_name = BTreeMap::new();
    let mut next = 100;
    let mut add = |body: BrepBodyV2,
                   class: &str,
                   predefined: &str,
                   ifc_class: &str,
                   volume: f64,
                   parent: Option<&str>,
                   profile: &str| {
        let name = body.id.0.clone();
        let uuid = uid(next);
        next += 5;
        by_name.insert(name.clone(), uuid.clone());
        occurrences.push(json!({"body_id":name,"uuid":uuid,"name":name,"storey_id":"level0","containment_uuid":uid(next-4),
            "class":class,"predefined_type":predefined,"object_type":null,"layer":null,"material":null,"quantity":null}));
        profiles.push(json!({"body_id":name,"profile":profile}));
        expected.push(
            json!({"name":name,"uuid":uuid,"class":ifc_class,"predefined_type":predefined,
            "volume_m3":volume,"parent":parent,"storey":"Ground","containment_uuid":uid(next-4)}),
        );
        bodies.push(body);
    };
    // Three authored disjoint wall voids; explicit fillings (material geometry).
    add(
        cuboid("wall", [0., 0., 0.], [12., 1., 4.]),
        "wall",
        "STANDARD",
        "IfcWall",
        36.,
        None,
        "strict_default",
    );
    add(
        cuboid("door", [1., 0.25, 0.], [3., 0.75, 3.]),
        "door",
        "DOOR",
        "IfcDoor",
        3.,
        None,
        "strict_default",
    );
    add(
        cuboid("window-a", [5., 0.25, 1.], [7., 0.75, 2.5]),
        "window",
        "WINDOW",
        "IfcWindow",
        1.5,
        None,
        "strict_default",
    );
    add(
        cuboid("window-b", [9., 0.25, 1.], [11., 0.75, 2.5]),
        "window",
        "WINDOW",
        "IfcWindow",
        1.5,
        None,
        "strict_default",
    );
    add(
        cuboid("beam", [0., 5., 3.5], [8., 5.5, 4.]),
        "beam",
        "BEAM",
        "IfcBeam",
        2.,
        None,
        "strict_default",
    );
    add(
        cuboid("floor", [0., 1., 0.], [8., 5., 0.25]),
        "slab",
        "FLOOR",
        "IfcSlab",
        8.,
        None,
        "strict_default",
    );
    add(
        cuboid("column", [1., 5., 0.], [1.5, 5.5, 3.5]),
        "column",
        "COLUMN",
        "IfcColumn",
        0.875,
        None,
        "strict_default",
    );
    let steps = [
        [0., 0.],
        [3., 0.],
        [3., 1.5],
        [2., 1.5],
        [2., 1.],
        [1., 1.],
        [1., 0.5],
        [0., 0.5],
    ];
    add(
        cross_section("flight-a", &steps, [14., 2., 0.], 1.5),
        "stair_flight",
        "STRAIGHT",
        "IfcStairFlight",
        4.5,
        Some("stairs"),
        "cardinal_facets",
    );
    add(
        cuboid("landing", [17., 2., 1.25], [18.5, 3.5, 1.5]),
        "slab",
        "LANDING",
        "IfcSlab",
        0.5625,
        Some("stairs"),
        "strict_default",
    );
    add(
        cross_section("flight-b", &steps, [18.5, 2., 1.5], 1.5),
        "stair_flight",
        "STRAIGHT",
        "IfcStairFlight",
        4.5,
        Some("stairs"),
        "cardinal_facets",
    );
    add(
        cuboid("facade-mullion", [4., 8., 0.], [4.25, 8.25, 3.]),
        "member",
        "MULLION",
        "IfcMember",
        0.1875,
        Some("facade"),
        "strict_default",
    );
    add(
        cuboid("facade-panel", [4.25, 8., 0.], [7., 8.25, 3.]),
        "plate",
        "CURTAIN_PANEL",
        "IfcPlate",
        2.0625,
        Some("facade"),
        "strict_default",
    );
    add(
        cuboid("rail-post", [14., 4., 1.5], [14.25, 4.25, 2.5]),
        "member",
        "POST",
        "IfcMember",
        0.0625,
        Some("rail"),
        "strict_default",
    );
    add(
        cuboid("rail-infill", [14.25, 4., 1.5], [17., 4.25, 2.5]),
        "building_element_part",
        "PRECASTPANEL",
        "IfcBuildingElementPart",
        0.6875,
        Some("rail"),
        "strict_default",
    );
    add(
        cuboid("standalone-curtain", [0., 10., 0.], [4., 10.25, 3.]),
        "curtain_wall",
        "NOTDEFINED",
        "IfcCurtainWall",
        3.,
        None,
        "strict_default",
    );
    add(
        cuboid("standalone-rail", [0., 11., 0.], [4., 11.25, 1.]),
        "railing",
        "GUARDRAIL",
        "IfcRailing",
        1.,
        None,
        "strict_default",
    );
    add(
        cuboid("footing", [1., 4., -1.], [3., 6., -0.5]),
        "footing",
        "PAD_FOOTING",
        "IfcFooting",
        2.,
        None,
        "strict_default",
    );
    add(
        cross_section("roof", &[[0., 0.], [4., 0.], [4., 2.]], [0., 1., 4.], 2.),
        "roof",
        "SHED_ROOF",
        "IfcRoof",
        8.,
        None,
        "planar_facets",
    );
    drop(add);
    let mut assemblies = Vec::new();
    for (i, (name, class, ifc_class, predefined, members)) in [
        (
            "stairs",
            "stair",
            "IfcStair",
            "TWO_STRAIGHT_RUN_STAIR",
            vec!["flight-a", "landing", "flight-b"],
        ),
        (
            "facade",
            "curtain_wall",
            "IfcCurtainWall",
            "NOTDEFINED",
            vec!["facade-mullion", "facade-panel"],
        ),
        (
            "rail",
            "railing",
            "IfcRailing",
            "BALUSTRADE",
            vec!["rail-post", "rail-infill"],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let n = 1000 + i as u64 * 10;
        assemblies.push(json!({"uuid":uid(n),"name":name,"class":class,"predefined_type":predefined,
            "object_type":null,"storey_id":"level0","world_frame":plane([0.,0.,0.]),"containment_uuid":uid(n+1),
            "aggregation_uuid":uid(n+2),"member_uuids":members.iter().map(|name|&by_name[*name]).collect::<Vec<_>>() }));
        for occurrence in &mut occurrences {
            if members
                .iter()
                .any(|member| occurrence["name"].as_str() == Some(*member))
            {
                occurrence["containment_uuid"] = json!(uid(n + 2));
            }
        }
        expected.push(
            json!({"name":name,"uuid":uid(n),"class":ifc_class,"predefined_type":predefined,
            "members":members,"volume_m3":null,"parent":null,"storey":"Ground",
            "containment_uuid":uid(n+1),"aggregation_uuid":uid(n+2)}),
        );
    }
    let cutters = [
        cuboid("door-hole", [1., -1., 0.], [3., 3., 3.]),
        cuboid("window-a-hole", [5., -1., 1.], [7., 3., 2.5]),
        cuboid("window-b-hole", [9., -1., 1.], [11., 3., 2.5]),
    ];
    let openings=cutters.iter().enumerate().map(|(i,b)|json!({"host_body_id":"wall","opening_body_id":b.id.0,
        "uuid":uid(2000+i as u64),"name":b.id.0,"relation_uuid":uid(2010+i as u64),"predefined_type":"opening"})).collect::<Vec<_>>();
    let fills = ["door", "window-a", "window-b"]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            json!({"opening_uuid":uid(2000+i as u64),
        "filling_body_id":name,"relation_uuid":uid(2020+i as u64)})
        })
        .collect::<Vec<_>>();
    let expected_openings = cutters
        .iter()
        .enumerate()
        .map(|(i, b)| {
            json!({"name":b.id.0,"uuid":uid(2000+i as u64),
        "host":"wall","fill":(["door","window-a","window-b"][i]),
        "volume_m3":([24.,12.,12.][i]),"void_uuid":uid(2010+i as u64),"fill_uuid":uid(2020+i as u64)})
        })
        .collect::<Vec<_>>();
    let n = bodies.len();
    bodies.extend(cutters);
    let mut session = KernelSessionV2::new("architectural-b1").unwrap();
    session.import_bodies_atomic_at(0, bodies).unwrap();
    let checkpoint = session.export_checkpoint_json().unwrap();
    fs::write(d.0.join("source.json"), &checkpoint).unwrap();
    d.json("mapping.json",&json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":session.revision(),
        "mapping":{
            "project":{"id":"project","uuid":uid(1),"name":"Generic mixed architectural model"},
            "spatial":[
                {"id":"site","uuid":uid(2),"name":"Site","parent_id":"project","aggregation_uuid":uid(3),"kind":"site","world_frame":plane([0.,0.,0.])},
                {"id":"building","uuid":uid(4),"name":"Building","parent_id":"site","aggregation_uuid":uid(5),"kind":"building","world_frame":plane([0.,0.,0.])},
                {"id":"level0","uuid":uid(6),"name":"Ground","parent_id":"building","aggregation_uuid":uid(7),"kind":"storey","world_frame":plane([0.,0.,0.])}],
            "materials":[],"occurrences":occurrences,"assemblies":assemblies
        },"profiles":profiles,"openings":openings,"fills":fills}));
    d.json(
        "expected.json",
        &json!({"products":expected,"openings":expected_openings}),
    );
    let receipt = d.run(&[
        "ifc",
        "export-model",
        "source.json",
        "--mapping",
        "mapping.json",
        "--out",
        "architecture.ifc",
    ]);
    assert_eq!(receipt["occurrences"].as_array().unwrap().len(), n);
    assert_eq!(
        fs::read_to_string(d.0.join("source.json")).unwrap(),
        checkpoint
    );
    let text = fs::read_to_string(d.0.join("architecture.ifc")).unwrap();
    let read = tomo_cad::ifc4::read_ifc4_planar_exchange(&text).unwrap();
    assert_eq!(read.bodies.len(), n);
    assert_eq!(read.openings.len(), 3);
    let model = serde_json::to_value(&read.model).unwrap();
    assert_eq!(model["assemblies"].as_array().unwrap().len(), 3);
    for a in &assemblies {
        let restored = model["assemblies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["uuid"] == a["uuid"])
            .unwrap();
        assert_eq!(restored["class"], a["class"]);
        // The legacy default is deliberately omitted in native JSON, but
        // the actual IFC enum remains NOTDEFINED.
        assert_eq!(restored["predefined_type"].as_str().unwrap_or("NOTDEFINED"), a["predefined_type"].as_str().unwrap());
        assert_eq!(restored["containment_uuid"], a["containment_uuid"]);
        assert_eq!(restored["aggregation_uuid"], a["aggregation_uuid"]);
        let ids = |v: &Value| {
            v.as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_str().unwrap().to_owned())
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(ids(&restored["member_uuids"]), ids(&a["member_uuids"]));
    }
    for a in &occurrences {
        let restored = model["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["uuid"] == a["uuid"])
            .unwrap();
        assert_eq!(restored["class"], a["class"]);
        // The legacy default is deliberately omitted in native JSON, but
        // the actual IFC enum remains NOTDEFINED.
        assert_eq!(restored["predefined_type"].as_str().unwrap_or("NOTDEFINED"), a["predefined_type"].as_str().unwrap());
        assert_eq!(restored["containment_uuid"], a["containment_uuid"]);
    }
    let wall = read
        .model
        .occurrences
        .iter()
        .find(|o| o.name == "wall")
        .unwrap();
    let wall_body = read.bodies.iter().find(|b| b.id == wall.body_id).unwrap();
    assert_eq!(
        tomo_nurbs::brep::v2::measure::measure(wall_body)
            .unwrap()
            .volume,
        36.
    );
    let imported = d.run(&["ifc", "import", "architecture.ifc", "--out", "source-bound.json"]);
    assert_eq!(imported["body_count"], n);
    d.run(&["ifc", "checkpoint", "source-bound.json", "--out", "cold.json"]);
    let cold = KernelSessionV2::import_checkpoint_json(
        "mixed-local-file-cold", &fs::read_to_string(d.0.join("cold.json")).unwrap(),
    ).unwrap();
    assert_eq!(cold.entities().count(), n);
    let reexport = d.run(&["ifc", "re-export", "source-bound.json", "--out", "returned.ifc"]);
    assert_eq!(reexport["cold_reimport_verified"], true);
    let returned = d.run(&["ifc", "import", "returned.ifc", "--out", "returned.json"]);
    assert_eq!(returned["body_count"], n);
    if let Some(path) = std::env::var_os("TOMO_B1_ARCHITECTURAL_PROOF") {
        let out = PathBuf::from(path);
        fs::create_dir_all(&out).unwrap();
        for name in [
            "source.json",
            "mapping.json",
            "expected.json",
            "architecture.ifc",
            "returned.ifc",
            "source-bound.json",
            "cold.json",
        ] {
            fs::copy(d.0.join(name), out.join(name)).unwrap();
        }
        fs::write(
            out.join("receipt.json"),
            serde_json::to_vec_pretty(&receipt).unwrap(),
        )
        .unwrap();
    }
}

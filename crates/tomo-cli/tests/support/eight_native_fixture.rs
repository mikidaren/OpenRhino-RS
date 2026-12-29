//! One editable native source document shared by the IFC4, 3DM and STEP checks.
//! Usage: cargo run -p tomo-cli --example eight_native_exchange_fixture -- NEW_OUTPUT_DIRECTORY
use serde_json::json;
use std::{fs, path::Path};
use tomo_cad::{
    native_building_linear::{build_linear_building, LinearBuildingPath, LinearBuildingRecipe},
    native_building_solid::{build_foundation, build_roof_panel, FoundationSpec, RoofPanelSpec},
    native_building_stair::{build_stair, StairFlightSpec, StairLandingSpec, StairRecipe},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    measure::measure,
    primitives::create_box,
    session::KernelSessionV2,
    session_document::{
        DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentGroupV2,
        DocumentIdV2, DocumentLayerV2, DocumentMaterialSourceV2, DocumentObjectModeV2,
        DocumentObjectV2, DocumentOwnerV2,
    },
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, RigidPlacement, ShellKind,
};

fn uid(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}
fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(uid(n))
}
fn plane(origin: [f64; 3]) -> Plane {
    Plane { origin: Vec3::new(origin[0], origin[1], origin[2]), ..Plane::xy() }
}
fn rectangle(x0: f64, z0: f64, x1: f64, z1: f64) -> [[f64; 2]; 4] {
    [[x0,z0], [x1,z0], [x1,z1], [x0,z1]]
}
fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    points.iter().enumerate().map(|(i, &start)| ProfileSegment::Line {
        start, end: points[(i + 1) % points.len()],
    }).collect()
}
fn section(name: &str, origin: [f64; 3], outer: &[[f64;2]], holes: &[[[f64; 2];4]], width: f64) -> BrepBodyV2 {
    let frame = Plane {x_axis: Vec3::unit_x(), y_axis: Vec3::unit_z(), normal: -Vec3::unit_y(),
        ..plane(origin)};
    let holes = holes.iter().map(|hole| {
        let mut cw = *hole;
        cw.reverse();
        ring(&cw)
    }).collect();
    create_extrude_profile(BodyId(name.into()), &PlanarProfile {frame, outer: ring(outer), holes},
        -Vec3::unit_y()*width, 1e-9).unwrap()
}
fn box_at(name: &str, start: [f64; 3], size: [f64; 3]) -> BrepBodyV2 {
    create_box(BodyId(name.into()), RigidPlacement::try_from(plane(start)).unwrap(), size[0], size[1], size[2]).unwrap()
}
struct Part {
    body: BrepBodyV2,
    category: usize,
    class: &'static str,
    predefined: &'static str,
    profile: &'static str,
}
impl Part {
    fn planar(body: BrepBodyV2, category: usize, class: &'static str, predefined: &'static str) -> Self {
        Self {body, category, class, predefined, profile: "planar_facets"}
    }
    fn box_part(body: BrepBodyV2, category: usize, class: &'static str, predefined: &'static str) -> Self {
        Self {body, category, class, predefined, profile: "strict_default"}
    }
}
const CATEGORIES: [&str; 8] = [
    "Multi-opening wall", "Sloped beam", "Unequal-width stair", "Continuous sloped railing",
    "Curtain wall", "Raft foundation", "Isolated footing", "Sloped roof",
];
const LAYERS: [&str; 8] = [
    "A-Wall", "S-Beam", "A-Stair", "A-Guardrail", "A-CurtainWall",
    "S-Raft", "S-PadFooting", "A-Roof",
];

fn analytic_volume(id: &str, compound_roof: bool) -> f64 {
    match id {
        "wall" => (7. * 3.5 - 2. * 1.5 * 1.5) * 0.5,
        "sloped-beam" => 6. * 0.5 * 0.5,
        "sloped-railing" => (3. + 3.) * 0.25,
        "mullion" => 0.25 * 0.25 * 3.5,
        "curtain-panel" => 3.5 * 0.125 * 3.5,
        "raft" => 8. * 6. * 0.5,
        "isolated-footing" => 0.75 / 3. * (4. + 1. + 2.),
        "sloped-roof" if compound_roof => 4. * (1. + 0.35_f64.powi(2) + 0.07_f64.powi(2)).sqrt() * 0.2,
        "sloped-roof" => 8. * 6. * (1. + 0.25_f64.powi(2)).sqrt() * 0.25,
        "flight-a" => 5. * 0.25 * (0.25 + 0.125 / 2.),
        "flight-b" => 5. * 0.25 * (0.25 + 0.125 / 2.) * 1.375,
        "landing" => 1.25 * 1.5 * 0.25,
        other => panic!("unexpected authored body: {other}"),
    }
}

pub fn generate(output: &Path, compound_roof: bool) {
    fs::create_dir(output).unwrap();
    // Square-ended, through-wall voids on the original native host, not
    // visualization holes, separately sampled geometry, or material boxes.
    let holes = [rectangle(1.,1.,2.5,2.5), rectangle(4.,1.,5.5,2.5)];
    let wall = section("wall", [0.,0.5,0.], &rectangle(0.,0.,7.,3.5), &holes, 0.5);
    assert!((measure(&wall).unwrap().volume - 10.).abs() < 1e-9);
    let beam = section("sloped-beam", [0.,5.,3.], &[[0.,0.],[6.,1.5],[6.,2.],[0.,0.5]], &[], 0.5);
    let stair = build_stair(&StairRecipe {
        flights: vec![
            StairFlightSpec {body_id:"flight-a".into(), start:[9.,0.,0.], heading:[1.,0.], width:1.,
                steps:5, rise:0.125, tread:0.25, waist_thickness:0.25},
            StairFlightSpec {body_id:"flight-b".into(), start:[11.5,0.,0.625], heading:[1.,0.], width:1.375,
                steps:5, rise:0.125, tread:0.25, waist_thickness:0.25},
        ],
        landings: vec![StairLandingSpec {body_id:"landing".into(),
            outline:rectangle(10.25,0.,11.5,1.5).to_vec(), elevation:0.625, thickness:0.25}],
    }).unwrap();
    assert_eq!(stair.contacts.len(), 2);
    let verified_widths = stair.contacts.iter().map(|c| c.width_m).collect::<Vec<_>>();
    assert_eq!(verified_widths, vec![1.,1.375]);
    let railing = build_linear_building(&LinearBuildingRecipe {id:"sloped-railing".into(),
        path:LinearBuildingPath::Polyline {points:vec![[9.,3.,0.],[12.,3.,0.75],[12.,6.,1.5]]},
        thickness:0.25, height:1.}).unwrap();
    let raft = build_foundation(BodyId("raft".into()), &FoundationSpec::Strip {
        origin:[0.,0.,-1.], rotation_degrees:0., footprint:rectangle(0.,0.,8.,6.).to_vec(), height:0.5,
    }).unwrap();
    let pad = build_foundation(BodyId("isolated-footing".into()), &FoundationSpec::Tapered {
        origin:[15.,3.,-1.25], rotation_degrees:0., lower:[2.,2.], upper:[1.,1.], height:0.75,
    }).unwrap();
    let roof_spec = if compound_roof {
        RoofPanelSpec {
            origin:[0.15,-0.23,5.5], rotation_degrees:30.,
            footprint:vec![[0.,0.],[3.,0.],[3.,1.],[1.,1.],[1.,2.],[0.,2.]],
            rise_per_x:0.35, rise_per_y:0.07, thickness:0.2,
        }
    } else {
        RoofPanelSpec {
            origin:[0.,0.,5.5], rotation_degrees:0., footprint:rectangle(0.,0.,8.,6.).to_vec(),
            rise_per_x:0.25, rise_per_y:0., thickness:0.25,
        }
    };
    let roof = build_roof_panel(BodyId("sloped-roof".into()), &roof_spec).unwrap();
    let mut parts = vec![
        Part::planar(wall,0,"wall","STANDARD"),
        Part::planar(beam,1,"beam","BEAM"),
        Part::planar(railing,3,"railing","GUARDRAIL"),
        Part::box_part(box_at("mullion",[0.,7.,0.],[0.25,0.25,3.5]),4,"member","MULLION"),
        Part::box_part(box_at("curtain-panel",[0.25,7.,0.],[3.5,0.125,3.5]),4,"plate","CURTAIN_PANEL"),
        Part::planar(raft,5,"slab","BASESLAB"),
        Part::planar(pad,6,"footing","PAD_FOOTING"),
        Part::planar(roof,7,"roof","SHED_ROOF"),
    ];
    for b in stair.bodies {
        let (class,kind)=if b.id.0=="landing" {("slab","LANDING")} else {("stair_flight","STRAIGHT")};
        parts.push(Part::planar(b,2,class,kind));
    }
    let layers = LAYERS.iter().enumerate().map(|(i,name)|DocumentLayerV2 {
        id:id(10+i), name:(*name).into(), parent:None, material:None,
        color:[30 + i as u8 * 20,110,180,0], plot_color:[0;4], plot_weight_mm:0.25,
        visible:true, locked:false, expanded:true,
    }).collect();
    let groups = [(2,"Stair assembly"),(4,"Curtain wall assembly")].into_iter().map(|(category,name)|DocumentGroupV2 {
        id:id(50+category), name:name.into(),
        members:parts.iter().enumerate().filter(|(_,p)|p.category==category).map(|(i,_)|id(100+i)).collect(),
    }).collect();
    let mut entities = Vec::new();
    let mut objects = Vec::new();
    let mut occurrences = Vec::new();
    let mut profiles = Vec::new();
    let mut expected = Vec::new();
    for (i,p) in parts.into_iter().enumerate() {
        validate(&p.body,1e-9).unwrap();
        assert!(p.body.shells.iter().all(|s|s.kind==ShellKind::Outer));
        let mass=measure(&p.body).unwrap();
        assert!(mass.volume>0.);
        let entity=KernelEntityV2::Body {body:p.body};
        let name=entity.id().0;
        let expected_volume=analytic_volume(&name, compound_roof);
        assert!((mass.volume-expected_volume).abs()<1e-9, "{name}: expected {expected_volume}, measured {}",mass.volume);
        let object=id(100+i);
        objects.push(DocumentObjectV2 {
            id:object.clone(), name:name.clone(), owner:DocumentOwnerV2::Model,
            mode:DocumentObjectModeV2::Normal, layer:id(10+p.category), material:None,
            material_source:DocumentMaterialSourceV2::Layer,
            geometry:DocumentGeometryV2::SessionEntity {id:entity.id()},
        });
        let containment=if p.category==2 || p.category==4 {2002+p.category*10} else {1001+i*2};
        occurrences.push(json!({
            "body_id":name,"uuid":uid(1000+i*2),"name":name,"storey_id":"level0",
            "containment_uuid":uid(containment),"class":p.class,"predefined_type":p.predefined,
            "object_type":null,"layer":{"id":uid(10+p.category),"name":LAYERS[p.category]},"material":null,"quantity":null
        }));
        profiles.push(json!({"body_id":name,"profile":p.profile}));
        let b=entity.body().unwrap();
        expected.push(json!({
            "body_id":name,"object_id":object,"name":name,"layer":LAYERS[p.category],
            "category":CATEGORIES[p.category],"class":p.class,"predefined_type":p.predefined,"ifc_uuid":uid(1000+i*2),
            "volume_m3":mass.volume,"analytic_volume_m3":expected_volume,"area_m2":mass.area,"bounds_m":mass.bounds,"faces":b.faces.len(),"edges":b.edges.len(),
            "vertices":b.vertices.len(),"shells":b.shells.len()
        }));
        entities.push(entity);
    }
    let assemblies = [(2,"stairs","stair","TWO_STRAIGHT_RUN_STAIR"),
                      (4,"curtain-wall","curtain_wall","NOTDEFINED")].into_iter()
        .map(|(category,name,class,kind)| {
            let n=2000+category*10;
            let aggregate_id=uid(n+2);
            let members=occurrences.iter().filter(|o|o["containment_uuid"].as_str()==Some(aggregate_id.as_str()))
                .map(|o|&o["uuid"]).collect::<Vec<_>>();
            json!({"uuid":uid(n),"name":name,"class":class,"predefined_type":kind,
                "storey_id":"level0","world_frame":Plane::xy(),"containment_uuid":uid(n+1),
                "aggregation_uuid":uid(n+2),"member_uuids":members})
        }).collect::<Vec<_>>();
    let graph=DocumentGraphV2 {schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,
        source_omissions:vec![],layers,materials:vec![],groups,definitions:vec![],objects,instances:vec![]};
    let mut session=KernelSessionV2::new("eight-native-building").unwrap();
    session.import_document_atomic_at(0,graph,entities).unwrap();
    let checkpoint=session.export_checkpoint_json().unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("eight-native-cold",&checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(),checkpoint);
    fs::write(output.join("source.json"),checkpoint).unwrap();
    let mapping=json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":session.revision(),
        "mapping":{"project":{"id":"project","uuid":uid(1),"name":"Eight native building classes"},
            "spatial":[
                {"id":"site","uuid":uid(2),"name":"Site","parent_id":"project","aggregation_uuid":uid(3),"kind":"site","world_frame":Plane::xy()},
                {"id":"building","uuid":uid(4),"name":"Building","parent_id":"site","aggregation_uuid":uid(5),"kind":"building","world_frame":Plane::xy()},
                {"id":"level0","uuid":uid(6),"name":"Ground","parent_id":"building","aggregation_uuid":uid(7),"kind":"storey","world_frame":Plane::xy()}],
            "materials":[],"occurrences":occurrences,"assemblies":assemblies},
        "profiles":profiles,"openings":[]});
    fs::write(output.join("mapping.json"),serde_json::to_vec_pretty(&mapping).unwrap()).unwrap();
    fs::write(output.join("expected.json"),serde_json::to_vec_pretty(&json!({
        "categories":CATEGORIES,"layers":LAYERS,"physical":expected,"wall_cutout_count":holes.len(),
        "stair_contacts":stair.contacts,"ifc_assemblies":mapping["mapping"]["assemblies"],"native_revision":session.revision()
    })).unwrap()).unwrap();
}

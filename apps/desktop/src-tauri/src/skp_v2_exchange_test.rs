use super::*;
use tomo_skp::{SkpDirectedEdge, SkpExactDefinition, SkpExactEdge, SkpExactFace, SkpExactInstance};

fn box_graph() -> SkpExactImport {
    let mut root = SkpExactDefinition {
        name: "certified box".into(), guid: String::new(), is_group: false,
        vertices_in: Default::default(), vertices_m: Default::default(), edges: Default::default(),
        faces: Default::default(), instances: Vec::new(), complete_source_geometry: true,
    };
    for i in 0..8 {
        let point = [(i & 1) as f64 * 4., ((i >> 1)&1) as f64 * 7., ((i >> 2)&1) as f64 * 5.];
        root.vertices_in.insert(i,point);
        root.vertices_m.insert(i,point.map(|x| x * 0.0254));
    }
    let mut edges = std::collections::BTreeMap::new();
    for (i, ring) in [[0,2,3,1],[4,5,7,6],[0,1,5,4],[2,6,7,3],[0,4,6,2],[1,3,7,5]].iter().enumerate() {
        let cycle = (0..4).map(|j| {
            let (a,b) = (ring[j],ring[(j+1)%4]);
            let next = 20 + edges.len() as i64;
            let (lo,hi) = (a.min(b),a.max(b));
            let edge = *edges.entry((lo,hi)).or_insert_with(|| {
                root.edges.insert(next,SkpExactEdge{vertices:[lo,hi],curve_id:None,persistent_id:next as u64,hidden:false});
                next
            });
            SkpDirectedEdge{edge,forward:a<b}
        }).collect();
        root.faces.insert(100+i as i64,SkpExactFace{loops:vec![cycle],persistent_id:100+i as u64,layer:"Layer0".into(),hidden:false});
    }
    SkpExactImport{version:"synthetic".into(),root,definitions:Default::default(),diagnostics:Vec::new()}
}

#[test]
fn authored_watertight_box_yields_one_strict_command() {
    let cmd = prepare_graph(box_graph(), BodyId("box-1".into())).unwrap();
    let KernelCommandV2::ImportBrep { archive } = cmd else { panic!("not one atomic import"); };
    let body = tomo_nurbs::brep::v2::migrate::decode_v2_json(&archive).unwrap();
    assert_eq!(body.id, BodyId("box-1".into()));
    let mut session=tomo_nurbs::brep::v2::session::KernelSessionV2::new("skp-test").unwrap();
    assert!(session.execute_at(0,KernelCommandV2::ImportBrep{archive:archive.clone()}).is_ok());
    assert!(session.execute_at(0,KernelCommandV2::ImportBrep{archive}).is_err());
    assert_eq!(session.revision(),1);
}
#[test]
fn incomplete_source_and_invalid_input_are_not_guessed() {
    let mut graph=box_graph();
    graph.root.complete_source_geometry=false;
    assert!(prepare_graph(graph,BodyId("bad".into())).is_err());
    assert!(prepare_skp_v2_import(b"not SKP",BodyId("bad".into())).is_err());
    assert!(prepare_skp_v2_import(&[],BodyId("bad".into())).is_err());
}
#[test]
fn one_certified_occurrence_is_atomic_but_two_are_rejected() {
    let mut graph=box_graph();
    graph.definitions.insert(500,graph.root.clone());
    graph.root.vertices_m.clear(); graph.root.vertices_in.clear(); graph.root.edges.clear(); graph.root.faces.clear();
    let occurrence=SkpExactInstance{source_index:0,source_id:Some(501),name:"placed".into(),definition:500,matrix_z_up_m:None,matrix_z_up_in:None,layer:"Layer0".into(),hidden:false,is_group:false};
    graph.root.instances.push(occurrence.clone());
    assert!(prepare_graph(graph.clone(),BodyId("one".into())).is_ok());
    graph.root.instances.push(occurrence);
    assert!(prepare_graph(graph,BodyId("two".into())).is_err());
}

#[test]
fn real_sketch_up_triangle_bytes_do_not_become_an_exact_body() {
    let triangle = tomo_skp::SkpMeshOut {
        id: "triangle".into(), name: "triangle".into(), layer: String::new(),
        color: [10, 20, 30], opacity: 1.,
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        normals: vec![], indices: vec![0, 1, 2], edges: vec![],
    };
    let bytes = tomo_skp::export_skp_bytes(&[triangle], &[], &[], &Default::default()).unwrap();
    let failure = prepare_skp_v2_import(&bytes, BodyId("not-a-solid".into())).unwrap_err();
    assert!(!failure.contains("source decode failed"), "{failure}");
}

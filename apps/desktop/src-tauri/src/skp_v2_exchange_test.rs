use super::*;
use tomo_skp::{SkpDirectedEdge, SkpExactDefinition, SkpExactEdge, SkpExactFace, SkpExactImport};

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
fn two_certified_bodies_commit_once_and_undo_together() {
    use tomo_nurbs::brep::v2::{BodyId, session::KernelSessionV2};
    let graph = box_graph();
    let solid = |id: &str| tomo_skp::promote_skp_exact_box(&graph.root, BodyId(id.into()), 1e-9).unwrap().body;
    let cmd = encode_batch(&[solid("first"), solid("second")]).unwrap();
    let KernelCommandV2::ImportBrepBatch { ref archives } = cmd else { panic!("expected one batch"); };
    assert_eq!(archives.len(), 2);
    for (archive,id) in archives.iter().zip(["first","second"]) {
        assert_eq!(tomo_nurbs::brep::v2::migrate::decode_v2_json(archive).unwrap().id, BodyId(id.into()));
    }
    let mut session = KernelSessionV2::new("skp-test").unwrap();
    session.execute_at(0,cmd.clone()).unwrap();
    assert!(session.execute_at(0,cmd).is_err());
    assert_eq!((session.entities().count(),session.history_depths()), (2,(1,0)));
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!((session.entities().count(),session.history_depths()), (0,(0,1)));
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!((session.entities().count(),session.history_depths()), (2,(1,0)));
}

#[test]
fn malformed_skp_never_yields_an_import_command() {
    assert!(prepare_skp_v2_import(b"not SKP", "malformed").is_err());
    assert!(prepare_skp_v2_import(&[], "empty").is_err());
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
    let failure = prepare_skp_v2_import(&bytes, "not-a-solid").unwrap_err();
    assert!(!failure.contains("source decode failed"), "{failure}");
}

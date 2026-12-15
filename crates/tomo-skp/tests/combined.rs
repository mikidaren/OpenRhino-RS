//! Synthetic combined regression. No external model bytes are stored.
use openskp::{DefinitionOptions, FaceOptions, GroupOptions, InstanceOptions, PolylineOptions};
use openskp::create_vff::{create_vff, VffCreateOptions};
use tomo_skp::{import_skp_bytes, inspect_skp_bytes, SkpImportOptions, SkpFormatFamily};

#[test]
fn combined_visibility_mirror_precision_and_siblings() {
    let mut b = create_vff(VffCreateOptions::default()).unwrap();
    let visible = b.add_layer("Visible", None, false, &[]).unwrap() as i32;
    let off = b.add_layer("Off", None, true, &[]).unwrap() as i32;
    let mut leaf = b.add_component_definition("Leaf", &DefinitionOptions::default()).unwrap();
    leaf.add_face(&[[0.,0.,0.],[10.,0.,0.],[0.,10.,10.]], &FaceOptions {
        layer: Some(visible), ..Default::default()
    }).unwrap();
    leaf.add_polyline(&[[0.,0.,20.],[10.,0.,20.]], &PolylineOptions {
        layer: Some(visible), ..Default::default()
    }).unwrap();
    let leaf = leaf.close().unwrap();
    let mut parent = b.add_component_definition("Parent", &DefinitionOptions::default()).unwrap();
    for (x, sx) in [(10.,-2.),(60.,2.)] {
        parent.add_instance(&leaf, &InstanceOptions {
            translation: [x,20.,5.], matrix3x3: Some([sx,0.,0.,0.,3.,0.,0.,0.,4.]),
            layer: Some(visible), ..Default::default()
        }).unwrap();
    }
    let parent = parent.close().unwrap();
    b.add_instance(&parent, &InstanceOptions {
        translation: [100.,200.,30.], matrix3x3: Some([0.,-1.,0.,1.,0.,0.,0.,0.,1.]),
        layer: Some(visible), ..Default::default()
    }).unwrap();
    for (x, tag, hidden) in [(1000.,off,false),(2000.,visible,true)] {
        let mut group = b.add_group(&GroupOptions {
            translation: [x,0.,0.], layer: Some(tag), hidden, ..Default::default()
        }).unwrap();
        group.add_instance(&leaf, &InstanceOptions {
            translation: [10.,20.,30.], layer: Some(visible), ..Default::default()
        }).unwrap();
        group.close().unwrap();
    }
    b.add_instance(&leaf, &InstanceOptions {
        translation: [40_000_000./0.0254,5_000_000./0.0254,0.],
        layer: Some(visible), ..Default::default()
    }).unwrap();
    let bytes = b.to_bytes().unwrap();
    let summary = inspect_skp_bytes(&bytes).unwrap();
    assert_eq!(summary.format_family, SkpFormatFamily::Vff);
    assert_eq!(summary.is_vff, Some(true));
    let normal = import_skp_bytes(&bytes,&Default::default()).unwrap();
    let all = import_skp_bytes(&bytes,&SkpImportOptions {
        include_hidden_layers:true, ..Default::default()
    }).unwrap();
    let near = |p:[f64;3], q:[f64;3]| (0..3).all(|k|(p[k]-q[k]).abs()<4e-6);
    let metres = |p:[f64;3]| p.map(|x|x*0.0254);
    let expected = [
        [[80.,210.,35.],[80.,190.,35.],[50.,210.,75.]],
        [[80.,260.,35.],[80.,280.,35.],[50.,260.,75.]]
    ];
    assert_eq!((normal.meshes.len(),normal.curves.len()),(2,2));
    assert_eq!((all.meshes.len(),all.curves.len()),(3,3));
    for scene in [&normal,&all] {
        assert_eq!(scene.skipped.iter().filter(|s|s.kind=="precisionLoss").count(),2);
        assert!(scene.warnings.iter().any(|w|w.contains("source visibility")));
        assert!(scene.meshes.iter().flat_map(|m|&m.positions).all(|p|p[0]<40.));
        assert!(scene.curves.iter().flat_map(|c|&c.points).all(|p|p[0]<40.));
        for (n,points) in expected.iter().enumerate() {
            let mesh = scene.meshes.iter().find(|m|points.iter().all(|p|m.positions.iter().any(|q|near(*q,metres(*p))))).unwrap();
            assert_eq!(mesh.indices.len(),3);
            assert_eq!(mesh.layer,"Visible");
            let [p,q,r] = [mesh.indices[0],mesh.indices[1],mesh.indices[2]].map(|i|mesh.positions[i as usize]);
            let u = [q[0]-p[0],q[1]-p[1],q[2]-p[2]];
            let v = [r[0]-p[0],r[1]-p[1],r[2]-p[2]];
            let c = [u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];
            let len = c.iter().map(|x|x*x).sum::<f64>().sqrt();
            assert!(near(c.map(|x|x/len),[0.8,0.,0.6]));
            assert!(mesh.normals.iter().all(|p|near(*p,[0.8,0.,0.6])));
            let ends = if n==0 {[[80.,210.,115.],[80.,190.,115.]]} else {[[80.,260.,115.],[80.,280.,115.]]};
            assert!(scene.curves.iter().any(|c|c.layer=="Visible" && ends.iter().all(|p|c.points.iter().any(|q|near(*q,metres(*p))))));
        }
    }
    assert!(all.meshes.iter().any(|m|m.positions.iter().any(|p|near(*p,metres([1010.,20.,30.])))));
    assert!(all.curves.iter().any(|c|c.points.iter().any(|p|near(*p,metres([1010.,20.,50.])))));
    let budget = SkpImportOptions {
        max_vertices:normal.meshes.iter().map(|m|m.positions.len()).sum::<usize>()+normal.curves.iter().map(|c|c.points.len()).sum::<usize>(),
        max_triangles:normal.meshes.iter().map(|m|m.indices.len()/3).sum(),
        ..Default::default()
    };
    assert_eq!(normal,import_skp_bytes(&bytes,&budget).unwrap());
    eprintln!("COMBINED default meshes={} curves={} skipped={:?}; hidden-tags meshes={} curves={} skipped={:?}",normal.meshes.len(),normal.curves.len(),normal.skipped,all.meshes.len(),all.curves.len(),all.skipped);
}

#[test]
fn combined_unknown_metadata_serializes_as_null() {
    let mut bytes=Vec::new();
    for token in ["SketchUp Model","{25.0.571}"] {
        bytes.extend([0xff,0xfe,0xff,token.encode_utf16().count() as u8]);
        bytes.extend(token.encode_utf16().flat_map(u16::to_le_bytes));
    }
    let summary=inspect_skp_bytes(&bytes).unwrap();
    assert_eq!(summary.format_family,SkpFormatFamily::Unknown);
    assert_eq!(summary.is_vff,None);
    let json=serde_json::to_value(summary).unwrap();
    assert_eq!(json["formatFamily"],"unknown");
    assert!(json.get("isVff").unwrap().is_null());
}

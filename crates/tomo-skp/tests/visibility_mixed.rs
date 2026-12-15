//! Source-id filtering must not leak hidden face boundaries or discard visible
//! geometry that shares the same definition/material.
use openskp::create_vff::{create_vff, VffCreateOptions};
use openskp::{DefinitionOptions, FaceOptions, InstanceOptions, PolylineOptions};
use tomo_skp::{import_skp_bytes, SkpImportOptions, SkpImportPayload};

#[test]
fn native_mixed_face_visibility_keeps_visible_geometry() {
    let mut b = create_vff(VffCreateOptions::default()).unwrap();
    let on = b.add_layer("Visible", None, false, &[]).unwrap() as i32;
    let off = b.add_layer("Off", None, true, &[]).unwrap() as i32;
    let mut d = b.add_component_definition("Mixed", &DefinitionOptions::default()).unwrap();
    for (x, layer, hidden) in [(0.,on,false),(100.,off,false),(200.,on,true)] {
        d.add_face(&[[x,0.,0.],[x+10.,0.,0.],[x,10.,0.]], &FaceOptions {
            layer:Some(layer), hidden, ..Default::default()
        }).unwrap();
    }
    d.add_polyline(&[[0.,0.,20.],[10.,0.,20.]], &PolylineOptions {
        layer:Some(on), ..Default::default()
    }).unwrap();
    let d=d.close().unwrap();
    b.add_instance(&d,&InstanceOptions {layer:Some(on),..Default::default()}).unwrap();
    let bytes=b.to_bytes().unwrap();
    let measure = |s: &SkpImportPayload| {
        let triangles=s.meshes.iter().map(|m|m.indices.len()/3).sum::<usize>();
        let max_x=s.meshes.iter().flat_map(|m|m.positions.iter()).map(|p|p[0]).fold(f64::NEG_INFINITY,f64::max);
        (triangles,s.curves.len(),(max_x/0.0254).round() as i64)
    };
    let normal=import_skp_bytes(&bytes,&SkpImportOptions::default()).unwrap();
    let tags=import_skp_bytes(&bytes,&SkpImportOptions {include_hidden_layers:true,..Default::default()}).unwrap();
    eprintln!("MIXED default={:?} include_tags={:?}",measure(&normal),measure(&tags));
    assert_eq!(measure(&normal),(1,1,10));
    assert_eq!(measure(&tags),(2,1,110));
    assert_eq!(normal.curves[0].layer,"Visible");
    assert!(normal.curves[0].points.iter().all(|p|(p[2]-20.*0.0254).abs()<1e-6));
    assert!(tags.curves[0].points.iter().all(|p|(p[2]-20.*0.0254).abs()<1e-6));
}

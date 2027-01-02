use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,Wire,
  evaluator::brep_v2_bridge::{evaluate_exact_node,evaluate_exact_preview_batch,ExactOutputPin}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId,ShellKind,Surface3D,measure::volume_centroid};
fn n(id:&str,kind:&str,params:Vec<(&str,PinValue)>)->NodeInstance{
  NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:params.into_iter().map(|(k,v)|(k.into(),v)).collect(),label:None}
}
fn rect(id:&str,w:f64,d:f64,origin:Vec3)->NodeInstance{
  n(id,"curve.rectangle",vec![("width",PinValue::Float(w)),("depth",PinValue::Float(d)),("center",PinValue::Vec3(origin))])
}
fn graph(nodes:Vec<NodeInstance>,wires:Vec<Wire>)->BlueprintGraph{
  BlueprintGraph{version:"1".into(),name:"Closed loft".into(),description:String::new(),nodes,wires}
}
fn w(src:&str,port:&str,dst:&str,pin:&str)->Wire{
  Wire{id:format!("{src}/{port}/{dst}/{pin}"),from_node:src.into(),from_pin:port.into(),to_node:dst.into(),to_pin:pin.into()}
}
fn loft()->NodeInstance{n("loft","solid.loft_sections",vec![("cap",PinValue::Bool(true))])}
#[test]
fn three_rectangles_with_distinct_size_and_offset_publish_one_closed_native_body(){
  let mut g=graph(vec![rect("a",6.,4.,Vec3::zero()),rect("b",4.,3.,Vec3::new(0.15,-0.23,3.)),rect("c",5.,2.,Vec3::new(-0.25,0.7,8.)),loft()],
    vec![w("a","curve","loft","a"),w("b","curve","loft","b"),w("c","curve","loft","d")]);
  let pins=[ExactOutputPin{node:"loft".into(),port:"geometry".into(),body:BodyId("loft".into())}];
  let check=|g:&BlueprintGraph,b_width:f64|{
    let p=evaluate_exact_preview_batch(g,&pins).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    assert_eq!(p.bodies.len(),1);
    let b=&p.bodies[0];
    assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(12,20,10));
    assert_eq!(b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),2);
    // Exact quadratic area integration per rectangular frustum, including
    // differently varying width and depth; offsets do not change area.
    let expected=3.*(24.+b_width*3.+4.*(6.+b_width)*0.5*3.5)/6.
      +5.*(b_width*3.+10.+4.*(b_width+5.)*0.5*2.5)/6.;
    let m=volume_centroid(b,1e-9).unwrap();
    assert!((m.volume-expected).abs()<1e-8,"{} != {expected}",m.volume);
  };
  check(&g,4.);
  g.nodes[1].params.insert("width".into(),PinValue::Float(5.));
  check(&g,5.);
}
#[test]
fn native_point_polylines_and_transformed_sections_use_real_corresponding_corners(){
  let points=|id:&str,z:f64,scale:f64|{
    let xs=vec![-3.*scale,3.*scale,3.*scale,-3.*scale];
    let ys=vec![-2.*scale,-2.*scale,2.*scale,2.*scale];
    n(id,"list.make_vec3",vec![("xs",PinValue::FloatList(xs)),("ys",PinValue::FloatList(ys)),("zs",PinValue::FloatList(vec![z]))])
  };
  let mut nodes=Vec::new();let mut wires=Vec::new();
  for (i,(z,s,angle)) in [(0.,1.,0.),(3.,0.6,20.),(8.,0.8,-10.)].into_iter().enumerate(){
    let p=format!("p{i}");let crv=format!("c{i}");let turn=format!("r{i}");
    nodes.extend([points(&p,z,s),n(&crv,"list.polyline_from_points",vec![("closed",PinValue::Bool(true))]),
      n(&turn,"transform.rotate_z",vec![("angle_deg",PinValue::Float(angle))])]);
    wires.extend([w(&p,"points",&crv,"points"),w(&crv,"curve",&turn,"geometry"),w(&turn,"geometry","loft",["a","b","c"][i])]);
  }
  nodes.push(loft());
  let g=graph(nodes,wires);
  let b=evaluate_exact_node(&g,"loft",BodyId("loft".into())).unwrap();
  assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(12,20,10));
  assert!(volume_centroid(&b,1e-9).unwrap().volume>0.);
}

#[test]
fn decimal_translated_sections_remain_valid_native_solids(){
  let g=graph(vec![rect("a",4.,2.,Vec3::new(0.15,0.23,2.)),rect("b",4.,2.,Vec3::new(0.15,0.23,7.)),loft()],
    vec![w("a","curve","loft","a"),w("b","curve","loft","b")]);
  let b=evaluate_exact_node(&g,"loft",BodyId("decimal".into())).unwrap();
  assert_eq!(b.shells[0].kind,ShellKind::Outer);
  assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(8,12,6));
  assert!((volume_centroid(&b,1e-9).unwrap().volume-40.).abs()<1e-8);
}

#[test]
fn independently_tilted_stations_keep_native_corner_folds() {
    let rings=[
        [[0.,0.,0.],[6.,0.,0.],[6.,4.,0.],[0.,4.,0.]],
        [[0.5,0.25,3.],[4.5,0.25,3.6],[4.5,3.25,3.3],[0.5,3.25,2.7]],
        [[-0.2,0.6,7.],[2.8,1.2,6.7],[2.3,3.7,7.5],[-0.7,3.1,7.8]],
    ];
    let mut nodes=Vec::new();let mut wires=Vec::new();
    for (i,ring) in rings.iter().enumerate(){
        let p=format!("p{i}");let crv=format!("c{i}");
        let axis=|j|PinValue::FloatList(ring.iter().map(|q|q[j]).collect());
        nodes.extend([n(&p,"list.make_vec3",vec![("xs",axis(0)),("ys",axis(1)),("zs",axis(2))]),
            n(&crv,"list.polyline_from_points",vec![("closed",PinValue::Bool(true))])]);
        wires.extend([w(&p,"points",&crv,"points"),w(&crv,"curve","loft",["a","b","d"][i])]);
    }
    nodes.push(loft());
    let g=graph(nodes,wires);
    let b=evaluate_exact_node(&g,"loft",BodyId("tilted".into())).unwrap();
    assert_eq!(b.shells[0].id.0,"ruled:affine-loft");
    assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(12,20,10));
    assert!((volume_centroid(&b,1e-9).unwrap().volume-96.169).abs()<1e-8);
    for &[x,y,z] in rings.iter().flatten(){
        let q=Vec3::new(x,y,z);
        assert!(b.vertices.iter().any(|v|b.placement.world_point(v.position).unwrap().distance(q)<1e-9));
    }
}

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

#[test]
fn ordered_native_curve_list_lofts_six_distinct_tilted_sections_without_resampling() {
    let mut nodes=Vec::new();
    let mut wires=Vec::new();
    let mut corners=Vec::new();
    for i in 0usize..6{
        let n=i as f64;
        let sign=if i%2==0{1.}else{-1.};
        let o=Vec3::new(0.15+0.2*n,0.23+0.1*sign,3.*n);
        let u=Vec3::new(6.-0.2*n,0.1*n,0.15*n);
        let v=Vec3::new(-0.05*n,4.+0.05*n,0.15*sign);
        let points=[o,o+u,o+u*(1.+0.18*sign)+v*(1.-0.24*sign),o+v];
        let point_id=format!("pts{i}");
        let curve_id=format!("ring{i}");
        let slot=format!("c{}",i.saturating_sub(1));
        nodes.push(self::n(&point_id,"list.make_vec3",vec![
                ("xs",PinValue::FloatList(points.iter().map(|p|p.x).collect())),
                ("ys",PinValue::FloatList(points.iter().map(|p|p.y).collect())),
                ("zs",PinValue::FloatList(points.iter().map(|p|p.z).collect())),
        ]));
        nodes.push(self::n(&curve_id,"list.polyline_from_points",vec![("closed",PinValue::Bool(true))]));
        wires.push(w(&point_id,"points",&curve_id,"points"));
        if i==0 {
            wires.push(w(&curve_id,"curve","loft","a"));
        }else{
            wires.push(w(&curve_id,"curve","list",&slot));
        }
        corners.extend(points);
    }
    nodes.extend([self::n("list","list.collect_curves",vec![]),loft()]);
    wires.push(w("list","curves","loft","sections"));
    let g=graph(nodes,wires);
    let body=evaluate_exact_node(&g,"loft",BodyId("ordered-tilted-sections".into())).unwrap();
    assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(24,44,22));
    for p in corners{
        assert!(body.vertices.iter().any(|v|body.placement.world_point(v.position).unwrap().distance(p)<1e-9));
    }
    let mass=volume_centroid(&body,1e-9).unwrap();
    assert!((mass.volume-345.2183484).abs()<1e-8);
}

#[test]
fn native_number_list_explicitly_pairs_unlike_loft_profiles_without_resampling() {
    let ring=|id:&str,vertices:&[[f64;2]],z:f64|{
        let points=format!("{id}-points");
        [
            n(&points,"list.make_vec3",vec![
                ("xs",PinValue::FloatList(vertices.iter().map(|x|x[0]).collect())),
                ("ys",PinValue::FloatList(vertices.iter().map(|x|x[1]).collect())),
                ("zs",PinValue::FloatList(vec![z])),
            ]),
            n(id,"list.polyline_from_points",vec![("closed",PinValue::Bool(true))]),
        ]
    };
    for (label,a,b,split,v,ncorners) in [
        ("triangle",&[[0.,0.],[6.,0.],[0.,4.]][..],&[[0.,0.],[6.,0.],[6.,4.],[0.,4.]][..],vec![1.,2.,1.,2.],108.,4),
        ("pentagon",&[[0.,0.],[6.,0.],[7.,2.],[5.,4.],[0.,4.]][..],&[[0.,0.],[6.,0.],[6.,4.],[0.,4.]][..],vec![2.,2.,1.,2.],122.5,5),
    ]{
        let z=if label=="triangle"{6.}else{5.};
        let mut nodes=vec![loft(),n("refine","input.float_list",vec![("values",PinValue::FloatList(split))])];
        nodes.extend(ring("a",a,0.));
        nodes.extend(ring("b",b,z));
        let mut g=graph(nodes,vec![w("a-points","points","a","points"),w("b-points","points","b","points"),
            w("a","curve","loft","a"),w("b","curve","loft","b")]);
        let id=BodyId(label.into());
        assert!(evaluate_exact_node(&g,"loft",id.clone()).is_err());
        g.wires.push(w("refine","values","loft","edge_splits"));
        let body=evaluate_exact_node(&g,"loft",id.clone()).unwrap();
        assert_eq!(body.shells[0].id.0,"ruled:refined-loft");
        assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(2*ncorners,3*ncorners,ncorners+2));
        assert!((volume_centroid(&body,1e-9).unwrap().volume-v).abs()<1e-9);
        g.nodes[1].params.insert("values".into(),PinValue::FloatList(vec![1.,2.,1.25,2.]));
        assert!(evaluate_exact_node(&g,"loft",id).is_err());
    }
}

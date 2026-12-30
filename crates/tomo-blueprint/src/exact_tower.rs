//! Native tower output; resolve true numeric pins using the existing exact
//! upstream resolver, never the legacy preview mesh or literal defaults in
//! place of live wires.
use super::{bad, number, resolution, Resolution, Result};
use crate::{BlueprintGraph, NodeInstance, PinType};
use tomo_nurbs::brep::v2::{ruled_tower::{self,TowerParameters}, BodyId, BrepBodyV2};

fn params(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<TowerParameters> {
    let count = |r: &mut Resolution<'_>, key| -> Result<usize> {
        r.input(n,key,PinType::Int)?.as_i64().and_then(|v|usize::try_from(v).ok())
            .ok_or_else(||bad(&n.id,format!("{key} must be a nonnegative integer")))
    };
    Ok(TowerParameters {
        radius:r.dim(n,"radius")?,
        sides:count(r,"sides")?,
        height:r.dim(n,"height")?,
        floors:count(r,"floors")?,
        twist_degrees:number(&r.input(n,"twist_deg",PinType::Float)?)
            .ok_or_else(||bad(&n.id,"invalid tower twist"))?,
        taper:r.dim(n,"taper")?,
    })
}

pub(super) fn body(r: &mut Resolution<'_>, n: &NodeInstance,id:BodyId) -> Result<BrepBodyV2> {
    Ok(ruled_tower::create(id,params(r,n)?,1e-9)?)
}

/// Exact ordered floor curves from the same controls as the authored B-Rep.
/// This is not the host's legacy sampled CurveList or a Bake into the scene.
pub fn evaluate_exact_tower_floor_curves(graph:&BlueprintGraph,node:&str) -> Result<Vec<tomo_nurbs::NurbsCurve>> {
    let mut r = resolution(graph)?;
    let n = r.engine.node_clone(node).filter(|n|n.kind=="solid.loft_tower")
        .ok_or_else(||bad(node,"expected a Loft Tower node"))?;
    Ok(ruled_tower::floor_curves(params(&mut r,&n)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_stock_twist_slider_feeds_ruled_body_and_native_outlines() {
        let mut g=crate::presets::preset_blueprints().into_iter()
            .find(|g|g.name=="Twisted Parametric Tower").unwrap();
        let body0=super::super::evaluate_exact_node(&g,"tower",BodyId("test:tower".into())).unwrap();
        assert_eq!((body0.vertices.len(),body0.edges.len(),body0.faces.len()),(102,198,98));
        assert_eq!(evaluate_exact_tower_floor_curves(&g,"tower").unwrap().len(),17);
        for twist in [-38., 0., 160.] {
            let slider=g.nodes.iter_mut().find(|n|n.id=="twist_deg").unwrap();
            slider.params.insert("value".into(),crate::PinValue::Float(twist));
            let body=super::super::evaluate_exact_node(&g,"tower",BodyId("test:tower".into())).unwrap();
            let curves=evaluate_exact_tower_floor_curves(&g,"tower").unwrap();
            for (i,curve) in curves.iter().enumerate(){
                assert!(curve.closed && curve.degree==1);
                let p=curve.control_points[0].pos;
                let t=i as f64/16.;
                assert_eq!(p,body.vertices[6*i].position);
                assert!((p.z-48.*t).abs()<1e-12);
                assert!((p.x.hypot(p.y)-10.*(1.-0.35*t)).abs()<1e-12);
                assert!((p.y.atan2(p.x)-(twist*t).to_radians()).abs()<1e-12);
            }
            assert_ne!(body0.vertices,body.vertices);
        }
    }
}

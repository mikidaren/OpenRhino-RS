//! Sew independently authored native sheets in a private topology session.
//! Open connected shells remain open; CreateSolid is the explicit strict
//! closure option. Planar holes are closed only by the existing Cap node.
use super::*;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2,KernelLocalPlaneV2},
    session::ExactReplacementV2,
};

pub(super) fn produce(r:&mut Resolution<'_>,n:&NodeInstance)->Result<native_arrays::Produced>{
    let PinValue::Bool(require_closed)=r.input(n,"require_closed",PinType::Bool)? else{
        return Err(bad(&n.id,"invalid CreateSolid closure option"));
    };
    let input=native_arrays::source(r,n)?.bodies;
    if !(2..=64).contains(&input.len()){
        return Err(bad(&n.id,"Join requires two to 64 native sheet members"));
    }
    let sources=input.iter().map(|b|EntityIdV2::from(&b.id)).collect();
    let result=EntityIdV2("blueprint:join:result".into());
    let mut session=KernelSessionV2::new("blueprint:join")?;
    session.import_bodies_atomic_at(0,input)?;
    session.execute(KernelCommandV2::ReplaceExact{
        edit:ExactReplacementV2::Join{
            sources,result:result.clone(),
            // The chart is for the native curve Join command variant only;
            // the sheet variant uses each actual native support frame.
            chart:KernelLocalPlaneV2{origin:Vec3::zero(),x_axis:Vec3::unit_x(),y_axis:Vec3::unit_y(),normal:Vec3::unit_z()},
            closed:false,object_ids:Vec::new(),
        }
    })?;
    let body=session.body(&result)?.clone();
    if require_closed && body.shells.iter().any(|s|s.kind==ShellKind::Open){
        let naked=body.coedges.iter().filter(|c|c.twin.is_none()).count();
        return Err(bad(&n.id,format!("CreateSolid has an open shell with {naked} naked boundary edges; connect missing faces or use Cap Holes for planar openings")));
    }
    Ok(native_arrays::Produced{bodies:vec![body],branches:None})
}

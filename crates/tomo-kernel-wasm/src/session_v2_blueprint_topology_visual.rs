//! Transport-only visual projection of already evaluated native graph refs.
//! The exact topology IDs come exclusively from Rust's current source member;
//! triangles are merely the view of that original native face, never CAD mesh.
use super::{adaptive_body_display_tolerance,json,Value};
use std::collections::HashMap;
use tomo_blueprint::evaluator::brep_v2_bridge::{PreviewTopologyKind,PreviewTopologyMember};
use tomo_nurbs::brep::v2::tessellate;
use tomo_geom::Vec3;

#[derive(serde::Serialize)]
#[serde(rename_all="camelCase")]
struct Item {
    topology_id: String,
    positions: Vec<[f64;3]>,
    indices: Vec<u32>,
}
fn xyz(p:Vec3)->[f64;3]{[p.x,p.y,p.z]}

fn member_display(kind:PreviewTopologyKind,row:&PreviewTopologyMember,tolerance:f64)->Result<Value,String>{
    let body=&row.body;
    let tolerance=adaptive_body_display_tolerance(body,tolerance);
    let mut items:Vec<Item>=row.topology_ids.iter().map(|id|Item{topology_id:id.clone(),positions:vec![],indices:vec![]}).collect();
    match kind {
        PreviewTopologyKind::Vertex=>{
            let vertices:HashMap<_,_>=body.vertices.iter().map(|v|(v.id.0.as_str(),v)).collect();
            for item in &mut items {
                let v=vertices.get(item.topology_id.as_str()).ok_or_else(||format!("Native reference vertex {} no longer exists",item.topology_id))?;
                item.positions.push(xyz(v.position));
            }
        }
        PreviewTopologyKind::Edge=>{
            let edges:HashMap<_,_>=body.edges.iter().map(|e|(e.id.0.as_str(),e)).collect();
            for item in &mut items {
                let edge=edges.get(item.topology_id.as_str()).ok_or_else(||format!("Native reference edge {} no longer exists",item.topology_id))?;
                item.positions=tessellate::tessellate_edge(edge,tolerance).map_err(|e|e.to_string())?.into_iter().map(xyz).collect();
            }
        }
        PreviewTopologyKind::Face=>{
            // One original trimmed tessellation per source member. Filter its
            // native face IDs, never infer the referenced face from a triangle
            // index, triangle normal, approximate plane or displayed outline.
            let d=tessellate::tessellate(body,tolerance).map_err(|e|e.to_string())?;
            let requested:HashMap<_,_>=row.topology_ids.iter().enumerate().map(|(i,id)|(id.as_str(),i)).collect();
            let mut local_indices:Vec<HashMap<u32,u32>>=(0..items.len()).map(|_|HashMap::new()).collect();
            for (face,triangle) in d.triangle_face_ids.iter().zip(d.mesh.indices.chunks_exact(3)) {
                if let Some(&i)=requested.get(face.0.as_str()) {
                    let item=&mut items[i];
                    for &index in triangle {
                        let local=*local_indices[i].entry(index).or_insert_with(||{
                            let mapped=item.positions.len() as u32;
                            item.positions.push(d.mesh.positions[index as usize].map(f64::from));
                            mapped
                        });
                        item.indices.push(local);
                    }
                }
            }
            if let Some(empty)=items.iter().find(|i|i.indices.is_empty()){
                return Err(format!("Native reference face {} has no visible trimmed patch",empty.topology_id));
            }
        }
    }
    Ok(json!({"sourceNode":row.source_node,"sourcePort":row.source_port,"item":row.item,
        "placement":body.placement,"items":items}))
}
pub(super) fn display(kind:PreviewTopologyKind,members:&[PreviewTopologyMember],tolerance:f64)->Result<Value,String>{
    let displays=members.iter().map(|row|member_display(kind,row,tolerance)).collect::<Result<Vec<_>,_>>()?;
    Ok(json!({"kind":"blueprint_topology","status":"ready","topologyKind":kind,"members":displays}))
}
pub(super) fn position_count(display:&Value)->usize{
    display["members"].as_array().into_iter().flatten()
        .flat_map(|row|row["items"].as_array().into_iter().flatten())
        .map(|item|item["positions"].as_array().map_or(0,Vec::len)).sum()
}

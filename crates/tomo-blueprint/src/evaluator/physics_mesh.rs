//! Graph adapter for the indexed native particle topology module.
use super::{lists::MAX_LIST_COUNT,tree::valid_tree,Evaluator};
use crate::{NodeInstance,PinValue,TreeBranch,physics::mesh_topology::{mesh_topology,MeshTopology}};
use tomo_geom::Vec3;

pub(super) fn mesh_node(kind:&str)->bool{kind=="physics.mesh_topology"}

/// Shared by the evaluator and exact visual dependency resolver.
pub(super) fn read_mesh(points:PinValue,faces:PinValue,tolerance:f64)->Result<(MeshTopology,Vec<Vec<i32>>),String>{
    let PinValue::Vec3List(points)=points else{return Err("Mesh requires a point list.".into());};
    let PinValue::FloatTree(faces)=faces else{return Err("Mesh faces require an index tree.".into());};
    if points.len()>MAX_LIST_COUNT as usize||faces.len()>MAX_LIST_COUNT as usize||!valid_tree(&faces,|v|v.is_finite()){
        return Err("Mesh exceeds the existing list budget or has invalid face paths.".into());
    }
    let (indices,paths):(Vec<_>,Vec<_>)=faces.into_iter().map(|b|(b.items,b.path)).unzip();
    let coordinates=points.into_iter().map(|p|[p.x,p.y,p.z]).collect::<Vec<_>>();
    Ok((mesh_topology(&coordinates,&indices,tolerance)?,paths))
}
fn numbers(values:impl IntoIterator<Item=u32>)->PinValue{PinValue::FloatList(values.into_iter().map(f64::from).collect())}
impl Evaluator<'_>{
    pub(super) fn compute_physics_mesh_node(&mut self,node:&NodeInstance)->Option<Vec<(String,PinValue)>>{
        if !mesh_node(&node.kind){return None;}
        Some(match self.physics_mesh_outputs(node){
            Ok(out)=>out,
            Err(message)=>{self.diagnose(Some(&node.id),"error",message);vec![]}
        })
    }
    fn physics_mesh_outputs(&mut self,node:&NodeInstance)->Result<Vec<(String,PinValue)>,String>{
        let points=self.physics_input(node,"points")?;
        let faces=self.physics_input(node,"faces")?;
        let tolerance=self.physics_input(node,"weld_tolerance")?.as_f64().ok_or("Expected a numeric weld tolerance.")?;
        let (mesh,paths)=read_mesh(points,faces,tolerance)?;
        let points=mesh.points.into_iter().map(|[x,y,z]|Vec3::new(x,y,z)).collect();
        let faces=mesh.faces.into_iter().zip(paths).map(|(f,path)|TreeBranch{path,items:f.into_iter().map(f64::from).collect()}).collect();
        Ok(vec![
            ("points".into(),PinValue::Vec3List(points)),
            ("faces".into(),PinValue::FloatTree(faces)),
            ("old_to_new".into(),numbers(mesh.old_to_new)),
            ("edges_a".into(),numbers(mesh.edges.iter().map(|x|x[0]))),
            ("edges_b".into(),numbers(mesh.edges.iter().map(|x|x[1]))),
            ("boundary_indices".into(),numbers(mesh.boundary_indices)),
        ])
    }
}

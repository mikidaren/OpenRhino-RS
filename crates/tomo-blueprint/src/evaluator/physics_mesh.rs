//! Graph adapter for the indexed native particle topology module.
use super::{lists::MAX_LIST_COUNT,tree::valid_tree,Evaluator};
use crate::{NodeInstance,PinValue,TreeBranch,physics::mesh_topology::{mesh_topology,quad_grid,MeshTopology}};
use tomo_geom::Vec3;

pub(super) fn mesh_node(kind:&str)->bool{matches!(kind,"physics.mesh_topology"|"physics.grid_mesh")}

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
    fn physics_grid_outputs(&mut self,node:&NodeInstance)->Result<Vec<(String,PinValue)>,String>{
        let mut corners=[[0.;3];4];
        for (i,pin) in ["corner_00","corner_10","corner_11","corner_01"].iter().enumerate(){
            let p=self.physics_input(node,pin)?.as_vec3().ok_or("Expected a grid corner point.")?;
            corners[i]=[p.x,p.y,p.z];
        }
        let mut count=[0usize;2];
        for (i,pin) in ["count_u","count_v"].iter().enumerate(){
            let value=self.physics_input(node,pin)?;
            let n=match value{
                PinValue::Int(n)=>usize::try_from(n).ok(),
                PinValue::Float(n) if n.is_finite()&&n.fract()==0.&&n>=0.&&n<=MAX_LIST_COUNT as f64=>Some(n as usize),
                _=>None,
            }.ok_or("Expected an integer particle count.")?;
            count[i]=n;
        }
        let grid=quad_grid(corners,count[0],count[1],MAX_LIST_COUNT as usize)?;
        Ok(vec![
            ("points".into(),PinValue::Vec3List(grid.points.into_iter().map(|[x,y,z]|Vec3::new(x,y,z)).collect())),
            ("faces".into(),PinValue::FloatTree(grid.faces.into_iter().enumerate().map(|(i,f)|TreeBranch{
                path:vec![(i/(count[0]-1)) as i32,(i%(count[0]-1)) as i32],
                items:f.into_iter().map(f64::from).collect(),
            }).collect())),
            ("corner_indices".into(),numbers(grid.corner_indices)),
        ])
    }
    fn physics_mesh_outputs(&mut self,node:&NodeInstance)->Result<Vec<(String,PinValue)>,String>{
        if node.kind=="physics.grid_mesh"{return self.physics_grid_outputs(node);}
        let points=self.physics_input(node,"points")?;
        let faces=self.physics_input(node,"faces")?;
        let tolerance=self.physics_input(node,"weld_tolerance")?.as_f64().ok_or("Expected a numeric weld tolerance.")?;
        let (mesh,paths)=read_mesh(points,faces,tolerance)?;
        let (hinges,skipped_hinges)=mesh.oriented_hinges();
        let particle_count=mesh.points.len() as u32;
        let points=mesh.points.into_iter().map(|[x,y,z]|Vec3::new(x,y,z)).collect();
        let faces=mesh.faces.into_iter().zip(paths).map(|(f,path)|TreeBranch{path,items:f.into_iter().map(f64::from).collect()}).collect();
        Ok(vec![
            ("points".into(),PinValue::Vec3List(points)),
            ("faces".into(),PinValue::FloatTree(faces)),
            ("old_to_new".into(),numbers(mesh.old_to_new)),
            ("edges_a".into(),numbers(mesh.edges.iter().map(|x|x[0]))),
            ("edges_b".into(),numbers(mesh.edges.iter().map(|x|x[1]))),
            ("boundary_indices".into(),numbers(mesh.boundary_indices)),
            ("particle_indices".into(),numbers(0..particle_count)),
            ("hinge_a".into(),numbers(hinges.iter().map(|h|h[0]))),
            ("hinge_b".into(),numbers(hinges.iter().map(|h|h[1]))),
            ("hinge_c".into(),numbers(hinges.iter().map(|h|h[2]))),
            ("hinge_d".into(),numbers(hinges.iter().map(|h|h[3]))),
            ("skipped_hinges".into(),PinValue::Int(skipped_hinges as i64)),
        ])
    }
}

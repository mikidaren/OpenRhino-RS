//! Stable indexed mesh topology for particle form-finding, not CAD entities.
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct MeshTopology {
    pub points: Vec<[f64;3]>,
    pub old_to_new: Vec<u32>,
    pub faces: Vec<Vec<u32>>,
    pub edges: Vec<[u32;2]>,
    pub boundary_indices: Vec<u32>,
    pub triangles: Vec<[u32;3]>,
}
type Cell=[i64;3];
fn cell(p:[f64;3],tol:f64)->Option<Cell>{
    let q=p.map(|x|(x/tol).floor());
    // Keep index arithmetic in its exactly representable integer range.
    q.iter().all(|x|x.is_finite()&&x.abs()<4503599627370496.).then(||q.map(|x|x as i64))
}
fn near(a:[f64;3],b:[f64;3],tol:f64)->bool {
    (a[0]-b[0]).hypot(a[1]-b[1]).hypot(a[2]-b[2])<=tol
}
pub fn mesh_topology(points:&[[f64;3]], faces:&[Vec<f64>],tolerance:f64)->Result<MeshTopology,String>{
    if !tolerance.is_finite()||tolerance<0.{return Err("Weld tolerance must be a finite nonnegative length.".into());}
    if points.len()>u32::MAX as usize||points.iter().flatten().any(|c|!c.is_finite()){
        return Err("Mesh requires finite coordinates and representable point indices.".into());
    }
    let mut unique=Vec::<[f64;3]>::new();
    let mut old_to_new=Vec::with_capacity(points.len());
    let mut cells=HashMap::<Cell,Vec<u32>>::new();
    let mut exceptional=Vec::<u32>::new();
    for &p in points{
        let index=if tolerance==0.{
            None
        }else if let Some(c)=cell(p,tolerance){
            let mut best=None;
            for dx in -1..=1{for dy in -1..=1{for dz in -1..=1{
                if let Some(ids)=cells.get(&[c[0]+dx,c[1]+dy,c[2]+dz]){
                    for &id in ids{
                        if near(p,unique[id as usize],tolerance)&&best.is_none_or(|first|id<first){best=Some(id);}
                    }
                }
            }}}
            for &id in &exceptional{
                if near(p,unique[id as usize],tolerance)&&best.is_none_or(|first|id<first){best=Some(id);}
            }
            best
        }else{
            // Ratios beyond the grid's exact-integer range are rare. Compare
            // directly instead of clamping unrelated cells or refusing them.
            unique.iter().position(|&q|near(p,q,tolerance)).map(|i|i as u32)
        };
        let id=index.unwrap_or_else(||{
            let i=unique.len() as u32;unique.push(p);
            if tolerance>0.{
                if let Some(c)=cell(p,tolerance){cells.entry(c).or_default().push(i);}else{exceptional.push(i);}
            }
            i
        });
        old_to_new.push(id);
    }
    let mut indexed=Vec::with_capacity(faces.len());
    let mut edges=Vec::new();
    let mut edge_lookup=HashMap::<[u32;2],usize>::new();
    let mut uses=Vec::<usize>::new();
    let mut triangles=Vec::new();
    for (i,f) in faces.iter().enumerate(){
        if !(3..=4).contains(&f.len()){return Err(format!("Face {i} needs three or four indices."));}
        let mut seen=HashSet::new();
        let mut face=Vec::with_capacity(f.len());
        for &x in f{
            if !x.is_finite()||x<0.||x.fract()!=0.||x>=points.len() as f64{return Err(format!("Face {i} refers to an invalid particle index."));}
            let id=old_to_new[x as usize];
            if !seen.insert(id){return Err(format!("Face {i} repeats a particle or collapses under weld tolerance."));}
            face.push(id);
        }
        for j in 0..face.len(){
            let (a,b)=(face[j],face[(j+1)%face.len()]);
            let edge=[a.min(b),a.max(b)];
            if let Some(&index)=edge_lookup.get(&edge){uses[index]+=1;}else{
                edge_lookup.insert(edge,edges.len());edges.push(edge);uses.push(1);
            }
        }
        triangles.push([face[0],face[1],face[2]]);
        if face.len()==4{triangles.push([face[0],face[2],face[3]]);}
        indexed.push(face);
    }
    let mut boundary=vec![false;unique.len()];
    for (edge,n) in edges.iter().zip(uses){if n==1{for &id in edge{boundary[id as usize]=true;}}}
    let boundary_indices=boundary.into_iter().enumerate().filter_map(|(i,b)|b.then_some(i as u32)).collect();
    Ok(MeshTopology{points:unique,old_to_new,faces:indexed,edges,boundary_indices,triangles})
}

#[cfg(test)]
#[path="mesh_topology_tests.rs"]
mod tests;

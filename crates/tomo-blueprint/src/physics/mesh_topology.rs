//! Stable indexed mesh topology for particle form-finding, not CAD entities.
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct MeshTopology {
    pub points: Vec<[f64;3]>,
    pub old_to_new: Vec<u32>,
    pub faces: Vec<Vec<u32>>,
    pub edges: Vec<[u32;2]>,
    pub boundary_indices: Vec<u32>,
    pub triangles: Vec<[u32;3]>,
}
impl MeshTopology {
    /// Return oriented triangle hinges [A,B,C,D] and the number of interior
    /// edges with ambiguous/invalid incidence. Calculate only for the
    /// topology output, not for the read-only solved mesh display path.
    pub fn oriented_hinges(&self)->(Vec<[u32;4]>,usize) {
        oriented_hinges(&self.triangles)
    }
}

/// Bilinear quad grid with row-major U-fast indexing, including all corners.
/// This is an authored particle mesh, not an exact CAD surface or solver.
#[derive(Debug, Clone, PartialEq)]
pub struct QuadGrid {
    pub points: Vec<[f64;3]>,
    pub faces: Vec<[u32;4]>,
    pub corner_indices: [u32;4],
}

pub fn quad_grid(corners:[ [f64;3];4],nu:usize,nv:usize,max_points:usize)->Result<QuadGrid,String>{
    if nu<2||nv<2{return Err("Grid needs at least two particles in each direction.".into());}
    let count=nu.checked_mul(nv).filter(|&n|n<=max_points&&n<=u32::MAX as usize)
        .ok_or("Grid exceeds the existing particle list budget.")?;
    if corners.iter().flatten().any(|x|!x.is_finite()){return Err("Grid corners must be finite.".into());}
    let lerp=|a:[f64;3],b:[f64;3],t:f64|{
        if t==0.{a}else if t==1.{b}else{std::array::from_fn(|k|a[k]*(1.-t)+b[k]*t)}
    };
    let [c00,c10,c11,c01]=corners;
    let mut points=Vec::with_capacity(count);
    for iy in 0..nv{
        let t=iy as f64/(nv-1) as f64;
        let (a,b)=(lerp(c00,c01,t),lerp(c10,c11,t));
        for ix in 0..nu {points.push(lerp(a,b,ix as f64/(nu-1) as f64));}
    }
    if points.iter().flatten().any(|x|!x.is_finite()){return Err("Grid coordinates exceed the numeric range.".into());}
    let mut faces=Vec::with_capacity((nu-1)*(nv-1));
    for iy in 0..nv-1{
        for ix in 0..nu-1{
            let a=iy*nu+ix;
            faces.push([a,a+1,a+nu+1,a+nu].map(|n|n as u32));
        }
    }
    Ok(QuadGrid{points,faces,corner_indices:[0,(nu-1) as u32,(count-1) as u32,((nv-1)*nu) as u32]})
}

#[derive(Default)]
struct HingeUse{forward:Option<u32>,backward:Option<u32>,count:usize}

fn oriented_hinges(triangles:&[[u32;3]])->(Vec<[u32;4]>,usize){
    // Sorted undirected edge keys give stable output order. A=min and B=max;
    // C comes from the actual ABC triangle and D from BAD, preserving sign.
    let mut incidence=BTreeMap::<[u32;2],HingeUse>::new();
    for t in triangles{
        for j in 0..3{
            let (a,b,c)=(t[j],t[(j+1)%3],t[(j+2)%3]);
            let use_=incidence.entry([a.min(b),a.max(b)]).or_default();
            use_.count+=1;
            if a<b{use_.forward.get_or_insert(c);}else{use_.backward.get_or_insert(c);}
        }
    }
    let mut hinges=Vec::new();let mut skipped=0;
    for ([a,b],use_) in incidence{
        if use_.count==1{continue;}
        match (use_.count,use_.forward,use_.backward){
            (2,Some(c),Some(d)) if c!=d=>hinges.push([a,b,c,d]),
            _=>skipped+=1,
        }
    }
    (hinges,skipped)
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

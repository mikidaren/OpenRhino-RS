use super::*;
#[test]
fn quad_strip_preserves_indices_and_boundary(){
 let p=[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[2.,0.,0.],[2.,1.,0.]];
 let m=mesh_topology(&p,&[vec![0.,1.,2.,3.],vec![1.,4.,5.,2.]],0.).unwrap();
 assert_eq!(m.old_to_new,vec![0,1,2,3,4,5]);assert_eq!(m.edges,vec![[0,1],[1,2],[2,3],[0,3],[1,4],[4,5],[2,5]]);
 assert_eq!(m.boundary_indices,vec![0,1,2,3,4,5]);assert_eq!(m.triangles,vec![[0,1,2],[0,2,3],[1,4,5],[1,5,2]]);
}
#[test]
fn closed_tetrahedron_has_no_boundary_and_keeps_winding(){
 let p=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
 let m=mesh_topology(&p,&[vec![0.,2.,1.],vec![0.,1.,3.],vec![1.,2.,3.],vec![2.,0.,3.]],0.).unwrap();
 assert!(m.boundary_indices.is_empty());assert_eq!(m.triangles,vec![[0,2,1],[0,1,3],[1,2,3],[2,0,3]]);
}
#[test]
fn coincident_and_unreferenced_particles_do_not_weld_or_disappear(){
 let p=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,0.],[2.,2.,2.]];
 let m=mesh_topology(&p,&[vec![0.,1.,2.],vec![3.,2.,1.]],0.).unwrap();
 assert_eq!(m.old_to_new,vec![0,1,2,3,4]);assert_eq!(m.boundary_indices,vec![0,1,2,3]);assert_eq!(m.triangles.len(),2);
}
#[test]
fn empty_and_nonplanar_quads_are_valid(){
 let p=[[0.,0.,0.],[3.,0.,1.],[3.,3.,0.],[0.,3.,2.]];
 assert!(mesh_topology(&p,&[],0.).unwrap().triangles.is_empty());
 assert_eq!(mesh_topology(&p,&[vec![0.,1.,2.,3.]],0.).unwrap().triangles.len(),2);
}
#[test]
fn invalid_face_never_becomes_a_preview_triangle(){
 let p=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]];
 for face in [vec![0.,1.,1.],vec![0.,1.,3.],vec![0.,1.,1.5],vec![0.,1.]]{
  assert!(mesh_topology(&p,&[face],0.).is_err());
 }
}

#[test]
fn weld_shared_seam_stably_remaps_faces_without_reordering(){
 let p=[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[1.+1e-7,0.,0.],[2.,0.,0.],[2.,1.,0.],[1.+1e-7,1.,0.]];
 let faces=[vec![0.,1.,2.,3.],vec![4.,5.,6.,7.]];
 let unwelded=mesh_topology(&p,&faces,0.).unwrap();
 assert_eq!(unwelded.points.len(),8);
 let welded=mesh_topology(&p,&faces,1e-5).unwrap();
 assert_eq!(welded.points.len(),6);assert_eq!(welded.old_to_new,[0,1,2,3,1,4,5,2]);assert_eq!(welded.faces[1],[1,4,5,2]);
 assert_eq!(welded.edges.len(),7);assert_eq!(welded.triangles.len(),4);
 assert!(mesh_topology(&p,&faces,1.1).is_err());
}

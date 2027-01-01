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

#[test]
fn grid_counts_and_wound_hinges_follow_original_quad_split() {
    let corners=[[0.,0.,4.],[4.,0.,4.],[4.,4.,4.],[0.,4.,4.]];
    for (nu,nv,np,nf,ne,nb,nh) in [(3,3,9,4,12,8,8),(9,9,81,64,144,32,176),(10,9,90,72,161,34,199)] {
        let grid=quad_grid(corners,nu,nv,100_000).unwrap();
        assert_eq!(grid.points.len(),np);
        assert_eq!(grid.faces.len(),nf);
        assert_eq!(grid.corner_indices,[0,(nu-1) as u32,(np-1) as u32,((nv-1)*nu) as u32]);
        for (a,b) in grid.corner_indices.iter().zip(&corners) {assert_eq!(grid.points[*a as usize],*b);}
        let faces=grid.faces.iter().map(|f|f.iter().map(|&i|f64::from(i)).collect()).collect::<Vec<_>>();
        let mesh=mesh_topology(&grid.points,&faces,0.).unwrap();
        let (hinges,skipped)=mesh.oriented_hinges();
        assert_eq!((mesh.edges.len(),mesh.boundary_indices.len(),hinges.len(),skipped),(ne,nb,nh,0));
        assert_eq!(mesh.triangles.len(),2*nf);
        // Every output tuple is the oriented ABC / BAD triangle pair, not
        // guessed display indices. The diagonal within each quad is included.
        let directed=mesh.triangles.iter().flat_map(|p|[[p[0],p[1],p[2]],[p[1],p[2],p[0]],[p[2],p[0],p[1]]]).collect::<std::collections::HashSet<_>>();
        for &[a,b,c,d] in &hinges {
            assert!(a<b && c!=d);
            assert!(directed.contains(&[a,b,c])&&directed.contains(&[b,a,d]));
        }
    }
}

#[test]
fn bilinear_grid_keeps_saddle_corners_and_checks_only_real_count_bounds() {
    let c=[[10.,20.,6.],[14.,20.,2.],[14.,24.,6.],[10.,24.,2.]];
    let mesh=quad_grid(c,3,3,9).unwrap();
    assert_eq!(mesh.points[4],[12.,22.,4.]);
    assert_eq!(mesh.faces[0],[0,1,4,3]);
    assert!(quad_grid(c,1,3,9).is_err());
    assert!(quad_grid(c,usize::MAX,2,9).is_err());
    assert!(quad_grid(c,3,4,9).is_err());
}

#[test]
fn bad_hinge_incidence_does_not_discard_usable_mesh_or_guess_fold() {
    let points=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,-1.,0.],[0.,0.,1.]];
    let same_winding=mesh_topology(&points,&[vec![0.,1.,2.],vec![0.,1.,3.]],0.).unwrap();
    assert_eq!(same_winding.triangles.len(),2);
    let (hinges,skipped)=same_winding.oriented_hinges();
    assert_eq!(skipped,1);
    assert!(hinges.is_empty());
    let nonmanifold=mesh_topology(&points,&[vec![0.,1.,2.],vec![1.,0.,3.],vec![0.,1.,4.]],0.).unwrap();
    assert_eq!(nonmanifold.triangles.len(),3);
    let (hinges,skipped)=nonmanifold.oriented_hinges();
    assert_eq!(skipped,1);
    assert!(hinges.is_empty());
    let valid=mesh_topology(&points,&[vec![0.,1.,2.],vec![1.,0.,3.]],0.).unwrap();
    assert_eq!(valid.oriented_hinges(),(vec![[0,1,2,3]],0));
}

#[test]
fn welded_seam_builds_hinges_from_welded_particle_ids() {
    let points=[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[1.+1e-7,0.,0.],[2.,0.,0.],[2.,1.,0.],[1.+1e-7,1.,0.]];
    let faces=[vec![0.,1.,2.,3.],vec![4.,5.,6.,7.]];
    let m=mesh_topology(&points,&faces,1e-5).unwrap();
    let (hinges,skipped)=m.oriented_hinges();
    assert_eq!(hinges.len(),3);
    assert!(hinges.iter().all(|h|h.iter().all(|&i|(i as usize)<m.points.len())));
    assert!(hinges.contains(&[1,2,0,5]));
    assert_eq!(skipped,0);
}

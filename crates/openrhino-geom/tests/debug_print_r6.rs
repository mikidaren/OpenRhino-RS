use openrhino_geom::*;
fn signed_volume(mesh: &TriMesh) -> f64 {
    let mut volume = 0.0;
    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len() { continue; }
        let a = Vec3::from_f32(mesh.positions[ia]);
        let b = Vec3::from_f32(mesh.positions[ib]);
        let c = Vec3::from_f32(mesh.positions[ic]);
        volume += a.dot(b.cross(c)) / 6.0;
    }
    volume
}
#[test]
fn debug_print() {
    let mesh = make_box(4.0, 4.0, 4.0, Vec3::zero());
    let shelled = shell_mesh(&mesh, 0.5);
    println!("SHELL vol={:.12} tris={} bbox={:?}", signed_volume(&shelled), shelled.triangle_count(), shelled.bounding_box());
    for p in &shelled.positions { let v=Vec3::from_f32(*p); if v.x.abs()<1.6 && v.x.abs()>1.4 { println!("  inner-ish {:?}", v); } }
    let wire = Curve { points: vec![Vec3::new(-1.0,-1.0,0.0), Vec3::new(1.0,-1.0,0.0), Vec3::new(1.0,1.0,0.0), Vec3::new(-1.0,1.0,0.0)], closed: true, kind: CurveKind::Polygon };
    let (inside, outside) = wire_cut(&mesh, &wire);
    println!("WIRE inside vol={:.12} tris={} outside vol={:.12} tris={}", signed_volume(&inside), inside.triangle_count(), signed_volume(&outside), outside.triangle_count());
}

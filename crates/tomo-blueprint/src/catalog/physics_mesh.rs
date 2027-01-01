use super::*;
pub(super) fn nodes()->Vec<NodeSpec>{
    use PinType::*;
    let points=||Some(PinValue::Vec3List(vec![]));
    let faces=||Some(PinValue::FloatTree(vec![]));
    vec![
        spec("physics.grid_mesh","Grid Mesh Particles",NodeCategory::Math,true,
             "Build an indexed quad grid between four authored corners, including all boundaries. U varies fastest, counts are particle counts, face branches are row/column indices. Connect to Mesh Topology and the native form-finding goals; this is a particle mesh, not CAD geometry.",
             vec![input("corner_00",Vec3,v(0.,0.,4.)),input("corner_10",Vec3,v(4.,0.,4.)),
                  input("corner_11",Vec3,v(4.,4.,4.)),input("corner_01",Vec3,v(0.,4.,4.)),input("count_u",Int,i(9)),input("count_v",Int,i(9))],
             vec![output("points",Vec3List,points()),output("faces",FloatTree,faces()),output("corner_indices",FloatList,empty_float_list())]),
        spec("physics.mesh_topology","Mesh Topology",NodeCategory::Math,true,
             "Extract indexed particles, edges, boundary indices and oriented manifold triangle hinges. Weld Tolerance zero preserves original particles; positive length welds and remaps. Each quad's first-to-third diagonal is included for bending; ambiguous shared edges are counted and omitted, not guessed.",
             vec![input("points",Vec3List,points()),input("faces",FloatTree,faces()),input("weld_tolerance",Float,f(0.))],
             vec![output("points",Vec3List,points()),output("faces",FloatTree,faces()),output("old_to_new",FloatList,empty_float_list()),
                  output("edges_a",FloatList,empty_float_list()),output("edges_b",FloatList,empty_float_list()),output("boundary_indices",FloatList,empty_float_list()),
                  output("particle_indices",FloatList,empty_float_list()),output("hinge_a",FloatList,empty_float_list()),output("hinge_b",FloatList,empty_float_list()),
                  output("hinge_c",FloatList,empty_float_list()),output("hinge_d",FloatList,empty_float_list()),output("skipped_hinges",Int,i(0))]),
        spec("physics.mesh_display","Mesh Display",NodeCategory::Math,true,
             "Display indexed triangle and quad panels at solved particle locations. This is a read-only visual mesh, not a CAD or Bake entity.",
             vec![input("points",Vec3List,points()),input("faces",FloatTree,faces())],vec![]),
    ]
}

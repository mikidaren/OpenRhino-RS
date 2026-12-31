use super::*;
pub(super) fn nodes()->Vec<NodeSpec>{
    use PinType::*;
    let points=||Some(PinValue::Vec3List(vec![]));
    let faces=||Some(PinValue::FloatTree(vec![]));
    vec![
        spec("physics.mesh_topology","Mesh Topology",NodeCategory::Math,true,
             "Extract indexed triangle or quad mesh particles, edges and boundary indices. Weld Tolerance zero preserves all original particles; a positive model length explicitly merges nearby particles and remaps face indices.",
             vec![input("points",Vec3List,points()),input("faces",FloatTree,faces()),input("weld_tolerance",Float,f(0.))],
             vec![output("points",Vec3List,points()),output("faces",FloatTree,faces()),output("old_to_new",FloatList,empty_float_list()),
                  output("edges_a",FloatList,empty_float_list()),output("edges_b",FloatList,empty_float_list()),output("boundary_indices",FloatList,empty_float_list())]),
        spec("physics.mesh_display","Mesh Display",NodeCategory::Math,true,
             "Display indexed triangle and quad panels at solved particle locations. This is a read-only visual mesh, not a CAD or Bake entity.",
             vec![input("points",Vec3List,points()),input("faces",FloatTree,faces())],vec![]),
    ]
}

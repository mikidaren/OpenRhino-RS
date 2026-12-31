use super::*;
pub(super) fn nodes() -> Vec<NodeSpec> {
    use PinType::*;
    let list = || Some(PinValue::Vec3List(vec![]));
    let tree = || Some(PinValue::Vec3Tree(vec![]));
    let tree_in = || input("points", Vec3Tree, tree());
    let tree_out = || output("points", Vec3Tree, tree());
    let make = |kind, title, desc, inputs, outputs| {
        spec(kind, title, NodeCategory::List, true, desc, inputs, outputs)
    };
    vec![
        make("tree.partition_points","Partition Points","Splits a point list into consecutive groups of Size, retaining a shorter final group.",
          vec![input("points",Vec3List,list()),input("size",Int,i(4))],vec![tree_out()]),
        make("tree.flatten_points","Flatten Points","Combines all branches into one point list in authored branch and item order.",
          vec![tree_in()],vec![output("points",Vec3List,list())]),
        make("tree.graft_points","Graft Points","Appends the local item index to each branch path, retaining empty branches.",
          vec![tree_in()],vec![tree_out()]),
        make("tree.simplify_points","Simplify Point Paths","Removes shared path indices, retaining at least one index in each nonempty path.",
          vec![tree_in()],vec![tree_out()]),
        make("tree.shift_points","Shift Point Branches","Shifts each branch independently; positive offsets move the head to the tail when Wrap is enabled.",
          vec![tree_in(),input("offset",Int,i(1)),input("wrap",Bool,b(true))],vec![tree_out()]),
        make("tree.replace_point_path_prefix","Replace Point Path Prefix","Replaces matching path prefixes written as semicolon-separated indices; coincident branches are merged in order.",
          vec![tree_in(),input("from_prefix",String,s("0")),input("to_prefix",String,s("1"))],vec![tree_out()]),
        make("list.cross_reference_points","Cross Reference Points","Pairs every A with every B in A-major order, returning aligned point lists.",
          vec![input("a",Vec3List,list()),input("b",Vec3List,list())],vec![output("a",Vec3List,list()),output("b",Vec3List,list())]),
    ]
}

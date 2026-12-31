import type { NodeSpec, PinDef, PinType, PinValue } from "../../types/blueprint";

const list = (): PinValue => ({kind:"Vec3List", value:[]});
const tree = (): PinValue => ({kind:"Vec3Tree", value:[]});
const pin = (id:string, pin_type:PinType, direction:PinDef["direction"], default_value:PinValue):PinDef => ({
  id,name:id.split("_").map(w=>w[0].toUpperCase()+w.slice(1)).join(" "),pin_type,direction,default_value,
});
const input=(id:string,type:PinType,value:PinValue)=>pin(id,type,"Input",value);
const output=(id:string,type:PinType,value:PinValue)=>pin(id,type,"Output",value);
const treeIn=()=>input("points","Vec3Tree",tree());
const treeOut=()=>output("points","Vec3Tree",tree());
const make=(kind:string,title:string,description:string,inputs:PinDef[],outputs:PinDef[]):NodeSpec=>({kind,title,description,inputs,outputs,category:"List",is_pure:true});

// Metadata only: actual tree evaluation is shared native/WASM Rust.
export function buildPointTreeCatalog():NodeSpec[]{
  return [
    make("tree.partition_points","Partition Points","Splits a point list into consecutive groups of Size, retaining a shorter final group.",
      [input("points","Vec3List",list()),input("size","Int",{kind:"Int",value:4})],[treeOut()]),
    make("tree.flatten_points","Flatten Points","Combines all branches into one point list in authored branch and item order.",
      [treeIn()],[output("points","Vec3List",list())]),
    make("tree.graft_points","Graft Points","Appends the local item index to each branch path, retaining empty branches.",
      [treeIn()],[treeOut()]),
    make("tree.simplify_points","Simplify Point Paths","Removes shared path indices, retaining at least one index in each nonempty path.",
      [treeIn()],[treeOut()]),
    make("tree.shift_points","Shift Point Branches","Shifts each branch independently; positive offsets move the head to the tail when Wrap is enabled.",
      [treeIn(),input("offset","Int",{kind:"Int",value:1}),input("wrap","Bool",{kind:"Bool",value:true})],[treeOut()]),
    make("tree.replace_point_path_prefix","Replace Point Path Prefix","Replaces matching path prefixes written as semicolon-separated indices; coincident branches are merged in order.",
      [treeIn(),input("from_prefix","String",{kind:"String",value:"0"}),input("to_prefix","String",{kind:"String",value:"1"})],[treeOut()]),
    make("list.cross_reference_points","Cross Reference Points","Pairs every A with every B in A-major order, returning aligned point lists.",
      [input("a","Vec3List",list()),input("b","Vec3List",list())],[output("a","Vec3List",list()),output("b","Vec3List",list())]),
  ];
}

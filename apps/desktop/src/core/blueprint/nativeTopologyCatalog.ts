import type { NodeSpec, PinDef, PinValue } from "../../types/blueprint";
import { emptyMeshData } from "../geometry/math";

// Typed references preserve native graph topology identity; no browser geometry computation.
export function buildNativeTopologyCatalog(): NodeSpec[] {
  const geometry=():PinValue=>({kind:"Geometry",value:emptyMeshData("")});
  const refs=(kind:"EdgeRefs"|"FaceRefs"|"VertexRefs"):PinValue=>({kind,value:[]});
  const indices=():PinValue=>({kind:"FloatList",value:[]});
  const direction=():PinValue=>({kind:"Vec3",value:{x:0,y:0,z:0}});
  const length=():PinValue=>({kind:"Float",value:0.1});
  const pin=(id:string,value:PinValue,direction:PinDef["direction"]="Input"):PinDef=>({id,name:id[0].toUpperCase()+id.slice(1),pin_type:value.kind,direction,default_value:value});
  const geo=()=>pin("geometry",geometry());
  const out=(id:string,value:PinValue)=>pin(id,value,"Output");
  const result=()=>[out("geometry",geometry())];
  const node=(kind:string,title:string,description:string,inputs:PinDef[],outputs:PinDef[]):NodeSpec=>({kind,title,description,category:"Solid",is_pure:true,inputs,outputs});
  return [
    node("solid.join_sheets","Join/Sew (Native)","Sew 2–64 connected native bounded faces along exact common straight edge intervals, including authored partial shared boundaries. Open shells remain open. Require Closed (CreateSolid) returns a closed solid or reports the actual naked boundary edges. Use Cap Holes separately for planar openings.",
      [geo(),pin("require_closed",{kind:"Bool",value:false})],result()),
    node("solid.boolean_many","Boolean Many (Native)","Atomic native Boolean across an ordered list of 2–16 closed B-Reps. Difference subtracts every later member from the first; intersection uses every member. Disconnected union results remain separate. Preview is read-only; Bake publishes all results.",
      [geo(),pin("operation",{kind:"String",value:"union"})],result()),
    node("solid.boolean_sets","Boolean Sets (Native)","Atomic native Boolean between target A and tool B sets (one or more closed B-Reps each, up to 16 total). Split returns every partition, not cutters. Difference and intersection keep genuine results only. Preview is read-only; Bake publishes all results.",
      [pin("a",geometry()),pin("b",geometry()),pin("operation",{kind:"String",value:"difference"})],result()),
    node("brep.deconstruct_topology","Deconstruct B-Rep Topology","Read current native edges, faces and vertices for each source member. References carry their graph source, member index and actual topology ID; they are not display indices or bakeable geometry." ,
      [geo()],[out("edges",refs("EdgeRefs")),out("faces",refs("FaceRefs")),out("vertices",refs("VertexRefs"))]),
    node("brep.select_edges","Select Native Edges","Select zero-based indices within each source member's input list; an empty index list keeps all. A nonzero world direction selects parallel straight edges in either orientation; zero direction disables that filter. Preview the chosen original rails." ,
      [pin("edges",refs("EdgeRefs")),pin("indices",indices()),pin("direction",direction())],[out("edges",refs("EdgeRefs"))]),
    node("brep.select_faces","Select Native Faces","Select zero-based indices within each source member's input list; an empty index list keeps all. A nonzero world direction selects planar faces with matching outward normal; zero direction disables that filter." ,
      [pin("faces",refs("FaceRefs")),pin("indices",indices()),pin("direction",direction())],[out("faces",refs("FaceRefs"))]),
    node("solid.fillet_edges_exact","Fillet Native Edges","Round the selected original native rails on the same input body or body group, with the radius in metres. Genuine analytic blends; an empty selection keeps the input. Bake is separate." ,
      [geo(),pin("edges",refs("EdgeRefs")),pin("radius",length())],result()),
    node("solid.chamfer_edges_exact","Chamfer Native Edges","Bevel the selected original native rails on the same input body or body group, with equal setback in metres on each support. An empty selection keeps the input. Bake is separate." ,
      [geo(),pin("edges",refs("EdgeRefs")),pin("distance",length())],result()),
    node("solid.shell_openings_exact","Shell With Openings","Hollow every input body at positive inward thickness in metres, with its selected original native faces removed as openings. A member with no selected face receives a sealed cavity. No automatic thickness clamp." ,
      [geo(),pin("faces",refs("FaceRefs")),pin("thickness",length())],result()),
    node("brep.extract_faces","Extract Native Faces","Copy selected native faces in place into independent open B-Rep sheets with their genuine trims; the original bodies are unchanged. Bake the explicit geometry output to publish the sheets." ,
      [pin("faces",refs("FaceRefs"))],result()),
  ];
}

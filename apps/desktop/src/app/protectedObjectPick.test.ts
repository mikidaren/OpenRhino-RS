import {expect,it,vi} from "vitest";
import {BufferGeometry,DoubleSide,Float32BufferAttribute,Group,Mesh,MeshBasicMaterial,Raycaster,Vector3} from "three";
import {protectedObjectRay} from "../viewport/protectedObjectRay";
import {startProtectedObjectPick,type ProtectedObjectCommand} from "./protectedObjectPick";
import type {InteractiveSessionState,CurveData,TriMeshData} from "../types/blueprint";
import type {DocSnapshot,LayerState} from "./types";

const mesh=(id:string):TriMeshData=>({id,name:id,layer:"Default",color:[200,200,200],indices:[0,1,2],
  positions:[[0,0,0],[2,0,0],[0,2,0]],edges:[],normals:[]});
const curve=(id:string):CurveData=>({id,name:id,layer:"Default",kind:"Line",closed:false,
  points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]});
function fixture(name:ProtectedObjectCommand){
  const meshes=[mesh("m"),mesh("layer-m"),mesh("hidden-locked")];
  const curves=[curve("c"),curve("unmasked"),curve("layer-c")];
  const layers:LayerState[]=[{name:"override",color:[1,2,3],layerHidden:{meshIds:["layer-m"],curveIds:[]},
    layerLocked:{meshIds:["layer-m"],curveIds:["layer-c"]}}];
  const source={meshes,curves,layers,hiddenMeshIds:["m","layer-m","hidden-locked"],hiddenCurveIds:["c"],
    lockedMeshIds:["m","layer-m","hidden-locked"],lockedCurveIds:["c","layer-c"]};
  if(name==="UnlockSelected"){source.hiddenMeshIds=["hidden-locked"];source.hiddenCurveIds=[];}
  let mode:InteractiveSessionState|null=null, alive=true;
  const commit=vi.fn((_patch:Partial<DocSnapshot>)=>true);
  startProtectedObjectPick(name,{read:()=>source,current:()=>alive,session:()=>mode,commit,
    present:next=>{mode=next;},report:vi.fn()});
  return {source,mode:()=>mode,current:()=>mode?.protectedObjectPick,commit,expire:()=>{alive=false;},escape:()=>{mode=null;}};
}

it("raycasts only renderer receipts from this lease; an actual unmarked closer triangle is not eligible",()=>{
  const f=fixture("ShowSelected"), picker=f.current()!, preview=picker.preview()!.protectedObjects!;
  const group=new Group();
  const face=new Float32BufferAttribute([0,0,0,2,0,0,0,2,0],3);
  const geometry=new BufferGeometry().setAttribute("position",face);
  const material=new MeshBasicMaterial({side:DoubleSide});
  const eligible=new Mesh(geometry,material), closer=new Mesh(geometry,material);
  eligible.userData.protectedObject=preview.meshes[0];
  closer.position.z=2; group.add(closer,eligible);group.updateMatrixWorld(true);
  const ray=new Raycaster(new Vector3(.25,.25,5),new Vector3(0,0,-1));
  const receipt=protectedObjectRay(ray,group,picker.marker,.08);
  expect(receipt?.id).toBe("m");
  expect(protectedObjectRay(ray,group,{},.08)).toBeUndefined();
  expect(preview.meshes.map(item=>item.id)).not.toContain("layer-m");
  picker.accept(receipt,"replace");
  f.current()!.accept(preview.curves[0],"add");
  f.current()!.accept(receipt,"remove");
  expect(f.commit).not.toHaveBeenCalled();
  expect(f.source.hiddenCurveIds).toEqual(["c"]);
  f.current()!.finish();
  expect(f.commit.mock.calls).toEqual([[{hiddenMeshIds:["m","layer-m","hidden-locked"],hiddenCurveIds:[]}]]);
  expect(f.mode()).toBeNull();
});

it("keeps independent locks and layer overrides separate; stale or escaped picks never write",()=>{
  const f=fixture("UnlockSelected"), picker=f.current()!;
  const preview=picker.preview()!.protectedObjects!;
  expect(preview.meshes.map(r=>r.id)).toEqual(["m"]);
  expect(preview.curves.map(r=>r.id)).toEqual(["c"]);
  picker.accept({...preview.meshes[0]},"replace");
  picker.finish();
  expect(f.commit).not.toHaveBeenCalled();
  picker.accept(preview.meshes[0],"replace");
  f.current()!.finish();
  expect(f.commit.mock.calls).toEqual([[{lockedMeshIds:["layer-m","hidden-locked"],lockedCurveIds:["c","layer-c"]}]]);
  expect(f.source.layers[0]?.layerLocked?.meshIds).toEqual(["layer-m"]);
  for(const retire of ["expire","escape"] as const){
    const other=fixture("UnlockSelected"), active=other.current()!;
    active.accept(active.preview()!.protectedObjects!.meshes[0],"replace");
    const picked=other.current()!;
    other[retire]();
    expect(picked.preview()).toBeNull();
    picked.finish();expect(other.commit).not.toHaveBeenCalled();
  }
});

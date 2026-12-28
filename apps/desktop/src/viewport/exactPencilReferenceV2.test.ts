import {it,expect} from "vitest";
import {OrthographicCamera} from "three";
import {appendExactSnapsV2} from "./exactInteractionV2";
import {nextPencilReference,pickPencilReferences,resolvePencilReference} from "./exactPencilReferenceV2";
import type {SnapSegment} from "./osnap";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const view:KernelReadProjectionV2={documentId:"pencil",revision:1,undoDepth:1,redoDepth:0,unavailable:[],
  caches:[{bodyId:"box",placement,positions:[],indices:[],triangleFaceIds:[],normals:[],
    edges:[[-1,0,1],[1,0,1],[-1,0,2],[0,0,2],[0,0,2],[1,0,2]],edgeSegmentIds:["rim","arc","arc"]}],
  curveCaches:[{representation:"line",entityId:"guide",placement,positions:[[0,-1,0],[0,1,0]]}]};
function pool(hidden:string[]=[]){
  const rows:SnapSegment[]=[];
  appendExactSnapsV2([],rows,view,()=>true,new Set(hidden),new Set(hidden));
  return rows;
}
const camera=new OrthographicCamera(-2,2,2,-2,0.1,100);
camera.position.z=8;camera.updateMatrixWorld();
const pointer={camera,cursor:{x:0,y:0},size:{width:600,height:600}};
it("ranks coincident exact donors by depth and cycles through eligible edges only",()=>{
  const rows=pickPencilReferences(pool(),pointer,()=>true);
  expect(rows.map(r=>r.edge.a[2])).toEqual([1,0]);
  expect(nextPencilReference(rows,rows[0]!.edge.source)).toBe(rows[1]);
  expect(nextPencilReference(rows,rows[1]!.edge.source)).toBe(rows[0]);
  expect(pickPencilReferences(pool(),pointer,p=>p[2]>0)).toHaveLength(1);
  expect(pickPencilReferences(pool(["box","guide"]),pointer,()=>true)).toEqual([]);
});
it("drops donors on buffer replacement and uses pane pixel distances",()=>{
  const buffer=pool();
  const ref=pickPencilReferences(buffer,pointer,()=>true)[0]!;
  expect(resolvePencilReference(buffer,ref.id,ref.edge.source)).toBe(ref.edge);
  expect(resolvePencilReference(pool(),ref.id,ref.edge.source)).toBeNull();
  expect(pickPencilReferences(buffer,{...pointer,cursor:{x:.04,y:.03}},()=>true)).toHaveLength(0);
});

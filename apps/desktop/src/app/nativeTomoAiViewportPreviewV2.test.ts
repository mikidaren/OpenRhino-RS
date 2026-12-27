import * as THREE from "three";
import {describe,expect,it,vi} from "vitest";
import {prepareNativeTomoAiGhostV2} from "./nativeTomoAiViewportPreviewV2";
import {projectKernelReadReplyV2,kernelReadProjectionSupportsDeltaV2,projectKernelStagedReadV2} from "./kernelReadProjectionV2";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";

const lease={documentId:"doc",revision:8};
const p=(x:number,y:number,z:number)=>({x,y,z});
const placement={origin:p(0,0,0),x_axis:p(1,0,0),y_axis:p(0,1,0),normal:p(0,0,1)};
const body=(entityId:string)=>({entityId,display:{kind:"body",status:"ready",placement,
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  triangleFaceIds:["f"],edges:[[0,0,0],[1,0,0]],edgeSegmentIds:["e"]}});
const style={layer:"layer",material:null,material_source:"layer"};
const model={kind:"model"};
const transform=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
const instance=(id:string,x:number)=>({id,name:id,owner:model,mode:"normal",definition:"def",
  native_transform:transform(x),metre_transform:transform(x),...style});
const object=(id:string)=>({id,name:id,entityId:id,owner:model,mode:"normal",...style});
function wire(added=false){
  return {protocolVersion:2,ok:true,...lease,result:{op:"read",undoDepth:2,redoDepth:0,supportsDelta:true,
    views:[body("original-loose"),...(added?[body("new-loose")]:[])],
    documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],materials:[],groups:[],
      layers:[{id:"layer",name:"Main",parent:null,material:null,color:[1,2,3,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}],
      definitions:[{id:"def",name:"Block",description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
      objects:[{id:"member",name:"Shape",owner:{kind:"definition",id:"def"},mode:"definition_member",entityId:"shape",...style},
        object("original-loose"),...(added?[object("new-loose")]:[])],
      instances:[instance("old-root",1),...(added?[instance("new-root-a",5),instance("new-root-b",8)]:[])],
      definitionViews:[{objectId:"member",definitionId:"def",view:body("shape")}],
    }
  }};
}
const staged=()=>({read:wire(true),addedRootObjectIds:["new-loose"],addedRootInstanceIds:["new-root-a","new-root-b"]});

describe("Native TOMOAI staged Block viewport (wire fixture)",()=>{
  it("projects actual native wire shapes separately, draws only new root occurrences and loose bodies, and retires without authoring",async()=>{
    const current=projectKernelReadReplyV2(wire(),lease)!;
    expect(current.documentGraph?.status).toBe("ready");
    expect(kernelReadProjectionSupportsDeltaV2(current)).toBe(true);
    expect(kernelReadProjectionSupportsDeltaV2(projectKernelStagedReadV2(wire(true),current)!)).toBe(false);
    const ready=prepareNativeTomoAiGhostV2(current,staged())!;
    expect(ready.graph?.instances.map(r=>r.id)).toEqual(["new-root-a","new-root-b"]);
    expect(ready.bodies.map(r=>r.bodyId)).toEqual(["new-loose"]);
    const d=new KernelReadDisplay(),rendered=vi.fn();d.sync(undefined,current);
    d.setNativeBatchGhost(current,{...ready,rendered});
    const overlay=d.group.getObjectByName("exact-native-batch-preview")!;
    expect(overlay).toBeDefined();
    expect(overlay.getObjectByName("Native block old-root")).toBeUndefined();
    expect(overlay.getObjectByName("preview-body:original-loose")).toBeUndefined();
    expect(overlay.getObjectByName("preview-body:new-loose")).toBeDefined();
    d.group.updateMatrixWorld(true);
    const roots=["new-root-a","new-root-b"].map(id=>overlay.getObjectByName("Native block "+id)!);
    expect(roots.map(o=>o.getWorldPosition(new THREE.Vector3()).x)).toEqual([5,8]);
    const ray=new THREE.Raycaster(new THREE.Vector3(5.2,.2,5),new THREE.Vector3(0,0,-1));
    expect(ray.intersectObject(overlay,true)).toEqual([]);
    expect(d.isExactVisibleV2(current,"new-loose")).toBe(false);
    let mesh:THREE.Mesh|undefined;
    roots[0].traverse(o=>{if(o instanceof THREE.Mesh)mesh=o;});
    expect(mesh).toBeDefined();
    const paint=mesh!.onAfterRender as Function;
    paint({getRenderTarget:()=>({})});await Promise.resolve();expect(rendered).not.toHaveBeenCalled();
    paint({getRenderTarget:()=>null});await Promise.resolve();expect(rendered).toHaveBeenCalledTimes(1);
    const disposed=vi.fn();mesh!.geometry.addEventListener("dispose",disposed);
    d.sync(undefined,{...current,revision:9});
    expect(d.group.getObjectByName(overlay.name)).toBeUndefined();expect(disposed).toHaveBeenCalledTimes(1);
    expect(current.caches.map(c=>c.bodyId)).toEqual(["original-loose"]);
    d.dispose();
  });
  it("refuses old roots, unbound revision, missing staged leaf and altered history metadata",()=>{
    const current=projectKernelReadReplyV2(wire(),lease)!;
    expect(prepareNativeTomoAiGhostV2(current,{...staged(),addedRootInstanceIds:["old-root"]})).toBeUndefined();
    expect(prepareNativeTomoAiGhostV2(current,{...staged(),addedRootObjectIds:["original-loose"]})).toBeUndefined();
    expect(prepareNativeTomoAiGhostV2(current,{...staged(),addedRootInstanceIds:["absent"]})).toBeUndefined();
    expect(prepareNativeTomoAiGhostV2(current,{...staged(),read:{...wire(true),revision:9}})).toBeUndefined();
    const wrong=wire(true);wrong.result.undoDepth=3;
    expect(prepareNativeTomoAiGhostV2(current,{...staged(),read:wrong})).toBeUndefined();
  });
  it("projects selected move and array as read-only loose native body ghosts",()=>{
    const native=(ids:string[])=>({...wire(),result:{op:"read",undoDepth:2,redoDepth:0,views:ids.map(body),documentGraph:null}});
    const baseline=native(["selected","other"]);const {documentGraph:_,...committed}=baseline.result;
    const current=projectKernelReadReplyV2({...baseline,result:committed},lease)!;
    const proposal=(ids:string[])=>({read:native(ids),addedRootObjectIds:[],addedRootInstanceIds:[],editedLooseEntityIds:ids});
    expect(prepareNativeTomoAiGhostV2(current,proposal(["selected"]),["selected"])?.bodies.map(c=>c.bodyId)).toEqual(["selected"]);
    expect(prepareNativeTomoAiGhostV2(current,proposal(["array-a","array-b"]),["selected"])?.bodies.map(c=>c.bodyId)).toEqual(["array-a","array-b"]);
    expect(prepareNativeTomoAiGhostV2(current,proposal(["other"]),["selected"])).toBeUndefined();
    expect(prepareNativeTomoAiGhostV2(current,proposal(["selected"]))).toBeUndefined();
    expect(current.caches.map(c=>c.bodyId)).toEqual(["selected","other"]);
  });
});

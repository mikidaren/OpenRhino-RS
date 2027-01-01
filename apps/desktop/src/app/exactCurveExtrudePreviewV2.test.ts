import * as T from "three";
import {describe,expect,it,vi} from "vitest";
import {createExactCurveExtrudePreviewV2} from "./exactCurveExtrudePreviewV2";
import type {ExactOutputPresentationV2} from "../viewport/exactOutputsPreviewSceneV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
const lease={documentId:"exact",revision:4},id="chosen";
const cmd={type:"sweep1",id};
const native={...lease,owner:"native-owner",generation:1,outputs:[{id,kind:"body" as const}]};
const vec=(x:number,y:number,z:number)=>({x,y,z});
const projection:KernelReadProjectionV2={...lease,undoDepth:1,redoDepth:0,unavailable:[],
  caches:[{bodyId:id,placement:{origin:vec(0,0,0),x_axis:vec(1,0,0),y_axis:vec(0,1,0),normal:vec(0,0,1)},
    positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
    indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}]};
const settled={kind:"preview" as const,revision:4,lease:native,projection};
function fixture(pending:Promise<typeof settled>=Promise.resolve(settled)){
  const controller={
    previewOutputs:vi.fn(async()=>pending),
    cancelPreviewOutputs:vi.fn(async()=>({kind:"unchanged" as const,revision:4})),
    markPreviewOutputsRendered:vi.fn(()=>true),
    commitPreviewOutputs:vi.fn(async()=>({kind:"published" as const,revision:5})),
    peekLayerBody:vi.fn(async()=>({kind:"projection" as const,projection})),
    execute:vi.fn(async()=>({kind:"published" as const,revision:5})),
  };
  let view:ExactOutputPresentationV2|undefined;
  const tool=createExactCurveExtrudePreviewV2(()=>({controller,current:()=>true}),()=>native.owner,
    v=>{view=v;},v=>{if(view===v){view.certifiedBody?.unmount();view=undefined;}});
  const scene=new T.Scene(),camera=new T.PerspectiveCamera();
  camera.position.set(0,0,4);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const canvas={isConnected:true,width:640,height:480,ownerDocument:{visibilityState:"visible"}};
  const renderer={getRenderTarget:()=>null,domElement:canvas,getContext:()=>({isContextLost:()=>false})} as unknown as T.WebGLRenderer;
  const confirm=()=>tool.confirm({lease,id,command:cmd,current:()=>true});
  function mount(){
    expect(view?.certifiedBody?.mount(scene,undefined,new T.MeshBasicMaterial(),new T.LineBasicMaterial(),()=>{})).toBe(true);
    const mesh=scene.children[0]?.children.find(o=>o instanceof T.Mesh) as T.Mesh;
    expect(mesh).toBeDefined();
    return mesh;
  }
  return {tool,controller,confirm,mount,scene,camera,renderer,view:()=>view};
}

describe("exact extrusion confirmation frame",()=>{
  it("draws a hover ticket without publishing and retires it on cancel",async()=>{
    const f=fixture();
    f.tool.show({lease,id,command:cmd,current:()=>true});
    await vi.waitFor(()=>expect(f.view()?.lease).toBe(native));
    const mesh=f.mount();
    mesh.onAfterRender(f.renderer,f.scene,f.camera,mesh.geometry,mesh.material as T.Material,null!);
    f.scene.onAfterRender(f.renderer,f.scene,f.camera,null!,null!,null!);
    await Promise.resolve();
    expect(f.controller.commitPreviewOutputs).not.toHaveBeenCalled();
    expect(f.controller.execute).not.toHaveBeenCalled();
    f.tool.cancel();
    await vi.waitFor(()=>expect(f.controller.cancelPreviewOutputs).toHaveBeenCalledWith(lease,native));
    expect(f.view()).toBeUndefined();
  });
  it("commits the selected loose extrusion lease only after its main scene draw",async()=>{
    const f=fixture(),done=f.confirm();
    await vi.waitFor(()=>expect(f.view()?.lease).toBe(native));
    const mesh=f.mount();
    f.scene.onAfterRender(f.renderer,f.scene,f.camera,null!,null!,null!);
    await Promise.resolve();
    expect(f.controller.commitPreviewOutputs).not.toHaveBeenCalled();
    mesh.onAfterRender(f.renderer,f.scene,f.camera,mesh.geometry,mesh.material as T.Material,null!);
    expect(f.controller.commitPreviewOutputs).not.toHaveBeenCalled();
    f.scene.onAfterRender(f.renderer,f.scene,f.camera,null!,null!,null!);
    expect(await done).toEqual({kind:"published",revision:5});
    expect(f.controller.markPreviewOutputsRendered).toHaveBeenCalledWith(lease,native,[id],projection);
    expect(f.controller.commitPreviewOutputs).toHaveBeenCalledWith(lease,native);
    expect(f.controller.commitPreviewOutputs).toHaveBeenCalledTimes(1);
    expect(f.controller.cancelPreviewOutputs).not.toHaveBeenCalled();
  });
  it("only lets a genuinely out-of-frustum output use a completed onscreen frame opportunity",async()=>{
    const f=fixture(),done=f.confirm();
    await vi.waitFor(()=>expect(f.view()?.lease).toBe(native));f.mount();
    f.camera.position.x=500;f.camera.updateMatrixWorld(true);
    f.scene.onAfterRender(f.renderer,f.scene,f.camera,null!,null!,null!);
    expect(await done).toEqual({kind:"published",revision:5});
    expect(f.controller.commitPreviewOutputs).toHaveBeenCalledTimes(1);
  });
  it("retires a real lease arriving after Escape and neither paints nor writes",async()=>{
    let release!:(r:typeof settled)=>void;
    const f=fixture(new Promise(resolve=>{release=resolve;})),done=f.confirm();
    await vi.waitFor(()=>expect(f.controller.previewOutputs).toHaveBeenCalledTimes(1));
    f.tool.cancel();release(settled);
    expect(await done).toMatchObject({kind:"rejected"});
    await vi.waitFor(()=>expect(f.controller.cancelPreviewOutputs).toHaveBeenCalledWith(lease,native));
    expect(f.controller.commitPreviewOutputs).not.toHaveBeenCalled();
    expect(f.view()).toBeUndefined();
  });
});

import {describe,it,expect,vi} from "vitest";
import nativeFixture from "../__tests__/fixtures/circleExtrudeNativePreview.json";
import {MeshBasicMaterial,LineBasicMaterial,PerspectiveCamera,Scene,type WebGLRenderer} from "three";
import {stageCircleExtrudePreviewV2} from "./exactCircleExtrudePreviewV2";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";

// Frozen Rust session wire: original GUI r=4 Circle + prepare(+2 BothSides) + leased read.
// No sample generator. These fitted adapter tests do NOT claim an actual browser display.
// Decoded fixture SHA256: f26c9b52fab419262630e9443164129d581ee6123bb0808e1b381c49fa241121
const data=():any=>structuredClone(nativeFixture);
function setup(edit?:(x:ReturnType<typeof data>)=>void){
  const f=data();edit?.(f);const l={documentId:f.sourceRead.documentId,revision:1},owner="preview-owner";
  const published=projectKernelReadReplyV2(f.sourceRead,l)!,projection=projectKernelReadReplyV2(f.previewRead,l)!;
  const pick={...l,kind:"curve" as const,entityId:f.feature.profile};
  const token={...l,generation:1,owner,outputs:[{id:"tube",kind:"body" as const}]};
  let active=true;
  const controller={
    prepareSurfaceFeature:vi.fn(async()=>({kind:"prepared" as const,command:f.command})),
    previewOutputs:vi.fn(async()=>({kind:"preview" as const,lease:token,revision:1,projection})),
    markPreviewOutputsRendered:vi.fn(()=>true),
    cancelPreviewOutputs:vi.fn(async()=>({kind:"unchanged" as const,revision:1})),
    commitPreviewOutputs:vi.fn(async()=>({kind:"published" as const,revision:2})),
  };
  const r={controller,lease:l,published,pick,bothSides:true as const,solid:true as const,frame:f.feature.frame,distance:2,bodyId:"tube",owner,stillCurrent:()=>active,
    resolve:(p:typeof pick)=>p===pick?published.curveCaches?.[0]:undefined};
  return {r,f,token,projection,controller,stale:()=>{active=false;}};
}
async function mounted(t:{r:Parameters<typeof stageCircleExtrudePreviewV2>[0]}){
  const stage=await stageCircleExtrudePreviewV2(t.r);
  if(stage.kind!=="circlePreview")throw Error("Stage not available: "+JSON.stringify(stage));
  const scene=new Scene(),camera=new PerspectiveCamera(),surface=new MeshBasicMaterial(),wire=new LineBasicMaterial();
  expect(stage.mount(scene,camera,surface,wire,()=>{})).toBe(true);
  const [body,edges]=scene.children[0].children;
  // Simulate onscreen Three callbacks only to exercise state ordering, not verify actual GPU paint.
  let offscreen=false;
  const renderer={info:{render:{frame:0}},getRenderTarget:()=>offscreen?{}:null,getContext:()=>({isContextLost:()=>false})} as unknown as WebGLRenderer;
  const draw=(target:typeof body,frame:number,off=false)=>{
    renderer.info.render.frame=frame;offscreen=off;
    (target.onAfterRender as Function)(renderer,scene,camera);
  };
  return {stage,scene,body,edges,draw,dispose:()=>{surface.dispose();wire.dispose();}};
}
describe("held circle extrusion preview",()=>{
  it("checks symmetric caps relative to the live source when workplane origin is elsewhere",async()=>{
    const t=setup();
    const shifted={...t.r,frame:{...t.r.frame,origin:{...t.r.frame.origin,z:-1.5}}};
    const u=await mounted({...t,r:shifted});
    expect(t.controller.prepareSurfaceFeature).toHaveBeenCalledWith(t.r.lease,{...t.f.feature,sourcePlane:true,frame:shifted.frame});
    expect(u).toBeDefined();
  });
  it("reads the pinned source, preserves all native arc segments and waits for surface AND wire in the same screen frame",async()=>{
    const t=setup(),u=await mounted(t);expect(t.controller.prepareSurfaceFeature).toHaveBeenCalledWith(t.r.lease,{...t.f.feature,sourcePlane:true});
    expect(u.stage.projection).toBe(t.projection);
    expect(t.projection.caches[0].edgeSegmentIds).toHaveLength(98);
    u.draw(u.body,1);u.draw(u.edges,1,true);expect((await u.stage.confirm()).kind).toBe("rejected");
    u.draw(u.edges,2);expect(t.controller.markPreviewOutputsRendered).not.toHaveBeenCalled();
    u.draw(u.body,2);expect(t.controller.markPreviewOutputsRendered).toHaveBeenCalledWith(t.r.lease,t.token,["tube"],t.projection);
    expect((await u.stage.confirm()).kind).toBe("published");expect((await u.stage.confirm()).kind).toBe("rejected");
    expect(t.controller.commitPreviewOutputs).toHaveBeenCalledTimes(1);expect(u.scene.children).toHaveLength(0);u.dispose();
  });
  it("paints the retired native authored-layer peek then executes the exact same wrapped object once",async()=>{
    const t=setup(),layer="10000000-0000-0000-0000-000000000001",object_id="20000000-0000-0000-0000-000000000001";
    const typed={type:"extrude_profile_options",id:"tube",distance:2,both_sides:true};
    const command={type:"document_edit",edit:{kind:"create_on_layer",edit:{layer,object_id,geometry:typed}}};
    const wrap=vi.fn(()=>({kind:"ready" as const,command})),peekLayerBody=vi.fn(async(_l:unknown,_c:unknown)=>({kind:"projection" as const,projection:t.projection}));
    const execute=vi.fn(async(_l:unknown,_c:unknown)=>({kind:"published" as const,revision:2}));
    const controller={...t.controller,peekLayerBody,execute,
      prepareSurfaceFeature:vi.fn(async(_l:unknown,f:{authored?:boolean;type:string})=>({kind:"prepared" as const,command:f.authored?typed:t.f.command}))};
    const r={...t.r,controller,creation:{kind:"ready" as const,authored:true,current:()=>true,wrap}};
    const u=await mounted({r});
    expect(peekLayerBody).toHaveBeenCalledWith(t.r.lease,command);expect(wrap).toHaveBeenCalledOnce();
    expect(u.stage.displayScope.lease).toBeUndefined();expect(u.stage.displayScope.layerRead?.outputs).toEqual([{id:"tube",kind:"body"}]);
    expect((await u.stage.confirm()).kind).toBe("rejected");expect(execute).not.toHaveBeenCalled();
    u.draw(u.body,4);u.draw(u.edges,4);expect((await u.stage.confirm()).kind).toBe("published");
    expect(execute).toHaveBeenCalledWith(t.r.lease,command);expect(execute.mock.calls[0]?.[1]).toBe(peekLayerBody.mock.calls[0]?.[1]);
    expect(wrap).toHaveBeenCalledOnce();expect(t.controller.previewOutputs).not.toHaveBeenCalled();expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();u.dispose();
  });
  it("Esc retires the exact original token before any paint or commit",async()=>{
    const t=setup(),u=await mounted(t);expect((await u.stage.cancel()).kind).toBe("unchanged");
    expect(t.controller.cancelPreviewOutputs).toHaveBeenCalledWith(t.r.lease,t.token);
    expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();expect(u.scene.children).toHaveLength(0);u.dispose();
  });
  it("rejects chord-only, one-sided and wrong-ID native-display substitutions and retires the lease",async()=>{
    for(const change of [(f:any)=>{const d=f.previewRead.result.views[0].display;d.edges.splice(2,46);d.edgeSegmentIds.splice(1,23);},
      (f:any)=>{const b=JSON.parse(f.command.archive);b.edges.find((e:any)=>e.curve.kind==="arc").curve.frame.origin.z=0;f.command.archive=JSON.stringify(b);},
      (f:any)=>{f.previewRead.result.views[0].display.edgeSegmentIds[0]="different";}]){
      const t=setup(change);expect((await stageCircleExtrudePreviewV2(t.r)).kind).toBe("rejected");
      expect(t.controller.cancelPreviewOutputs).toHaveBeenCalledWith(t.r.lease,t.token);
      expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();
    }
  });
  it("does not accept a stale authority or a source from a different projection",async()=>{
    const t=setup(),u=await mounted(t);u.draw(u.body,1);u.draw(u.edges,1);t.stale();
    expect((await u.stage.confirm()).kind).toBe("rejected");expect(t.controller.cancelPreviewOutputs).toHaveBeenCalledTimes(1);
    expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();u.dispose();
    const wrong=setup();const copy={...wrong.r.published.curveCaches![0]};
    expect((await stageCircleExtrudePreviewV2({...wrong.r,resolve:()=>copy})).kind).toBe("rejected");
    expect(wrong.controller.prepareSurfaceFeature).not.toHaveBeenCalled();
  });
});

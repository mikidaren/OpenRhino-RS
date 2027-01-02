import {describe,expect,it,vi} from "vitest";
import {matchesSurfacePreparationV2} from "../api/kernelPreparedSurfaceV2";
import {preparedProjectionBatchV2,type ExactProjectPullFeatureV2} from "../api/kernelProjectPullV2";
import {createExactProjectPullToolV2} from "./exactProjectPullToolV2";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import type {M2Command,M2Ghost,M2ToolPorts} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";
import type {PreviewFrameV2} from "./splitResultPreviewV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {m2PreviewIds,m2PreviewPlan} from "./m2PreviewV2";

const lease={documentId:"projection",revision:5},v=(x:number,y:number,z:number)=>({x,y,z});
const top={origin:v(0,0,0),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};
const front={...top,y_axis:v(0,0,1),normal:v(0,-1,0)};
const source=(id:string):EditHit=>({id,kind:"curve",owns:()=>true});
const surface=(id:string,face?:string):EditHit=>({id,kind:"body",owns:()=>true,...(face?{projectionFace:face}:{})});
const layer="00000000-0000-4000-8000-000000000001",objectId="00000000-0000-4000-8000-000000000002";
const creation:ExactLayerCreationV2={kind:"ready",authored:true,surfaceOutput:{layer,objectId},current:()=>true,wrap:command=>({kind:"ready",command})};
const line=(id:string)=>({type:"line" as const,id,start:v(1,2,.5),end:v(2,3,.5)});
function prepareOutput(f:ExactProjectPullFeatureV2,n=1):M2Command{
  return f.batch?{type:"document_edit",edit:{kind:"create_on_layer_batch",edit:{layer:f.batch.layer,
    objects:f.batch.objectIds.slice(0,n).map((object_id,i)=>({object_id,geometry:line(f.bodyId+":"+(i+1))}))}}}:line(f.bodyId);
}
function setup(selected:EditHit[]=[],view?:KernelReadProjectionV2){
  let session:ReturnType<M2ToolPorts["session"]>=null;
  let serial=0,objects=10;
  const prepare=vi.fn(async (_lease:typeof lease,f:ExactProjectPullFeatureV2)=>({kind:"prepared" as const,command:prepareOutput(f,2)}));
  const peek=vi.fn(async (_lease:typeof lease,cmd:M2Command):Promise<M2Ghost>=>({lease,bodies:[],points:[],curves:
    (preparedProjectionBatchV2(cmd)?.objects.map(o=>o.geometry.id)??[String(cmd.id)]).map(entityId=>({entityId,
      representation:"line",placement:top,positions:[[1,2,.5],[2,3,.5]]}))}));
  const paint=vi.fn<(_ghost:M2Ghost&PreviewFrameV2|undefined)=>void>(),execute=vi.fn(async()=>({kind:"published"})),report=vi.fn();
  const p:M2ToolPorts={current:()=>lease,selected:()=>selected,mint:()=>"proj-"+(++serial),session:()=>session,clear(){},
    setSession:s=>{session=s;},paint,peek,execute,report,prepareProjectPull:prepare};
  const tool=createExactProjectPullToolV2(p,()=>view,()=>"00000000-0000-4000-8000-"+String(++objects).padStart(12,"0"));
  const frame=()=>paint.mock.lastCall?.[0];
  return {tool,p,peek,prepare,execute,report,frame};
}
const settle=async()=>{for(let i=0;i<28;i++)await Promise.resolve();};

describe("native Project and Pull",()=>{
  it("preselects one curve and the actual clicked face, previews all native pieces, and commits once on the same early Enter",async()=>{
    const f=setup([source("input"),surface("box","picked-top")]);
    expect(f.tool.start("Project","","m",top,undefined,creation)).toBe(true);
    const commit=f.tool.finish();await settle();
    expect(f.prepare).toHaveBeenCalledTimes(1);
    const feature=f.prepare.mock.calls[0][1];
    expect(feature).toMatchObject({type:"project_curve",profile:"input",target:{body:"box",face:"picked-top"},direction:v(-0,-0,-1),batch:{layer}});
    const bytes=(v:unknown)=>new TextEncoder().encode(JSON.stringify(v)).length;
    expect(bytes(feature)).toBeLessThanOrEqual(4096);
    expect(bytes({...feature,batch:{layer,objectIds:[...feature.batch!.objectIds,objectId]}})).toBeGreaterThan(4096);
    const cmd=f.peek.mock.calls[0][1], plan=m2PreviewPlan(cmd)!;
    expect(m2PreviewIds(plan,{upserted:["proj-1:2","proj-1:1"],removed:[]})).toHaveLength(2);
    expect(m2PreviewIds(plan,{upserted:["proj-1:1"],removed:[]})).toBeUndefined();
    expect(f.frame()?.curves.map(c=>c.entityId)).toEqual(["proj-1:1","proj-1:2"]);
    expect(f.execute).not.toHaveBeenCalled();
    f.frame()?.rendered?.();expect(await commit).toBe(true);
    expect(f.execute).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledWith(lease,cmd);
  });

  it("uses the target pane's current CPlane, then updates all selected source curves from a typed world vector in one native batch",async()=>{
    const f=setup();
    f.tool.start("Project","","m",top,undefined,creation,pane=>pane==="front"?front:top);
    expect(f.p.session()?.exactTransformPostSelect?.()).toBe(true);
    f.tool.pick(source("a"));f.tool.pick(source("b"));
    await f.tool.finish();
    expect(f.p.session()?.exactTransformPostSelect?.()).toBe(true);
    f.tool.pick({...surface("body","right"),projectionPane:"front"});await settle();
    expect(f.prepare.mock.calls.map(row=>row[1])).toEqual([
      expect.objectContaining({profile:"a",direction:v(-0,1,-0)}),expect.objectContaining({profile:"b",direction:v(-0,1,-0)})]);
    expect(f.tool.text("Direction=1,2,-3")).toBe(true);await settle();
    expect(f.prepare.mock.calls.slice(-2).map(row=>row[1])).toEqual([
      expect.objectContaining({profile:"a",direction:v(1,2,-3)}),expect.objectContaining({profile:"b",direction:v(1,2,-3)})]);
    const command=f.peek.mock.lastCall![1],batch=preparedProjectionBatchV2(command)!;
    expect(batch.layer).toBe(layer);expect(batch.objects).toHaveLength(4);
    expect(new Set(batch.objects.map(r=>r.object_id)).size).toBe(4);
    const commit=f.tool.finish();await settle();f.frame()?.rendered?.();await commit;
    expect(f.execute).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledWith(lease,command);
  });

  it("returns to the remaining face's CPlane when a target in another pane is deselected",async()=>{
    const f=setup([source("a")]);
    f.tool.start("Project","","m",top,undefined,creation,pane=>pane==="front"?front:top);
    const wall={...surface("box","wall"),projectionPane:"front" as const};
    const roof={...surface("box","roof"),projectionPane:"top" as const};
    f.tool.pick(wall);await settle();
    const wallDirection=v(-0,1,-0);
    expect(f.prepare.mock.lastCall?.[1]).toMatchObject({target:{face:"wall"},direction:wallDirection});
    f.tool.pickGroup?.([roof],"add");await settle();
    expect(f.prepare.mock.calls.slice(-2).map(row=>row[1])).toEqual([
      expect.objectContaining({target:{body:"box",face:"wall"},direction:v(-0,-0,-1)}),
      expect.objectContaining({target:{body:"box",face:"roof"},direction:v(-0,-0,-1)})]);
    const superseded=f.frame();
    f.tool.pickGroup?.([roof],"remove");
    const done=f.tool.finish();await settle();superseded?.rendered?.();
    expect(f.prepare.mock.lastCall?.[1]).toMatchObject({target:{face:"wall"},direction:wallDirection});
    expect(f.execute).not.toHaveBeenCalled();
    f.frame()?.rendered?.();await done;
    expect(f.execute).toHaveBeenCalledOnce();
  });

  it("returns from an explicit direction to the picked face's CPlane without another pick",async()=>{
    const f=setup([source("a")]);
    f.tool.start("Project","Direction=1,2,-3","m",top,undefined,creation,pane=>pane==="front"?front:top);
    f.tool.pick({...surface("box","wall"),projectionPane:"front"});await settle();
    expect(f.prepare.mock.lastCall?.[1]).toMatchObject({target:{face:"wall"},direction:v(1,2,-3)});
    expect(f.tool.text("Direction=CPlane")).toBe(true);await settle();
    expect(f.prepare.mock.lastCall?.[1]).toMatchObject({target:{face:"wall"},direction:v(-0,1,-0)});
    expect(f.frame()?.curves.length).toBe(2);
    const done=f.tool.finish();await settle();f.frame()?.rendered?.();await done;
    expect(f.execute).toHaveBeenCalledOnce();
  });

  it("keeps a synthetic whole multi-face selection as a pending target, then pulls on the actual picked face without a direction",async()=>{
    const f=setup([source("curve"),surface("multi")]);
    f.tool.start("Pull","","m",top,undefined,creation);
    expect(f.p.session()?.exactTransformPostSelect?.()).toBe(true);await f.tool.finish();
    expect(f.prepare).not.toHaveBeenCalled();
    f.tool.pick(surface("multi","true-face"));await settle();
    const request=f.prepare.mock.calls[0][1];
    expect(request).toMatchObject({type:"pull_curve",target:{body:"multi",face:"true-face"}});
    expect(request).not.toHaveProperty("direction");
    const pending=f.tool.finish();await settle();const frame=f.frame();
    f.p.session()?.exactDocumentCancel?.();frame?.rendered?.();await pending;
    expect(f.execute).not.toHaveBeenCalled();
  });

  it("checks actual prepared destination IDs and does not write a partial mixed projection if one native operand refuses",async()=>{
    const f=setup([source("a"),source("b"),surface("box","top")]);
    f.prepare.mockImplementationOnce(async(_lease,req)=>({kind:"prepared",command:prepareOutput(req)}));
    f.p.prepareProjectPull=async(l,req)=>req.profile==="b"?{kind:"rejected",code:"surfaceFeatureRejected"}:f.prepare(l,req);
    f.tool.start("Project","Direction=0,0,-1","m",top,undefined,creation);
    await f.tool.finish();expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    const request=f.prepare.mock.calls[0][1],good=prepareOutput(request,2);
    expect(matchesSurfacePreparationV2(request,good)).toBe(true);
    expect(matchesSurfacePreparationV2({...request,batch:{layer:"other",objectIds:request.batch!.objectIds}},good)).toBe(false);
    const ids=[...request.batch!.objectIds];[ids[0],ids[1]]=[ids[1],ids[0]];
    expect(matchesSurfacePreparationV2({...request,batch:{layer,objectIds:ids}},good)).toBe(false);
  });
});

it("leases a native authored two-curve preview, reads both, and cancels the disposable draft before any commit",async()=>{
  const second="00000000-0000-4000-8000-000000000005";
  const command=prepareOutput({type:"pull_curve",bodyId:"projected",profile:"source",
    target:{body:"panel",face:"actual"},batch:{layer,objectIds:[objectId,second]}},2);
  const outputs=["projected:1","projected:2"],writes:M2Command[]=[],reads:unknown[]=[];
  let published:ExactAuthoringLeaseV2|undefined;
  const native={session:"preview-native",owner:outputs[0],generation:1,base_revision:0};
  const host=createExactAuthoringV2({documentId:"named-native",chordTolerance:.001,
    client:{async send(input){
      const req=JSON.parse(input);
      const reply=(result:unknown)=>({kind:"reply" as const,output:JSON.stringify({ok:true,protocolVersion:2,documentId:"named-native",revision:0,result})});
      if(req.op==="open")return reply({op:"open"});
      if(req.op==="read"){
        if(req.previewLease)reads.push(req.entityIds);
        return reply({op:"read",views:req.previewLease?outputs.map(entityId=>({entityId,display:{kind:"curve",status:"ready"}})):[]});
      }
      writes.push(req.command);
      const output=req.command.type==="preview"?{kind:"preview",lease:native,change:{upserted:outputs,removed:[],document_changed:true,document_upserted:[objectId,second]}}:
        {kind:"preview_cancelled"};
      return reply({op:"execute",reply:{base_revision:0,revision:0,output}});
    }},project:(_reply,lease)=>lease,publish:(_projection,lease)=>{published=lease;return true;}});
  await host.open();
  expect(await host.peekM2(published!,command)).toMatchObject({kind:"projection",projection:published});
  expect(reads).toEqual([outputs]);
  expect(writes).toEqual([{type:"preview",owner:outputs[0],base_revision:0,edit:command},{type:"cancel_preview",lease:native}]);
  expect(host.canSave()).toBe(true);
});

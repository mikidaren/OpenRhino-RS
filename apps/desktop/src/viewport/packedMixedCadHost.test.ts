import {describe,it,expect,vi} from "vitest";
import {OrthographicCamera,Vector2,Vector3} from "three";
import {prepareOrdinaryMixedDxf} from "../cad/packedMixedDxfCpuImport";
import {serializeTomo3DProjectStrict,deserializeTomo3DProject} from "../core/projectIO";
import {PackedMixedCadHost,type MixedCadHostAuthority} from "./packedMixedCadHost";
import {buildMixedCadIndex,mixedCadJobBuffers,type MixedCadJob,type MixedCadReply} from "./packedCadMixedTransfer";

const payloadLabel="屋面核对";
const last=<T>(items:readonly T[])=>items[items.length-1];
const line=(i:number)=>[0,"LINE",8,"L",10,5+i*.04,20,-2,30,0,11,5+i*.04,21,-1,31,0];
const arc=[0,"ARC",8,"A",10,0,20,0,30,2,40,2,50,0,51,90];
const text=[0,"TEXT",8,"NOTES",10,1,20,1,30,2,40,.24,1,payloadLabel];
const dxf=(extra:(number|string)[]=[],arcRecord=arc,label=text,unit=6)=>[0,"SECTION",2,"HEADER",9,"$INSUNITS",70,unit,0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",...Array.from({length:512},(_,i)=>line(i)).flat(),...arcRecord,...label,...extra,
  0,"ENDSEC",0,"EOF",""].join("\n");
const scope={enabled:true,rhino:true,layout:"single",preset:"top",knownUnclipped:true,osnapEnabled:true,
  filterKinds:["End","Mid"],command:"Line" as const,gridSnap:false};
function setup(){
  const file=prepareOrdinaryMixedDxf("synthetic.dxf",dxf(),"1");
  const receipt=file.receipt;
  expect(receipt).not.toBeNull();
  if(!receipt)throw Error("synthetic ordinary source must certify");
  const hidden=new Set<string>();
  let live:MixedCadHostAuthority={lease:{session:{},geometryRevision:1,visibility:hidden,visibilityRevision:1},
    curves:file.scene.curves,hiddenIds:hidden};
  let hasLegacy=false;
  const deferred:Array<{job:MixedCadJob;signal:AbortSignal;reply:(reply:MixedCadReply)=>void}>=[];
  const spy=vi.fn(()=>({
    request:(job:MixedCadJob,signal:AbortSignal)=>new Promise<MixedCadReply>(reply=>{
      deferred.push({job:structuredClone(job,{transfer:mixedCadJobBuffers(job)}),signal,reply});
    }),
    dispose:vi.fn(),
  }));
  const host=new PackedMixedCadHost(()=>live,x=>hasLegacy&&x===live.lease,spy,()=>0);
  const steps=(count=50)=>{for(let i=0;i<count;i++)host.step();};
  const next=()=>{const hidden=new Set<string>();live={...live,hiddenIds:hidden,
    lease:{session:{},geometryRevision:1,visibility:hidden,visibilityRevision:1}};};
  const hide=(id:string)=>{
    const hidden=new Set([id]);
    live={...live,hiddenIds:hidden,lease:{...live.lease,visibility:hidden,visibilityRevision:live.lease.visibilityRevision+1}};
  };
  const edit=()=>{live={...live,curves:[...file.scene.curves],lease:{...live.lease,geometryRevision:2}};};
  return {host,receipt,file,spy,deferred,steps,next,hide,edit,
    output:(jobIndex=0)=>deferred[jobIndex].reply(buildMixedCadIndex(deferred[jobIndex].job)),
    live:()=>live,legacy:(yes:boolean)=>{hasLegacy=yes;}};
}
const pointContext=()=>{
  const camera=new OrthographicCamera(-5,5,5,-5,.1,100);
  camera.position.set(0,0,20);camera.lookAt(0,0,0);camera.updateMatrixWorld();camera.updateProjectionMatrix();
  return {
    session:{commandName:"Line",pickConstraint:{kind:"cplane" as const},pickedPoints:[[3,2,0] as [number,number,number]],stepIndex:1},
    panes:new Map([["top" as const,{camera,target:new Vector3()}]]),layout:"single" as const,
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,
    aids:{osnap:true,gridSnap:false,ortho:false,planar:false,osnapFilters:{
      end:false,mid:true,point:false,quad:false,near:false,int:false,tan:false,perp:false,cen:false,grid:false,
    }},ndcForClient:(x:number,y:number)=>new Vector2(x/500-1,1-y/500),
  } as unknown as Parameters<import("./packedEndMidSnap").PackedEndMidSnap["query"]>[1];
};

describe("private ordinary mixed DXF Host seam",()=>{
  it("certifies exact ordinary output, preserves ARC/text codec, and refuses lossy raw records only for the trial",()=>{
    const off=prepareOrdinaryMixedDxf("synthetic.dxf",dxf(),undefined);
    const on=prepareOrdinaryMixedDxf("synthetic.dxf",dxf(),"1");
    expect(off.receipt).toBeNull();
    expect(on.receipt).not.toBeNull();
    expect(on.scene).toEqual(off.scene);
    const {mixedSnapInventory,...ordinaryParsed}=on.parsed;
    expect(mixedSnapInventory).toEqual({LINE:512,ARC:1,TEXT:1});
    expect(ordinaryParsed).toEqual(off.parsed);
    const saved=serializeTomo3DProjectStrict({name:"Synthetic ordinary mixed flow",savedAt:new Date(0).toISOString(),
      curves:on.scene.curves,annotations:on.scene.annotations});
    const reopen=deserializeTomo3DProject(saved);
    expect(reopen.ok).toBe(true);
    if(!reopen.ok)throw Error("ordinary codec did not reopen");
    expect(reopen.project.curves).toHaveLength(513);
    expect(last(reopen.project.curves)).toMatchObject({kind:"Arc",points:last(on.scene.curves)?.points});
    expect(reopen.project.annotations?.[0]).toMatchObject({kind:"text",value:payloadLabel,insertion:{x:1,y:1,z:2},height:.24});
    const records=[
      dxf([0,"XLINE",8,"A",10,0,20,0,11,1,21,1]),
      dxf([0,"ATTDEF",8,"NOTES",10,0,20,0,40,1,1,"not text"]),
      dxf([0,"INSERT",8,"L",2,"UNRESOLVED",10,0,20,0]),
      dxf([],arc,[...text,67,1]),
      dxf([],arc,text,0),
      dxf([],arc.map((v,i)=>i===arc.length-1?0:v)),
      dxf([],arc.map((v,i)=>i===arc.length-1?359.99997:v)),
      dxf().replace("0\nEOF\n",""),
      dxf()+"10\n123\n",
    ];
    for(const raw of records){
      const ordinary=prepareOrdinaryMixedDxf("bad.dxf",raw,undefined),selected=prepareOrdinaryMixedDxf("bad.dxf",raw,"1");
      expect(selected.receipt).toBeNull();
      expect(selected.scene).toEqual(ordinary.scene);
    }
    expect(prepareOrdinaryMixedDxf("synthetic.dxf",dxf(),"1",{includeLayers:["L","A"]}).receipt).toBeNull();
    expect(prepareOrdinaryMixedDxf("synthetic.dxf",dxf(),"1",{unitScaleOverride:1}).receipt).toBeNull();
  });
  it("allocates one real packet only when eligible and uses an ARC sample Mid, not the chord or text",async()=>{
    const x=setup();
    for(const [flag,view] of [[undefined,scope],["true",scope],["1",{...scope,gridSnap:true}],
      ["1",{...scope,filterKinds:["Near"]}],["1",{...scope,filterKinds:["End","Int"]}],
      ["1",{...scope,rhino:false}],["1",{...scope,knownUnclipped:false}]] as const){
      expect(x.host.prepare(flag,view,x.receipt)).toBe(false);
      expect(x.host.route(flag,view).route).toBe("legacy");
    }
    expect(x.host.prepare("1",scope,{...x.receipt})).toBe(false); // no source authority
    expect(x.spy).not.toHaveBeenCalled();
    expect(x.host.prepare("1",scope,x.receipt)).toBe(true);
    expect(x.host.route("1",scope).route).toBe("waiting");
    x.legacy(true);expect(x.host.route("1",scope).route).toBe("matching-legacy");
    x.legacy(false);
    for(let i=0;i<50;i++){x.host.prepare("1",scope,x.receipt);x.host.step();}
    expect(x.deferred).toHaveLength(1);
    expect(x.spy).toHaveBeenCalledOnce();
    x.output();
    await Promise.resolve();
    expect(x.host.route("1",scope).route).toBe("waiting");
    x.steps();
    const route=x.host.route("1",scope);
    expect(route.route).toBe("packed");
    if(route.route!=="packed")throw Error();
    const context=pointContext(),a=last(x.file.scene.curves).points[15],b=last(x.file.scene.curves).points[16];
    const expected=[(a.x+b.x)/2,(a.y+b.y)/2,2];
    const placed=route.receiver.query(x.live().lease,context,500+100*expected[0],500-100*expected[1],"top");
    expect(placed.state).toBe("ready");
    if(placed.state!=="ready")throw Error();
    expect(placed.evidence.raw).toMatchObject({kind:"Mid",point:expected});
    expect(route.receiver.authorize(placed.evidence,x.live().lease,context.session!)?.point).toEqual(expected);
    const chordOrText=route.receiver.query(x.live().lease,context,600,400,"top");
    expect(chordOrText).toMatchObject({state:"ready",evidence:{raw:null}});
  });
  it("drops late Worker publication on hidden changes, route change, same-number new session, or edited canonical curves",async()=>{
    const x=setup();
    expect(x.host.prepare("1",scope,x.receipt)).toBe(true);
    x.steps();expect(x.deferred).toHaveLength(1);
    x.hide(last(x.receipt.curves).id!);
    expect(x.host.prepare("1",scope,x.receipt)).toBe(true);
    expect(x.deferred[0].signal.aborted).toBe(true);
    x.steps();expect(x.deferred).toHaveLength(2);
    x.output(0);await Promise.resolve();
    expect(x.host.route("1",scope).route).toBe("waiting");
    x.output(1);await Promise.resolve();
    x.steps();
    const packed=x.host.route("1",scope);
    expect(packed.route).toBe("packed");
    if(packed.route!=="packed")throw Error();
    const picks=packed.receiver.query(x.live().lease,pointContext(),641,359,"top");
    expect(picks).toMatchObject({state:"ready",evidence:{raw:null}}); // ARC hidden
    const previous=x.live().lease;
    x.next();
    expect(x.host.route("1",scope).route).toBe("legacy");
    expect(packed.receiver.query(previous,pointContext(),641,359,"top").state).toBe("stale");
    expect(x.host.prepare("1",scope,x.receipt)).toBe(true);
    x.steps();expect(x.deferred).toHaveLength(3);
    x.edit();
    expect(x.host.prepare("1",scope,x.receipt)).toBe(false);
    x.output(2);await Promise.resolve();
    x.steps();
    expect(x.host.route("1",scope).route).toBe("legacy");
    expect(x.host.route("1",{...scope,preset:"perspective"}).route).toBe("legacy");
  });
});

it("uses the same ordinary background reader and decoded text with evidence only for its audited request",async()=>{
  type Result=import("../cad/dxfReader.worker").DxfReaderResponse;
  type Request=import("../cad/dxfReader.worker").DxfReaderRequest;
  const replies:Result[]=[];
  const thread:{onmessage:((event:MessageEvent<Request>)=>void)|null;postMessage:(reply:Result)=>void}={
    onmessage:null,postMessage:reply=>replies.push(reply),
  };
  vi.stubGlobal("self",thread);
  try{
    await import("../cad/dxfReader.worker");
    const encoded=new TextEncoder().encode(dxf());
    const buffer=encoded.buffer as ArrayBuffer;
    thread.onmessage!({data:buffer} as MessageEvent<Request>);
    thread.onmessage!({data:{buffer,auditMixed:true}} as MessageEvent<Request>);
    expect(replies).toHaveLength(2);
    const [normal,audited]=replies;
    expect(normal.ok&&audited.ok).toBe(true);
    if(!normal.ok||!audited.ok)throw Error();
    const {mixedSnapInventory,...parsed}=audited.doc;
    expect(mixedSnapInventory).toEqual({LINE:512,ARC:1,TEXT:1});
    expect(normal.doc.mixedSnapInventory).toBeUndefined();
    expect(parsed).toEqual(normal.doc);
  }finally{vi.unstubAllGlobals();}
});

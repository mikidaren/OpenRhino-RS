import * as THREE from "three";
import {expect,it,vi} from "vitest";
import {dispatchCommandLine,type CommandLinePorts} from "./commands/useCommandDispatch";
import {createExactAuthoringV2} from "./exactAuthoringV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {orderedWorkbenchV2} from "./orderedWorkbenchV2";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";
import {pickKernelAt} from "../viewport/viewportPickController";
import type {InteractiveSessionState} from "../types/blueprint";
import type {M2Ghost} from "./m2ToolPortsV2";

type Pt=[number,number,number];
const xyz=([x,y,z]:Pt)=>({x,y,z});
const frame={origin:{x:13,y:-4,z:7},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:.6,z:.8},normal:{x:0,y:-.8,z:.6}};
const world=(u:number,v:number):Pt=>[13+u,-4+.6*v,7+.8*v];
const start=world(0,0),station=world(30/17,36/17),middle=world(66/19,60/19),endCut=world(774/173,468/173);
const bad:Pt=[middle[0],middle[1],middle[2]+0.01];
const inputWorld=(p:Pt)=>"w"+p.map(x=>1000*x).join(",");
type Split={type:"replace_exact";edit:{operation:"split_batch";targets:string[];cutters:string[];points:{x:number;y:number;z:number}[];chart:typeof frame;output_prefix:string}};
type Wire={op:string;documentId:string;expectedRevision?:number;previewLease?:unknown;command?:
  Split|{type:"preview";owner:string;edit:Split}|{type:"nurbs_curve"|"point"|"cancel_preview"}};
type Exchange=(raw:string)=>string;
const pointRow={entityId:"station",display:{kind:"point",status:"ready",point:xyz(station)}};
const curveRow=(entityId:string,positions:Pt[])=>({entityId,display:{kind:"curve",status:"ready",representation:"nurbs_polyline",
  placement:{origin:frame.origin,x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions}});

// Default tests exercise the real TS driver/controller over fixture wire
// receipts. The opt-in test sends the identical gestures to compiled Rust.
function fixtureWire():Exchange{
  let revision=0,generation=0,created=false,pointAdded=false,outputs:ReturnType<typeof curveRow>[]=[];
  let preview:ReturnType<typeof curveRow>[]|undefined;
  const resident=curveRow("rail",[[0,0,0],[2,3,0],[4,3,0],[6,0,0]]);
  return raw=>{
    const q=JSON.parse(raw) as Wire;
    const reply=(result:unknown)=>JSON.stringify({protocolVersion:2,documentId:q.documentId,revision,ok:true,result});
    if(q.op==="open")return reply({op:"open"});
    if(q.op==="read"){
      const views=q.previewLease?preview:[...(outputs.length?outputs:created?[resident]:[]),...(pointAdded?[pointRow]:[])];
      return reply({op:"read",undoDepth:revision,redoDepth:0,views});
    }
    const command=q.command,base_revision=revision;
    if(!command||q.expectedRevision!==revision)throw Error(raw);
    if(command.type==="point"||command.type==="nurbs_curve"){
      if(command.type==="point")pointAdded=true;else created=true;
      revision++;
      return reply({op:"execute",reply:{revision,base_revision,output:{kind:"edited",change:{upserted:[pointAdded?"station":"rail"],removed:[]}}}});
    }
    if(command.type==="cancel_preview"){
      preview=undefined;
      return reply({op:"execute",reply:{revision,base_revision,output:{kind:"preview_cancelled"}}});
    }
    if(command.type!=="preview"&&command.type!=="replace_exact")throw Error(raw);
    const e=command.type==="preview"?command.edit.edit:command.edit;
    if(e.points.some(p=>p.z>middle[2]+0.005))return JSON.stringify({protocolVersion:2,documentId:q.documentId,revision,ok:false,error:{code:"geometryRejected"}});
    const parts=Array.from({length:1+e.points.length+e.cutters.length},(_,i)=>curveRow("pieces:0:"+i,[[0,0,0],[i+1,1,0]]));
    const change={upserted:parts.map(p=>p.entityId),removed:["rail"]};
    if(command.type==="preview"){
      preview=parts;
      return reply({op:"execute",reply:{revision,base_revision,output:{kind:"preview",change,lease:{session:q.documentId,owner:command.owner,base_revision,generation:++generation}}}});
    }
    outputs=parts;revision++;
    return reply({op:"execute",reply:{revision,base_revision,output:{kind:"edited",change}}});
  };
}

async function splitDriver(exchange:Exchange,documentId:string){
  let current:KernelReadProjectionV2|undefined,mode:InteractiveSessionState|null=null;
  const calls:Wire[]=[];
  const controller=createExactAuthoringV2({documentId,chordTolerance:.001,project:projectKernelReadReplyV2,
    publish(v){current=v;return true;},client:{async send(raw){calls.push(JSON.parse(raw));return {kind:"reply",output:exchange(raw)};}}});
  await controller.open();
  const controls=([[0,0,1],[2,4,.5],[4,4,2],[6,0,1]] as const).map(([x,y,w])=>[...world(x,y),w]);
  expect(await controller.execute(current!,{type:"nurbs_curve",id:"rail",degree:3,knots:[0,0,0,0,1,1,1,1],controls,closed:false})).toMatchObject({kind:"published"});
  expect(await controller.execute(current!,{type:"point",id:"station",point:xyz(station)})).toMatchObject({kind:"published"});
  const view=current!,owns=()=>current,b=bindKernelViewportV2(view,owns),display=new KernelReadDisplay();
  display.sync(undefined,view);
  const report=vi.fn(),paint=vi.fn<(ghost:M2Ghost|undefined)=>void>(),execute=vi.fn(controller.execute);
  const tool=orderedWorkbenchV2({selection:()=>({}),published:()=>current,current:owns,binding:()=>b,blocked:()=>false,
    mint:()=>"pieces",clear:()=>{},execute,session:()=>mode,setSession:s=>{mode=s;},paint:()=>{},peek:async()=>undefined,report,
    splitPreview:{paint,async peek(lease,command,kinds){
      const r=await controller.peekM2(lease,command,kinds);
      if(r.kind==="projection")return {lease,bodies:r.projection.caches,curves:r.projection.curveCaches??[],points:r.projection.pointCaches??[]};
    }}});
  const canvas=new EventTarget();
  const binding={...b,picked:()=>{},curve:{readLease:owns,picked:tool.pickCurve}};
  const click=(p:Pt)=>{
    const camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,100);
    camera.position.set(p[0],p[1],p[2]+10);camera.lookAt(...p);camera.updateMatrixWorld(true);
    const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(),camera);
    return pickKernelAt({exact:binding,pane:{camera,target:new THREE.Vector3(...p)},display,canvas,
      interactive:mode,wholeSelection:tool.marquee,subDPostSelect:null,hasPreview:false,lockedCurves:[],lockedBodies:[],
      modelRayAt:()=>ray,ordinary:()=>[],paneHeight:()=>100,paneAtClient:()=>"top",pickCameraKey:()=>"key",allows:()=>true},
      {target:canvas,clientX:50,clientY:50,altKey:false,ctrlKey:false,metaKey:false,shiftKey:false},
      {pane:"top",interactionProfile:"rhino",sessionAtDown:mode,ctrlKey:false,shiftKey:false,exactViewAtDown:view,pickReuse:{cameraKey:"key"}},"body");
  };
  const issue=vi.fn(async(raw:string)=>{expect(raw).toBe("Split");expect(tool.start(raw,"","mm",frame)).toBe(true);});
  const consolePorts={consumeToolText:tool.text,finishEmpty:async()=>tool.finish(),
    issue,settings:()=>({aliases:{},zh:false,contourActive:false}),resetLine:()=>{},resetPrimitive:()=>{},
    log:report,refuseSave:()=>false,beginLine:()=>undefined,cancelPreviewTools:()=>{}} as unknown as CommandLinePorts;
  const send=(text:string)=>dispatchCommandLine(consolePorts,text,true);
  try{
    await send("Split");
    expect(click(start)).toBe(true);
    await send("");
    expect(click(station)).toBe(true);
    await vi.waitFor(()=>expect(paint,JSON.stringify(calls)).toHaveBeenLastCalledWith(expect.objectContaining({curves:[
      expect.objectContaining({entityId:"pieces:0:0"}),expect.objectContaining({entityId:"pieces:0:1"})]})));
    await send("Point");
    await send((66000/19)+","+(60000/19)+",0"); // bare CPlane coordinates in mm
    await tool.settled();
    await send(inputWorld(bad));
    await tool.settled();
    await send(""); // native rejection must leave the exact document and valid draft inputs intact
    expect(tool.active()).toBe(true);
    expect(current).toBe(view);
    expect(execute).toHaveBeenCalledTimes(1);
    expect(report.mock.lastCall?.[1]).toContain("Type U");
    await send("U");
    await vi.waitFor(()=>expect(paint).toHaveBeenLastCalledWith(expect.objectContaining({curves:expect.arrayContaining([expect.objectContaining({entityId:"pieces:0:2"})])})));
    await send(inputWorld(endCut)); // w coordinates bypass the tilted CPlane
    await vi.waitFor(()=>expect(paint).toHaveBeenLastCalledWith(expect.objectContaining({curves:expect.arrayContaining([expect.objectContaining({entityId:"pieces:0:3"})])})));
    const goodPreview=calls.filter(q=>q.command?.type==="preview").pop()?.command;
    if(goodPreview?.type!=="preview")throw Error("missing staged split command");
    const edit=goodPreview.edit.edit;
    expect(edit).toMatchObject({targets:["rail"],cutters:["station"],chart:frame});
    expect(edit.points).toHaveLength(2);
    edit.points.forEach((p,i)=>{
      const [x,y,z]=[middle,endCut][i];
      expect(Math.hypot(p.x-x,p.y-y,p.z-z)).toBeLessThan(1e-12);
    });
    await send("");
    expect(execute).toHaveBeenLastCalledWith(expect.objectContaining({documentId,revision:2}),goodPreview.edit);
    expect(execute).toHaveBeenCalledTimes(2);
    expect(tool.active()).toBe(false);
    expect(current?.revision).toBe(3);
    expect(current?.curveCaches?.map(c=>c.entityId).sort()).toEqual(["pieces:0:0","pieces:0:1","pieces:0:2","pieces:0:3"]);
    expect(current?.pointCaches?.map(c=>c.entityId)).toEqual(["station"]);
    expect(issue).toHaveBeenCalledOnce();
  }finally{display.dispose();}
}

const env=(globalThis as {process?:{env:Record<string,string|undefined>}}).process?.env;
it("routes a physical Point resident and exact typed points through preview, Undo and commit",()=>splitDriver(fixtureWire(),"split-point-desktop"));
it.skipIf(!env?.TOMO_SPLIT_POINT_WASM||!env?.TOMO_SPLIT_POINT_GLUE)("runs the complete driver on generated Rust WASM",async()=>{
  const fsName:string="node:fs";
  const {readFileSync}=await import(/* @vite-ignore */fsName) as {
    readFileSync(path:string):Uint8Array;readFileSync(path:string,encoding:"base64"):string;
  };
  const moduleName="data:text/javascript;base64,"+readFileSync(env!.TOMO_SPLIT_POINT_GLUE!,"base64");
  const kernel=await import(/* @vite-ignore */moduleName) as {
    initSync(input:{module:Uint8Array}):void;session_command_v2(raw:string):string;
  };
  kernel.initSync({module:readFileSync(env!.TOMO_SPLIT_POINT_WASM!)});
  await splitDriver(kernel.session_command_v2,"split-point-desktop-wasm");
});

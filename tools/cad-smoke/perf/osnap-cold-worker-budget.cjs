#!/usr/bin/env node
// Exact #573 cold S6 serialization budget using worker_threads and synthetic editable LINEs.
// Probe-only in-memory index reader/adopter; never a production Worker or CAD publication.
"use strict";
const assert=require("node:assert/strict"),{execFileSync}=require("node:child_process");
const {Worker}=require("node:worker_threads"),path=require("node:path"),fs=require("node:fs");
const root=path.resolve(process.argv[2]??"."),app=path.join(root,"apps/desktop");
const base="349af3efac31e4e4fff2c7d5fee2ad22c307a070";
const git=(...args)=>execFileSync("git",["-C",root,...args],{encoding:"utf8"}).trim();
assert.equal(git("rev-parse","HEAD:apps/desktop/src"),git("rev-parse",base+":apps/desktop/src"));
git("diff","--quiet","HEAD","--","apps/desktop/src");
const esbuild=require(path.join(app,"node_modules/esbuild"));
const report=(s)=>console.log(JSON.stringify(s));
const round=n=>Math.round(n*100)/100;
const inject={
  name:"probe-only S6 serialization boundary",
  setup(b){
    b.onLoad({filter:/\/snapPointIndex\.ts$/},args=>{
      const src=fs.readFileSync(args.path,"utf8");
      assert(src.includes("const indexes = new WeakMap"));
      return {loader:"ts",contents:src+`
export const coldProbeRead=(geometry:readonly SnapCandidate[])=>indexes.get(geometry);
export const coldProbeInstall=(geometry:readonly SnapCandidate[], index:PointIndex)=>indexes.set(geometry,index);
`};
    });
  },
};
function line(i){
  if(i<0)return [0,0,0,.8,0,0];
  const x=6+i%250*.2,y=7+Math.floor(i/250)*.2,z=i%23*.01;
  return [x,y,z,x+.004,y+.007,z+.003];
}
const sources=`
const kinds=["End","Point","Mid","Cen","Quad"];
function packIndex(index) {
  const objects=[index.root];
  for(let i=0;i<objects.length;i++){
    const n=objects[i];if(n.children)objects.push(n.children[0],n.children[1]);
  }
  const ids=new Map(objects.map((object,i)=>[object,i]));
  const bounds=new Float64Array(objects.length*6), links=new Uint32Array(objects.length*4);
  const NONE=0xffffffff;
  for(let i=0;i<objects.length;i++){
    const n=objects[i];bounds.set(n.min,i*6);bounds.set(n.max,i*6+3);
    links.set([n.from,n.to,n.children?ids.get(n.children[0]):NONE,n.children?ids.get(n.children[1]):NONE],i*4);
  }
  return {bounds,links,order:index.order};
}
function packPoints(input){
  const xyz=new Float64Array(input.length*3),tags=new Uint8Array(input.length);
  for(let i=0;i<input.length;i++){xyz.set(input[i].point,i*3);tags[i]=kinds.indexOf(input[i].kind);}
  return {xyz,tags};
}
function unpack(input){
  if (!(input instanceof Float64Array)||input.length%6!==0)throw Error("invalid line packet");
  const curves=[];
  for(let i=0;i<input.length;i+=6){
    const [ax,ay,az,bx,by,bz]=input.subarray(i,i+6);
    if(![ax,ay,az,bx,by,bz].every(Number.isFinite))throw Error("nonfinite synthetic LINE");
    curves.push({id:"",kind:"Line",closed:false,points:[{x:ax,y:ay,z:az},{x:bx,y:by,z:bz}]});
  }
  return curves;
}
function restore(p,max){
  if(!(p.xyz instanceof Float64Array)||!(p.tags instanceof Uint8Array)||!(p.bounds instanceof Float64Array)||
      !(p.links instanceof Uint32Array)||!(p.order instanceof Uint32Array)||
      p.tags.length>max||p.xyz.length!==p.tags.length*3||p.order.length!==p.tags.length||
      p.bounds.length%6||p.links.length*6!==p.bounds.length*4||!p.links.length)throw Error("invalid S6 packet");
  const before=performance.now();
  const candidates=Array.from(p.tags,(tag,i)=>{
    if(tag>=kinds.length||p.order[i]>=p.tags.length)throw Error("invalid S6 candidate");
    return {point:[p.xyz[i*3],p.xyz[i*3+1],p.xyz[i*3+2]],kind:kinds[tag]};
  });
  const nodes=Array.from({length:p.links.length/4},(_,i)=>{
    const pos=i*6;
    return {min:[p.bounds[pos],p.bounds[pos+1],p.bounds[pos+2]],max:[p.bounds[pos+3],p.bounds[pos+4],p.bounds[pos+5]],
      from:p.links[i*4],to:p.links[i*4+1]};
  });
  for(let i=0;i<nodes.length;i++){
    const l=p.links[i*4+2],r=p.links[i*4+3];
    if(nodes[i].from>nodes[i].to||nodes[i].to>p.order.length)throw Error("invalid S6 range");
    if(l!==0xffffffff&&(l<=i||r<=i||r>=nodes.length||l>=nodes.length))throw Error("invalid S6 child");
    if(l!==0xffffffff)nodes[i].children=[nodes[l],nodes[r]];
    else if(r!==0xffffffff)throw Error("mismatched S6 child");
  }
  coldProbeInstall(candidates,{order:p.order,root:nodes[0]});
  return {candidates,nodes:nodes.length,mainRestoreMs:performance.now()-before};
}
export {restore};
`;
function compile(worker){
  const imports=`import {buildSnapCandidates,findOsnapHit,computeInteractivePoint} from "./src/viewport/osnap";
    import {coldProbeRead,coldProbeInstall} from "./src/viewport/snapPointIndex";
    export {findOsnapHit,buildSnapCandidates,computeInteractivePoint}; export * as THREE from "three";`;
  const main=worker?`
    import {parentPort} from "node:worker_threads";
    parentPort.on("message",({stamp,input})=>{
      const t0=performance.now(),curves=unpack(input),t1=performance.now();
      // Invokes real candidate derivation AND the #573 WeakMap S6 index builder.
      const built=buildSnapCandidates([],curves,new Set()), t2=performance.now();
      const packet={...packIndex(coldProbeRead(built)),...packPoints(built)}, t3=performance.now();
      const buffers=[packet.xyz.buffer,packet.tags.buffer,packet.order.buffer,packet.bounds.buffer,packet.links.buffer];
      parentPort.postMessage({stamp,packet,workerUnpackMs:t1-t0,workerDeriveAndIndexMs:t2-t1,workerPackMs:t3-t2,
        returnedBytes:buffers.reduce((sum,buffer)=>sum+buffer.byteLength,0)},buffers);
    });
    parentPort.postMessage({ready:true});
  `:"";
  return esbuild.build({stdin:{contents:imports+sources+main,resolveDir:app},bundle:true,platform:"node",format:"cjs",
    write:false,plugins:[inject]}).then(r=>r.outputFiles[0].text);
}
if(require.main!==module)module.exports={coldProbeCompile:compile};
else (async()=>{
  const [workerCode,mainCode]=await Promise.all([compile(true),compile(false)]);
  const module={exports:{}};
  new Function("require","module","exports",mainCode)(require,module,module.exports);
  const api=module.exports,started=performance.now(),worker=new Worker(workerCode,{eval:true});
  let serial=0,current,active=null;
  let readyResolve;
  const ready=new Promise(resolve=>{readyResolve=resolve;});
  const pending=new Map();
  const same=(a,b)=>a.document===b.document&&a.geometryRevision===b.geometryRevision&&a.visibility===b.visibility&&a.visibilityRevision===b.visibilityRevision;
  worker.on("error",error=>{for(const request of pending.values())request.reject(error);process.exitCode=1;console.error(error);});
  worker.on("message",result=>{
    if(result.ready){readyResolve();return;}
    const request=pending.get(result.stamp.id);
    if(!request)return;
    pending.delete(result.stamp.id);
    if(!same(request.lease,current)||request.stamp.geometry!==result.stamp.geometry||
        request.stamp.visibility!==result.stamp.visibility){
      request.resolve({accepted:false,restored:false,reason:"stale-geometry/document/visibility"});return;
    }
    const built=api.restore(result.packet,request.lines*5);
    active={...built,lease:request.lease};
    request.resolve({accepted:true,lines:request.lines,points:built.candidates.length,nodes:built.nodes,
      bytesOut:result.returnedBytes,mainPackMs:round(request.packMs),postCallMs:round(request.postMs),
      workerUnpackMs:round(result.workerUnpackMs),workerDeriveAndIndexMs:round(result.workerDeriveAndIndexMs),
      workerPackMs:round(result.workerPackMs),mainRestoreMs:round(built.mainRestoreMs),
      readinessWallMs:round(performance.now()-request.started)});
  });
  try{
    await ready;
    report({workerStartupMs:round(performance.now()-started),engine:process.version});
    const clock=()=>performance.now();
    const ask=(lines,lease)=>{
      const started=clock(),input=new Float64Array(lines*6);
      for(let i=0;i<lines-1;i++)input.set(line(i),i*6);
      input.set(line(-1),(lines-1)*6);
      const packMs=clock()-started, bytesIn=input.byteLength;
      const stamp={id:++serial,geometry:lease.geometryRevision,visibility:lease.visibilityRevision};
      const answer=new Promise((resolve,reject)=>pending.set(stamp.id,
        {resolve,reject,lease,stamp,lines,started,packMs,postMs:0}));
      const posted=clock();worker.postMessage({stamp,input},[input.buffer]);
      pending.get(stamp.id).postMs=clock()-posted;
      assert.equal(input.byteLength,0,"the parent no longer owns the transferred line buffer");
      return answer.then(answer=>({...answer,bytesIn}));
    };
    const startLease=()=>({document:{},geometryRevision:1,visibility:{},visibilityRevision:1});
    const readable=()=>active&&same(active.lease,current)?active:null;
    for(const lines of [8_006,50_006]){
      current=startLease();assert.equal(readable(),null,"readiness is pending; no old snap path may publish a point");
      const ready=await ask(lines,current);assert(ready.accepted);assert(readable());
      const {THREE}=api,cam=new THREE.OrthographicCamera(-5,5,5,-5,.1,1000);
      cam.position.z=10;cam.lookAt(0,0,0);
      const picks=Array.from({length:12},(_,i)=>api.findOsnapHit(500+i%5-2,500,"top",{
        aids:{osnap:true,osnapFilters:{end:true,point:false,mid:false,near:false,cen:false}},
        panes:new Map([["top",{camera:cam,target:new THREE.Vector3()}]]),
        canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})},layout:"single",
        options:{modelingAids:{osnapRadiusPx:14}},snapCandidates:readable().candidates,
      }));
      assert(picks.every(hit=>hit?.kind==="End"&&hit.point.every(n=>n===0)));
      report({...ready,verifiedLateEndpoint:12,cloudNodeWorker:true});
    }
    for(const revoked of ["document","visibility","geometryRevision"]){
      current=startLease();const stale=ask(900,current);
      current={...current,[revoked]:revoked==="geometryRevision"?2:{}};
      assert.equal(readable(),null);
      const reply=await stale;assert.equal(reply.accepted,false);assert.equal(reply.restored,false);
      report({staleRun:revoked,rejectedBeforeMainRestore:true});
    }
  }finally{await worker.terminate();}
})().catch(error=>{console.error(error);process.exitCode=1;});

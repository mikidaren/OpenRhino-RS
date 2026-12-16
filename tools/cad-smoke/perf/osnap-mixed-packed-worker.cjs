// Isolated CPU probe; never enables the App/Viewport pilot or opens a client file.
// node tools/cad-smoke/perf/osnap-mixed-packed-worker.cjs EXACT_PUBLIC_573 [8k_or_50k]
"use strict";
const {strict:assert}=require("node:assert"), path=require("node:path");
const {Worker}=require("node:worker_threads"),{execFileSync}=require("node:child_process");
const root=path.resolve(__dirname,"../../.."), app=path.join(root,"apps/desktop"),
  base=path.resolve(process.argv[2]??""), baseApp=path.join(base,"apps/desktop");
const sha=execFileSync("git",["-C",base,"rev-parse","HEAD"],{encoding:"utf8"}).trim();
assert.equal(sha,"349af3efac31e4e4fff2c7d5fee2ad22c307a070","baseline must be exact #573");
const deps=path.join(app,"node_modules"),esbuild=require(path.join(deps,"esbuild"));
const baseExports=`export * as THREE from "three";
  export {buildSnapCandidates,computeInteractivePoint,findOsnapHit} from "./src/viewport/osnap";`;
const compile=(code,dir)=>esbuild.buildSync({stdin:{contents:code,resolveDir:dir},
  nodePaths:[deps],bundle:true,platform:"node",format:"cjs",write:false,logLevel:"silent"}).outputFiles[0].text;
const load=(code,dir)=>{const m={exports:{}};new Function("require","module","exports",compile(code,dir))(require,m,m.exports);return m.exports;};
const legacy=load(baseExports,baseApp);
const mixed=load(baseExports+`
  export {PackedEndMidSnap} from "./src/viewport/packedEndMidSnap";
  export {issueMixedCadJob,mixedCadJobBuffers,MixedCadPackQueue} from "./src/viewport/packedCadMixedTransfer";`,app);
const script=compile(`
  import {parentPort} from "node:worker_threads";
  import {buildMixedCadIndex,mixedCadReplyBuffers} from "./src/viewport/packedCadMixedTransfer";
  parentPort.postMessage("ready");
  parentPort.on("message",job=>{
    const at=performance.now(),reply=buildMixedCadIndex(job);
    parentPort.postMessage({reply,workerMs:performance.now()-at},mixedCadReplyBuffers(reply));
  });`,app);

const asView=(api,x=0,y=0,z=0)=>{
  const camera=new api.THREE.OrthographicCamera(-5,5,5,-5,.1,1000);
  camera.position.set(x,y,z+30);camera.lookAt(x,y,z);
  camera.updateMatrixWorld();camera.updateProjectionMatrix();
  return {panes:new Map([["top",{camera,target:new api.THREE.Vector3(x,y,z)}]]),
    layout:"single",canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})},
    options:{modelingAids:{osnapRadiusPx:9}},
    ndcForClient:(px,py)=>new api.THREE.Vector2(px/500-1,1-py/500)};
};
const filters=(types,planar)=>({osnap:true,ortho:false,gridSnap:false,planar,
  osnapFilters:Object.fromEntries(["end","point","mid","cen","near","int","perp","tan","quad","grid"].map(k=>[k,types.includes(k)]))});
const arc=(id,x,y,z,r=2)=>({id,kind:"Arc",closed:false,points:Array.from({length:33},(_,i)=>{
  const a=i*Math.PI/64;return {x:x+r*Math.cos(a),y:y+r*Math.sin(a),z};})});
const line=(id,x,y,z,dx=.04,dy=.025)=>({id,kind:"Line",closed:false,points:[{x,y,z},{x:x+dx,y:y+dy,z}]});
function make(n){
  const curves=[arc("floor arc",0,0,0),arc("roof arc",0,0,4),line("line witness",-2,-2,1,1.1,.1)];
  for(let i=curves.length;i<n;i++){
    const x=20+i%200*.45,y=20+Math.floor(i/200)*.45,z=i%7*.1;
    curves.push(i%64===0 ? arc("arc "+i,x,y,z,.14) : line("line "+i,x,y,z));
  }
  return curves;
}
const f=x=>+x.toFixed(2);
const P=(sorted,fraction)=>f(sorted[Math.floor((sorted.length-1)*fraction)]);
(async()=>{
  const worker=new Worker(script,{eval:true});
  const next=(job)=>{
    const timer=setTimeout(()=>worker.terminate(),90000);
    return new Promise((resolve,reject)=>{
      const cleanup=()=>{worker.off("message",msg);worker.off("error",err);worker.off("exit",exit);clearTimeout(timer);};
      const msg=r=>{cleanup();resolve(r);};
      const err=e=>{cleanup();reject(e);};
      const exit=code=>err(Error("Worker exit "+code));
      worker.once("message",msg);worker.once("error",err);worker.once("exit",exit);
      if(job)worker.postMessage(job,mixed.mixedCadJobBuffers(job));
    });
  };
  try{
    await next();
    let sequence=0;
    const queued=process.env.TOMO_PACKED_MIXED_QUEUE==="1";
    const only=Number(process.argv[3]);
    const sizes=only?[only]:[8000,50000];
    assert(sizes.every(n=>n===8000||n===50000),"use 8000 or 50000");
    for(const n of sizes){
      const curves=make(n),nArc=curves.filter(c=>c.kind==="Arc").length;
      const episode={
        curves,source:{format:"editable-dxf",counts:{LINE:n-nArc,ARC:nArc,TEXT:2808},
          meshCount:0,lockedCount:0,retainedCount:0,annotationKinds:Array(2808).fill("text")},
      };
      const session={commandName:"Line",pickConstraint:{kind:"cplane"},pickedPoints:[[0,-2,0]],stepIndex:1};
      const document={};
      let current;
      let prior;
      const queue=new mixed.MixedCadPackQueue(()=>current);
      for(const names of [[],["roof arc","line witness"]]){
        const hiddenIds=new Set(names),input={...episode,hiddenIds};
        current={session:document,geometryRevision:1,visibility:hiddenIds,visibilityRevision:names.length};
        const start=performance.now();
        let issue,slices=[],uiChecks=0;
        if(queued){
          const task=queue.schedule(++sequence,current,input);
          assert(task);
          let status;
          do{
            if(uiChecks<32&&slices.length%3===0){
              // A camera/selection state update provides the same source stamps.
              assert.equal(queue.schedule(sequence,current,{...input}),task);
              uiChecks++;
            }
            const at=performance.now();
            status=task.step(512,2);
            slices.push(performance.now()-at);
            assert(status.operations<=512);
            assert(!["cancelled","unsupported","stale"].includes(status.phase));
            if(status.phase!=="awaiting-transfer")await new Promise(resolve=>setImmediate(resolve));
          }while(status.phase!=="awaiting-transfer");
          assert.equal(task.pickWhilePending(()=>false),"waiting");
          issue=task.take();
          assert.equal(queue.schedule(sequence,current,input),task);
          assert.equal(task.take(),null);
        }else issue=mixed.issueMixedCadJob(++sequence,current,input,()=>current);
        const packedAt=performance.now();
        assert(issue);
        if(prior)assert.equal(prior.issue.adoption(prior.reply,()=>true),"stale");
        const inputBytes=mixed.mixedCadJobBuffers(issue.job).reduce((sum,buf)=>sum+buf.byteLength,0);
        const {reply,workerMs}=await next(issue.job);
        const replyAt=performance.now();
        assert.equal(issue.job.xyz.byteLength,0);
        assert.equal(reply.status,"ready");
        assert.equal(issue.adoption(reply,()=>false),"validate-packed");
        const oldBuild=performance.now();
        const canonical=legacy.buildSnapCandidates([],curves,new Set(),hiddenIds);
        const oldBuildMs=performance.now()-oldBuild;
        assert.equal(reply.packet.tags.length,canonical.length);
        const namesOf=["End","Point","Mid","Cen","Quad"];
        let sourceReceipts=0,maxVisited=0;
        const arcSegments=new Map();
        for(let i=0;i<canonical.length;i++){
          const {kind,point}=canonical[i];
          assert.equal(namesOf[reply.packet.tags[i]],kind);
          for(let k=0;k<3;k++)assert(Object.is(reply.packet.xyz[3*i+k],point[k]));
          if(kind!=="End"&&kind!=="Mid")continue;
          const witness=issue.readSource(i,reply);
          assert(witness&&witness.kind===kind&&!hiddenIds.has(witness.sourceId));
          assert.equal(witness.sourceId,curves[witness.sourceOrdinal].id);
          assert.equal(witness.curveKind,curves[witness.sourceOrdinal].kind);
          if(witness.kind==="Mid"&&witness.curveKind==="Arc"){
            arcSegments.set(witness.sourceId,(arcSegments.get(witness.sourceId)??0)+1);
          }
          sourceReceipts++;
        }
        assert.equal(arcSegments.get("floor arc"),32);
        assert.equal(arcSegments.get("roof arc")??0,hiddenIds.has("roof arc")?0:32);
        const proof=new mixed.PackedEndMidSnap(()=>current);
        const token=proof.begin(current),adoptAt=performance.now();
        const wire=reply.packet;
        assert.equal(proof.receive(token,current,wire),"pending");
        assert.equal(wire.xyz.byteLength,0);
        let received,verifiedSlots=0,turns=0;
        do{
          received=proof.validate(current,4096,2);verifiedSlots+=received.examined;turns++;
          if(received.state==="pending")await new Promise(resolve=>setImmediate(resolve));
        }while(received.state==="pending");
        const validateMs=performance.now()-adoptAt;
        assert.equal(received.state,"ready");
        const near=[[2,0],[0,2],[Math.SQRT2,Math.SQRT2],[1,1],[-2,-2],[-1.45,-1.95],[0,0],
          [4,-4],[20.55,20.1],[23.1,22.8]];
        let count=0,snapped=0;
        for(const [x,y] of near)for(const types of [["end"],["mid"],["end","mid"]])for(const planar of [false,true]){
          const before={...asView(legacy,x,y),session,aids:filters(types,planar)};
          const after={...asView(mixed,x,y),session,aids:filters(types,planar)};
          for(const [px,py] of [[500,500],[503,499],[498,502],[514,515]]){
            const raw=legacy.findOsnapHit(px,py,"top",{...before,snapCandidates:canonical});
            const landed=legacy.computeInteractivePoint(px,py,"top",false,{...before,findOsnapHit:()=>raw});
            const evidence=proof.query(current,after,px,py,"top");
            assert.equal(evidence.state,"ready");
            assert.deepEqual(evidence.evidence.raw,raw);
            assert.deepEqual(evidence.evidence.landed,landed);
            maxVisited=Math.max(maxVisited,evidence.evidence.candidatesVisited);
            count++;
            if(raw){
              assert.deepEqual(proof.authorize(evidence.evidence,current,session),landed);
              snapped++;
            }
          }
        }
        console.log(JSON.stringify({
          n,nArc,labelsExcluded:2808,hidden:[...hiddenIds],canonicalCandidates:canonical.length,sourceReceipts,
          ...(queued ? {sameLeaseUiUpdates:uiChecks,sliceActiveMs:{
            count:slices.length,over16_7:slices.filter(x=>x>16.7).length,max:f(Math.max(...slices)),
            p95:P(slices.sort((a,b)=>a-b),.95),p99:P(slices,.99),
          }} : {}),
          exactPointerPicks:count,exactAuthorized:snapped,maxVisited,inputBytes,verifiedSlots,turns,
          timingsNodeMs:{[queued?"packRafIndependentWall":"packStandalone"]:f(packedAt-start),workerBuild:f(workerMs),workerRoundTrip:f(replyAt-packedAt),
            legacyBuildCPU:f(oldBuildMs),cooperativeValidation:f(validateMs)},
        }));
        prior={issue,reply};
      }
    }
  }finally{await worker.terminate();}
})().catch(error=>{console.error(error);process.exitCode=1;});

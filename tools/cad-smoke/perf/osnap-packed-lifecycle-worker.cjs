// True private Worker module under Node worker_threads. App/Viewport are not loaded.
"use strict";
const assert=require("node:assert/strict"),path=require("node:path"),fs=require("node:fs");
const {Worker}=require("node:worker_threads"),{execFileSync}=require("node:child_process");
const [publicTree,privateTree]=process.argv.slice(2).map(p=>path.resolve(p));
assert(publicTree&&privateTree,"Pass exact #573 and the private lifecycle worktrees");
const base="349af3efac31e4e4fff2c7d5fee2ad22c307a070";
const git=(root,...args)=>execFileSync("git",["-C",root,...args],{encoding:"utf8"}).trim();
assert.equal(git(publicTree,"rev-parse","HEAD"),base);
git(privateTree,"merge-base","--is-ancestor",base,"HEAD");
for (const file of ["App.tsx","components/Viewport3D.tsx"]) {
  // Prototype modules and imports must not change the installed host path.
  assert.equal(fs.readFileSync(path.join(privateTree,"apps/desktop/src",file),"utf8"),
    fs.readFileSync(path.join(publicTree,"apps/desktop/src",file),"utf8"));
}
const app=path.join(privateTree,"apps/desktop"),esbuild=require(path.join(app,"node_modules/esbuild"));
const clock=()=>performance.now(),round=n=>Number(n.toFixed(3));
const exportsOf=code=>{const module={exports:{}};new Function("require","module","exports",code)(require,module,module.exports);return module.exports;};
const compile=(root,contents)=>esbuild.build({stdin:{contents,resolveDir:path.join(root,"apps/desktop")},
  platform:"node",format:"cjs",bundle:true,write:false}).then(r=>r.outputFiles[0].text);
const three='export * as THREE from "three";';
const core='export {buildSnapCandidates,findOsnapHit,computeInteractivePoint} from "./src/viewport/osnap";';
function nodeTransport(worker){
  return {
    request(input,signal){
      if(signal.aborted)return Promise.reject(new Error("aborted before transfer"));
      return new Promise((resolve,reject)=>{
        const cleanup=()=>{worker.off("message",message);worker.off("error",error);signal.removeEventListener("abort",abort);};
        const error=e=>{cleanup();reject(e);};
        const abort=()=>{cleanup();reject(new Error("request cancelled"));};
        const message=reply=>{if(reply.requestId!==input.requestId)return;cleanup();resolve(reply);};
        worker.on("message",message);worker.on("error",error);signal.addEventListener("abort",abort,{once:true});
        worker.postMessage(input,[input.coords.buffer]);
        assert.equal(input.coords.byteLength,0);
      });
    },
    dispose(){},
  };
}
function fixtures(n){
  const line=(id,a,b)=>({id,kind:"Line",closed:false,points:[a,b].map(([x,y,z])=>({x,y,z}))});
  const curves=Array.from({length:n},(_,i)=>{
    const x=6+i%250*.2,y=7+Math.floor(i/250)*.2,z=i%23*.01;
    return line("geometry-"+i,[x,y,z],[x+.004,y+.007,z+.003]);
  });
  curves.push(line("last",[0,0,0],[.8,0,0]),line("lower",[2,0,0],[2,1,0]),line("upper",[2,0,3],[2,-1,3]));
  return curves;
}
const q=(arr,f)=>round([...arr].sort((a,b)=>a-b)[Math.floor((arr.length-1)*f)]??0);
const scope={enabled:true,rhino:true,layout:"single",preset:"top",knownUnclipped:true,osnapEnabled:true,filterKinds:["End","Mid"]};
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
function context(api,aim,planar,preset="top"){
  const {THREE}=api,cam=new THREE.OrthographicCamera(-5,5,5,-5,.1,1000);
  cam.position.set(aim[0],aim[1],20);cam.lookAt(new THREE.Vector3(aim[0],aim[1],0));cam.updateMatrixWorld();
  return {
    aids:{osnap:true,planar,ortho:false,gridSnap:false,osnapFilters:{
      end:true,mid:true,near:false,grid:false,point:false,cen:false,perp:false,tan:false,quad:false,int:false,
    }},
    session:{commandName:"Line",pickConstraint:{kind:"cplane"},pickedPoints:[[1,1,0]],stepIndex:1},
    panes:new Map([[preset,{camera:cam,target:new THREE.Vector3(...aim)}]]),layout:"single",
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})},
    options:{modelingAids:{osnapRadiusPx:14}},ndcForClient:(x,y)=>new THREE.Vector2(x/500-1,1-y/500),
  };
}
(async()=>{
  const [before,after,workerCode]=await Promise.all([
    compile(publicTree,three+core),compile(privateTree,three+core+
      'export {PackedCadSnapLifecycle} from "./src/viewport/packedCadSnapLifecycle";'),
    compile(privateTree,'import "./src/viewport/packedCadIndex.worker";'),
  ]);
  const old=exportsOf(before),next=exportsOf(after);
  const worker=new Worker(`
    const {parentPort}=require("node:worker_threads");
    globalThis.postMessage=(value,transfer)=>parentPort.postMessage(value,transfer);
    ${workerCode}
    parentPort.on("message",data=>globalThis.onmessage({data}));
  `,{eval:true});
  try{
    for(const n of [8000,50000]){
      const curves=fixtures(n),hidden=new Set(["upper"]);
      const baseline=old.buildSnapCandidates([],curves,new Set(),hidden);
      let live={session:{},geometryRevision:2,visibility:{},visibilityRevision:3};
      const gate=new next.PackedCadSnapLifecycle(()=>live,()=>false,nodeTransport(worker),clock,60_000);
      let sent=0, packing=[],validation=[],waitingTurns=0, uiTicks=0, prev=clock(), gaps=[];
      const heartbeat=setInterval(()=>{const now=clock();gaps.push(now-prev);prev=now;uiTicks++;},5);
      const start=clock();
      try{
        assert.equal(gate.start(scope,{lease:live,curves,hiddenIds:hidden,editableLinesOnly:true}),"queued");
        assert.equal(gate.route(scope).route,"blocked");
        assert.deepEqual(gate.route({...scope,osnapEnabled:false}),{route:"legacy",reason:"object-snaps-off"});
        for(let i=0;i<25000&&gate.route(scope).route!=="packed";i++){
          const t=clock(),result=gate.step(512,2),ms=clock()-t;
          if(result.stage==="packing")packing.push(ms);
          if(result.stage==="validating")validation.push(ms);
          if(result.stage==="worker"){if(result.worked&&!sent)sent=clock();waitingTurns++;}
          if(result.stage==="legacy")throw Error("unexpected lifecycle fallback");
          // Approximate UI event service using Node task turns; not rendered UI, not a browser frame.
          assert.equal(gate.route({...scope,enabled:false}).route,"legacy");
          await wait(1);
        }
        const duration=clock()-start,ready=gate.route(scope);
        assert.equal(ready.route,"packed");
        let exact=0,positive=0,local=0;
        for(const [focus,planar] of [[[0,0,0],false],[[.4,0,0],false],[[2,0,0],false],[[2,0,0],true],[[20,-20,0],false]]) {
          const a=context(old,focus,planar),b=context(next,focus,planar);
          for(const dx of [-4,-2,0,2,4]){
            const x=500+dx,y=500;
            const raw=old.findOsnapHit(x,y,"top",{...a,snapCandidates:baseline});
            const original=old.computeInteractivePoint(x,y,"top",false,{...a,findOsnapHit:()=>raw});
            const result=ready.receiver.query(live,b,x,y,"top");
            assert.equal(result.state,"ready");
            assert.deepEqual(result.evidence.raw,raw);
            assert.deepEqual(result.evidence.landed,original);
            assert.deepEqual(ready.receiver.authorize(result.evidence,live,b.session),raw?original:null);
            exact++;if(raw)positive++;
            local=Math.max(local,result.evidence.candidatesVisited);
          }
        }
        assert(local<128);
        const expired=live;
        live={...live,visibility:{},visibilityRevision:4};
        assert.equal(ready.receiver.query(expired,{},500,500,"top").state,"stale");
        assert.deepEqual(gate.route(scope).requestMatchingLegacy,true);
        out({lines:curves.length,exact,positive,local,readyWallMs:round(duration),workerPostedAtMs:round(sent-start),
          packingSlices:packing.length,packingP95Ms:q(packing,.95),validationSlices:validation.length,
          validationP95Ms:q(validation,.95),waitingTaskTurns:waitingTurns,approxHost5msTicks:uiTicks,
          approxHostTickP95Ms:q(gaps,.95),approxHostTickMaxMs:round(Math.max(...gaps)),
          listenerBindingsUnchanged:true,reactRuntime:false,gpu:false,browser:false});
      }finally{clearInterval(heartbeat);gate.close();}
    }
  }finally{await worker.terminate();}
})().catch(error=>{console.error(error);process.exitCode=1;});
function out(value){console.log(JSON.stringify(value));}

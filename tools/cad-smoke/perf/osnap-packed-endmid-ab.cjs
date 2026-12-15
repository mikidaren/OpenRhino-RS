// Reuse the genuine cold-budget worker packet on exact #573; no App/browser/GPU.
"use strict";
const assert=require("node:assert/strict"),path=require("node:path"),{execFileSync}=require("node:child_process");
const {Worker}=require("node:worker_threads"),{coldProbeCompile}=require("./osnap-cold-worker-budget.cjs");
const [publicTree,privateTree]=process.argv.slice(2).map(p=>path.resolve(p));
assert(publicTree&&privateTree,"Use exact public #573 and the private proof tree");
const rev=root=>execFileSync("git",["-C",root,"rev-parse","HEAD"],{encoding:"utf8"}).trim();
assert.equal(rev(publicTree),"349af3efac31e4e4fff2c7d5fee2ad22c307a070");
const out=x=>console.log(JSON.stringify(x)),point=([x,y,z])=>({x,y,z});
const fmt=n=>Number(n.toFixed(4)),p=(list,f)=>fmt([...list].sort((a,b)=>a-b)[Math.floor((list.length-1)*f)]);
const app=path.join(privateTree,"apps/desktop"),esbuild=require(path.join(app,"node_modules/esbuild"));
const toExports=code=>{const m={exports:{}};new Function("require","module","exports",code)(require,m,m.exports);return m.exports;};
const rest=(n)=>Array.from({length:n},(_,i)=>{
  const x=6+i%250*.2,y=7+Math.floor(i/250)*.2,z=i%23*.01;
  return [[x,y,z],[x+.004,y+.007,z+.003]];
});
const fixtures=[[[0,0,0],[.8,0,0]],[[2,0,0],[2,1,0]],[[2,0,3],[2,-1,3]],
  [[2,2,0],[3,2,0]],[[-2,-2,0],[-3,-2,0]],[[0,0,.01],[0,1,.01]]];
const lease=(geometryRevision=1)=>({session:{},geometryRevision,visibility:{},visibilityRevision:2});
const modes=(rules)=>Object.fromEntries(["end","mid","cen","point","near","int","perp","tan","quad","grid"]
  .map(k=>[k,rules.includes(k)]));
const first=[[0,0],[1,0],[-1,2],[4,1],[-3,-1],[2,-2],[-8,3],[8,4]];
(async()=>{
  const [workerText,oldText,compiled]=await Promise.all([coldProbeCompile(true),coldProbeCompile(false),esbuild.build({
    stdin:{contents:`export * as THREE from "three";
      export {PackedEndMidSnap} from "./src/viewport/packedEndMidSnap";
      export {serializeTomo3DProjectStrict} from "./src/core/projectIO";
      export {computeInteractivePoint} from "./src/viewport/osnap";`,resolveDir:app},
    write:false,bundle:true,platform:"node",format:"cjs",
  })]);
  const old=toExports(oldText),cur=toExports(compiled.outputFiles[0].text);
  const worker=new Worker(workerText,{eval:true});
  const ask=(stamp,input)=>new Promise((resolve,reject)=>{
    const error=e=>{worker.off("message",message);reject(e);};
    const message=data=>{worker.off("error",error);resolve(data);};
    worker.once("error",error);worker.once("message",message);
    if(stamp)worker.postMessage({stamp,input},[input.buffer]);
  });
  try{
    await ask();
    for(const n of [8000,50000]){
      const lines=[...rest(n),...fixtures], input=new Float64Array(lines.length*6);
      for(let i=0;i<lines.length;i++)input.set([...lines[i][0],...lines[i][1]],i*6);
      const sourceIndex=old.buildSnapCandidates([],lines.map(([a,b],i)=>({
        id:"synthetic-"+i,kind:"Line",closed:false,points:[point(a),point(b)],
      })),new Set());
      let live=lease(n);
      const gate=new cur.PackedEndMidSnap(()=>live),request=gate.begin(live);
      const elapsed=performance.now();
      const answer=await ask({id:n,geometry:live.geometryRevision,visibility:live.visibilityRevision},input);
      assert.equal(input.byteLength,0);
      const adoptionAt=performance.now();
      assert.equal(gate.receive(request,live,answer.packet),"pending");
      const adoptMs=performance.now()-adoptionAt;
      assert.equal(answer.packet.xyz.byteLength,0);
      let phase,visited=0;
      const slices=[];
      do {
        const at=performance.now();
        phase=gate.validate(live,4096,2);slices.push(performance.now()-at);visited+=phase.examined;
        assert(phase.examined<=4096);
        assert.notEqual(phase.state,"invalid");
        await new Promise(resolve=>setImmediate(resolve));
      }while(phase.state==="pending");
      const readyMs=performance.now()-elapsed;
      assert.equal(phase.state,"ready");

      let cases=0,confirmed=0,misses=0,maxCandidates=0,maxNodes=0;
      const hot=[];
      for(const sc of [
        {focus:[0,0,0],mode:["end"]},{focus:[.4,0,0],mode:["mid"]},
        {focus:[2,0,0],mode:["end"],planar:false},{focus:[2,0,0],mode:["end"],planar:true},
        {focus:[2,2,0],mode:["end","mid"],zoom:.8},{focus:[-2,-2,0],mode:["end","mid"],zoom:1.5},
        {focus:[20,-9,0],mode:["end","mid"]},
      ]){
        const make=api=>{
          const {THREE}=api,camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,1000);
          camera.position.set(sc.focus[0],sc.focus[1],sc.focus[2]+20);camera.lookAt(new THREE.Vector3(...sc.focus));
          camera.zoom=sc.zoom??1;camera.updateMatrixWorld();camera.updateProjectionMatrix();
          return {
            aids:{osnap:true,planar:!!sc.planar,ortho:false,gridSnap:false,osnapFilters:modes(sc.mode)},
            session:{commandName:"Line",pickConstraint:{kind:"cplane"},pickedPoints:[[1,1,0]],stepIndex:1},
            panes:new Map([["top",{camera,target:new THREE.Vector3(...sc.focus)}]]),
            layout:"single",canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})},
            options:{modelingAids:{osnapRadiusPx:14}},
            ndcForClient:(x,y)=>new THREE.Vector2(x/500-1,1-y/500),
          };
        };
        const before=make(old), after=make(cur);
        for(const [dx,dy] of first){
          const x=500+dx,y=500+dy;
          const raw=old.findOsnapHit(x,y,"top",{...before,snapCandidates:sourceIndex});
          const landed=old.computeInteractivePoint(x,y,"top",false,{...before,findOsnapHit:()=>raw});
          const started=performance.now(),read=gate.query(live,after,x,y,"top");
          hot.push(performance.now()-started);
          assert.equal(read.state,"ready");
          assert.deepEqual(read.evidence.raw,raw);
          assert.deepEqual(read.evidence.landed,landed);
          maxCandidates=Math.max(maxCandidates,read.evidence.candidatesVisited);
          maxNodes=Math.max(maxNodes,read.evidence.nodes);
          cases++;
          const result=gate.authorize(read.evidence,live,after.session);
          if(raw){
            const saved=xyz=>{
              const {savedAt,...project}=JSON.parse(cur.serializeTomo3DProjectStrict({name:"Packed LINE workflow",
                meshes:[],curves:[
                  {id:"verified",kind:"Line",closed:false,points:[{x:1,y:1,z:0},point(xyz)]},
                ]}));
              assert(Number.isFinite(Date.parse(savedAt)));
              return project;
            };
            assert(result&&landed);
            assert.deepEqual(saved(result.point),saved(landed.point));
            confirmed++;
          }else{assert.equal(result,null);misses++;}
          if(cases===1){
            const evidence=gate.query(live,after,x,y,"top").evidence;
            assert.equal(gate.authorize(evidence,{...live,visibilityRevision:99},after.session),null);
          }
        }
      }
      assert(maxCandidates<128,"packed query evaluates only local candidates");
      const stale=live;
      live={...live,geometryRevision:live.geometryRevision+1};
      assert.deepEqual(gate.query(stale,{},500,500,"top"),{state:"stale"});
      out({lines:lines.length,points:sourceIndex.length,transferredBytes:answer.returnedBytes,
        mainNoObjectAdoptMs:fmt(adoptMs),mainValidationChunks:slices.length,validatedUnits:visited,validationBudgetMs:2,
        validateTotalCpuMs:fmt(slices.reduce((x,y)=>x+y,0)),validateP95SliceMs:p(slices,.95),
        validateLongestSliceMs:fmt(Math.max(...slices)),readyWallMs:fmt(readyMs),queriesEqual:cases,
        savedGeometryEqual:confirmed,provenMissNoSave:misses,maxLocalCandidates:maxCandidates,maxNodes,
        hotCpuP95Ms:p(hot,.95),browser:false,renderer:false});
    }
  }finally{await worker.terminate();}
})().catch(error=>{console.error(error);process.exitCode=1;});

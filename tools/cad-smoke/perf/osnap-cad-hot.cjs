// CPU-only #573 replay: exact indexed solver and actual snap-build effect;
// useEffect is replayed by referential dependency comparison, not by React.
"use strict";
const assert=require("node:assert/strict"), fs=require("node:fs"), path=require("node:path");
const {execFileSync}=require("node:child_process");
const root=path.resolve(process.argv[2]??"."),app=path.join(root,"apps/desktop");
const base="349af3efac31e4e4fff2c7d5fee2ad22c307a070";
const git=(...args)=>execFileSync("git",["-C",root,...args],{encoding:"utf8"}).trim();
assert.equal(git("rev-parse","HEAD:apps/desktop/src"),git("rev-parse",base+":apps/desktop/src"));
git("diff","--quiet","HEAD","--","apps/desktop/src");
const esbuild=require(path.join(app,"node_modules/esbuild")),ts=require(path.join(app,"node_modules/typescript"));
const count={index:[],scans:[]};
globalThis.__cadHotInstrumentation=count;
const observe={
  name:"observe exact production index construction and whole segment-scan branch",
  setup(build){
    build.onLoad({filter:/\/(snapPointIndex|osnap)\.ts$/},args=>{
      let contents=fs.readFileSync(args.path,"utf8");
      const index=args.path.endsWith("/snapPointIndex.ts");
      const signal=index?"indexes.set(candidates,build(candidates));":"const limit = 64;\n    for (const seg of segments)";
      assert.equal(contents.split(signal).length,2);
      contents=contents.replace(signal,index?`const observedAt=performance.now();
        indexes.set(candidates,build(candidates));
        globalThis.__cadHotInstrumentation.index.push(performance.now()-observedAt);`:
        `const limit = 64; globalThis.__cadHotInstrumentation.scans.push(segments.length);
        for (const seg of segments)`);
      return {contents,loader:"ts"};
    });
  },
};
function extractEffect(){
  const file=path.join(app,"src/components/Viewport3D.tsx");
  const ast=ts.createSourceFile(file,fs.readFileSync(file,"utf8"),ts.ScriptTarget.Latest,true,ts.ScriptKind.TSX);
  const matches=[];
  function walk(node){
    if(ts.isCallExpression(node)&&node.expression.getText(ast)==="useEffect"&&
      node.arguments[0]?.getText(ast).includes("snapCandidatesRef.current = buildSnapCandidates("))matches.push(node);
    ts.forEachChild(node,walk);
  }
  walk(ast);
  assert.equal(matches.length,1);
  const dependencies=matches[0].arguments[1].getText(ast);
  const js=ts.transpileModule(matches[0].getText(ast)+";",{compilerOptions:{target:ts.ScriptTarget.ES2020}}).outputText;
  return {dependencies,invoke:new Function("scene","hooks",`
    const {result,extraMeshes,extraCurves,hiddenMeshIds,hiddenCurveIds}=scene;
    const {useEffect,buildSnapCandidates,buildCurveSegments,snapCandidatesRef,snapSegmentsRef}=hooks;
    ${js}
  `)};
}
const line=(id,a,b)=>({id,kind:"Line",closed:false,points:[a,b].map(([x,y,z=0])=>({x,y,z}))});
const modes=(...on)=>Object.fromEntries(["end","point","mid","cen","near","int","perp","tan","quad","grid"].map(k=>[k,on.includes(k)]));
const eq=(a,b)=>!!a&&a.length===b.length&&b.every((n,i)=>Math.abs(n-a[i])<1e-8);
const exact=(kind,value)=>res=>res?.snap?.kind===kind&&eq(res.point,value);
const deltas=[[-6,-2],[-4,1],[-1,2],[0,0],[1,-2],[3,1],[6,1],[-3,-3]];
const samples=Number(process.env.OSNAP_HOT_SAMPLES??48);
const sourceLines=Number(process.env.OSNAP_CAD_LINES??50_000);
assert(Number.isSafeInteger(samples)&&samples>=24);
assert(Number.isSafeInteger(sourceLines)&&sourceLines>=8_000&&sourceLines<=50_000);
const round=n=>Number(n.toFixed(4)),pct=(a,f)=>round([...a].sort((x,y)=>x-y)[Math.floor((a.length-1)*f)]);
const A=[0,0,0],P=[2,2,0],Q=[-2,-2,0],L=[2,0,0],U=[2,0,3],ROOF=[20,0,80];
const world={name:"World Top",origin:A,xAxis:[1,0,0],yAxis:[0,1,0]};
const tilted={name:"Offset tilted work plane",origin:[0,0,2],xAxis:[1,0,0],yAxis:[0,1,.5]};
const roofPlane={name:"Roof work plane",origin:ROOF,xAxis:[1,0,0],yAxis:[0,1,0]};
const mesh={id:"preview",name:"transient synthetic fixture",layer:"Default",color:[128,128,128],
  positions:[[68,70,0],[69,70,0],[68,71,0]],indices:[0,1,2],normals:[],edges:[]};

async function run(){
  const built=await esbuild.build({stdin:{contents:`
     export * from "./src/viewport/osnap";
     export {prepareSnapPointIndex,visitSnapPointAperture} from "./src/viewport/snapPointIndex";
     export {DEFAULT_AIDS} from "./src/app/constants";
     export * as THREE from "three";
  `,resolveDir:app},platform:"node",format:"cjs",bundle:true,write:false,plugins:[observe]});
  const mod={exports:{}};
  new Function("require","module","exports",built.outputFiles[0].text)(require,mod,mod.exports);
  const api=mod.exports,{THREE}=api,effect=extractEffect();
  const rect={left:37,top:82,width:1000,height:1000},pane={left:0,top:0,width:1000,height:1000};
  const curves=Array.from({length:sourceLines},(_,i)=>{
    const x=6+i%250*.2,y=7+Math.floor(i/250)*.2,z=i%23*.01;
    return line("cad-wall-"+i,[x,y,z],[x+.004,y+.007,z+.003]);
  });
  curves.push(line("resident",A,[.8,0,0]),line("pan-A",P,[2.8,2,0]),line("pan-B",Q,[-2.8,-2,0]),
    line("overlap-lower",L,[2,1,0]),line("overlap-upper",U,[2,-1,3]),line("roof",[19,0,80],[21,0,80]));
  const scene={result:null,extraMeshes:[],extraCurves:curves,hiddenMeshIds:[],hiddenCurveIds:[]};
  const refs={snapCandidatesRef:{current:[]},snapSegmentsRef:{current:[]}};
  const updates=[], rows=[];
  let prevDeps;
  function render(name,override={}){
    const before=count.index.length,t=performance.now();
    let ran=false;
    effect.invoke({...scene,...override},{
      ...refs,buildSnapCandidates:api.buildSnapCandidates,buildCurveSegments:api.buildCurveSegments,
      useEffect(fn,deps){
        if(prevDeps&&prevDeps.length===deps.length&&deps.every((p,i)=>Object.is(p,prevDeps[i])))return;
        prevDeps=deps;ran=true;fn();
      },
    });
    if(ran){
      const builds=count.index.slice(before);
      updates.push({event:name,sceneEffectMs:round(performance.now()-t),indexBuilds:builds.length,
        indexMs:round(builds.reduce((a,b)=>a+b,0)),candidates:refs.snapCandidatesRef.current.length,
        segments:refs.snapSegmentsRef.current.length});
    }
    return ran;
  }
  function context(sc,override){
    const aim=sc.aim??A,preset=sc.preset??"top";
    const cam=preset==="perspective"?new THREE.PerspectiveCamera(52,1,.1,10000):
      new THREE.OrthographicCamera(-5,5,5,-5,.1,10000);
    cam.position.set(aim[0],aim[1],aim[2]+(preset==="perspective"?10:140));
    cam.lookAt(new THREE.Vector3(...aim));cam.zoom=sc.zoom??1;cam.updateMatrixWorld();cam.updateProjectionMatrix();
    const ctx={
      canvasWrapEl:{getBoundingClientRect:()=>rect},
      layout:"single",panes:new Map([[preset,{camera:cam,target:new THREE.Vector3(...aim)}]]),
      aids:{...api.DEFAULT_AIDS,gridSnap:false,osnapFilters:modes(...(sc.modes??["end"])),...sc.aids},
      cplane:sc.cp??world,
      session:{commandName:"Line",pickConstraint:{kind:"cplane"},stepIndex:sc.prev?1:0,pickedPoints:sc.prev?[sc.prev]:[]},
      options:{modelingAids:{osnapRadiusPx:14}},snapCandidates:override??refs.snapCandidatesRef.current,
      snapSegments:refs.snapSegmentsRef.current,prevPoint:sc.prev??null,
      ndcForClient:(x,y)=>new THREE.Vector2((x-rect.left-500)/500,1-2*(y-rect.top)/1000),
    };
    ctx.findOsnapHit=(x,y,p)=>api.findOsnapHit(x,y,p,ctx);
    const at=([dx,dy])=>[rect.left+500+dx,rect.top+500+dy,preset];
    return {cam,ctx,point:p=>api.computeInteractivePoint(...at(p),false,ctx),raw:p=>ctx.findOsnapHit(...at(p))};
  }
  function replay(name,specFor,truth,{correct=samples}={}){
    const firstBuild=count.index.length,times=[],outputs=[],oracle=[];
    const warm=context(specFor(0,false));for(const p of deltas)warm.point(p);
    const firstScan=count.scans.length;
    for(let i=0;i<samples;i++){
      const spec=specFor(i,true),delta=deltas[i%deltas.length],pick=context(spec);
      const t=performance.now(),out=pick.point(delta);
      times.push(performance.now()-t);outputs.push({out,spec,delta});
      if(i<8)oracle.push(pick);
    }
    const scans=count.scans.slice(firstScan);
    let ok=0,missing=0,wrong=0,local=0;
    for(const {out,spec,delta} of outputs){
      if(truth(out,delta,spec))ok++;else if(!out?.snap)missing++;else wrong++;
    }
    for(let i=0;i<oracle.length;i++){
      const {spec,delta,out}=outputs[i],pick=oracle[i];
      // SnapPointIndex is keyed by exact array identity, so a shallow copy
      // is the unbiased flat control using the identical candidate geometry.
      assert.deepEqual(context(spec,pick.ctx.snapCandidates.slice()).point(delta),out,name+" exact flat control #"+i);
      let visits=0;
      api.visitSnapPointAperture(pick.ctx.snapCandidates,pick.cam,pane,500+delta[0],500+delta[1],14,()=>{visits++;});
      local=Math.max(local,visits);
    }
    assert.equal(ok,correct,name+" requested point correctness");
    assert.equal(count.index.length-firstBuild,0,name+" index reuse");
    const row={name,samples,correct:ok,missing,wrong,flatOracle:oracle.length,leafVisitsMax:local,indexBuilds:0,
      segmentScanQueries:scans.length,segmentsVisitedEachMax:Math.max(0,...scans),
      hotP50Ms:pct(times,.5),hotP95Ms:pct(times,.95),hotMaxMs:round(Math.max(...times))};
    rows.push(row);console.log(JSON.stringify(row));
  }
  assert(render("initial editable LINE snapshot"));assert.equal(count.index.length,1);
  const original=refs.snapCandidatesRef.current;
  replay("1 normal discrete End + Near",()=>({modes:["end","mid","near"]}),exact("End",A));
  replay("2 selection none / one / many", (i,live)=>{
    if(live)assert.equal(render("selection only",{selectedCurveIds:i%3===0?[]:i%3===1?[curves[i].id]:
      curves.slice(i,i+5).map(c=>c.id),selectedMeshIds:i%7?[]:["ui-only"]}),false);
    return {modes:["end","near"]};
  },exact("End",A));
  replay("3 pan three targets and zoom", (i,live)=>{
    if(live)assert.equal(render("navigation/cursor",{cameraStamp:i,pointer:deltas[i%deltas.length]}),false);
    return {aim:[A,P,Q][i%3],zoom:[.6,1,2][i%3],modes:["end","near"]};
  },(out,_,spec)=>exact("End",spec.aim)(out));
  replay("4 change End/Mid/Near filters", (i,live)=>{
    const mode=["end","mid","near"][i%3];
    if(live)assert.equal(render("filter",{osnapFilters:modes(mode)}),false);
    return {modes:[mode],aim:i%3===0?A:[.4,0,0],mode};
  },(out,p,sc)=>sc.mode==="near"?exact("Near",[.4+p[0]/100,0,0])(out):
    exact(sc.mode==="end"?"End":"Mid",sc.aim)(out));
  replay("5 switch tilted CPlane with no local End", (i,live)=>{
    if(live)assert.equal(render("set CPlane",{cplane:i%2?tilted:world}),false);
    return {preset:"perspective",aim:[-4,4,0],modes:["end"],cp:i%2?tilted:world};
  },(out,_,spec)=>!!out?.point&&!out.snap&&(spec.cp===world?Math.abs(out.point[2])<1e-8:
    Math.abs(out.point[2]-2-.5*out.point[1])<1e-8));
  replay("6 Planar changes output, not raw front source",i=>({
    aim:L,modes:["end"],aids:{planar:!!(i%2)},prev:[1,1,0],
  }),(out,_,spec)=>exact("End",spec.aids.planar?L:U)(out));
  const planar=context({aim:L,modes:["end"],aids:{planar:true},prev:[1,1,0]});
  assert.deepEqual(planar.raw([0,0])?.point,U);assert.deepEqual(planar.point([0,0])?.point,L);
  assert.equal(refs.snapCandidatesRef.current,original);
  replay("7 Near only: no local discrete candidate",()=>({modes:["near"],aim:[.4,0,0]}),
    (out,p)=>exact("Near",[.4+p[0]/100,0,0])(out));
  replay("7b DEFAULT End/Point/Mid/Cen/Near, cursor between features",()=>({
    modes:["end","point","mid","cen","near"],aim:[.2,0,0],
  }),(out,p)=>exact("Near",[.2+p[0]/100,0,0])(out));
  replay("8 Int on while an exact End wins",()=>({modes:["end","int"],aim:A}),exact("End",A));
  const roof=(out,p)=>exact("Near",[20+p[0]/100,0,80])(out);
  replay("9 80m roof FIRST: top Near only",()=>({modes:["near"],aim:ROOF}),roof,{correct:0});
  replay("10 80m roof FIRST: explicit perspective CPlane",()=>({
    modes:["near"],preset:"perspective",aim:ROOF,cp:roofPlane,
  }),out=>out?.snap?.kind==="Near"&&Math.abs(out.point[2]-80)<1e-8,{correct:0});
  replay("11 80m roof NEXT: previous point on same level",()=>({modes:["near"],aim:ROOF,prev:[20,.2,80]}),roof);

  assert(!render("unchanged scene"));api.prepareSnapPointIndex(refs.snapCandidatesRef.current);
  assert.equal(count.index.length,1);
  assert(render("hide upper curve",{hiddenCurveIds:["overlap-upper"]}));
  assert.deepEqual(context({aim:L,modes:["end"]}).point([0,0])?.snap?.point,L);
  assert(render("unhide upper curve"));
  assert.deepEqual(context({aim:L,modes:["end"]}).point([0,0])?.snap?.point,U);
  assert(render("append line / committed geometry",{extraCurves:[...scene.extraCurves,line("new",[-4,4,0],[-3.9,4,0])]}));
  assert.deepEqual(context({aim:[-4,4,0],modes:["end"]}).point([0,0])?.snap?.point,[-4,4,0]);
  assert(render("equal geometry but new result wrapper",{result:{meshes:[],curves:[]}}));
  assert(render("same transient mesh #1 new extraMeshes array",{extraMeshes:[...scene.extraMeshes,mesh]}));
  assert(render("same transient mesh #2 new extraMeshes array",{extraMeshes:[...scene.extraMeshes,mesh]}));
  console.log(JSON.stringify({
    source:base,viewportEffectDependencies:effect.dependencies,syntheticLineCount:curves.length,
    hotRows:rows.length,hotQueries:rows.length*samples,coldAndInvalidation:updates,
    examplePlanar:{raw:planar.raw([0,0])?.point,landed:planar.point([0,0])?.point},
    browser:false,gpu:false,reactRuntime:false,
  },null,2));
}
run().finally(()=>{delete globalThis.__cadHotInstrumentation;}).catch(e=>{console.error(e);process.exitCode=1;});

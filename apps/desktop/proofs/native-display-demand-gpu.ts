import * as T from "three";
import {KernelReadDisplay} from "../src/viewport/kernelReadDisplay";
import receipt from "../src/api/canonicalBoxSideWitness.json";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../src/app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../src/app/kernelViewportV2";
const source=receipt.samples[0].reply,body=source.body,mesh=source.localMesh;
const byId=new Map(body.vertices.map(v=>[v.id,v.point]));
const edges=body.edges.flatMap(e=>[byId.get(e.start)!,byId.get(e.end)!]);
const vertices=body.vertices.map(v=>({id:v.id,position:v.point}));
function cache(id:string,x:number,y:number,z:number):KernelRenderCacheV2{
  return {bodyId:id,placement:{origin:{x,y,z},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:mesh.positions,normals:mesh.normals,indices:mesh.indices,triangleFaceIds:source.triangleFaceIds,edges,
    edgeSegmentIds:body.edges.map(e=>e.id),topologyVertices:vertices} as unknown as KernelRenderCacheV2;
}
function frame():KernelReadProjectionV2 {
  const caches:KernelRenderCacheV2[]=[];
  for(let y=0;y<25;y++)for(let x=0;x<100;x++)for(let i=0;i<4;i++)
    caches.push(cache(`body-${y}-${x}-${i}`,x*16+(i%2)*8.4,y*16,Math.floor(i/2)*6));
  return {documentId:"generic-native-display-demand",revision:1,undoDepth:0,redoDepth:0,unavailable:[],caches} as KernelReadProjectionV2;
}
const size=600;
function camera(x:number,y:number){
  const c=new T.OrthographicCamera(-20,20,20,-20,.1,80);c.position.set(x,y,50);c.up.set(0,1,0);c.lookAt(x,y,0);c.updateProjectionMatrix();c.updateMatrixWorld(true);return c;
}
const delay=()=>new Promise(r=>setTimeout(r,100));
async function main(){
  const renderer=new T.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});renderer.setSize(size,size);renderer.shadowMap.enabled=false;
  document.body.appendChild(renderer.domElement);
  const gl=renderer.getContext() as WebGL2RenderingContext;
  const ext=gl.getExtension("WEBGL_debug_renderer_info");
  const result:any={backend:ext?gl.getParameter(ext.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER),rows:[]};
  const scene=new T.Scene();scene.background=new T.Color(0xf1f2f4);scene.add(new T.AmbientLight(0xffffff,1));
  const sun=new T.DirectionalLight(0xffffff,1.5);sun.position.set(700,-200,900);sun.target.position.set(800,200,0);
  sun.shadow.mapSize.set(512,512);const sc=sun.shadow.camera;sc.left=sc.bottom=-900;sc.right=sc.top=900;sc.near=.1;sc.far=2000;sc.updateProjectionMatrix();
  scene.add(sun,sun.target);
  const projection=frame(),a=camera(16,16),b=camera(496,224),c=camera(1408,352);
  const pixels=()=>{const data=new Uint8Array(size*size*4);gl.readPixels(0,0,size,size,gl.RGBA,gl.UNSIGNED_BYTE,data);return data;};
  const diff=(a:Uint8Array,b:Uint8Array)=>a.reduce((n,v,i)=>n+(v!==b[i]?1:0),0);
  function pick(d:KernelReadDisplay,cam:T.Camera){const ray=new T.Raycaster();ray.setFromCamera(new T.Vector2(0,0),cam);return d.pickV2({...bindKernelViewportV2(projection,()=>projection),picked:()=>{}},ray,cam,[],true,0)?.pick??null;}
  const all=async(demand:boolean)=>{
    const d=new KernelReadDisplay();scene.add(d.group);const begin=performance.now();d.sync(undefined,projection);const syncMs=performance.now()-begin;
    const original=d.group.children,firstBody=d.renderSurface(projection.caches[0].bodyId),firstGeom=firstBody?.geometry;
    const draw=(cam:T.Camera, forceEager=false)=>{
      let bytes=0,tiles=0;const start=performance.now();let submitMs=0;let renderedChildren:T.Object3D[]=[];
      d.renderBodies(()=>{submitMs=performance.now()-start;renderedChildren=d.group.children;renderer.render(scene,cam);},undefined,undefined,demand&&!forceEager?cam:undefined);
      gl.finish();const elapsed=performance.now()-start;
      for(const child of renderedChildren){if(child.name==='exact-cad-body-display-batch'||child.name==='exact-cad-body-edge-display-batch'){
        const g=(child as T.Mesh).geometry;bytes+=Object.values(g.attributes).reduce((n,a)=>n+(a as T.BufferAttribute).array.byteLength,0)+((g.index?.array.byteLength)??0);if(child.name==='exact-cad-body-display-batch')tiles++;}}
      if(d.group.children!==original||d.renderSurface(projection.caches[0].bodyId)!==firstBody||firstBody?.geometry!==firstGeom)throw Error('resident mutation');
      return {ms:elapsed,prepareMs:submitMs,bytes,tiles,calls:renderer.info.render.calls,triangles:renderer.info.render.triangles,lines:renderer.info.render.lines};
    };
    const first=draw(a),pa=pixels(),pickA=pick(d,a),warm=[];for(let i=0;i<12;i++)warm.push(draw(a).ms);
    const reveal=draw(b),pb=pixels(),pickB=pick(d,b),reveal2=draw(c),pc=pixels();
    const returned=draw(a),pr=pixels();
    // Actual no-shadow -> shadow-on transition must materialize every caster.
    renderer.shadowMap.enabled=true;sun.castShadow=true;
    const eager=draw(a,true),pe=pixels(),shadowResult=new Uint8Array(512*512*4);
    renderer.readRenderTargetPixels(sun.shadow.map!,0,0,512,512,shadowResult);
    renderer.shadowMap.enabled=false;sun.castShadow=false;
    scene.remove(d.group);d.dispose();await delay();return {syncMs,first,warmP95:warm.sort((a,b)=>a-b)[11],reveal,reveal2,returned,eager,pa,pb,pc,pr,pe,shadowResult,pickA,pickB};
  };
  // Real same kernel-derived display path, warm shaders with a disposable complete baseline.
  await all(false);
  for(let i=0;i<3;i++){
    const first=i%2?await all(true):await all(false),second=i%2?await all(false):await all(true);
    const base=i%2?second:first,demand=i%2?first:second;
    const {pa,pb,pc,pr,pe,shadowResult:sa,...metrics}=base,{pa:da,pb:db,pc:dc,pr:dr,pe:de,shadowResult:sd,...dm}=demand;
    const diffs=[diff(pa,da),diff(pb,db),diff(pc,dc),diff(pr,dr),diff(pe,de),diff(sa,sd)];
    result.rows.push({base:metrics,demand:dm,diffs,pickSame:JSON.stringify(base.pickA)===JSON.stringify(demand.pickA)&&JSON.stringify(base.pickB)===JSON.stringify(demand.pickB)});
    if(diffs.some(n=>n!==0)||!base.pickA||!base.pickB||JSON.stringify(base.pickA)!==JSON.stringify(demand.pickA)||JSON.stringify(base.pickB)!==JSON.stringify(demand.pickB)||base.first.calls!==demand.first.calls||base.reveal.calls!==demand.reveal.calls||base.eager.bytes!==demand.eager.bytes)throw Error(JSON.stringify(result));
  }
  // An initial zoom-extents view must allocate the complete actual draw cache.
  const overview=()=>{const cam=camera(800,200);cam.left=-820;cam.right=820;cam.top=250;cam.bottom=-250;cam.updateProjectionMatrix();return cam;};
  const full=(demand:boolean)=>{
    const d=new KernelReadDisplay();scene.add(d.group);d.sync(undefined,projection);
    const original=d.group.children,cam=overview();let tiles=0;
    d.renderBodies(()=>{tiles=d.group.children.filter(o=>o.name==='exact-cad-body-display-batch').length;renderer.render(scene,cam);},undefined,undefined,demand?cam:undefined);
    gl.finish();const image=pixels(),calls=renderer.info.render.calls;const unchanged=d.group.children===original;
    scene.remove(d.group);d.dispose();return {tiles,calls,image,unchanged};
  };
  const fullBase=full(false),fullDemand=full(true);result.full={baseTiles:fullBase.tiles,demandTiles:fullDemand.tiles,baseCalls:fullBase.calls,demandCalls:fullDemand.calls,diff:diff(fullBase.image,fullDemand.image),unchanged:fullBase.unchanged&&fullDemand.unchanged};
  if(fullBase.tiles!==2500||fullDemand.tiles!==2500||result.full.diff||fullBase.calls!==fullDemand.calls||!result.full.unchanged)throw Error(JSON.stringify(result.full));
  result.ok=true;document.querySelector('#result')!.textContent=JSON.stringify(result);
}
main().catch(e=>document.querySelector('#result')!.textContent=JSON.stringify({ok:false,error:String(e)}));

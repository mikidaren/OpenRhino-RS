import * as T from "three";
import {KernelReadDisplay} from "../src/viewport/kernelReadDisplay";
import {createNativeDisplayOcclusionV2} from "../src/viewport/nativeDisplayOcclusionV2";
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
function fixture(slit=false,transparent=false,hide=false,rev=1):KernelReadProjectionV2{
  const front:KernelRenderCacheV2[]=[],inside:KernelRenderCacheV2[]=[];
  for(let x=0;x<2;x++)for(let z=0;z<4;z++)front.push(cache("wall-"+x+"-"+z,x*(slit?8.30:8.25),0,z*3));
  if(!slit&&!transparent){
    for(let i=1;i<65;i++)for(let x=0;x<2;x++)for(let z=0;z<3;z++)for(let y=0;y<2;y++)
      inside.push(cache("inner-"+i+"-"+x+"-"+z+"-"+y,x?8:.5,i*16+3+y*6,z*3+1.5));
  }else{
    // True 0.05m open slit between native wall blocks; target tile behind it.
    inside.push(cache("target-a",4.5,35,3),cache("target-b",4.5,35,6));
    // Keep body batching on with unrelated offscreen native objects.
    for(let i=0;i<128;i++)inside.push(cache("off-"+i,100+Math.floor(i/8)*16,32+(i%2)*6,3*Math.floor((i%8)/2)));
  }
  const graph={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],
    layers:[{id:"wall",name:"Wall",parent:null,material:null,color:[187,199,218,transparent?120:0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:!hide,locked:false,expanded:true},
      {id:"inner",name:"Inner",parent:null,material:null,color:[60,145,210,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}],
    objects:[...front,...inside].map(c=>({id:"row-"+c.bodyId,name:c.bodyId,owner:{kind:"model"},mode:"normal",layer:c.bodyId.startsWith("wall")?"wall":"inner",material:null,material_source:"layer",entityId:c.bodyId})),
    groups:[],definitions:[],instances:[],materials:[],definitionViews:[]};
  return {documentId:"native-kernel-canonical-prisms-occlusion-proof",revision:rev,undoDepth:rev,redoDepth:0,unavailable:[],
    caches:[...front,...inside],documentGraph:graph} as unknown as KernelReadProjectionV2;
}
function makeCamera(x=4.125,y=-28,z=6,tx=4.125,ty=100,tz=6,span=26){
  const camera=new T.OrthographicCamera(-span/2,span/2,span*0.7/2,-span*0.7/2,.1,2000);
  camera.position.set(x,y,z);camera.up.set(0,0,1);camera.lookAt(tx,ty,tz);camera.updateProjectionMatrix();camera.updateMatrixWorld(true);return camera;
}
const pause=(ms:number)=>new Promise(r=>setTimeout(r,ms));
const result:any={rows:[],checks:[]};
async function main(){
  const renderer=new T.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});renderer.setSize(1000,700);renderer.localClippingEnabled=true;
  document.body.appendChild(renderer.domElement);
  const gl=renderer.getContext() as WebGL2RenderingContext;
  const ext=gl.getExtension("WEBGL_debug_renderer_info");
  result.backend=ext?gl.getParameter(ext.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER);
  result.samples=gl.getParameter(gl.SAMPLES);result.depthBits=gl.getParameter(gl.DEPTH_BITS);
  const scene=new T.Scene();scene.background=new T.Color(0xf1f2f4);
  scene.add(new T.AmbientLight(0xffffff,1));
  const sun=new T.DirectionalLight(0xffffff,1.5);sun.position.set(100,-200,300);sun.target.position.set(4,300,5);
  sun.castShadow=true;sun.shadow.mapSize.set(1024,1024);
  const sc=sun.shadow.camera;sc.left=sc.bottom=-700;sc.right=sc.top=700;sc.near=.1;sc.far=2200;sc.updateProjectionMatrix();
  scene.add(sun,sun.target);renderer.shadowMap.enabled=true;renderer.shadowMap.type=T.PCFSoftShadowMap;
  const display=new KernelReadDisplay();scene.add(display.group);
  let wakes=0;const occlusion=createNativeDisplayOcclusionV2(()=>{wakes++;});
  let current=fixture();display.sync(undefined,current);
  const camera=makeCamera();
  let tileCount=0,callbackCount=0;
  function draw(camera:T.Camera,enabled:boolean,mode="shaded",syncGPU=true){
    const start=performance.now();
    const ordinary=()=>renderer.render(scene,camera);
    display.renderBodies(ordinary,undefined,(rows,submit)=>{
      callbackCount++;tileCount=rows.length;
      if(enabled)return occlusion.render({renderer,scene,camera,enabled:mode==="shaded"},rows,submit);
      return submit();
    });
    if(syncGPU)gl.finish();
    return {ms:performance.now()-start,calls:renderer.info.render.calls,triangles:renderer.info.render.triangles,lines:renderer.info.render.lines,tiles:tileCount};
  }
  function pixels(){
    const a=new Uint8Array(renderer.domElement.width*renderer.domElement.height*4);
    gl.readPixels(0,0,renderer.domElement.width,renderer.domElement.height,gl.RGBA,gl.UNSIGNED_BYTE,a);
    return a;
  }
  function diff(a:Uint8Array,b:Uint8Array){let n=0;for(let i=0;i<a.length;i+=4)if(a[i]!==b[i]||a[i+1]!==b[i+1]||a[i+2]!==b[i+2]||a[i+3]!==b[i+3])n++;return n;}
  function shadow(){
    const map=sun.shadow.map!;const a=new Uint8Array(map.width*map.height*4);
    renderer.readRenderTargetPixels(map,0,0,map.width,map.height,a);return a;
  }
  function picked(camera:T.Camera){
    const ray=new T.Raycaster();ray.setFromCamera(new T.Vector2(0,0),camera);
    return display.pickV2({...bindKernelViewportV2(current,()=>current),picked:()=>{}},ray,camera,[],true,0)?.pick??null;
  }
  // Query must show all on capture and reveal frames. No blocking GPU call in production.
  async function settle(camera:T.Camera){const reveal=draw(camera,true);const query=draw(camera,true);await pause(200);return {reveal,query,after:draw(camera,true)};}
  const base=draw(camera,false),baseImage=pixels(),baseShadow=shadow(),basePick=picked(camera);
  const screenshotBefore=renderer.domElement.toDataURL('image/png');
  const s=await settle(camera),after=pixels(),afterShadow=shadow(),afterPick=picked(camera);
  Object.assign(window,{proofImages:[screenshotBefore,renderer.domElement.toDataURL('image/png')]});
  result.rows.push({case:"opaque nested native prisms",bodies:current.caches.length,base,...s,changedPixels:diff(baseImage,after),
    changedShadowPixels:diff(baseShadow,afterShadow),samePick:JSON.stringify(basePick)===JSON.stringify(afterPick),pick:!!basePick,wakes});
  if(!(s.after.calls<base.calls&&s.after.triangles<base.triangles&&diff(baseImage,after)===0&&diff(baseShadow,afterShadow)===0))throw Error("opaque cull did not improve exact GPU submissions "+JSON.stringify(result));
  // Warm alternating GPU measurements; no production finish/readback.
  sun.shadow.autoUpdate=false;
  const b=[],a=[];for(let i=0;i<12;i++){b.push(draw(camera,false));a.push(draw(camera,true));}
  const p95=(rows:any[])=>rows.map(r=>r.ms).sort((a,b)=>a-b)[Math.ceil(rows.length*.95)-1];
  result.rows.push({case:"warm paired 12 frames",baseP95:p95(b),culledP95:p95(a),base:b[0],after:a[0]});
  sun.shadow.autoUpdate=true;
  // Move into the building/rotate: first frame must be the complete base path.
  const inside=makeCamera(4.125,9,6,4.125,100,6),side=makeCamera(-40,80,6,4,80,6,100);
  for(const [name,c] of [["inside",inside],["rotate",side]] as const){
    const expected=draw(c,false),im=pixels(),reveal=draw(c,true),changed=diff(im,pixels());
    result.checks.push({name,expectedCalls:expected.calls,revealCalls:reveal.calls,changedPixels:changed,revealMs:reveal.ms});
    if(changed||reveal.calls!==expected.calls)throw Error(name+" first frame incomplete");
  }
  // Layer Hide/reopen (same source roots, real display graph mask), must reveal in same pane.
  current=fixture(false,false,true,2);display.sync(undefined,current);
  let expected=draw(camera,false),im=pixels(),reveal=draw(camera,true),changed=diff(im,pixels());
  result.checks.push({name:"hide occluder",expectedCalls:expected.calls,revealCalls:reveal.calls,changedPixels:changed,revealMs:reveal.ms});
  if(changed||reveal.calls!==expected.calls)throw Error("hide failed");
  current=fixture(false,false,false,3);display.sync(undefined,current);
  expected=draw(camera,false);im=pixels();reveal=draw(camera,true);changed=diff(im,pixels());
  result.checks.push({name:"undo hide",expectedCalls:expected.calls,revealCalls:reveal.calls,changedPixels:changed});
  if(changed||reveal.calls!==expected.calls)throw Error("undo failed");
  // 4 panes, independently keyed, scissor preserved.
  const c4=[camera,side,inside,makeCamera(4,80,120,4,80,0,120)];
  function quad(enabled:boolean){
    renderer.setScissorTest(true);
    const rows=[];for(let i=0;i<4;i++){
      const x=(i%2)*500,y=Math.floor(i/2)*350;renderer.setViewport(x,y,500,350);renderer.setScissor(x,y,500,350);
      rows.push(draw(c4[i],enabled));
    }renderer.setScissorTest(false);return rows;
  }
  const qb=quad(false),qim=pixels();quad(true);quad(true);await pause(200);const qa=quad(true),qd=diff(qim,pixels());
  result.checks.push({name:"4view independent",base:qb.map(x=>x.calls),after:qa.map(x=>x.calls),changedPixels:qd});
  if(qd)throw Error("quad image mismatch");
  renderer.setViewport(0,0,1000,700);renderer.setScissor(0,0,1000,700);
  // Thin slit/transparent front: target native BRep must remain visible.
  for(const [name,slit,transparent] of [["slit",true,false],["transparent",false,true]] as const){
    current=fixture(slit,transparent,false,(name==="slit"?4:5));display.sync(undefined,current);
    const c=name==="slit"?makeCamera(4.275,-28,5.9,4.275,100,5.9):camera;
    const base=draw(c,false),image=pixels(),hit=picked(c),s=await settle(c);
    const changed=diff(image,pixels()),samePick=JSON.stringify(hit)===JSON.stringify(picked(c));
    result.checks.push({name,baseCalls:base.calls,afterCalls:s.after.calls,changedPixels:changed,samePick,throughSlit:name==="slit"?hit?.bodyId.startsWith("target-"):undefined});
    if(changed||!samePick||name==="slit"&&!hit?.bodyId.startsWith("target-"))throw Error(name+" geometry mismatch");
  }
  // Nonopaque presentation and clipping must bypass culling entirely.
  sun.shadow.autoUpdate=false;
  for(const mode of ["wireframe","ghosted","xray"] as any[]){
    display.setMode(mode);draw(camera,false,mode);const first=pixels(),base=draw(camera,false,mode),image=pixels(),wakeBefore=wakes,callbackBefore=callbackCount,r=draw(camera,true,mode);
    const baselineRepeat=diff(first,image),changed=diff(image,pixels());
    result.checks.push({name:mode,changedPixels:changed,baselineRepeatPixels:baselineRepeat,baseCalls:base.calls,afterCalls:r.calls,wakeDelta:wakes-wakeBefore,callbackDelta:callbackCount-callbackBefore});
    // Transparent render paths can vary by a few raster pixels between two
    // otherwise identical default draws. Assert the actual renderer does not
    // enter the occlusion callback at all, and submits identical geometry.
    if(base.calls!==r.calls||base.triangles!==r.triangles||base.lines!==r.lines||wakes!==wakeBefore||callbackCount!==callbackBefore)
      throw Error(mode+" bypass failed");
  }
  sun.shadow.autoUpdate=true;
  current=fixture(false,false,false,6);display.sync(undefined,current);
  display.setMode("shaded");display.clip([new T.Plane(new T.Vector3(1,0,0),-4.5)]);
  const clipBase=draw(camera,false),clipImage=pixels(),clipAfter=draw(camera,true);
  result.checks.push({name:"clip-section",changedPixels:diff(clipImage,pixels()),baseCalls:clipBase.calls,afterCalls:clipAfter.calls});
  if(diff(clipImage,pixels())||clipBase.calls!==clipAfter.calls)throw Error("clip bypass failed");
  occlusion.dispose();display.dispose();renderer.dispose();result.ok=true;
}
main().catch(error=>{result.error=String(error);}).finally(()=>{document.querySelector("#result")!.textContent=JSON.stringify(result);});

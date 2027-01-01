// Actual product GPU Studio regression. Select a generic native checkpoint
// with textured planar receivers and at least one native closed B-Rep.
// Never substitutes a raster or changes the native checkpoint.
import { Studio, start } from "../src/render/studio";
import { finishAtlas } from "../src/materials/mapping";
import { loadEnvironmentMap } from "../src/viewport/hdri";
import { projectNativeDisplayIndexV2, createNativeDisplayPagesV2 } from "../src/app/kernelReadProjectionV2";
import { digest } from "../src/tomoAsset/digest";
const receipt:Record<string,unknown> = {};
Object.assign(window,{proof:receipt});
const input=document.querySelector<HTMLInputElement>("#checkpoint")!;
const canvas=document.querySelector<HTMLCanvasElement>("#tomo")!;
input.addEventListener("change",()=>{void run(input.files![0]).catch(e=>{receipt.error=String(e);console.error(e);});});
async function run(file:File){
  const archive=await file.text();
  receipt.sourceSha=await digest(new TextEncoder().encode(archive));
  const modulePath="/src/api/generated/prism.js";
  const wasm=await import(/* @vite-ignore */ modulePath);await wasm.default();
  const documentId=crypto.randomUUID();
  const rpc=(x:Record<string,unknown>)=>{
    const q=JSON.parse(wasm.session_command_v2(JSON.stringify({protocolVersion:2,documentId,...x})));
    if(q.ok!==true)throw Error(JSON.stringify(q.error));
    return q;
  };
  const opened=rpc({op:"stage_open",archive});
  const lease={documentId,revision:opened.revision};
  const result=rpc({op:"read_display_index",expectedRevision:lease.revision});
  const index=projectNativeDisplayIndexV2(result,lease);
  if(!index||!index.roots.length)throw Error("Expected native B-Rep document");
  const page=createNativeDisplayPagesV2(index);
  const ids=index.roots.map(r=>r.entityId);
  for(let i=0;i<ids.length;i+=96){
    const batch=ids.slice(i,i+96);
    const r=rpc({op:"read_display_page",expectedRevision:lease.revision,chordTolerance:0.02,entityIds:batch,definitionObjectIds:[]});
    if(!page.accept(r,batch))throw Error("Native page rejected");
  }
  const view=page.complete();
  if(!view||view.unavailable.length)throw Error("Incomplete native display");
  rpc({op:"close",expectedRevision:lease.revision});
  receipt.bodyCount=view.caches.length;
  const [gpu,atlas,sky]=await Promise.all([start(canvas),finishAtlas(),loadEnvironmentMap({sky:"kloppenheim_03_puresky",visible:true})]);
  if(!gpu.set_shadow_resolution)throw Error("Adaptive shadow map missing");
  const original=gpu.set_shadow_resolution.bind(gpu);const accepted:number[]=[];
  gpu.set_shadow_resolution=(requested:number)=>{const actual=original(requested);accepted.push(actual);return actual;};
  let environmentCalls=0;const environment=gpu.environment.bind(gpu);
  gpu.environment=(...args)=>{environmentCalls++;environment(...args);};
  const s=new Studio(canvas,gpu,()=>undefined,error=>{receipt.studioError=error;},atlas);
  cancelAnimationFrame(s.raf);s.previewEdges=false;s.sky(sky);s.altitude=26.119;s.azimuth=-28.26;s.ev=-0.65;
  s.update({view,meshes:[],hidden:[]});
  s.camera.position.set(0,-9,8);s.controls.target.set(0,0,0);
  s.mm=17.5/(Math.tan(Math.PI/6)*(16/9));s.controls.update();s.dirty=true;
  const a=await s.png(1600,16/9);
  const before=environmentCalls;
  const low=gpu.set_shadow_resolution(2048);
  const high=gpu.set_shadow_resolution(8192);
  if(low>2048||high>4096||high<low)throw Error("Device shadow budget violated");
  // Exercise genuine product PNG export after swap, not a diagnostic
  // image. The same map resolution and texture views must give the
  // same exact authored appearance and no new atlas upload.
  const b=await s.png(1600,16/9);
  const oldSha=await digest(await a.arrayBuffer()),newSha=await digest(await b.arrayBuffer());
  if(oldSha!==newSha)throw Error("Resize/rebind changed fixed-scene image");
  if(environmentCalls!==before)throw Error("Resize caused environment upload");
  if(receipt.studioError)throw Error(String(receipt.studioError));
  receipt.result={low,high,accepted,environmentCallsBefore:before,environmentCallsAfter:environmentCalls,oldSha,newSha};
  receipt.done=true;
  console.log("SHADOW_PROOF",JSON.stringify(receipt));
  s.dispose();
}

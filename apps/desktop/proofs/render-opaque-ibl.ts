// Actual Studio proof for grazing-angle opaque environment reflection.
// Prepare two-slab or five-control native fixtures with the companion Python
// script; select the checkpoint, then download the product PNG for A/B review.
import { Studio, start } from "../src/render/studio";
import { finishAtlas } from "../src/materials/mapping";
import { loadEnvironmentMap } from "../src/viewport/hdri";
import { projectNativeDisplayIndexV2, createNativeDisplayPagesV2 } from "../src/app/kernelReadProjectionV2";
import { digest } from "../src/tomoAsset/digest";
const receipt:Record<string,unknown>={};
Object.assign(window,{proof:receipt});
const input=document.querySelector<HTMLInputElement>("#checkpoint")!;
const canvas=document.querySelector<HTMLCanvasElement>("#tomo")!;
input.addEventListener("change",()=>{void run(input.files![0]).catch(e=>{receipt.error=String(e);console.error(e);});});
async function run(file:File){
  const archive=await file.text();receipt.sourceSha=await digest(new TextEncoder().encode(archive));
  const path="/src/api/generated/prism.js";
  const wasm=await import(/* @vite-ignore */ path);await wasm.default();
  const documentId=crypto.randomUUID();
  const rpc=(x:Record<string,unknown>)=>{
    const response=JSON.parse(wasm.session_command_v2(JSON.stringify({protocolVersion:2,documentId,...x})));
    if(response.ok!==true)throw Error(JSON.stringify(response.error));return response;
  };
  const open=rpc({op:"stage_open",archive});
  const lease={documentId,revision:open.revision};
  const index=projectNativeDisplayIndexV2(rpc({op:"read_display_index",expectedRevision:lease.revision}),lease);
  if(!index||![2,5].includes(index.roots.length))throw Error("Expected generic two-tone or five-material native fixture");
  const pages=createNativeDisplayPagesV2(index),ids=index.roots.map(r=>r.entityId);
  if(!pages.accept(rpc({op:"read_display_page",expectedRevision:lease.revision,chordTolerance:0.02,entityIds:ids,definitionObjectIds:[]}),ids))throw Error("Native page rejected");
  const view=pages.complete();if(!view||view.unavailable.length)throw Error("Native display incomplete");
  rpc({op:"close",expectedRevision:lease.revision});
  receipt.bodyCount=view.caches.length;
  const [gpu,atlas,sky]=await Promise.all([start(canvas),finishAtlas(),loadEnvironmentMap({sky:"kloppenheim_03_puresky",visible:true})]);
  const s=new Studio(canvas,gpu,()=>undefined,error=>{receipt.studioError=error;},atlas);
  cancelAnimationFrame(s.raf);s.previewEdges=false;s.sky(sky);
  s.altitude=26.119;s.azimuth=-28.26;s.ev=-.65;s.update({view,meshes:[],hidden:[]});
  s.camera.position.set(0,ids.length===2?-9:-16,ids.length===2?1.15:2);
  s.controls.target.set(0,0,0);s.mm=17.5/(Math.tan(Math.PI/6)*(16/9));s.controls.update();s.dirty=true;
  const shot=await s.png(1600,16/9);
  if(receipt.studioError)throw Error(String(receipt.studioError));
  receipt.pngSha=await digest(await shot.arrayBuffer());receipt.done=true;
  const download=document.querySelector<HTMLAnchorElement>("#download")!;
  download.href=URL.createObjectURL(shot);download.hidden=false;
  console.log("IBL_PROOF",JSON.stringify(receipt));
}

// Build the Rust kernel, then serve Vite with VITE_CANONICAL_KERNEL=1.
// Open /proofs/native-preview-outputs.html in Chromium and wait for PASS.
import * as THREE from "three";
import {createKernelSessionV2Client} from "../src/api/kernelSessionV2";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "../src/app/exactAuthoringV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "../src/app/kernelReadProjectionV2";
import {mountExactOutputsPreviewV2} from "../src/viewport/exactOutputsPreviewSceneV2";

const status=document.querySelector("output")!;
const vec=(x:number,y:number,z:number)=>({x,y,z});
const placement={origin:vec(0,0,0),x_axis:vec(1,0,0),y_axis:vec(0,1,0),normal:vec(0,0,1)};
const check=(value:unknown,message:string)=>{if(!value)throw Error(message);};

async function main(){
  const renderer=new THREE.WebGLRenderer({antialias:false});
  renderer.setSize(1024,240);
  document.body.append(renderer.domElement);
  const scene=new THREE.Scene();
  scene.add(new THREE.AmbientLight(0xffffff,2));
  const camera=new THREE.OrthographicCamera(-150,150,35,-35,.1,120);
  camera.position.set(128,0,25);camera.lookAt(128,0,0);camera.updateMatrixWorld();
  const target=new THREE.WebGLRenderTarget(1024,240);
  const messages=[];
  for(const count of [7,256]){
    const mixed=count===256;
    const client=createKernelSessionV2Client({native:false});
    let committed:KernelReadProjectionV2|undefined, current:ExactAuthoringLeaseV2|undefined;
    const controller=createExactAuthoringV2({documentId:"preview-proof-"+count,chordTolerance:.001,client,
      project:projectKernelReadReplyV2,publish(view,lease){committed=view;current=lease;return true;}});
    check((await controller.open()).kind==="published","could not open Rust WASM session");
    check((await controller.execute(current!,{type:"box",id:"source",placement,width:1,depth:1,height:1})).kind==="published","could not create native body");
    if(mixed)check((await controller.execute(current!,{type:"line",id:"line",start:vec(0,2,0),end:vec(1,2,0)})).kind==="published","could not create native curve");
    const before=current!, live=committed!, targets=[{kind:"entity",id:"source"},...(mixed?[{kind:"entity",id:"line"}]:[])];
    const outputs=Array.from({length:count},(_,i)=>({id:"array-"+i,kind:mixed&&i%2?"curve":"body"} as const));
    const edit={type:"array_batch",targets,outputs:outputs.map(({id})=>({kind:"entity",entity_id:id})),
      pattern:{kind:"linear",world_step:vec(2,0,0),copies:count/targets.length}};
    let authority=true;
    const p=await controller.previewOutputs(before,"view-proof",outputs,edit,()=>authority);
    if(p.kind!=="preview")throw Error("could not draft exact array: "+JSON.stringify(p));
    check(committed===live,"preview published the committed document prematurely");
    let ackCount=0;
    const cleanup=mountExactOutputsPreviewV2(scene,live,{lease:p.lease,projection:p.projection,rendered(ids,projection){
      check(controller.markPreviewOutputsRendered(before,p.lease,ids,projection),"invalid painter acknowledgement");
      ackCount++;
    }},()=>{});
    if(!cleanup)throw Error("could not mount all native outputs");
    const group=scene.children.find(o=>o.type==="Group")!;
    renderer.setRenderTarget(target);renderer.render(scene,camera);renderer.setRenderTarget(null);
    await Promise.resolve();
    check(ackCount===0,"offscreen rendering incorrectly acknowledged the lease");
    const last=group.children.at(-1)!;
    last.visible=false;
    renderer.render(scene,camera);await Promise.resolve();
    check(ackCount===0,"partial onscreen rendering incorrectly acknowledged the lease");
    const blocked=await controller.commitPreviewOutputs(before,p.lease);
    check(blocked.kind==="rejected"&&blocked.code==="previewNotRendered","partial preview could issue commit");
    last.visible=true;
    renderer.render(scene,camera);await Promise.resolve();
    check(ackCount===1,"full onscreen rendering did not acknowledge the lease exactly once");
    if(count===7){
      authority=false;
      const stale=await controller.commitPreviewOutputs(before,p.lease);
      check(stale.kind==="rejected"&&stale.code==="stalePreviewAuthority"&&committed===live,"same-revision stale preview reached commit");
    }else{
      const committedOutcome=await controller.commitPreviewOutputs(before,p.lease);
      check(committedOutcome.kind==="published"&&current!.revision===before.revision+1,"native commit was not one edit");
      check(committed!.caches.length+(committed!.curveCaches?.length??0)===targets.length+count,"native commit mismatch");
      check((await controller.execute(current!,{type:"undo"})).kind==="published","native undo failed");
      check(committed!.caches.length+(committed!.curveCaches?.length??0)===targets.length,"native undo did not restore the whole batch");
    }
    cleanup();client.dispose();
    messages.push(`${count} exact outputs: offscreen/partial refusal, full draw and ${count===7?"stale cancellation":"atomic commit/undo"}`);
  }
  target.dispose();renderer.dispose();
  status.textContent="PASS: "+messages.join("; ");
}

void main().catch(error=>{status.textContent="FAIL: "+String(error);console.error(error);});

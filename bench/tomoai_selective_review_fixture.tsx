// Browser QA only: production React panel, native ghost presenter and detached
// review pointer routing. Geometry, staging tokens and Apply receipts are
// synthetic host fixture data, not an executing TOMO3D/TOMOAI kernel or provider.
// The Python runner temporarily copies this entry next to desktop/src.
import React,{useEffect,useRef} from "react";
import {createRoot} from "react-dom/client";
import * as THREE from "three";
import {NativeTomoAIPanel,useNativeTomoAI,type NativeTomoAIHost,type AgentRunStatus} from "./src/components/NativeTomoAIPanel";
import {reviewRoots,type ReviewRoot,type ReviewRoots} from "./src/app/nativeTomoAiRootReview";
import type {NativeBatchGhostV2} from "./src/viewport/nativeBatchGhostV2";
import {mountNativeBatchGhostV2} from "./src/viewport/nativeBatchGhostV2";
import {bindNativeReviewPointer} from "./src/viewport/nativeTomoAiReviewPicking";
const rows:ReviewRoot[]=[{id:"root-wall",entityId:"wall",kind:"object",name:"Wall"},{id:"root-column",entityId:"column",kind:"object",name:"Column"}];
let serial=0,ack=false,log:string[]=[],status:AgentRunStatus={id:"fixture-run",state:"preview",message:"Native fixture",previewAvailable:true};(window as any).reviewLog=log;
const lease={documentId:"fixture",revision:1};
const mesh=(id:string,x:number)=>({bodyId:id,placement:{origin:{x,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[[0,0,0],[1,0,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]});
const host:NativeTomoAIHost={start:async()=>status,poll:async()=>status,cancel:async()=>({...status,state:"cancelled"}),sourceMatches:()=>true,preview:async(_id,roots=reviewRoots(rows,()=>true))=>{
  ack=false;const reviewId="fixture-"+(++serial),ghost:NativeBatchGhostV2={lease,bodies:[...(roots.rootObjectIds.includes("root-wall")?[mesh("wall",0)]:[]),...(roots.rootObjectIds.includes("root-column")?[mesh("column",2)]:[])],curves:[],points:[]};
  log.push("stage:"+reviewId+":"+roots.rootObjectIds.join(","));
  return status={...status,applyAvailable:false,appendReview:{id:reviewId,rows,roots},viewportPreview:ghost.bodies.length?ghost:undefined};
},acknowledgeReview:async(_id,token)=>{if(status.appendReview?.id!==token)throw Error("stale");log.push("paint:"+token);ack=true;status={...status,applyAvailable:true};return true;},apply:async()=>{if(!ack)throw Error("No real paint");log.push("apply:"+status.appendReview!.roots.rootObjectIds.join(","));return status={id:status.id,state:"completed",nativeRevision:2,message:"Fixture applied"};},discard:async()=>({...status,state:"cancelled"})};
const project={};
function Demo(){
  const c=useNativeTomoAI(project,host,0),canvas=useRef<HTMLDivElement>(null),scene=useRef<THREE.Scene>(),group=useRef<THREE.Group>(),renderer=useRef<THREE.WebGLRenderer>();
  useEffect(()=>{c.state.status=status;c.setPrompt("");
    const r=new THREE.WebGLRenderer({antialias:false}),s=new THREE.Scene(),g=new THREE.Group(),camera=new THREE.OrthographicCamera(-1,4,2,-1,.1,20);
    camera.position.set(0,0,8);camera.lookAt(0,0,0);camera.updateMatrixWorld();r.setSize(500,300);s.add(g,new THREE.AmbientLight(0xffffff,2));canvas.current!.appendChild(r.domElement);scene.current=s;group.current=g;renderer.current=r;
    const hostPort:any={exactBinding:{current:{view:lease}},sessionRef:{current:null},rendererRef:{current:r},pointerOwner:{mode:"idle"},paneAtClient:()=> "Top",containerSize:()=>({w:500,h:300}),paneRectForPreset:()=>({left:0,top:0,width:500,height:300}),panesRef:{current:new Map([["Top",{camera,target:new THREE.Vector3()}]])},setMarquee:()=>{},modelRayAt:(x:number,y:number)=>{const b=r.domElement.getBoundingClientRect(),ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2((x-b.left)/500*2-1,1-(y-b.top)/300*2),camera);return ray;}};
    const review=bindNativeReviewPointer(hostPort,canvas.current!);const down=(e:PointerEvent)=>review.down(e),move=(e:PointerEvent)=>review.move(e),up=(e:PointerEvent)=>review.up(e);
    canvas.current!.addEventListener("pointerdown",down,true);window.addEventListener("pointermove",move);window.addEventListener("pointerup",up);let frame:number;const render=()=>{r.render(s,camera);frame=requestAnimationFrame(render)};render();
    return()=>{cancelAnimationFrame(frame);r.dispose();canvas.current?.removeEventListener("pointerdown",down,true);window.removeEventListener("pointermove",move);window.removeEventListener("pointerup",up);};
  },[]);
  useEffect(()=>{if(!c.viewportGhost||!group.current)return;const mounted=mountNativeBatchGhostV2(group.current,c.viewportGhost,null);return()=>mounted?.dispose();},[c.viewportGhost]);
  return <main style={{display:"flex",gap:16}}><div ref={canvas} style={{width:500,height:300}}/><div style={{width:600}}><NativeTomoAIPanel conversation={c} language="en"/></div></main>;
}
createRoot(document.getElementById("root")!).render(<Demo/>);

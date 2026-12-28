// Browser QA: actual useNativeTomoAIHost, committed inspection picks and
// Three ghost paint. Only the Tauri IPC responses/commit sink are synthetic.
import React,{useEffect,useRef,useState} from "react";
import {createRoot} from "react-dom/client";
import * as THREE from "three";
import {useNativeTomoAIHost} from "./src/app/useNativeTomoAIHost";
import {createExactInteractionSelectionV2} from "./src/app/exactInteractionSelectionV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./src/app/kernelReadProjectionV2";
import {buildKernelViewportResidentV2} from "./src/app/kernelViewportV2";
import {mountNativeBatchGhostV2,type NativeBatchGhostV2} from "./src/viewport/nativeBatchGhostV2";
import type {AgentRunStatus,AgentSettings} from "./src/components/NativeTomoAIPanel";
import type {TomoAiApplySource} from "./src/api/kernelSessionV2";
import type {ReviewRoots} from "./src/app/nativeTomoAiRootReview";

const p=(x:number,y:number,z:number)=>({x,y,z});
const placement=(x:number)=>({origin:p(x,0,0),x_axis:p(1,0,0),y_axis:p(0,1,0),normal:p(0,0,1)});
const shape=(entityId:string,x:number)=>({entityId,display:{kind:"body",status:"ready",placement:placement(x),positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],triangleFaceIds:["f"],edges:[[0,0,0],[1,0,0]],edgeSegmentIds:["e"]}});
const object=(id:string)=>({id,name:id,entityId:id,owner:{kind:"model"},mode:"normal",layer:"layer",material:null,material_source:"layer"});
const graph=(ids:string[])=>({status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],materials:[],groups:[],
  layers:[{id:"layer",name:"Main",parent:null,material:null,color:[1,2,3,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}],definitions:[],objects:ids.map(object),instances:[],definitionViews:[]});
const wire=(revision:number,views:ReturnType<typeof shape>[],documentGraph?:unknown)=>({protocolVersion:2,ok:true,documentId:"scope-doc",revision,result:{op:"read",undoDepth:2,redoDepth:0,views,...(documentGraph===undefined?{}:{documentGraph})}});
const current=(revision:number)=>projectKernelReadReplyV2(wire(revision,[shape("existing-a",0),shape("existing-b",2)]),{documentId:"scope-doc",revision})!;
type MockRun={id:string;source:TomoAiApplySource;token?:string;painted:boolean};
let revision=4,serial=0,runSerial=0;
const runs=new Map<string,MockRun>(),messages:{command:string;args:any}[]=[],applied:{id:string;source:TomoAiApplySource}[]=[];
const clone=<T,>(v:T)=>JSON.parse(JSON.stringify(v)) as T;
const same=(a:unknown,b:unknown)=>JSON.stringify(a)===JSON.stringify(b);
const status=(run:MockRun):AgentRunStatus=>({id:run.id,state:"preview",message:"Synthetic review",previewAvailable:true,applyAvailable:run.painted});
(window as any).__TAURI_INTERNALS__={invoke:async(command:string,args:any)=>{
  messages.push({command,args:clone(args)});
  if(command==="tomoai_desktop_config")return {configured:true,currentDocumentApplySupported:true,selectedEditSupported:true};
  if(command==="tomoai_desktop_start"){
    const run={id:"scope-run-"+(++runSerial),source:clone<TomoAiApplySource>(args.request.source),painted:false};runs.set(run.id,run);return status(run);
  }
  const run=runs.get(args.id);if(!run)throw Error("Unknown synthetic run");
  if(command==="tomoai_desktop_status")return status(run);
  if(command!=="tomoai_desktop_preview")throw Error("Unexpected IPC "+command);
  if(run.source.revision!==revision)throw Error("Native revision expired");
  if(run.source.selectionVersion!==undefined){
    if(args.review!==null)throw Error("Selected edit received append review argument");
    run.painted=true;
    return {applyAvailable:true,viewportPreview:{read:wire(revision,[shape(run.source.selectionIds[0],0)],null),addedRootObjectIds:[],addedRootInstanceIds:[],editedLooseEntityIds:run.source.selectionIds}};
  }
  const request=args.review;
  if(!same(run.source,request.source))throw Error("Project review changed the original source pin");
  if(request.reviewId&&request.reviewId!==run.token)throw Error("Stale synthetic token");
  if(request.painted){run.painted=true;return {reviewId:run.token,applyAvailable:true};}
  run.token="scope-review-"+(++serial);run.painted=false;
  const ids=request.roots?.rootObjectIds??["new-a","new-b"];
  return {reviewId:run.token,applyAvailable:false,...(ids.length?{viewportPreview:{read:wire(revision,ids.map((id:string)=>shape(id,id==="new-a"?3.5:4.5)),graph(ids)),addedRootObjectIds:ids,addedRootInstanceIds:[]}}:{})};
}};
const picks=createExactInteractionSelectionV2(),plane={version:2};
function Demo(){
 const [view,setView]=useState(current(revision)),viewRef=useRef<KernelReadProjectionV2>(view);viewRef.current=view;
 const read=useRef(()=>viewRef.current).current;
 const [ghost,setGhost]=useState<NativeBatchGhostV2>(),group=useRef<THREE.Group>(),camera=useRef<THREE.OrthographicCamera>(),canvas=useRef<HTMLDivElement>(null);
 const [planeVersion,setPlaneVersion]=useState(plane.version),[run,setRun]=useState<string>(),[result,setResult]=useState<AgentRunStatus>();
 const {host}=useNativeTomoAIHost(true,read,picks,async()=>{},async(id,source)=>{
   const owner=[...runs.values()].find(row=>row.id===id||row.token===id);
   if(!owner||!owner.painted||!same(owner.source,source)||source.revision!==revision)throw Error("Apply crossed the original pin");
   applied.push({id,source:clone(source)});
 },()=>plane.version);
 const hostRef=useRef(host);hostRef.current=host;
 useEffect(()=>{
   const r=new THREE.WebGLRenderer({antialias:false}),scene=new THREE.Scene(),g=new THREE.Group(),c=new THREE.OrthographicCamera(-1,6,2,-1,.1,30);
   c.position.set(0,0,10);c.lookAt(0,0,0);c.updateMatrixWorld();r.setSize(700,300);camera.current=c;group.current=g;
   scene.add(g,new THREE.AmbientLight(0xffffff,2));canvas.current!.appendChild(r.domElement);
   const mat=new THREE.MeshStandardMaterial({side:THREE.DoubleSide}),wire=new THREE.LineBasicMaterial();
   const residents=viewRef.current.caches.map(cache=>buildKernelViewportResidentV2(cache,mat,wire)!);
   residents.forEach(row=>scene.add(row.root));
   const click=(event:MouseEvent)=>{const rect=r.domElement.getBoundingClientRect(),ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2((event.clientX-rect.left)/700*2-1,1-(event.clientY-rect.top)/300*2),c);
     const hit=ray.intersectObjects(residents.map(row=>row.surface),false)[0];const row=residents.find(row=>row.surface===hit?.object);if(row)picks.body(viewRef.current,{intent:"body",pick:{documentId:viewRef.current.documentId,revision:viewRef.current.revision,bodyId:row.cache.bodyId,kind:"face",id:"f"}});
   };
   r.domElement.addEventListener("click",click);let frame:number;const draw=()=>{r.render(scene,c);frame=requestAnimationFrame(draw)};draw();
   return()=>{cancelAnimationFrame(frame);r.domElement.removeEventListener("click",click);residents.forEach(row=>row.dispose());mat.dispose();wire.dispose();r.dispose();};
 },[]);
 useEffect(()=>{if(!ghost||!group.current)return;const mounted=mountNativeBatchGhostV2(group.current,ghost,null);return()=>mounted?.dispose();},[ghost]);
 const settings=(scope:"project"|"selection"):AgentSettings=>({mode:"quick",scope,builder:"fixture",supervisor:"",totalTokens:1000,grants:{text:true,images:false,derivedText:false,publicResearch:false,supervisorReview:false}});
 const qa={ready:!!host,scope:()=>run?hostRef.current?.sourceMatches?.(run):undefined,current:()=>({revision:viewRef.current.revision,pickVersion:picks.version,planeVersion,camera:camera.current?.position.toArray(),picks:picks.get().body?.pick.bodyId,result,run,messages,applied}),
   async start(scope:"project"|"selection"){const started=await hostRef.current!.start({prompt:"Synthetic source scope",settings:settings(scope),attachments:[]});setRun(started.id);setResult(started);return started.id;},
   async preview(id:string,roots?:ReviewRoots){const next=await hostRef.current!.preview!(id,roots);const reviewId=next.appendReview?.id;
     if(next.viewportPreview)setGhost({...next.viewportPreview,rendered:()=>{if(reviewId)void hostRef.current!.acknowledgeReview!(id,reviewId).then(ok=>{if(ok)setResult({...next,applyAvailable:true});});}});
     else setGhost(undefined);setResult(next);return reviewId;
   },
   async poll(id:string){return hostRef.current!.poll(id);},
   async apply(id:string){try{return {ok:true,status:await hostRef.current!.apply!(id)}}catch(error){return {ok:false,message:String(error)};}},
 };
 (window as any).scopeQa=qa;
 return <main><div ref={canvas}/><button onClick={()=>{++plane.version;setPlaneVersion(plane.version);}}>Change workplane</button>
   <button onClick={()=>{camera.current!.position.z+=3;camera.current!.updateMatrixWorld(true);}}>Inspect camera</button>
   <button onClick={()=>{revision++;setView(current(revision));setGhost(undefined);}}>Advance native revision</button></main>;
}
createRoot(document.getElementById("root")!).render(<Demo/>);

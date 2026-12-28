// Copied to the dev root by tomoai_stage_viewport_browser.py.
// The binary response is a deterministic local protocol fixture. Real
// production Worker, React, exact picking and Three render paths are used;
// this does not start an external model or impersonate WebView2/Windows.
import React,{useEffect,useMemo,useRef,useState} from "react";
import {createRoot} from "react-dom/client";
import * as THREE from "three";
import {OrbitControls} from "three/examples/jsm/controls/OrbitControls.js";
import {KernelReadDisplay,type KernelViewportV2Binding} from "./src/viewport/kernelReadDisplay";
import {createQuadFrameGate} from "./src/viewport/quadFrameGate";
import {useKernelViewportPresentation} from "./src/viewport/useKernelViewportPresentation";
import {createExactInteractionSelectionV2} from "./src/app/exactInteractionSelectionV2";
import {projectKernelReadReplyV2} from "./src/app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "./src/app/kernelViewportV2";
import {useNativeTomoAIHost} from "./src/app/useNativeTomoAIHost";
import {useNativeTomoAI,NativeTomoAIPanel} from "./src/components/NativeTomoAIPanel";
import {applyExactLayerPanelActionV2} from "./src/app/exactDocumentEditV2";
import {readNativeTomoAiInspection} from "./src/app/nativeTomoAiInspectionV2";
const source={documentId:"qa-live",revision:37},project={};
const p=(x:number,y:number,z:number)=>({x,y,z});
const placement={origin:p(0,0,0),x_axis:p(1,0,0),y_axis:p(0,1,0),normal:p(0,0,1)};
const body=(id:string)=>({entityId:id,display:{kind:"body",status:"ready",placement,
   positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
   triangleFaceIds:["f"],edges:[[0,0,0],[1,0,0]],edgeSegmentIds:["e"]}});
const style={layer:"layer",material:null,material_source:"layer"};
const inst=(i:number)=>{const x=3+(i%40)*.55,y=Math.floor(i/40)*.55;
  const t=[[.25,0,0,x],[0,.25,0,y],[0,0,.25,0],[0,0,0,1]];
  return {...style,id:"root-"+i,name:"root-"+i,owner:{kind:"model"},mode:"normal",definition:"def",native_transform:t,metre_transform:t};};
const common={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],materials:[],
  layers:[{id:"layer",name:"Walls",parent:null,material:null,color:[8,135,184,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}]};
const initial=projectKernelReadReplyV2({...source,protocolVersion:2,ok:true,result:{op:"read",undoDepth:2,redoDepth:0,views:[body("live-wall")],
   documentGraph:{...common,groups:[],instances:[],definitions:[],definitionViews:[],
     objects:[{...style,id:"live-wall-object",name:"Existing wall",entityId:"live-wall",owner:{kind:"model"},mode:"normal"}]}}},source)!;
let current=initial,phase=1,done=false,viewportCalls:any[]=[];
function status(){return {id:"qa-run",state:done?"cancelled":"running",message:"Local protocol fixture",
  progressiveProgress:{phase:"floor_review",sequence:phase,preview_sha256:phase.toString(16).repeat(64),preview_revision:phase,current_review:"pending"}};}
(window as any).__TAURI_INTERNALS__={invoke:async(name:string,args:any)=>{
  if(name==="tomoai_desktop_config")return {configured:true,currentDocumentApplySupported:false};
  if(name==="tomoai_desktop_start"||name==="tomoai_desktop_status")return status();
  if(name==="tomoai_desktop_cancel"){done=true;return status();}
  if(name==="tomoai_desktop_progress_viewport"){
    const n=args.sequence===1?128:1500;
    const graph={...common,groups:[{id:"floor",name:"Pending floor",members:["root-"+(n-1)]}],
      definitions:[{id:"def",name:"Post",description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
      objects:[{...style,id:"member",name:"Post",owner:{kind:"definition",id:"def"},mode:"definition_member",entityId:"post"}],
      instances:Array.from({length:n},(_,i)=>inst(i)),definitionViews:[{objectId:"member",definitionId:"def",view:body("post")}]};
    let viewport:any={pendingGroupId:"floor",read:{protocolVersion:2,ok:true,documentId:"tomoai-isolated-progress",revision:args.sequence,
      result:{op:"read",undoDepth:2,redoDepth:0,views:[],documentGraph:graph}}};
    if(args.baseSequence===1&&args.sequence===2){
      const {groups,instances,layers,materials,objects,definitions,definitionViews,...rest}=graph;
      viewport={...viewport,read:{...viewport.read,result:{...viewport.read.result,views:null,documentGraph:rest}},
        graphDelta:{baseSequence:1,tables:{instances:{upsert:instances.slice(128),removed:[]},groups:{upsert:groups,removed:[]}}}};
    }
    const bytes=new TextEncoder().encode(JSON.stringify({schema:"tomoai.staged-native-viewport/1",runId:"qa-run",source,sequence:args.sequence,
      previewSha256:args.sha256,checkpointSha256:args.sha256,revision:args.sequence,projectWriteAuthorized:false,viewport}));
    viewportCalls.push({sequence:args.sequence,base:args.baseSequence,bytes:bytes.byteLength});
    await new Promise(r=>setTimeout(r,200));
    return bytes.buffer;
  }
  throw Error("Unexpected fixture command "+name);
}};
const picks=createExactInteractionSelectionV2();
const live=()=>current;
const ensure=async()=>{},apply=async()=>{},plane=()=>0;
const display=new KernelReadDisplay(),frames=createQuadFrameGate();
const scene=new THREE.Scene();scene.background=new THREE.Color(0x282d38);scene.add(display.group,new THREE.HemisphereLight(0xffffff,0x888999,2.5));
const camera=new THREE.PerspectiveCamera(49,680/480,.01,500);camera.position.set(10,-11,22);camera.up.set(0,0,1);camera.lookAt(0,0,0);
const counts=()=>{const all:Record<string,number>={};display.group.getObjectByName("exact-native-agent-progress")?.traverse(o=>{
   if(o instanceof THREE.InstancedMesh){const shard=o.parent?.parent?.parent?.name??"";all[shard]=(all[shard]??0)+o.count;}
 });return all;};
const ids=new WeakMap<object,number>();let identity=0,renders=0,clicks=0;
function stageDrawIdentity(){
  const stage=display.group.getObjectByName("agent-stage:added:0");
  let buffer:THREE.InstancedBufferAttribute|undefined;
  stage?.traverse(o=>{if(o instanceof THREE.InstancedMesh)buffer=o.instanceMatrix;});
  if(!buffer)return null;
  if(!ids.has(buffer))ids.set(buffer,++identity);
  return ids.get(buffer);
}
function pendingMeshes(){
  let count=0;
  display.group.getObjectByName("agent-stage:pending:0")?.traverse(o=>{if(o instanceof THREE.Mesh&&o.visible)count++;});
  return count;
}
function QA(){
  const [v,setView]=useState(initial),[number,clicked]=useState(0);
  const r=useRef<HTMLDivElement>(null),kernelDisplayRef=useRef(display),kernelBinding=useRef(undefined),exactBinding=useRef<KernelViewportV2Binding>();
  const {host}=useNativeTomoAIHost(true,live,picks,ensure,apply,plane),c=useNativeTomoAI(project,host,number);
  const binding=useMemo(()=>({...bindKernelViewportV2(v,live),nativePreview:c.viewportGhost,picked:(pick:any)=>picks.body(v,{intent:"body",pick})}),[v,c.viewportGhost]);
  useKernelViewportPresentation({kernelRead:undefined,sceneVisibility:undefined,kernelViewportV2:binding,displayMode:"shaded",
    exactSelectionV2:undefined,exactSubObjectsV2:undefined,exactMarqueeSelectionV2:undefined,exactSelectionIntentV2:undefined,
    kernelBinding,exactBinding,kernelDisplayRef,quadFrames:frames});
  useEffect(()=>{(window as any).qa={advance:()=>{phase=2;},newRevision:()=>{current={...current,revision:38};setView(current);},
    metrics:()=>({revision:current.revision,undo:current.undoDepth,phase:c.state.viewedStage?.nativeStage.sequence,
      rendered:c.state.viewportRendered,conflict:c.liveConflict,staged:!!c.viewportGhost,counts:counts(),calls:viewportCalls,clicks,renders,
      camera:camera.position.toArray(),layer:readNativeTomoAiInspection()?.byId.layer,
      firstBuffer:stageDrawIdentity(),pendingMeshes:pendingMeshes()}),
    pixel:()=>{const world=new THREE.Vector3(.2,.2,0).project(camera),rect=r.current!.getBoundingClientRect();return [rect.left+(world.x+1)*340,rect.top+(1-world.y)*240];}};
  });
  useEffect(()=>{
    const render=new THREE.WebGLRenderer();render.setSize(680,480);
    r.current!.append(render.domElement);
    const controls=new OrbitControls(camera,render.domElement);controls.mouseButtons={LEFT:undefined,MIDDLE:THREE.MOUSE.PAN,RIGHT:THREE.MOUSE.ROTATE};controls.update();
    render.domElement.addEventListener("contextmenu",e=>e.preventDefault());
    const invalidate=()=>frames.invalidate();controls.addEventListener("change",invalidate);
    const unlisten=frames.listen(render.domElement);
    let frame=0;const animate=(t:number)=>{frame=requestAnimationFrame(animate);controls.update();if(frames.take(t,false)!=="skip"){render.render(scene,camera);renders++;}};frame=requestAnimationFrame(animate);
    const select=(e:MouseEvent)=>{
      if(e.button!==0)return;
      const b=render.domElement.getBoundingClientRect(),ray=new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(2*(e.clientX-b.x)/b.width-1,1-2*(e.clientY-b.y)/b.height),camera);
      const owner=exactBinding.current;
      if(!owner)return;
      const hit=display.pickV2(owner,ray,camera,[],true,0);
      if(hit?.pick){picks.body(current,{intent:"body",pick:hit.pick});clicked(++clicks);}
    };
    render.domElement.addEventListener("click",select);
    return()=>{unlisten();cancelAnimationFrame(frame);controls.dispose();render.dispose();render.domElement.remove();};
  },[]);
  return <><div ref={r} id="stage-canvas" style={{width:680,height:480}}/><p id="read-status">Selected {number}</p>
    <button id="toggle-layer" onClick={()=>applyExactLayerPanelActionV2({view:live,owner:()=>{throw Error("native write forbidden in QA");},session:()=>project},{kind:"visibility",name:"Walls",value:false},()=>{})}>Toggle layer visibility</button>
    <NativeTomoAIPanel conversation={c} language="en"/></>;
}
createRoot(document.getElementById("root")!).render(<QA/>);

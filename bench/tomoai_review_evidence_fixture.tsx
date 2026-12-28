// Browser QA only: real production viewport presentation/camera rig,
// reference-plane renderer, floor binding forms and in-memory reference
// metadata. CAD linework and conflict notices are synthetic native-shaped
// receipts. No file parser, Tauri, provider, project storage or B-Rep execution.
// The Python runner temporarily copies this entry next to desktop/src.
import React,{useEffect,useLayoutEffect,useRef,useState} from "react";
import {createRoot} from "react-dom/client";
import * as THREE from "three";
import {NativeTomoAIDesignNotices,type DesignConfirmationNotice} from "./src/components/NativeTomoAIDesignNotices";
import {NativeCadFloorOverlayBinding} from "./src/components/NativeCadFloorOverlayBinding";
import {NativeFloorUnderlayList} from "./src/components/NativeDwgFloorBinding";
import {useDwgFloorUnderlays} from "./src/app/useDwgFloorUnderlays";
import {useKernelViewportPresentation} from "./src/viewport/useKernelViewportPresentation";
import {nativeTomoAiReviewEvidence} from "./src/viewport/nativeTomoAiReviewEvidence";
import {createViewportSceneResources} from "./src/viewport/viewportSceneResources";
import {useViewportCameraRig} from "./src/viewport/useViewportCameraRig";
import {createPaneCameras} from "./src/viewport/cameraController";
import {KernelReadDisplay} from "./src/viewport/kernelReadDisplay";
import {createQuadFrameGate} from "./src/viewport/quadFrameGate";
import {createReferencePlanes} from "./src/viewport/referencePlanes";
import {validateDwgOverlay,type NativeDwgOverlay} from "./src/viewport/nativeDwgReferenceOverlay";
import type {ReferenceImage} from "./src/core/referenceImage";
const pin="a".repeat(64),project={},lease={documentId:"evidence-doc",revision:4};
const notices:DesignConfirmationNotice[]=[{kind:"source_design_conflict",source_sha256:pin,confirmation_required:true,conflict:{level_id:"L2",examples:[{kind:"material_overlap",current:{instance:"Proposed",bounds_mm:[[2000,1000,3000],[3000,2000,4000]]},accepted:{instance:"Accepted",bounds_mm:[[2400,1300,2500],[3600,2400,3200]]}}]}}];
const f32=(values:number[])=>btoa(String.fromCharCode(...new Uint8Array(new Float32Array(values).buffer)));
function drawing(kind:"dxf"|"dwg",id:string,hash:string):NativeDwgOverlay{
 return validateDwgOverlay({schema:"tomoai.native-dwg-reference-overlay/1",attachment_id:id,source_kind:kind,source_sha256:hash,source_units:"Meters",physical_scale_verified:false,unitless_display_only:false,display_scale:1,source_bounds_xy:[0,0,10,10],raw_origin_xy:[0,0],projection:"native_visible_source_xy",groups:[
  {source_layer:"WALL",rgb:[30,160,220],segment_count:1,positions_f32le_base64:f32([1,1,0,8,1,0])},
  {source_layer:"GRID",rgb:[150,60,20],segment_count:1,positions_f32le_base64:f32([1,2,0,8,8,0])}
 ],segment_count:2,native_display_curve_count:2,native_display_mesh_count:0,source_layer_count:2,source_block_definition_count:0,decoded_annotation_count:0,text_glyphs_rendered:false,source_unchanged:true,provider_calls:0,project_writes:0},id,hash,kind);
}
const a=drawing("dxf","arch",pin),b=drawing("dwg","service","b".repeat(64)),r=<T,>(current:T)=>({current});
const rowsData=(rows:ReferenceImage[])=>rows.map(x=>({id:x.id,name:x.name,visible:x.visible,opacity:x.opacity,origin:x.origin,sheet:x.dwgFloorBinding!.sheetId,source:x.dwgFloorBinding!.sourceSha256,verified:x.dwgFloorBinding!.measurementVerified}));
function Fixture(){
 const [resources]=useState(createViewportSceneResources),[gate]=useState(createQuadFrameGate),[view,setView]=useState({...lease,caches:[],unavailable:[],undoDepth:0,redoDepth:0}),[images,setImages]=useState<ReferenceImage[]>([]);
 const imagesRef=useRef(images);imagesRef.current=images;
 const host=useRef<HTMLDivElement>(null),[selection]=useState(()=>r(["existing-sentinel"])),exactBinding=useRef<any>(),kernelBinding=useRef<any>();
 const [ports]=useState(()=>({layoutRef:r("single"),cameraPresetRef:r("perspective"),activePaneRef:r("perspective"),setActivePane:()=>{},isControlsBusy:()=>false,gfxQualityRef:r({}),exactBinding,selectedRef:selection,selectedCurveRef:r([]),cadRenderInputs:r({})} as any));
 const rig=useViewportCameraRig(resources,ports);
 const port=useDwgFloorUnderlays(project,images,()=>imagesRef.current,next=>{imagesRef.current=next;setImages(next);return true;},image=>{const pane=resources.panesRef.current.get("perspective")!;rig.fitPaneToBox(pane,new THREE.Box3(new THREE.Vector3(image.origin.x-image.width/2,image.origin.y-image.height/2,image.origin.z),new THREE.Vector3(image.origin.x+image.width/2,image.origin.y+image.height/2,image.origin.z)),false)},()=>{});
 const painted=useRef(new Set<string>());
 useLayoutEffect(()=>{
   const box=host.current!,renderer=new THREE.WebGLRenderer({antialias:false,preserveDrawingBuffer:true}),scene=new THREE.Scene();renderer.setSize(600,420);box.appendChild(renderer.domElement);
   const display=new KernelReadDisplay(gate.invalidate);scene.add(display.group);resources.canvasWrapRef.current=box;resources.rendererRef.current=renderer;resources.sceneRef.current=scene;resources.kernelDisplayRef.current=display;
   resources.panesRef.current=createPaneCameras(renderer.domElement,600/420);const pane=resources.panesRef.current.get("perspective")!;pane.controls.addEventListener("change",gate.invalidate);
   resources.referencePlanesRef.current=createReferencePlanes(scene,gate.invalidate);
   let frame:number;const draw=()=>{const group=display.group.getObjectByName("Nominal native review evidence (read-only)");for(const child of group?.children??[])child.onAfterRender=()=>painted.current.add(child.name);
   if(gate.take(performance.now(),false)!=="skip")renderer.render(scene,pane.camera);frame=requestAnimationFrame(draw)};draw();
   return()=>{cancelAnimationFrame(frame);resources.referencePlanesRef.current?.dispose();display.dispose();renderer.dispose();};
 },[]);
 const binding={view} as any;
 useKernelViewportPresentation({kernelViewportV2:binding,kernelBinding,exactBinding,kernelDisplayRef:resources.kernelDisplayRef,quadFrames:gate,displayMode:"shaded"} as any);
 useEffect(()=>{resources.referencePlanesRef.current?.update(images);gate.invalidate()},[images]);
 useEffect(()=>{nativeTomoAiReviewEvidence.publish("run-fixture",lease,notices);return()=>nativeTomoAiReviewEvidence.clear("run-fixture")},[]);
 (window as any).inspectFixture=()=>({markers:resources.kernelDisplayRef.current?.group.getObjectByName("Nominal native review evidence (read-only)")?.children.map(x=>x.name)??[],painted:[...painted.current],target:resources.panesRef.current.get("perspective")?.controls.target.toArray(),rows:rowsData(imagesRef.current),selected:selection.current});
 return <main><div ref={host} style={{width:600,height:420}}/><button onClick={()=>{nativeTomoAiReviewEvidence.clearStale({...lease,revision:5});setView({...view,revision:5});}}>Switch revision</button>
 <NativeTomoAIDesignNotices notices={notices} language="en" onLocate={m=>nativeTomoAiReviewEvidence.locate("run-fixture",view,m)}/>
 <section aria-label="Architect layer"><NativeCadFloorOverlayBinding source={a} sourceName="architecture.dxf" layer="WALL" port={port} language="en"/></section>
 <section aria-label="Services layer"><NativeCadFloorOverlayBinding source={b} sourceName="services.dwg" layer="GRID" port={port} language="en"/></section>
 <NativeFloorUnderlayList port={port} language="en"/>
 </main>;
}
createRoot(document.getElementById("root")!).render(<Fixture/>)

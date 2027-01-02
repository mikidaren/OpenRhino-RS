import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {pickKernelAt,type KernelPickHost} from "./viewportPickController";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {bindExactSubobjectEditV2} from "../app/exactSubobjectEditV2";
import {acceptWorkbenchMarqueeV2} from "../app/useExactWorkbenchV2";
import {createExactInteractionSelectionV2,ownsExactOrganizationOccurrencesV2} from "../app/exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "../app/exactBatchTargetsV2";
const lease={documentId:"clipped-pointer",revision:4};
const pose=(x=0,z=0)=>({origin:{x,y:0,z},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}});
const matrix=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
const body=(bodyId:string,x:number,z=0)=>({bodyId,placement:pose(x,z),positions:[[0,0,0],[1,0,0],[0,1,0]] as const,
 normals:[[0,0,1],[0,0,1],[0,0,1]] as const,indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]});
const curve=(entityId:string,x:number)=>({entityId,representation:"line" as const,placement:pose(x),positions:[[0,0,0],[1,0,0]] as const});
const layer={id:"normal",name:"Normal",parent:null,visible:true,locked:false,material:null,color:[37,67,97,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0,expanded:true};
const style={name:"Member",mode:"normal" as const,layer:layer.id,material:null,material_source:"layer" as const};
function fixture(){
 const view:KernelReadProjectionV2={...lease,caches:[body("body",0),body("locked",3)],curveCaches:[curve("curve",7)],pointCaches:[{entityId:"point",point:{x:5,y:0,z:0}}],undoDepth:0,redoDepth:0,unavailable:[],
  documentGraph:{status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],layers:[layer,{...layer,id:"protected",locked:true}],
  definitions:[{id:"unit",name:"Unit",description:"",url:"",url_tag:"",units:0,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
  instances:[{...style,id:"occurrence",owner:{kind:"model"},definition:"unit",native_transform:matrix(9),metre_transform:matrix(9)},{...style,id:"occurrence2",owner:{kind:"model"},definition:"unit",native_transform:matrix(10.5),metre_transform:matrix(10.5)}],
  objects:[...["body","locked","curve","point"].map(id=>({...style,id:"obj-"+id,owner:{kind:"model" as const},entityId:id,...(id==="locked"?{layer:"protected"}:{})})),{...style,id:"member",owner:{kind:"definition",id:"unit"},mode:"definition_member",entityId:"native-line"}],
  definitionViews:[{objectId:"member",cache:curve("native-line",0)}],groups:[]}};
 const display=new KernelReadDisplay(),scene=new THREE.Scene(),picks=createExactInteractionSelectionV2();scene.add(display.group);display.sync(undefined,view);scene.updateMatrixWorld(true);
 const bound=bindKernelViewportV2(view,()=>lease);
 const binding={...bound,...bindExactSubobjectEditV2(bound,()=>lease),picked:vi.fn(),blocked:vi.fn(),curve:{readLease:()=>lease,picked:vi.fn()}};
 const camera=new THREE.OrthographicCamera(-12,12,12,-12,.1,100);camera.position.z=10;camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
 const canvas=new EventTarget(),ray=new THREE.Raycaster(),ordinary:THREE.Object3D[]=[];
 const host:KernelPickHost={exact:binding,pane:{camera,target:new THREE.Vector3()},display,canvas,interactive:null,
   wholeSelection:(hits,mode)=>{acceptWorkbenchMarqueeV2(binding,lease,view,picks,hits,mode);},subDPostSelect:null,hasPreview:false,lockedCurves:[],lockedBodies:[],
   modelRayAt:()=>ray,ordinary:()=>ordinary,paneHeight:()=>1200,paneAtClient:()=>"top",pickCameraKey:()=>"key",allows:()=>true};
 const click=(x:number,y:number,shift=false,ctrl=false,intent:"body"|"subObject"="body")=>{
   ray.setFromCamera(new THREE.Vector2(x/12,y/12),camera);
   return pickKernelAt(host,{target:canvas,clientX:x,clientY:y,altKey:false,ctrlKey:ctrl,metaKey:false,shiftKey:shift},
    {pane:"top",interactionProfile:"rhino",sessionAtDown:null,ctrlKey:ctrl,shiftKey:shift,exactViewAtDown:view,pickReuse:{cameraKey:"key"}},intent);
 };
 const ids=()=>resolveExactBatchSelectionV2(picks.get(),binding)?.targets.map(t=>t.id).sort()??[];
 return {display,binding,picks,ordinary,click,ids,clip:(x:number)=>display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-x)])};
}
describe("physical visible root picking under clipping",()=>{
 it("picks actual visible partial body, curve, point and occurrence with Shift add/Ctrl subtract, then revokes old proof on clip movement",()=>{
  const h=fixture();try{
   h.clip(.5);
   expect(h.click(.75,.1)).toBe(true);expect(h.ids()).toEqual(["body"]);
   const bodyPick=h.picks.get().body!.pick;expect(h.binding.ownsBody(bodyPick)).toBe(true);
   expect(h.binding.faceEditSelection([bodyPick])).toBeUndefined();
   expect(h.click(5,0,true)).toBe(true);expect(h.ids()).toEqual(["body","point"]);
   expect(h.click(7.5,0,true)).toBe(true);expect(h.ids()).toEqual(["body","curve","point"]);
   expect(h.click(9.5,0,true)).toBe(true);expect(h.ids()).toEqual(["body","curve","occurrence","point"]);
   expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(true);
   h.click(7.5,0,false,true);expect(h.ids()).toEqual(["body","occurrence","point"]);
   expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(true);
   h.clip(10);expect(h.binding.ownsBody(bodyPick)).toBe(false);expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(false);
  }finally{h.display.dispose();}
 });
 it("retains one actual occurrence proof through 20,000 mixed body and 2,000 occurrence add/remove cycles without wrapping or retaining removed proof",()=>{
  const h=fixture();try{
   h.clip(.5);h.click(.75,.1);const body=h.picks.get().body!.pick;
   h.click(9.5,0);const a=h.picks.get().drawingOccurrenceProof!;
   h.click(11,0);const b=h.picks.get().drawingOccurrenceProof!;
   expect(a()).toBe(true);expect(b()).toBe(true);
   h.picks.marquee(h.binding.view,{bodies:[],curves:[],drawingOccurrences:["occurrence"],drawingOccurrenceProof:a},"replace");
   const initial=h.picks.get().drawingOccurrenceProof;
   for(let i=0;i<20_000;i++){
     h.picks.marquee(h.binding.view,{bodies:[body],curves:[]},"add");
     h.picks.marquee(h.binding.view,{bodies:[body],curves:[]},"remove");
   }
   expect(()=>ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).not.toThrow();
   expect(h.picks.get().drawingOccurrenceProof).toBe(initial);
   expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(true);
   for(let i=0;i<2_000;i++){
     h.picks.marquee(h.binding.view,{bodies:[],curves:[],drawingOccurrences:["occurrence2"],drawingOccurrenceProof:b},"add");
     if(i===0)expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(true);
     h.picks.marquee(h.binding.view,{bodies:[],curves:[],drawingOccurrences:["occurrence2"],drawingOccurrenceProof:b},"remove");
   }
   expect(h.picks.get().drawingOccurrenceProof).toBe(a);
   expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(true);
   // An ID-only ordinary selection never borrows A's authenticated proof.
   h.picks.marquee(h.binding.view,{bodies:[],curves:[],drawingOccurrences:["occurrence2"]},"add");
   expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(false);
   h.picks.marquee(h.binding.view,{bodies:[],curves:[],drawingOccurrences:["occurrence2"]},"remove");
   expect(h.picks.get().drawingOccurrenceProof).toBe(a);
   h.clip(10);expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(false);
  }finally{h.display.dispose();}
 });
 it("does not pick clipped-away body, locked root, hidden fragments or Ctrl+Shift subobject topology; visible front occlusion remains",()=>{
  const h=fixture();try{
   h.clip(.5);expect(h.click(.1,.1)).toBe(false);expect(h.ids()).toEqual([]);
   h.click(3.2,.1);expect(h.ids()).toEqual([]);
   h.click(.75,.1,true,true,"subObject");expect(h.ids()).toEqual([]);expect(h.binding.picked).not.toHaveBeenCalled();
   const blocker=new THREE.Mesh(new THREE.PlaneGeometry(.25,.25),new THREE.MeshBasicMaterial({side:THREE.DoubleSide}));
   blocker.position.set(.75,.1,2);blocker.updateMatrixWorld(true);h.ordinary.push(blocker);
   h.click(.75,.1);expect(h.ids()).toEqual([]);
   blocker.position.set(.1,.1,2);blocker.updateMatrixWorld(true);h.click(.75,.1);expect(h.ids()).toEqual(["body"]);
  }finally{h.display.dispose();}
 });
});

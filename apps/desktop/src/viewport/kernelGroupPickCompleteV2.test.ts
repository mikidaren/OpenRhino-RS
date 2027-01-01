import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {createExactGroupInteractionV2} from "../app/exactGroupEditV2";
const lease={documentId:"group-pick",revision:1};
const pose={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const layer={id:"layer",name:"Layer",parent:null,visible:true,locked:false,material:null,
  color:[37,67,97,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0,expanded:true};
const style={name:"Member",mode:"normal" as const,layer:layer.id,material:null,material_source:"layer" as const};
const matrix=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
const body={bodyId:"body",placement:pose,positions:[[0,0,0],[1,0,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
  indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]};
const allow: (id:string)=>boolean=()=>true;
const camera=new THREE.OrthographicCamera(-10,10,10,-10,.1,50);
camera.position.z=10;camera.lookAt(0,0,0);camera.updateProjectionMatrix();camera.updateMatrixWorld(true);
const pane={left:0,top:0,width:200,height:200};
const aroundInstance={startX:175,curX:155,startY:90,curY:110};
const aroundBody={startX:112,curX:98,startY:88,curY:112};
function fixture(members:readonly string[],bodyMode:"normal"|"hidden"|"locked"="normal",instanceMode:"normal"|"hidden"|"locked"="normal"){
  const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],layers:[layer],
    definitions:[{id:"unit",name:"Unit",description:"",url:"",url_tag:"",units:0,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
    instances:[{...style,id:"occurrence",owner:{kind:"model"},mode:instanceMode,definition:"unit",native_transform:matrix(6),metre_transform:matrix(6)},
      {...style,id:"other",owner:{kind:"model"},definition:"unit",native_transform:matrix(-6),metre_transform:matrix(-6)}],
    objects:[{...style,id:"object",owner:{kind:"model"},entityId:"body",mode:bodyMode},
      {...style,id:"member",owner:{kind:"definition",id:"unit"},mode:"definition_member",entityId:"native-line"}],
    definitionViews:[{objectId:"member",cache:{entityId:"native-line",representation:"line",placement:pose,positions:[[0,0,0],[1,0,0]]}}],
    groups:members.length?[{id:"group",name:"Group",members:[...members]}]:[]};
  const view:KernelReadProjectionV2={...lease,caches:[body],unavailable:[],undoDepth:1,redoDepth:0,documentGraph:graph};
  const display=new KernelReadDisplay(),scene=new THREE.Scene();
  scene.add(display.group);display.sync(undefined,view);
  const groupEdit=createExactGroupInteractionV2();
  const binding={...bindKernelViewportV2(view,()=>lease),curve:{readLease:()=>lease,picked:vi.fn()},picked:vi.fn(),groupEdit:{current:groupEdit.current,doubleClick:()=>false}};
  const marquee=(area=aroundInstance,canBody=allow)=>display.computeExactMarqueeSelection(binding,area,camera,pane,canBody,allow);
  const pick=(id:string,canBody=allow)=>display.expandExactGroupSelectionV2(binding,{bodies:[],curves:[],drawingOccurrences:[id]},canBody,allow);
  return {display,view,binding,marquee,pick,groupEdit};
}
describe("complete native Block/group marquee",()=>{
  it("a real crossing hit of an instance expands its entire mixed group and mints the body",()=>{
    const h=fixture(["object","occurrence"]);try{
      const hit=h.marquee();
      expect(hit.drawingOccurrences).toEqual(["occurrence"]);
      expect(hit.bodies.map(p=>p.bodyId)).toEqual(["body"]);
      expect(h.binding.ownsBody(hit.bodies[0])).toBe(true);
      const click=h.pick("occurrence");
      expect(click.bodies.map(p=>p.bodyId)).toEqual(["body"]);
      expect(click.drawingOccurrences).toEqual(["occurrence"]);
    }finally{h.display.dispose();}
  });
  it.each(["hidden","locked"] as const)("cannot add instance from a group with a %s body",mode=>{
    const h=fixture(["object","occurrence"],mode);try{
      expect(h.marquee().drawingOccurrences??[]).toEqual([]);
      expect(h.marquee().bodies).toEqual([]);
      expect(h.pick("occurrence").drawingOccurrences??[]).toEqual([]);
    }finally{h.display.dispose();}
  });
  it("pure occurrence group selects all and respects renderer-side root eligibility",()=>{
    const h=fixture(["occurrence","other"]);try{
      expect(h.marquee().drawingOccurrences).toEqual(["occurrence","other"]);
      expect(h.marquee(aroundInstance,id=>id!=="other").drawingOccurrences??[]).toEqual([]);
      expect(h.pick("occurrence",id=>id!=="other").drawingOccurrences??[]).toEqual([]);
    }finally{h.display.dispose();}
  });
  it.each(["hidden","locked"] as const)("body crossing never recovers a %s grouped occurrence separately",mode=>{
    const h=fixture(["object","occurrence"],"normal",mode);try{
      const hit=h.marquee(aroundBody);expect(hit.bodies).toEqual([]);expect(hit.drawingOccurrences??[]).toEqual([]);
    }finally{h.display.dispose();}
  });
});
it("respects the actual entered group scope, excludes outside instances and retires prior body proof",()=>{
  const h=fixture(["object","occurrence"]);try{
    const outside=h.marquee(aroundBody);
    expect(outside.bodies).toHaveLength(1);
    expect(h.groupEdit.doubleClick(h.view,["body","occurrence"])).toMatchObject({kind:"enter"});
    expect(h.binding.ownsBody(outside.bodies[0])).toBe(false);
    expect(h.marquee().drawingOccurrences).toEqual(["occurrence"]);
    expect(h.marquee().bodies).toEqual([]);
    expect(h.pick("other").drawingOccurrences??[]).toEqual([]);
    expect(h.marquee(aroundBody).bodies.map(p=>p.bodyId)).toEqual(["body"]);
    expect(h.marquee(aroundBody).drawingOccurrences??[]).toEqual([]);
  }finally{h.display.dispose();}
});
it("keeps a loose occurrence on the native renderer eligibility path",()=>{
  const h=fixture([]);try{
    expect(h.marquee().drawingOccurrences).toEqual(["occurrence"]);
    expect(h.marquee(aroundInstance,id=>id!=="occurrence").drawingOccurrences??[]).toEqual([]);
    expect(h.pick("occurrence",()=>false).drawingOccurrences??[]).toEqual([]);
  }finally{h.display.dispose();}
});
it("one real marquee of 1024 members returns all current body receipts once",()=>{
  const h=fixture([]),g=h.view.documentGraph!;
  if(g.status!=="ready")throw new Error("expected graph");
  const caches=Array.from({length:1024},(_,i)=>({...body,bodyId:"b"+i}));
  const objects=caches.map(c=>({...style,id:"object-"+c.bodyId,owner:{kind:"model" as const},entityId:c.bodyId}));
  const view:KernelReadProjectionV2={...h.view,caches,documentGraph:{...g,instances:[],definitions:[],definitionViews:[],objects,
    groups:[{id:"large",name:"Large",members:objects.map(o=>o.id)}]}};
  try{
    h.display.sync(undefined,view);
    const binding={...bindKernelViewportV2(view,()=>lease),curve:{readLease:()=>lease,picked:vi.fn()},picked:vi.fn()};
    const hits=h.display.computeExactMarqueeSelection(binding,aroundBody,camera,pane,allow,allow);
    expect(hits.bodies).toHaveLength(1024);
    expect(new Set(hits.bodies.map(p=>p.bodyId)).size).toBe(1024);
    expect(hits.bodies.every(binding.ownsBody)).toBe(true);
    let enabled=true;
    const picked=h.display.expandExactGroupSelectionV2(binding,hits,()=>enabled,allow);
    expect(picked.bodies).toHaveLength(1024);
    enabled=false;
    expect(picked.bodies.every(p=>!binding.ownsBody(p))).toBe(true);
  }finally{h.display.dispose();}
});

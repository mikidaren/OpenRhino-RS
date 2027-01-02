import * as THREE from "three";
import {describe,it,expect} from "vitest";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "../app/exactBatchTargetsV2";
import {pickKernelAt} from "./viewportPickController";
import {beginExactGumballV2} from "../app/exactGumballInteractionV2";
import {exactPointDefinitionV2} from "../app/exactPointCatalogV2";
import {WORLD_TOP_CPLANE} from "./cplane";
import {QUALITY_PRESETS} from "./graphicsQuality";

const lease={documentId:"doc",revision:1};
const row=(id:string,x:number,y:number,z:number)=>({entityId:id,display:{kind:"point",status:"ready",point:{x,y,z}}});
const read=(views:unknown[])=>projectKernelReadReplyV2({ok:true,protocolVersion:2,...lease,result:{op:"read",undoDepth:1,redoDepth:0,views}},lease);
function scene(){
  const view=read([row("p",0,0,0),row("q",2,0,0)])!;
  let current:typeof lease|undefined=lease;
  const active=()=>current;
  const binding={...bindKernelViewportV2(view,active),picked:()=>{},curve:{readLease:active,picked:()=>{}}};
  const display=new KernelReadDisplay();display.sync(undefined,view);
  const picks=createExactInteractionSelectionV2();
  const camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,100);
  camera.position.z=10;camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(0,0),camera);
  return {view,binding,picks,display,camera,ray,active,retire:()=>{current=undefined;}};
}

describe("standalone exact points",()=>{
  it("preserves world f64s and rejects malformed point views without partial geometry",()=>{
    const large=1e8+.0001,view=read([row("survey",large,2,-1)])!;
    expect(view.pointCaches![0].point.x).toBe(large);
    expect(Object.isFrozen(view.pointCaches![0].point)).toBe(true);
    expect(read([row("ok",0,0,0),row("broken",NaN,0,0)])).toBeUndefined();
    expect(read([row("same",0,0,0),row("same",2,0,0)])).toBeUndefined();
  });
  it("routes a current point-only ray to a whole-object selection with a zero-extent Gumball pivot",()=>{
    const {display,view,camera,ray,picks,binding}=scene(),canvas=new EventTarget();
    const picked=pickKernelAt({exact:binding,pane:{camera,target:new THREE.Vector3()},display,canvas,interactive:null,
      wholeSelection:(hits,mode)=>picks.marquee(view,hits,mode),subDPostSelect:null,hasPreview:false,lockedCurves:[],lockedBodies:[],
      modelRayAt:()=>ray,ordinary:()=>[],paneHeight:()=>100,paneAtClient:()=>"top",pickCameraKey:()=>"key",allows:()=>true},
      {target:canvas,clientX:50,clientY:50,altKey:false,ctrlKey:false,metaKey:false,shiftKey:false},
      {pane:"top",interactionProfile:"rhino",sessionAtDown:null,ctrlKey:false,shiftKey:false,exactViewAtDown:view,pickReuse:{cameraKey:"key"}},"body");
    expect(picked).toBe(true);
    const selection=resolveExactBatchSelectionV2(picks.get(),binding)!;
    expect(selection.targets).toEqual([{kind:"entity",id:"p"}]);
    expect(display.exactGumballTargetsV2(view,selection)?.box.getCenter(new THREE.Vector3()).toArray()).toEqual([0,0,0]);
    const sent:unknown[]=[];
    beginExactGumballV2(selection,view,()=>true,c=>sent.push(c),()=>{},()=>"new")!({
      mode:"translate",pivot:[0,0,0],translate:[2,0,0],rotateDeg:[0,0,0],scale:[1,1,1],copy:true});
    expect(sent).toMatchObject([{type:"copy_batch",copies:[{source:{kind:"entity",id:"p"},destination:{entity_id:"new"}}]}]);
    display.dispose();
  });
  it("marquees and highlights point residents by real proof, revoking after clip, replay or replacement",()=>{
    const {display,view,camera,picks,binding,retire}=scene();
    const hits=display.computeExactMarqueeSelection(binding,{startX:38,startY:35,curX:75,curY:63},camera,{left:0,top:0,width:100,height:100},()=>true,()=>true);
    expect(hits.points?.map(p=>p.entityId)).toEqual(["p","q"]);
    picks.marquee(view,hits,"replace");
    const p=hits.points![0];expect(binding.ownsPoint({...p})).toBe(false);
    const obj=display.pointDisplay.object("p")!,rest=(obj.material as THREE.PointsMaterial).color.getHex();
    display.pointDisplay.highlight([p]);expect((obj.material as THREE.PointsMaterial).color.getHex()).not.toBe(rest);
    expect(resolveExactBatchSelectionV2(picks.get(),binding)?.targets.length).toBe(2);
    display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),0)]);
    expect(resolveExactBatchSelectionV2(picks.get(),binding)).toBeUndefined();
    display.clip([]);expect(binding.ownsPoint(p)).toBe(false);
    retire();expect(display.computeExactMarqueeSelection(binding,{startX:0,startY:0,curX:100,curY:100},camera,
      {left:0,top:0,width:100,height:100},()=>true,()=>true).points?.length??0).toBe(0);
    display.dispose();
  });
  it("keeps distinct point and curve identities in one mixed selection and one edit",()=>{
    const view=read([row("p",1,1,0),{entityId:"line",display:{kind:"curve",status:"ready",representation:"line",
      placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
      positions:[[0,0,0],[1,0,0]]}}])!;
    const {camera}=scene(),active=()=>lease,display=new KernelReadDisplay(),picks=createExactInteractionSelectionV2();
    const binding={...bindKernelViewportV2(view,active),picked:()=>{},curve:{readLease:active,picked:()=>{}}};
    display.sync(undefined,view);
    const hits=display.computeExactMarqueeSelection(binding,{startX:40,startY:30,curX:70,curY:64},camera,
      {left:0,top:0,width:100,height:100},()=>true,()=>true);
    picks.marquee(view,hits,"replace");
    const selection=resolveExactBatchSelectionV2(picks.get(),binding)!;
    expect(selection.targets).toEqual([{kind:"entity",id:"line"},{kind:"entity",id:"p"}]);
    expect(selection.curves.map(c=>c.entityId)).toEqual(["line"]);expect(selection.points?.map(c=>c.entityId)).toEqual(["p"]);
    display.dispose();
  });
  it("honors the independent point filter during all-or-none native group expansion",()=>{
    const base=read([row("p",0,0,0),row("q",2,0,0)])!;
    const view:KernelReadProjectionV2={...base,documentGraph:{status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],
      layers:[{id:"l",name:"Layer",parent:null,material:null,color:[180,180,180,0],plot_color:[0,0,0,0],
        plot_weight_mm:0,visible:true,locked:false,expanded:true}],materials:[],definitions:[],instances:[],definitionViews:[],
      groups:[{id:"g",name:"Points",members:["o1","o2"]}],objects:["p","q"].map((entityId,i)=>({
        id:"o"+(i+1),entityId,name:"",owner:{kind:"model"},layer:"l",mode:"normal",material:null,material_source:"layer"}))}};
    const camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,100);
    camera.position.z=10;camera.updateMatrixWorld(true);
    const active=()=>lease,display=new KernelReadDisplay();
    const binding={...bindKernelViewportV2(view,active),picked:()=>{},curve:{readLease:active,picked:()=>{}}};
    display.sync(undefined,view);
    const filter=(point:(id:string)=>boolean)=>display.computeExactMarqueeSelection(binding,{startX:45,startY:45,curX:55,curY:55},
      camera,{left:0,top:0,width:100,height:100},()=>false,()=>false,point).points??[];
    expect(filter(()=>true).map(p=>p.entityId)).toEqual(["p","q"]);
    expect(filter(id=>id==="p")).toEqual([]);
    display.dispose();
  });
  it("picks a cutter on its source curve even when a pixel misses the exact center",()=>{
    const {display,view,camera,active}=scene();
    const curve=new THREE.Line(new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(-1,0,-1),new THREE.Vector3(1,0,1)]));
    curve.updateMatrixWorld(true);
    const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(.01,0),camera);
    expect(display.pickPointV2(view,active,ray,camera,[curve],.12)?.pick?.entityId).toBe("p");
    curve.position.z=.4;curve.updateMatrixWorld(true);
    expect(display.pickPointV2(view,active,ray,camera,[curve],.12)).toBeUndefined();
    curve.geometry.dispose();display.dispose();
  });
  it("does not select a point through a foreground mesh",()=>{
    const {display,view,camera,ray,active}=scene(),cover=new THREE.Mesh(new THREE.PlaneGeometry(12,12));
    cover.position.z=3;cover.updateMatrixWorld(true);
    expect(display.pickPointV2(view,active,ray,camera,[cover],.1)).toBeUndefined();
    expect(display.pickPointV2(view,active,ray,camera,[],.1)?.pick?.entityId).toBe("p");
    display.dispose();cover.geometry.dispose();
  });
  it("stages typed world, relative, and unit-aware coordinates without authoring a default",()=>{
    const def=exactPointDefinitionV2("Points")!,ctx={id:"p",plane:WORLD_TOP_CPLANE,units:"mm" as const};
    expect(def.start("Center=malformed",ctx)).toBeUndefined();
    const first=def.start("Center=w1000mm,2m,3m",ctx)!;
    const second=first.step({kind:"text",text:"r2m,1000mm,0"});
    if(!("step" in second))throw Error("expected staged typed point");
    expect(second.step({kind:"finish"})).toMatchObject({command:{type:"point_batch",points:[
      {point:{x:1,y:2,z:3}},{point:{x:3,y:3,z:3}}]}});
  });
  it("Points accumulates actual viewport picks, never creates a default origin, and submits once on finish",()=>{
    const start=exactPointDefinitionV2("Points")!.start("",{id:"p",plane:WORLD_TOP_CPLANE,units:"m"})!;
    expect(start.step({kind:"finish"})).toHaveProperty("error");
    const first=start.step({kind:"point",point:[3,8,12]});if(!("step" in first))throw Error("draft expected");
    expect(first.step({kind:"finish"})).toEqual({command:{type:"point",id:"p",point:{x:3,y:8,z:12}}});
    const second=first.step({kind:"point",point:[9,-2,.25]});if(!("step" in second))throw Error("draft expected");
    expect(second.step({kind:"finish"})).toMatchObject({command:{type:"point_batch",points:[{id:"p",point:{x:3,y:8,z:12}},{point:{x:9,y:-2,z:.25}}]}});
  });
});

it("batches thousands of fully detailed native survey points only during painting, preserving their exact residents and point authority",()=>{
  const view=read(Array.from({length:4096},(_,i)=>row(`survey-${i}`,1e8+.0001+(i%64)*.75,Math.floor(i/64)*.75,.125*(i%7))))!;
  const display=new KernelReadDisplay();display.sync(undefined,view);
  const camera=new THREE.PerspectiveCamera(45,1,.1,10000);camera.position.set(1e8+20,20,100);camera.lookAt(1e8+20,20,0);camera.updateMatrixWorld(true);
  const presentation={camera,viewportHeightPx:600,quality:QUALITY_PRESETS.high};
  const original=display.group.children,holder=display.pointDisplay.object("survey-0")!,geometry=holder.geometry,
    start=holder.position.clone(),readLease=()=>lease;
  const points=()=>display.group.children.filter((o):o is THREE.Points=>o instanceof THREE.Points&&o.visible);
  const readDraw=()=>display.renderBodies(()=>points().map(p=>({p,count:p.geometry.getAttribute("position").count})),presentation);
  const first=readDraw();expect(first.length).toBeLessThan(16);expect(first.reduce((n,r)=>n+r.count,0)).toBe(4096);
  expect(display.group.children).toBe(original);expect(display.pointDisplay.object("survey-0")).toBe(holder);expect(holder.geometry).toBe(geometry);
  // Three.add/remove mutates the same parent children array. Existing point
  // paint caches must never hide a newly mounted copy ghost/Gumball overlay.
  const ghost=new THREE.Group(),gumball=new THREE.Group();ghost.name="native-copy-ghost";gumball.name="gumball-overlay";
  const drawChildren=()=>display.renderBodies(()=>[...display.group.children],presentation);
  display.group.add(ghost,gumball);expect(display.group.children).toBe(original);
  expect(drawChildren()).toContain(ghost);expect(drawChildren()).toContain(gumball);
  display.group.remove(ghost);expect(display.group.children).toBe(original);expect(drawChildren()).not.toContain(ghost);
  display.group.add(ghost);expect(drawChildren().indexOf(ghost)).toBeGreaterThan(drawChildren().indexOf(gumball));
  display.group.add(gumball);expect(drawChildren().indexOf(gumball)).toBeGreaterThan(drawChildren().indexOf(ghost));
  display.group.remove(ghost,gumball);expect(drawChildren()).not.toContain(gumball);expect(drawChildren()).not.toContain(ghost);
  const batch=first.find(r=>r.p.userData.exactPointSources?.includes("survey-0"))!.p;const index=batch.userData.exactPointSources.indexOf("survey-0"),position=new THREE.Vector3().fromBufferAttribute(batch.geometry.getAttribute("position"),index).add(batch.position);
  expect(position.distanceTo(start)).toBeLessThan(.001);expect(holder.position).toEqual(start);
  const p=display.pointDisplay.receipt("survey-0",view,readLease)!,q=display.pointDisplay.receipt("survey-1",view,readLease)!;expect(display.pointDisplay.owns(p,view,readLease)).toBe(true);
  display.pointDisplay.highlight([p,q]);const selected=readDraw();expect(selected.reduce((n,r)=>n+r.count,0)).toBe(4096);
  expect(selected.filter(r=>(r.p.material as THREE.PointsMaterial).color.getHex()===0xffd43b).reduce((n,r)=>n+r.count,0)).toBe(2);
  expect(display.renderBodies(()=>points().length)).toBe(4096); // actual editing paint retains originals
  holder.position.x+=2;expect(readDraw().length).toBe(4096);holder.position.copy(start);
  holder.visible=false;expect(readDraw().length).toBe(4095);holder.visible=true;
  const style=holder.material as THREE.PointsMaterial;style.transparent=true;style.opacity=.5;expect(readDraw().length).toBe(4096);style.transparent=false;style.opacity=1;
  style.size=8;expect(readDraw().length).toBe(4096);style.size=6;
  style.sizeAttenuation=true;expect(readDraw().length).toBe(4096);style.sizeAttenuation=false;
  style.depthFunc=THREE.AlwaysDepth;expect(readDraw().length).toBe(4096);style.depthFunc=THREE.LessEqualDepth;
  style.toneMapped=false;expect(readDraw().length).toBe(4096);style.toneMapped=true;
  style.fog=false;expect(readDraw().length).toBe(4096);style.fog=true;
  holder.layers.set(4);expect(readDraw().length).toBe(4096);holder.layers.set(0);
  holder.renderOrder=10;expect(readDraw().length).toBe(4096);holder.renderOrder=0;
  holder.frustumCulled=false;expect(readDraw().length).toBe(4096);holder.frustumCulled=true;
  expect(readDraw().reduce((n,r)=>n+r.count,0)).toBe(4096);
  expect(()=>display.renderBodies(()=>{throw Error("paint failed")},presentation)).toThrow("paint failed");expect(display.group.children).toBe(original);
  display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-1e8)]);expect(readDraw().length).toBe(4096);display.clip([]);
  const updated=read([row("survey-0",1e8+.25,1,2),row("survey-1",1e8+1,1,2),row("survey-2",1e8+2,1,2)])!;
  display.sync(undefined,updated);expect(readDraw().reduce((n,r)=>n+r.count,0)).toBe(3);expect(display.pointDisplay.object("survey-0")).toBe(holder);expect(holder.geometry).toBe(geometry);
  display.dispose();
});

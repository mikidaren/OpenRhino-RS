import {it,expect,vi} from "vitest";
import {OrthographicCamera,Vector2,Vector3} from "three";
import {DEFAULT_AIDS} from "../app/constants";
import {computeInteractivePoint,type ComputeInteractivePointContext} from "./osnap";
import {WORLD_TOP_CPLANE,cplaneFromPoints,cplanePointToWorld,cplaneZAxis,effectiveCPlaneForPane,type CPlanePt,type CPlaneState} from "./cplane";
import {exactPointDefinitionV2} from "../app/exactPointCatalogV2";
import {startExactPointCommandV2,type ExactPointDefinitionV2,type ExactPointDraftV2} from "../app/exactPointCommandV2";
import type {CameraPreset,InteractiveSessionState,SnapHit} from "../types/blueprint";

const makePane=(preset:CameraPreset)=>{
 const camera=new OrthographicCamera(-20,20,20,-20,.1,100);
 const target=new Vector3(),pos:CPlanePt=preset==="front"?[0,-30,0]:preset==="back"?[0,30,0]:preset==="right"?[30,0,0]:preset==="left"?[-30,0,0]:[0,0,30];
 const up:CPlanePt=preset==="top"?[0,1,0]:[0,0,1];
 camera.up.set(...up);camera.position.set(...pos);camera.lookAt(target);camera.updateMatrixWorld();
 return {camera,target};
};
const session=(points:CPlanePt[]=[]):InteractiveSessionState=>({commandName:"Line",stepIndex:points.length,prompt:"Pick",options:{},pickedPoints:points,pickConstraint:{kind:"cplane"},selectedTargetIds:[],canFinishWithEnter:false});
function resolve(preset:CameraPreset,mode:InteractiveSessionState,target:CPlanePt,cp:CPlaneState=WORLD_TOP_CPLANE,snap:SnapHit|null=null,planar=false) {
 const pane=makePane(preset),p=new Vector3(...target).project(pane.camera);
 const ctx:ComputeInteractivePointContext={session:mode,cplane:cp,aids:{...DEFAULT_AIDS,planar,osnap:!!snap,gridSnap:false,ortho:false},panes:new Map([[preset,pane]]),options:undefined,layout:"4view",canvasWrapEl:null,ndcForClient:()=>new Vector2(p.x,p.y),findOsnapHit:()=>snap};
 return computeInteractivePoint(0,0,preset,false,ctx);
}
it.each(["front","back","right","left","top"] as const)("Planar locks the %s workplane normal, not a hardcoded world Z",preset=>{
 const first:CPlanePt=[1,3,1],point:CPlanePt=[4,9,5],snap:SnapHit={kind:"End",point};
 const expected=preset==="top"?[4,9,1]:preset==="front"||preset==="back"?[4,3,5]:[1,9,5];
 expect(resolve(preset,session([first]),point,WORLD_TOP_CPLANE,snap,true)?.point).toEqual(expected);
 expect(resolve(preset,session([first]),point,WORLD_TOP_CPLANE,snap,false)?.point).toEqual(point);
 expect(snap.point).toEqual(point);
});
function fixture(name:string,raw="",cp=WORLD_TOP_CPLANE,readPane:()=>CameraPreset=()=>"perspective",definition=exactPointDefinitionV2(name)!,creation?:import("../app/exactLayerCreationV2").ExactLayerCreationV2,repaintPreview?:()=>void){
 let mode:InteractiveSessionState|null=null;
 const lease={documentId:"audit",revision:4};
 const execute=vi.fn().mockResolvedValue({kind:"published"});
 const owner={controller:{execute,planarSrf:execute}};
 startExactPointCommandV2(definition,{name,raw,context:{id:"audit",plane:cp,units:"m"},operation:{current:()=>lease,active:()=>owner} as never,eligible:()=>true,current:()=>true,session:()=>mode,setSession:s=>{mode=s;},readPane,creation,repaintPreview,log:vi.fn()});
 const pick=(pane:CameraPreset,point:CPlanePt)=>{const s=mode!;s.exactCurveConstruction!.point(point,{session:s,pane,generation:0});};
 return {mode:()=>mode!,pick,execute,lease};
}
it.each(["Rectangle","Plane"] as const)("uses actual Front pane, not global preset, for two-corner %s",async name=>{
 const f=fixture(name);
 f.pick("front",[2,0,1]);f.pick("front",[6,0,4]);
 await Promise.resolve();
 expect(f.execute).toHaveBeenCalledTimes(1);
 const command=f.execute.mock.calls[0]![1];
 if(name==="Rectangle"){
  expect(command.points).toEqual([{x:2,y:0,z:1},{x:6,y:0,z:1},{x:6,y:0,z:4},{x:2,y:0,z:4}]);
 }else{
  expect(command.type).toBe("planar_srf");expect(command.profile.frame.origin).toEqual({x:2,y:0,z:1});expect(command.profile.frame.normal).toEqual({x:0,y:-1,z:0});
 }
});
it("retains typed Polygon side count across pre-first active plane change and puts radius into actual pane",async()=>{
 const f=fixture("Polygon");
 f.mode().exactCurveConstruction!.text("8");
 f.pick("front",[2,0,1]);
 f.pick("front",[6,0,4]);await Promise.resolve();
 expect(f.execute).toHaveBeenCalledTimes(1);
 const command=f.execute.mock.calls[0]![1];
 expect(command.points).toHaveLength(8);
 expect(command.points[0]).toEqual({x:6,y:0,z:4});
 for(const p of command.points){expect(p.y).toBe(0);expect(Math.hypot(p.x-2,p.z-1)).toBeCloseTo(5,10);}
});
it("first Circle or Circle3Pt point resolves in Front before the plane is defined",()=>{
 for(const name of ["Circle","Circle3Pt"]){
  const f=fixture(name),point=resolve("front",f.mode(),[2,0,1]);
  expect(f.mode().centerArcPlane).toBeUndefined();expect(point).not.toBeNull();
  f.pick("front",point!.point);
  expect(f.mode().pickedPoints).toHaveLength(1);
 }
});
it("typed first point uses current active pane and retained default side count",async()=>{
 let pane:CameraPreset="perspective";
 const f=fixture("Polygon","",WORLD_TOP_CPLANE,()=>pane);
 f.mode().exactCurveConstruction!.finish!();
 pane="right";f.mode().exactCurveConstruction!.text("0,2,1");
 f.pick("right",[0,6,4]);await Promise.resolve();
 const pts=f.execute.mock.calls[0]![1].points;
 expect(pts).toHaveLength(6);expect(pts[0]).toEqual({x:1,y:6,z:4});
 // The typed third CPlane component is the right-plane normal offset.
 for(const p of pts)expect(p.x).toBe(1);
});
it("planar policy freezes first accepted pane while a free 3D policy may change pane",async()=>{
 const def=exactPointDefinitionV2("Rectangle")!;
 const wrap=(policy:"plane"|"free"):ExactPointDefinitionV2=>({start(raw,ctx){
  const tag=(d:ReturnType<ExactPointDraftV2["step"]>):ReturnType<ExactPointDraftV2["step"]>=> "step" in d?{...d,planePolicy:policy,step:i=>tag(d.step(i))}:d;
  const d=def.start(raw,ctx);return d?tag(d) as ExactPointDraftV2:undefined;
 }});
 const planar=fixture("Rectangle","",WORLD_TOP_CPLANE,()=> "right",wrap("plane"));
 planar.pick("front",[2,0,1]);expect(planar.mode().centerArcPlane?.yAxis).toEqual([0,0,1]);
 expect(planar.mode().centerArcPlane?.origin).toEqual([2,0,1]);
 planar.pick("perspective",[6,0,4]);await Promise.resolve();
 expect(planar.execute).toHaveBeenCalledTimes(1);
 const free=fixture("Rectangle","",WORLD_TOP_CPLANE,()=> "right",wrap("free"));
 free.pick("front",[2,0,1]);expect(free.mode().centerArcPlane).toBeUndefined();
});
it("preserves tiny explicit offsets and legal tilted custom CPlane, not an end-on fake ray",()=>{
 const translated={...WORLD_TOP_CPLANE,origin:[0,0,1e-8] as CPlanePt};
 expect(effectiveCPlaneForPane(translated,"front")).toBe(translated);
 const cp=cplaneFromPoints([1,2,3],[2,2,3],[1,3,4])!,target=cplanePointToWorld(cp,3,4);
 const mode={...session(),viewportPointFrame:{plane:cp,basePlane:cp,preset:"perspective" as const,anyPane:true as const}};
 for(const preset of ["top","front"] as const){
  const hit=resolve(preset,mode,target,cp);
  expect(hit).not.toBeNull();
  expect(new Vector3(...hit!.point).sub(new Vector3(...cp.origin)).dot(new Vector3(...cplaneZAxis(cp)))).toBeCloseTo(0,9);
 }
 expect(resolve("right",mode,target,cp)).toBeNull();
});

it("actual native layer wrapper receives PlanarSrf geometry in exact DTO before single execute",async()=>{
 const wrap=vi.fn((command:Readonly<Record<string,unknown>>)=>({kind:"ready" as const,command:{type:"document_edit",edit:[{kind:"create_on_layer",geometry:command}]}}));
 const f=fixture("Plane","",WORLD_TOP_CPLANE,()=> "front",exactPointDefinitionV2("Plane")!,{kind:"ready",authored:true,current:()=>true,wrap});
 f.pick("front",[2,0,1]);f.pick("front",[6,0,4]);await Promise.resolve();
 expect(wrap).toHaveBeenCalledTimes(1);
 expect(wrap.mock.calls[0]![0]).toMatchObject({type:"planar_srf",id:"audit",profile:{frame:{origin:{x:2,y:0,z:1},normal:{x:0,y:-1,z:0}}}});
 expect(f.execute).toHaveBeenCalledTimes(1);
});
it("asynchronous ghost repaint keeps command identity, but cannot repaint a retired step",()=>{
 let repaint:()=>void=()=>{};
 const definition:ExactPointDefinitionV2={start:()=>({prompt:"first",points:[],hover(_point,done){repaint=done;},
  step(input){return input.kind==="point"?{prompt:"second",points:[input.point],step:()=>({error:"pick"})}:{error:"pick"};}})};
 const notify=vi.fn(),f=fixture("test","",WORLD_TOP_CPLANE,()=>"front",definition,undefined,notify);
 const first=f.mode();first.exactCurveConstruction!.hover!([1,0,1]);repaint();
 expect(f.mode()).toBe(first);expect(notify).toHaveBeenCalledTimes(1);
 f.pick("front",[2,0,1]);repaint();expect(notify).toHaveBeenCalledTimes(1);
});

it("uses the active pane for coordinates supplied with the Point command itself",async()=>{
 const f=fixture("Point","2,3",WORLD_TOP_CPLANE,()=>"right");
 expect(f.mode().pickedPoints).toEqual([[0,2,3]]);
 f.mode().exactCurveConstruction!.finish?.();await Promise.resolve();
 expect(f.execute).toHaveBeenCalledOnce();expect(f.execute.mock.calls[0]![1]).toMatchObject({type:"point",point:{x:0,y:2,z:3}});
});

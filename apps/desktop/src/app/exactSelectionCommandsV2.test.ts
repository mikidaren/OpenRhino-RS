import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import {KernelReadDisplay,type ExactRootSelectionFilterV2,type ExactRootSelectionPurposeV2} from "../viewport/kernelReadDisplay";
import {projectKernelReadReplyV2,type KernelReadProjectionV2,type KernelReadLeaseV2} from "./kernelReadProjectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {dispatchExactSelectionCommandV2} from "./exactSelectionCommandsV2";

const lease={documentId:"selection",revision:4};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body={kind:"body",status:"ready",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[[0,0,0],[1,0,0],[0,0,0],[0,1,0]],triangleFaceIds:["native-face"],edgeSegmentIds:["edge1","edge2"]};
const views=[{entityId:"body",display:body},{entityId:"line",display:{kind:"curve",status:"ready",representation:"line",placement:{...placement,origin:{x:0,y:0,z:1}},positions:[[0,0,0],[1,0,0]]}},
  {entityId:"point",display:{kind:"point",status:"ready",point:{x:1,y:2,z:3}}}];
const makeView=(rows:unknown[]=views)=>projectKernelReadReplyV2({ok:true,protocolVersion:2,...lease,result:{op:"read",views:rows,undoDepth:2,redoDepth:0}},lease)!;
const layer=(id:string,parent:string|null,visible:boolean,locked:boolean)=>({id,name:id,parent,visible,locked,expanded:true,material:null,
  color:[180,180,180,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0});
function scene(view=makeView()){
  let currentView:KernelReadProjectionV2|undefined=view,currentLease:KernelReadLeaseV2|undefined=lease;
  const active=()=>currentLease,picks=createExactInteractionSelectionV2(),log=vi.fn();
  const binding={...bindKernelViewportV2(view,active),picked:vi.fn(),curve:{readLease:active,picked:vi.fn()}};
  const display=new KernelReadDisplay(),scene=new THREE.Scene();scene.add(display.group);display.sync(undefined,view);
  const blocked=new Set<string>(),allow=(id:string)=>!blocked.has(id);
  const readCandidates=(filter:ExactRootSelectionFilterV2,onlyIds?:ReadonlySet<string>,purpose?:ExactRootSelectionPurposeV2)=>({binding,result:display.selectLooseRootsV2(binding,filter,allow,allow,allow,onlyIds,purpose)});
  const ports={readCandidates,currentView:()=>currentView,currentLease:active,picks,log};
  return {display,scene,binding,blocked,picks,log,ports,command:(name:string)=>dispatchExactSelectionCommandV2(name,ports),
    targets:()=>resolveExactBatchSelectionV2(picks.get(),binding)?.targets.map(t=>t.id)??[],
    replaceView:(next:KernelReadProjectionV2|undefined)=>{currentView=next;display.sync(undefined,next);},
    retire:()=>{currentLease=undefined;}};
}
describe("exact whole-root command selection",()=>{
  it("authenticates actual body, curve and point residents; supports independent filters and Invert",()=>{
    const s=scene();
    expect(s.command("SelAll")).toBe(true);expect(s.targets()).toEqual(["body","line","point"]);
    const pick=s.picks.get().group!.bodies[0];
    expect(s.binding.ownsBody(pick)).toBe(true);
    expect(s.binding.ownsBody({...pick})).toBe(false);
    expect(s.binding.faceEditSelection([pick])).toBeUndefined();
    s.command("SelCrv");expect(s.targets()).toEqual(["line"]);
    s.command("Invert");expect(s.targets()).toEqual(["body","point"]);
    s.command("Invert");expect(s.targets()).toEqual(["line"]);
    s.command("SelPt");expect(s.targets()).toEqual(["point"]);
    s.command("SelAll");s.command("Invert");expect(s.picks.get().view).toBeUndefined();
    s.display.dispose();
  });
  it("honors UI exclusion and native parent layer lock/visibility; never selects an excluded entity",()=>{
    const v=makeView();
    const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],
      layers:[layer("normal",null,true,false),layer("locked",null,true,true),layer("child","locked",true,false),layer("hidden",null,false,false)],
      groups:[],instances:[],definitions:[],definitionViews:[],materials:[],
      objects:["body","line","point"].map((entityId,i)=>({id:"object-"+i,entityId,name:entityId,owner:{kind:"model"},mode:"normal",
        layer:["normal","child","hidden"][i],material:null,material_source:"layer"}))};
    const s=scene({...v,documentGraph:graph});s.command("SelAll");expect(s.targets()).toEqual(["body"]);
    s.blocked.add("body");expect(s.targets()).toEqual([]);s.command("SelAll");expect(s.picks.get().view).toBeUndefined();
    s.display.dispose();
  });
  it("invalidates minted whole-object proofs permanently on clipping, masking, revision/replacement and disposal",()=>{
    const v=makeView(),s=scene(v);s.command("SelAll");const a=s.picks.get().group!,body=a.bodies[0],curve=a.curves[0],point=a.points![0];
    s.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),0)]);expect(s.binding.ownsBody(body)).toBe(false);
    const before=s.picks.get();s.command("SelAll");expect(s.picks.get()).not.toBe(before);expect(s.targets()).toEqual(["body","line","point"]);
    const clipped=s.picks.get().group!;
    s.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-.5)]);expect(s.binding.ownsBody(clipped.bodies[0])).toBe(false);
    expect(s.binding.ownsCurve(clipped.curves[0])).toBe(false);expect(s.binding.ownsPoint(clipped.points![0])).toBe(false);
    s.command("SelAll");expect(s.targets()).toEqual(["body","line","point"]);
    const moving=s.picks.get().group!;
    s.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-.5),new THREE.Plane(new THREE.Vector3(0,1,0),-.7)]);
    expect(s.binding.ownsBody(moving.bodies[0])).toBe(false);expect(s.binding.ownsCurve(moving.curves[0])).toBe(false);
    s.command("SelAll");expect(s.targets()).toEqual(["point"]);
    s.display.clip([]);expect(s.binding.ownsBody(body)).toBe(false);expect(s.binding.ownsCurve(curve)).toBe(false);expect(s.binding.ownsPoint(point)).toBe(false);
    s.command("SelAll");const second=s.picks.get().group!.bodies[0];
    const restore=s.display.maskV2(v,"body")!;restore.hide();expect(s.binding.ownsBody(second)).toBe(false);restore.restore();expect(s.binding.ownsBody(second)).toBe(false);
    s.command("SelAll");const third=s.picks.get().group!.bodies[0];
    s.replaceView({...v});expect(s.binding.ownsBody(third)).toBe(false);
    s.replaceView(v);expect(s.binding.ownsBody(third)).toBe(false);
    s.command("SelAll");const fourth=s.picks.get().group!.bodies[0];
    s.retire();expect(s.binding.ownsBody(fourth)).toBe(false);
    s.display.dispose();
  });
  it("refuses incomplete graphs, absent renderer, unsupported native classification and stale/forged selections without replacing selection",()=>{
    const s=scene();s.command("SelCrv");
    const prior=s.picks.get();
    for(const name of ["SelSrf","SelPolysrf"]) {expect(s.command(name)).toBe(true);expect(s.picks.get()).toBe(prior);}
    expect(s.command("constructor")).toBe(false);
    s.scene.remove(s.display.group);s.command("SelAll");expect(s.picks.get()).toBe(prior);s.scene.add(s.display.group);
    // Forged renderer output and forged prior selection are refused as a whole.
    const real=s.ports.readCandidates("all");expect(real.result.kind).toBe("ready");
    if(real.result.kind==="ready"){
      const realBody=real.result.hits.bodies[0];
      dispatchExactSelectionCommandV2("SelAll",{...s.ports,readCandidates:()=>({...real,result:{kind:"ready",hits:{bodies:[{...realBody}],curves:[]}}})});
      expect(s.picks.get()).toBe(prior);
      s.picks.marquee(s.binding.view,{bodies:[{...real.result.hits.bodies[0]}],curves:[]},"replace");
      const forged=s.picks.get();s.command("Invert");expect(s.picks.get()).toBe(forged);
    }
    s.display.dispose();
    const incomplete=scene(makeView([...views,{entityId:"bad",display:{kind:"body",status:"unavailable",code:"tessellationRejected"}}]));
    incomplete.command("SelAll");expect(incomplete.picks.get().view).toBeUndefined();expect(incomplete.log.mock.lastCall?.[1]).toContain("incomplete");
    incomplete.display.dispose();
    const g=makeView(),organized=scene({...g,documentGraph:{status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],
      layers:[layer("l",null,true,false)],groups:[{id:"g",name:"Group",members:["o"]}],objects:[{id:"o",entityId:"body",name:"Body",
      mode:"normal",owner:{kind:"model"},layer:"l",material:null,material_source:"layer"}],
      instances:[],definitions:[],definitionViews:[],materials:[]}});
    organized.command("SelAll");expect(organized.targets()).toEqual(["body","line","point"]);
    dispatchExactSelectionCommandV2("SelLast",{...organized.ports,lastPublishedIds:()=>["line","point"]});
    expect(organized.targets()).toEqual(["line","point"]);
    organized.display.dispose();
  });
  it.each(["vertex","edge","face","mixed"] as const)("SelSubD replaces an authoritative %s selection with editable SubD roots only",kind=>{
    const positions=[[0,0,0],[2,0,0],[2,2,0],[0,2,0]];
    const ids=["a","b","c","d"];
    const cage=(entityId:string,x:number)=>({entityId,display:{...body,placement:{...placement,origin:{x,y:0,z:0}},
      bodyClass:"subd",subdFlat:true,subdCage:{vertexCount:4,faceCount:1,edgeCount:4},
      positions,normals:positions.map(()=>[0,0,1]),indices:[0,1,2,0,2,3],
      edges:positions.flatMap((p,i)=>[p,positions[(i+1)%4]]),
      triangleFaceIds:["native-face","native-face"],edgeSegmentIds:["ab","bc","cd","da"],
      topologyVertices:positions.map((position,i)=>({id:ids[i],position}))}});
    const v=makeView([...views,cage("sub-a",4),cage("sub-b",8),cage("sub-locked",12),cage("sub-hidden",16)]);
    const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],
      layers:[layer("named",null,true,false),layer("locked",null,true,true),layer("child","locked",true,false),layer("hidden",null,false,false)],
      groups:[],instances:[],definitions:[],definitionViews:[],materials:[],
      objects:["body","sub-a","sub-b","sub-locked","sub-hidden"].map((entityId,i)=>({id:"obj-"+i,entityId,name:entityId,owner:{kind:"model"},mode:"normal",
        layer:["named","named","named","child","hidden"][i]!,material:null,material_source:"layer"}))};
    const s=scene({...v,documentGraph:graph});
    try{
      const exact=bindExactSubobjectEditV2(s.binding,()=>lease);
      const binding={...s.binding,...exact};
      const camera=new THREE.OrthographicCamera(-1,20,3,-1,.01,30);
      camera.position.z=10;camera.updateProjectionMatrix();camera.updateMatrixWorld();
      function press(type:"vertex"|"edge"|"face",p:[number,number,number]){
        const ndc=new THREE.Vector3(...p).project(camera),ray=new THREE.Raycaster();
        ray.setFromCamera(new THREE.Vector2(ndc.x,ndc.y),camera);
        const pick=s.display.pickV2(binding,ray,camera,[],true,.06)?.pick;
        expect(pick).toMatchObject({kind:type,bodyId:"sub-a"});expect(binding.owns(pick!)).toBe(true);
        return pick!;
      }
      const samples={vertex:press("vertex",[4,0,0]),edge:press("edge",[5,0,0]),face:press("face",[5,1,0])};
      s.picks.components(s.binding.view,kind==="mixed"?Object.values(samples):[samples[kind]],"replace");
      const components=s.picks.get();
      for(const name of ["Invert","SelCrv"]){expect(s.command(name)).toBe(true);expect(s.picks.get()).toBe(components);}
      s.blocked.add("sub-a");s.blocked.add("sub-b");
      expect(s.command("SelSubD")).toBe(true);expect(s.picks.get()).toBe(components);
      s.blocked.clear();
      expect(s.command("SelSubD")).toBe(true);expect(s.targets()).toEqual(["sub-a","sub-b"]);
      expect(s.picks.get().subObjects).toBeUndefined();
      expect(s.picks.get().group?.bodies.every(s.binding.ownsBody)).toBe(true);
    }finally{s.display.dispose();}
  });
  it("replaces a retained sub-object only with accessible published roots; empty or hidden-only receipts keep the prior selection",()=>{
    const s=scene();
    let recent:string[]=[];
    const run=(name:string)=>dispatchExactSelectionCommandV2(name,{...s.ports,lastPublishedIds:()=>recent});
    expect(run("SelCrv")).toBe(true);
    const prior=s.picks.get();
    expect(run("SelLast")).toBe(true);
    expect(s.picks.get()).toBe(prior);
    recent=["body","point"];
    expect(run("SelLast")).toBe(true);
    expect(s.targets()).toEqual(["body","point"]);
    s.blocked.add("body");
    s.blocked.add("point");
    const beforeBlocked=s.picks.get();
    expect(run("SelLast")).toBe(true);
    expect(s.picks.get()).toBe(beforeBlocked);
    s.blocked.clear();
    const face=s.binding.resolve(s.binding.view.caches[0],"face",0)!;
    s.picks.body(s.binding.view,{pick:face,intent:"subObject"});
    const subSnap=s.picks.get();
    recent=[];run("SelLast");expect(s.picks.get()).toBe(subSnap);
    recent=["body","point"];s.blocked.add("point");
    expect(run("SelLast")).toBe(true);expect(s.targets()).toEqual(["body"]);
    expect(s.picks.get().body?.intent).toBe("body");
    s.display.dispose();
  });
});

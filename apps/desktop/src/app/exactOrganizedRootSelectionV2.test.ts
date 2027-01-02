import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import {KernelReadDisplay,type ExactRootSelectionFilterV2,type ExactRootSelectionPurposeV2} from "../viewport/kernelReadDisplay";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {createExactGroupInteractionV2} from "./exactGroupEditV2";
import {createExactInteractionSelectionV2,ownsExactOrganizationOccurrencesV2} from "./exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {dispatchExactSelectionCommandV2} from "./exactSelectionCommandsV2";
const lease={documentId:"organized-root",revision:10};
const pose={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const layer={id:"normal",name:"Normal",parent:null,visible:true,locked:false,material:null,color:[37,67,97,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0,expanded:true};
const style={name:"Member",mode:"normal" as const,layer:layer.id,material:null,material_source:"layer" as const};
const matrix=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
const body={bodyId:"body",placement:pose,positions:[[0,0,0],[1,0,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
  indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]};
function fixture(overlap=false){
  const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],
    layers:[layer,{...layer,id:"protected",locked:true},{...layer,id:"hidden",visible:false}],
    definitions:[{id:"unit",name:"Unit",description:"",url:"",url_tag:"",units:0,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
    instances:[{...style,id:"occurrence",owner:{kind:"model"},definition:"unit",native_transform:matrix(6),metre_transform:matrix(6)},
      {...style,id:"other",owner:{kind:"model"},definition:"unit",native_transform:matrix(-6),metre_transform:matrix(-6)},
      {...style,id:"hidden-block",owner:{kind:"model"},definition:"unit",layer:"hidden",native_transform:matrix(8),metre_transform:matrix(8)}],
    objects:[{...style,id:"object",owner:{kind:"model"},entityId:"body"},
      {...style,id:"locked-object",owner:{kind:"model"},entityId:"locked-body",layer:"protected"},
      {...style,id:"loose-line",owner:{kind:"model"},entityId:"line"},
      {...style,id:"member",owner:{kind:"definition",id:"unit"},mode:"definition_member",entityId:"native-line"}],
    definitionViews:[{objectId:"member",cache:{entityId:"native-line",representation:"line",placement:pose,positions:[[0,0,0],[1,0,0]]}}],
    groups:[{id:"group",name:"Mixed",members:["object","occurrence"]},...(overlap?[{id:"overlap",name:"Overlap",members:["occurrence","other"]}]:[])]};
  const view:KernelReadProjectionV2={...lease,caches:[body,{...body,bodyId:"locked-body"}],
    curveCaches:[{entityId:"line",representation:"line",placement:pose,positions:[[0,0,0],[1,0,0]]}],undoDepth:3,redoDepth:0,unavailable:[],documentGraph:graph};
  const display=new KernelReadDisplay(),scene=new THREE.Scene(),picks=createExactInteractionSelectionV2(),log=vi.fn();
  scene.add(display.group);display.sync(undefined,view);
  const group=createExactGroupInteractionV2(),binding={...bindKernelViewportV2(view,()=>lease),picked:vi.fn(),curve:{readLease:()=>lease,picked:vi.fn()},
    groupEdit:{current:group.current,doubleClick:()=>false}};
  const blocked=new Set<string>(),allow=(id:string)=>!blocked.has(id);
  const readCandidates=(filter:ExactRootSelectionFilterV2,ids?:ReadonlySet<string>,purpose?:ExactRootSelectionPurposeV2)=>({binding,result:display.selectLooseRootsV2(binding,filter,allow,allow,allow,ids,purpose)});
  const ports={readCandidates,currentView:()=>view,currentLease:()=>lease,picks,log};
  const command=(name:string,ids?:string[])=>dispatchExactSelectionCommandV2(name,{...ports,lastPublishedIds:()=>ids??[]});
  return {display,view,group,binding,picks,blocked,ports,command,log,ids:()=>resolveExactBatchSelectionV2(picks.get(),binding)?.targets.map(t=>t.id).sort()??[]};
}
describe("organized native root selection commands",()=>{
  it("SelAll selects all complete accessible groups and root occurrences, not hidden/locked members/definitions",()=>{
    const h=fixture();try{
      expect(h.command("SelAll")).toBe(true);expect(h.ids()).toEqual(["body","line","occurrence","other"]);
      expect(h.log.mock.lastCall?.[1]).toContain("4 exact whole object");
      expect(h.command("Invert")).toBe(true);expect(h.ids()).toEqual([]);
      expect(h.command("Invert")).toBe(true);expect(h.ids()).toEqual(["body","line","occurrence","other"]);
      h.blocked.add("body");h.command("SelAll");expect(h.ids()).toEqual(["line","other"]);
    }finally{h.display.dispose();}
  });
  it("SelLast accepts actual native root occurrence receipts and selects complete group, Invert never leaves half a group",()=>{
    const h=fixture();try{
      h.command("SelLast",["occurrence"]);expect(h.ids()).toEqual(["body","occurrence"]);
      h.command("Invert");expect(h.ids()).toEqual(["line","other"]);
      h.command("Invert");expect(h.ids()).toEqual(["body","occurrence"]);
    }finally{h.display.dispose();}
  });
  it("SelBlockInstance selects only eligible complete occurrence groups, SelCrv leaves mixed groups untouched",()=>{
    const h=fixture();try{
      expect(h.command("SelBlockInstance")).toBe(true);expect(h.ids()).toEqual(["other"]);
      h.command("SelCrv");expect(h.ids()).toEqual(["line"]);
    }finally{h.display.dispose();}
  });
  it("SelAll and SelBlockInstance respect entered group editing scope",()=>{
    const h=fixture();try{
      expect(h.group.doubleClick(h.view,["body","occurrence"])).toMatchObject({kind:"enter"});
      h.command("SelAll");expect(h.ids()).toEqual(["body","occurrence"]);
      h.command("SelBlockInstance");expect(h.ids()).toEqual(["occurrence"]);
      h.command("Invert");expect(h.ids()).toEqual(["body"]);
    }finally{h.display.dispose();}
  });
});
it("rejects forged, copied and after-hide occurrence command receipts",()=>{
    const h=fixture();try{
      h.command("SelCrv");const prior=h.picks.get();
      dispatchExactSelectionCommandV2("SelBlockInstance",{...h.ports,readCandidates:()=>({binding:h.binding,result:{kind:"ready",
        hits:{bodies:[],curves:[],drawingOccurrences:["other"]}}})});
      expect(h.picks.get()).toBe(prior);
      const real=h.ports.readCandidates("instance",undefined,{});
      if(real.result.kind!=="ready")throw new Error("expected instance");
      const realHits=real.result.hits;
      dispatchExactSelectionCommandV2("SelBlockInstance",{...h.ports,readCandidates:()=>({...real,result:{kind:"ready",hits:{...realHits}}})});
      expect(h.picks.get()).toBe(prior);
      h.blocked.add("other");
      dispatchExactSelectionCommandV2("SelBlockInstance",{...h.ports,readCandidates:()=>real});
      expect(h.picks.get()).toBe(prior);
    }finally{h.display.dispose();}
});
it("never changes an existing selection if Invert would split an overlapping authored group",()=>{
    const h=fixture(true);try{
      h.command("SelLast",["body"]);expect(h.ids()).toEqual(["body","occurrence"]);
      const prior=h.picks.get();
      h.command("Invert");expect(h.picks.get()).toBe(prior);
      expect(h.log.mock.lastCall?.[1]).toContain("split an overlapping group");
    }finally{h.display.dispose();}
});

it("selects only genuinely clipped-visible native occurrence and complete authored groups",()=>{
  const h=fixture();try{
    h.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-.5)]);
    h.command("SelAll");expect(h.ids()).toEqual(["body","line","occurrence"]);
    const previous=h.picks.get(),oldBody=previous.group!.bodies[0];
    h.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-2)]);
    expect(h.binding.ownsBody(oldBody)).toBe(false);
    h.command("SelAll");expect(h.ids()).toEqual([]); // visible occurrence cannot authorize its now-clipped group member
    h.display.clip([new THREE.Plane(new THREE.Vector3(-1,0,0),-2)]);
    h.command("SelBlockInstance");expect(h.ids()).toEqual(["other"]);
    const occurrence=h.picks.get();expect(ownsExactOrganizationOccurrencesV2(occurrence,true)).toBe(true);
    h.display.clip([new THREE.Plane(new THREE.Vector3(-1,0,0),-8)]);
    expect(ownsExactOrganizationOccurrencesV2(occurrence,true)).toBe(false);
    h.command("SelAll");expect(h.ids()).toEqual([]);
    h.picks.marquee(h.view,{bodies:[],curves:[],drawingOccurrences:["other"]},"replace");
    expect(ownsExactOrganizationOccurrencesV2(h.picks.get(),true)).toBe(false);
  }finally{h.display.dispose();}
});

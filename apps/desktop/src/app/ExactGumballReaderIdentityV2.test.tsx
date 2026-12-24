import {expect,it,vi} from "vitest";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {KernelViewportV2Binding} from "../viewport/kernelReadDisplay";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {DEFAULT_AIDS} from "./constants";

// Model hook dependency lifetime across consecutive render calls, not DOM.
// All pick, committed read and selection resolution below use real app code.
const hooks=vi.hoisted(()=>({index:0,memos:[] as {deps:readonly unknown[];value:unknown}[]}));
vi.mock("react",async importOriginal=>{
  const real=await importOriginal<typeof import("react")>();
  return {...real,
    useSyncExternalStore:(_subscribe:unknown,get:()=>unknown)=>get(),
    useMemo:(fn:()=>unknown,deps:readonly unknown[])=>{
      const i=hooks.index++,old=hooks.memos[i];
      if(old&&old.deps.length===deps.length&&old.deps.every((d,j)=>Object.is(d,deps[j])))return old.value;
      const value=fn();hooks.memos[i]={deps,value};return value;
    },
  };
});
import {ExactViewport3D} from "./ExactWorkbenchReadersV2";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
function view(revision:number):KernelReadProjectionV2{
  return {documentId:"doc",revision,caches:[],curveCaches:[{entityId:"c",representation:"line",placement,positions:[[0,0,0],[1,0,0]]}],unavailable:[],undoDepth:revision,redoDepth:0};
}
it("keeps the active gesture selection identical through its own ghost paint but retires true authority changes",()=>{
  const v=view(2),native=bindKernelViewportV2(v,()=>v);
  const pick={documentId:v.documentId,revision:v.revision,kind:"curve" as const,entityId:"c"};
  expect(native.mintCurveAuthority(pick,()=>true)).toBe(true);
  let snapshot:ReturnType<Parameters<typeof ExactViewport3D>[0]["selectionSource"]["get"]>= {view:v,curve:pick};
  const source={get:()=>snapshot,subscribe:()=>()=>{}};
  function render(binding:KernelViewportV2Binding){
    hooks.index=0;
    return ExactViewport3D({selectionSource:source,kernelViewportV2:binding,axisLock:{current:null},
      result:null,displayMode:"shaded",cameraPreset:"perspective",viewportLayout:"single",aids:DEFAULT_AIDS}).props.exactGumballSelectionV2;
  }
  const actual={...native,orderedPicking:false} as KernelViewportV2Binding;
  const selection=render(actual);
  expect(selection.selection.targets).toEqual([{kind:"entity",id:"c"}]);
  // Both changes are purely presentation: no new view, pick or native owner.
  expect(render({...actual,nativePreview:{lease:v,bodies:[],curves:[],points:[]}})).toBe(selection);
  expect(render({...actual,nativePreview:undefined})).toBe(selection);
  expect(render({...actual,orderedPicking:true})).toBeUndefined();
  const restored=render(actual);expect(restored).toBeDefined();expect(restored).not.toBe(selection);
  // An actual user choice changes snapshot identity even if the same ID is selected.
  const replacement={...pick};expect(native.mintCurveAuthority(replacement,()=>true)).toBe(true);
  snapshot={view:v,curve:replacement};expect(render(actual)).not.toBe(restored);
  // New native proof owner cannot accept an old pick.
  expect(render({...bindKernelViewportV2(v,()=>v),orderedPicking:false} as KernelViewportV2Binding)).toBeUndefined();
  const next=view(3);
  expect(render({...bindKernelViewportV2(next,()=>next),orderedPicking:false} as KernelViewportV2Binding)).toBeUndefined();
});

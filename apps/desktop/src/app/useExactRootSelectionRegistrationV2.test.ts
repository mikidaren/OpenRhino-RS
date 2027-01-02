import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import {passesSelectionFilter,useExactRootCommandV2,useExactRootSelectionRegistrationV2} from "./useExactRootSelectionRegistrationV2";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
vi.mock("react",async actual=>({...await actual<typeof import("react")>(),
  useRef:<T,>(current:T)=>({current}),useCallback:<T,>(callback:T)=>callback,useLayoutEffect:(effect:()=>unknown)=>effect(),
}));
import type {SelectionFilterState} from "../components/SelectionFilterBar";
const enabled:SelectionFilterState={enabled:true,curves:true,surfaces:true,subd:true,meshes:true,annotations:true,lights:true,subObjects:true};
describe("root selection registration filters",()=>{
  it("preserves existing independent curve/surface filters and point/subobject routing",()=>{
    expect(passesSelectionFilter("surface",{...enabled,surfaces:false})).toBe(false);
    expect(passesSelectionFilter("curve",{...enabled,surfaces:false})).toBe(true);
    expect(passesSelectionFilter("point",{...enabled,subObjects:false})).toBe(false);
    expect(passesSelectionFilter("curve",{...enabled,subObjects:false})).toBe(true);
    expect(passesSelectionFilter("point",{...enabled,enabled:false,subObjects:false})).toBe(true);
  });
});

it.each([false,true])("does not cross the independent native surface/SubD filters (layer selection=%s)",layerSelection=>{
  const lease={documentId:"native-root-filter",revision:2},current=()=>lease;
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const brep:KernelRenderCacheV2={bodyId:"brep",placement,indices:[0,1,2],positions:[[0,0,0],[2,0,0],[0,2,0]],
    normals:[[0,0,1],[0,0,1],[0,0,1]],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]};
  const subd:KernelRenderCacheV2={...brep,bodyId:"subd",bodyClass:"subd",subdFlat:false,subdCage:{vertexCount:4,faceCount:1,edgeCount:4}};
  const view:KernelReadProjectionV2={...lease,undoDepth:2,redoDepth:0,unavailable:[],caches:[brep,subd],
    curveCaches:[{entityId:"rail",representation:"line",placement,positions:[[0,0,0],[2,0,0]]}]};
  const picks=createExactInteractionSelectionV2(),display=new KernelReadDisplay(),scene=new THREE.Scene();
  scene.add(display.group);display.sync(undefined,view);
  const noop=()=>{},binding={...bindKernelViewportV2(view,current),picked:noop,curve:{readLease:current,picked:noop}};
  const tool=useExactRootCommandV2({currentView:()=>view,currentLease:current,picks,log:noop,onApplied:noop});
  const filter={current:enabled},locked={current:[] as string[]},mount={isConnected:true,clientWidth:100,clientHeight:100} as HTMLElement;
  vi.stubGlobal("getComputedStyle",()=>({visibility:"visible"}));
  try{
    useExactRootSelectionRegistrationV2({readExactRootSelectionRef:tool.readExactRootSelectionRef,exactBinding:{current:binding},
      mountRef:{current:mount},kernelDisplayRef:{current:display},exactUi:{current:{hiddenMeshIds:[],hiddenCurveIds:[]}},
      lockedRef:locked,lockedCurveRef:{current:[]},selectionFilterRef:filter,passesSelectionFilter});
    const select=()=>{
      if(layerSelection)expect(tool.selectExactLayer(view,["brep","subd","rail"])).toMatchObject({kind:"selected"});
      else expect(tool.exactSelectionCommand("SelAll")).toBe(true);
      const selected=picks.get(),bodies=selected.group?.bodies??(selected.body?[selected.body.pick]:[]);
      expect(bodies.every(binding.ownsBody)).toBe(true);
      expect(selected.group?.curves[0]?.entityId??selected.curve?.entityId).toBe("rail");
      return bodies.map(p=>p.bodyId);
    };
    filter.current={...enabled,subd:false};expect(select()).toEqual(["brep"]);
    filter.current={...enabled,surfaces:false};expect(select()).toEqual(["subd"]);
    filter.current={...enabled,enabled:false,subd:false,surfaces:false};expect(select()).toEqual(["brep","subd"]);
    locked.current=["brep"];expect(select()).toEqual(["subd"]);
  }finally{vi.unstubAllGlobals();display.dispose();}
});

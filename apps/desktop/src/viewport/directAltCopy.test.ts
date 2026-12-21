import * as THREE from "three";
import {afterEach,expect,it,vi} from "vitest";
import type {PointerFlowHost} from "./viewportPointerPorts";
import {installDirectAltCopy} from "./directAltCopy";
import { viewportInteractionGeneration } from "../rhino/interactionPreference";

const ref=<T,>(current:T)=>({current});
afterEach(()=>vi.unstubAllGlobals());
function scene(){
  const camera=new THREE.OrthographicCamera(-10,10,10,-10,.01,100);
  camera.position.z=10;camera.updateMatrixWorld(true);
  const source=new THREE.Mesh(new THREE.BoxGeometry(),new THREE.MeshBasicMaterial());
  const root=new THREE.Group();root.add(source);
  const commit=vi.fn(), end=vi.fn(), cue={style:{},setAttribute:vi.fn(),remove:vi.fn(),textContent:""};
  const wrap={append:vi.fn()} as unknown as HTMLDivElement;
  vi.stubGlobal("document",{createElement:()=>cue});
  const host={
    callbacksRef:ref({onBeginDirectOrdinaryCopy:()=>({ids:["source"],current:()=>true,commit})}),
    downInfoRef:ref({interactionProfile:"rhino",pane:"top",startX:0,startY:0,startedOnMeshId:"source",
      pickedMeshDistance:9.5,interactionGeneration:viewportInteractionGeneration()}),
    exactBinding:ref(undefined),sessionRef:ref(null),
    panesRef:ref(new Map([["top",{camera}]])),recordsRef:ref([{id:"source",object:source}]),curveRecordsRef:ref([]),
    modelRayAt:(x:number,y:number)=>{const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(x/100,y/100),camera);return ray;},
    pointerOwner:{end},pickCameraKey:()=>"stable",invalidateDirectAltCopy:vi.fn(),
  } as unknown as PointerFlowHost;
  const event=(x=0)=>({pointerId:1,clientX:x,clientY:0,button:0,altKey:true} as PointerEvent);
  return {direct:installDirectAltCopy(host,wrap),camera,source,root,event,commit,end,cue};
}
it("maintains the actual source, displays a moving ghost and a plus, and commits exactly one ordinary copy",()=>{
  const a=scene();
  a.direct.down(a.event());
  expect(a.direct.move(a.event(4))).toBe(false);
  expect(a.direct.move(a.event(20))).toBe(true);
  expect(a.source.position.x).toBe(0);
  expect(a.root.children[1]?.position.x).toBeCloseTo(2);
  expect(a.cue.textContent).toBe("+");
  expect(a.direct.finish(a.event(20),false)).toBe(true);
  expect(a.direct.finish(a.event(20),false)).toBe(false);
  expect(a.commit.mock.calls).toEqual([[expect.objectContaining({copy:true,mode:"translate",
    translate:[expect.closeTo(2),0,0]})]]);
  expect(a.root.children).toEqual([a.source]);
});
it("Esc releases the pointer, clears the pending render clone and prevents writes",()=>{
  const a=scene();
  a.direct.down(a.event());
  a.direct.move(a.event(20));
  a.direct.cancel();
  expect(a.root.children).toEqual([a.source]);
  expect(a.end.mock.calls).toEqual([["canvas",1]]);
  a.direct.finish(a.event(25),false);
  expect(a.commit).not.toHaveBeenCalled();
});

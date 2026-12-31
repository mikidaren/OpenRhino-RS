import * as THREE from "three";
import {afterEach,expect,it,vi} from "vitest";
import {createViewportPointResolver} from "./viewportPointResolver";
import {createRhinoDirectionLock} from "./rhinoPointModifiers";
import {WORLD_TOP_CPLANE} from "./cplane";
import {registerPencilReference} from "./exactPencilReferenceV2";
import type {SnapSegment} from "./osnap";
import type {InteractiveSessionState} from "../types/blueprint";

const ref=<T>(current:T)=>({current});
afterEach(()=>vi.useRealTimers());

it("the shared preview/commit resolver uses 3D inference and renders a real cyan anchor and dashed distance guide",()=>{
  vi.useFakeTimers();
  const session={commandName:"Polyline",stepIndex:1,pickedPoints:[[8,3,2]],pickConstraint:{kind:"cplane"},options:{}} as InteractiveSessionState;
  const segments:SnapSegment[]=[];registerPencilReference(segments,"source-edge",[8,3,2],[9,5,5]);
  const preview=new THREE.Group(),camera=new THREE.PerspectiveCamera();camera.position.set(8,3,20);
  const smartTrack={clearTracking:vi.fn(),hideHud:vi.fn(),showVisualLineHud:vi.fn()};
  const input={sessionRef:ref(session),interactionProfileRef:ref("rhino"),cplaneRef:ref(WORLD_TOP_CPLANE),
    referenceInputs:ref({documentRevision:1}),layoutRef:ref("single"),axisLock:ref(null),snapSegmentsRef:ref(segments),
    panesRef:ref(new Map([["perspective",{camera}]])),lastHoverPickRef:ref(null),previewGroupRef:ref(preview),
    smartTrack,aidsRef:ref({}),optionsRef:ref({units:"m"}),pointerLanguage:ref("en"),pickCameraKey:()=>"camera",
    modelRayAt:(x:number,y:number)=>({ray:new THREE.Ray(new THREE.Vector3(x,y,20),new THREE.Vector3(0,0,-1))}),
    rhinoModifiers:{alt:false,direction:createRhinoDirectionLock()}} as unknown as Parameters<typeof createViewportPointResolver>[0];
  const resolver=createViewportPointResolver(input);
  const shift=resolver.computeInteractivePoint(10,7,"perspective",true)!;
  expect(shift.point[2]).toBeCloseTo(8);resolver.cacheHoverPick(shift,10,7,"perspective",true);
  expect(preview.getObjectByName("pick_point_visual_inference_line")).toBeInstanceOf(THREE.Line);
  expect(smartTrack.showVisualLineHud.mock.calls[0]?.[0]).toBeCloseTo(Math.sqrt(56));
  expect(smartTrack.showVisualLineHud.mock.calls[0]?.slice(1)).toEqual(["extension","en","m"]);
  resolver.clearVisualInference();
  resolver.cacheHoverPick({point:[9,5,5],snap:{kind:"End",point:[9,5,5]}},9,5,"perspective",false);
  vi.advanceTimersByTime(999);expect(preview.getObjectByName("pick_point_visual_inference_anchor")).toBeUndefined();
  vi.advanceTimersByTime(1);expect(preview.getObjectByName("pick_point_visual_inference_anchor")).toBeInstanceOf(THREE.Mesh);
  const hover=resolver.computeInteractivePoint(7,1,"perspective",false)!;
  const commit=resolver.computeInteractivePoint(7,1,"perspective",false,false,true)!;
  expect(hover.point[2]).toBeCloseTo(-1);expect(commit.point).toEqual(hover.point);
  resolver.clearVisualInference();expect(preview.getObjectByName("pick_point_visual_inference_anchor")).toBeUndefined();
});

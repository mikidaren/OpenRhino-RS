import * as THREE from "three";
import { computeInteractivePoint, type ComputeInteractivePointContext } from "../viewport/osnap";
import { expect, it } from "vitest";
import type { CurveData, InteractiveSessionState as Session } from "../types/blueprint";
import { WORLD_FRONT_CPLANE } from "../viewport/cplane";
import { beginCell } from "./unitCell";
import { startInteractiveSession, updateInteractiveSelection, applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, finishInteractiveSession } from "./interactive";

const line:CurveData = {id:"a",points:[{x:1,y:2,z:3},{x:0,y:0,z:0}],kind:"Line",closed:false};
const start = ()=>beginCell({...WORLD_FRONT_CPLANE,origin:[40,-6,9]},[],[line]).session!;
const text = (s:Session,v:string)=>applyInteractiveTextInput(s,v,[0,0,0],"Default",[],"mm").session!;

it("projects signed spacing to the active CPlane; accepts only after Enter",()=>{
  let s=["2","2","1"].reduce(text,start());
  s=applyInteractivePoint(s,[100,50,5],"Default",[]).session!;
  const preview=computeInteractivePreview(s,[103,30,3],[]);
  expect(preview.curves.map(c=>c.points[0])).toEqual([{x:1,y:2,z:1},{x:4,y:2,z:3},{x:4,y:2,z:1}]);
  s=applyInteractivePoint(s,[103,30,3],"Default",[]).session!;
  expect(computeInteractivePreview(s,[0,0,0],[]).curves).toEqual(preview.curves);
  expect(finishInteractiveSession(s,"Default").cellEdit?.offsets).toEqual([[0,0,-2],[3,0,0],[3,0,-2]]);
});

it("allows one axis with document units and rejects zero levels",()=>{
  const s=["1","3"].reduce(text,start());
  expect(text(s,"0")).toBe(s);
  const staged=["1","0,0","0,1500"].reduce(text,s);
  expect(finishInteractiveSession(staged,"Default").cellEdit?.offsets).toEqual([[0,0,1.5],[0,0,3]]);
});

it("guards empty, oversized, coincident and invalid input before preview",()=>{
  expect(beginCell(WORLD_FRONT_CPLANE,[],[]).status).toBe("cancel");
  const s=start();
  for (const v of ["0","-1","1.2","Infinity","1001"]) expect(text(s,v)).toBe(s);
  const x=text(s,"100");
  expect(text(x,"100")).toBe(x);
  const first=["2","2","1","0,0"].reduce(text,s);
  expect(text(first,"0,5")).toBe(first);
  expect(finishInteractiveSession(first,"Default").status).toBe("continue");
});

it("uses the Front CPlane normal for signed picked or typed heights; Enter confirms once",()=>{
  const waiting=["2","2","2","0,0","3m,2m"].reduce(text,start());
  const typed=text(waiting,"-1500mm");
  const picked=applyInteractivePoint(waiting,[900,-4.5,30],"Default",[]).session!;
  expect(computeInteractivePreview(waiting,[900,-4.5,30],[]).curves).toHaveLength(7);
  const offsets=finishInteractiveSession(typed,"Default").cellEdit!.offsets;
  expect(offsets).toEqual(finishInteractiveSession(picked,"Default").cellEdit!.offsets);
  expect(offsets[6]).toEqual([3,1.5,2]);
  expect(text(waiting,"0")).toBe(waiting);
  expect(text(waiting,"abc")).toBe(waiting);
});

it("uses width only on explicit Enter and waits for final acceptance",()=>{
  const waiting=["2","1","3","0,0","-1250,0"].reduce(text,start());
  const preview=finishInteractiveSession(waiting,"Default");
  expect(preview.status).toBe("continue");
  expect(preview.session?.unitCell?.height).toBe(1.25);
  expect(finishInteractiveSession(preview.session!,"Default").cellEdit!.offsets).toHaveLength(5);
});

it("allows a vertical stack, never guesses a zero width and enforces the XYZ product",()=>{
  const xy=["10","10"].reduce(text,start());
  expect(text(xy,"11")).toBe(xy);
  const waiting=["1","1","3","0,0","0,0"].reduce(text,start());
  expect(finishInteractiveSession(waiting,"Default").session).toBe(waiting);
  expect(finishInteractiveSession(text(waiting,"2m"),"Default").cellEdit!.offsets).toEqual([[0,-2,0],[0,-4,0]]);
});

it("constrains a Top viewport ray to the Front CPlane normal instead of world Z",()=>{
  const session=["2","1","2","0,0","3000,0"].reduce(text,start());
  const camera = new THREE.OrthographicCamera(-5,5,5,-5,.01,100);
  camera.position.set(40,-6,25);
  camera.updateMatrixWorld();
  const ctx:ComputeInteractivePointContext={
    session,panes:new Map([["top",{camera,target:new THREE.Vector3(40,-6,9)}]]),
    aids:{gridSnap:false,planar:false} as ComputeInteractivePointContext["aids"],
    options:undefined,layout:"single",
    canvasWrapEl:null,ndcForClient:()=>new THREE.Vector2(.2,-.5),findOsnapHit:()=>null,
  };
  const pick=computeInteractivePoint(0,0,"top",false,ctx)!;
  expect(pick.point).toEqual([40,-8.5,9]);
  expect(applyInteractivePoint(session,pick.point,"Default",[]).session?.unitCell?.height).toBe(2.5);
});

it("postselection never consumes counts, point input or Empty Enter as a legacy array",()=>{
  const initial = startInteractiveSession("Array",{},[]);
  const empty = updateInteractiveSelection({...initial,cellPostSelect:true},[]);
  expect(empty.prompt).toContain("0 selected");
  expect(text(empty,"3")).toBe(empty);
  expect(applyInteractivePoint(empty,[0,0,0],"Default",[]).session).toBe(empty);
  const mixed=updateInteractiveSelection(empty,["roof","line"]);
  expect(mixed.prompt).toContain("2 selected");
  const accepted=finishInteractiveSession(mixed,"Default");
  expect(accepted.acceptCellSelection).toBe(true);
  expect(accepted.status).toBe("continue");
  expect(accepted.transformAction).toBeUndefined();
  const counts = {...start(),cellPostSelect:true};
  expect(text(counts,"2").unitCell!.counts).toEqual([2]);
  expect(initial.cellPostSelect).toBeUndefined();
});

it("accepts named relative XY and signed normal Z spacing in document units",()=>{
  const counts=["2","2","2","4m,9m"].reduce(text,start());
  const x=text(counts,"XSpacing=-2m");
  expect(x.pickedPoints).toEqual(counts.pickedPoints);
  const cell=text(x,"YSpacing=3000");
  expect(cell.stepIndex).toBe(5);
  expect(finishInteractiveSession(text(cell,"ZSpacing=-1m"),"Default").cellEdit?.offsets).toEqual([
    [0,1,0],[0,0,3],[0,1,3],[-2,0,0],[-2,1,0],[-2,0,3],[-2,1,3],
  ]);
});

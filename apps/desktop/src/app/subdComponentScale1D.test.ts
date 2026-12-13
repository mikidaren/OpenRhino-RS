import { expect, it, vi } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../core/geometry/subd";
import { applyInteractivePoint, computeInteractivePreview, startInteractiveSession, componentScale1D } from "../rhino/interactive";
import type { SubObjectSelection } from "../types/blueprint";
import { prepareComponentMove } from "./subdComponentMove";

function fixture(copy = false) {
  const cage = createSubDBoxCage();
  const [a,b] = cage.faces[0];
  const pick: SubObjectSelection = {
    meshId:"a",kind:"edge",controlComponent:{kind:"edge",vertices:[a,b]},
    vertexIndices:[],triangleIndices:[],centroid:cage.vertices[a],normal:[0,0,1],area:0,
  };
  const state = {scene:[subdCageToMesh(cage,"a")], cages:new Map([["a",cage]]),
    picks:[pick,pick], eligible:new Set(["a"])};
  const publish = vi.fn(), reject = vi.fn();
  const plan = prepareComponentMove(state,()=>state,publish,reject);
  if (!plan.ok) throw Error(plan.message);
  const start = startInteractiveSession("Scale1D",{Copy:copy?"Yes":"No"},plan.ids);
  start.componentTransform = plan.move;
  const from = applyInteractivePoint(start,[1,2,3],"Default",state.scene).session!;
  const ref = applyInteractivePoint(from,[4,6,3],"Default",state.scene).session!;
  const preview = computeInteractivePreview(ref,[11,7,10],state.scene);
  expect(publish).not.toHaveBeenCalled();
  const action = applyInteractivePoint(ref,[11,7,10],"Default",state.scene).transformAction!;
  expect(action.scaleFactor).toBeCloseTo(2);
  ref.componentTransform!.finish(componentScale1D(action.pivot!,action.scaleAxis!,action.scaleFactor!,action.copy));
  return {a,b,preview,publish,reject,cage};
}

it("projects the third point onto the 3:4 axis and deforms only the selected authored edge", () => {
  const {a,b,preview,publish,cage} = fixture();
  expect(publish).toHaveBeenCalledTimes(1);
  const [scene,cages,count] = publish.mock.calls[0];
  expect(count).toBe(2);
  expect(scene[0].positions).toEqual(preview.meshes[0].positions);
  const edited = cages.get("a");
  cage.vertices.forEach(([x,y,z],i)=>{
    const d = [a,b].includes(i) ? (x-1)*0.6+(y-2)*0.8 : 0;
    expect(edited.vertices[i][0]).toBeCloseTo(x+d*0.6);
    expect(edited.vertices[i][1]).toBeCloseTo(y+d*0.8);
    expect(edited.vertices[i][2]).toBe(z);
  });
});

it("never copies a whole parent when component copying is unsupported", () => {
  const {preview,publish,reject} = fixture(true);
  expect(preview.meshes).toHaveLength(0);
  expect(publish).not.toHaveBeenCalled();
  expect(reject).toHaveBeenCalledOnce();
});

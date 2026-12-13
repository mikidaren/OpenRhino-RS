import { expect, it, vi } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../core/geometry/subd";
import { applyInteractivePoint, computeInteractivePreview, startInteractiveSession } from "../rhino/interactive";
import type { SubObjectSelection } from "../types/blueprint";
import { prepareComponentMove } from "./subdComponentMove";

function fixture() {
  const cage = createSubDBoxCage();
  const pick: SubObjectSelection = {
    meshId:"a", kind:"vertex", controlComponent:{kind:"vertex",index:0},
    vertexIndices:[],triangleIndices:[],centroid:cage.vertices[0],normal:[0,0,1],area:0,
  };
  const state = {scene:[subdCageToMesh(cage,"a")], cages:new Map([["a",cage]]),
    picks:[pick], eligible:new Set(["a"])};
  const publish = vi.fn(), reject = vi.fn();
  const plan = prepareComponentMove(state,()=>state,publish,reject);
  if (!plan.ok) throw Error(plan.message);
  return { state, cage, publish, reject, plan };
}

it("keeps the authored preview and two-point commit identical without moving the parent", () => {
  const {state,plan,publish,cage} = fixture();
  const start = startInteractiveSession("Move",{},plan.ids);
  start.componentTransform = plan.move;
  const next = applyInteractivePoint(start,[2,3,4],"Default",state.scene).session!;
  const preview = computeInteractivePreview(next,[2,3,6],state.scene);
  expect(publish).not.toHaveBeenCalled();
  const end = applyInteractivePoint(next,[2,3,6],"Default",state.scene);
  next.componentTransform!.finish({translate:end.transformAction!.translate!});
  expect(publish).toHaveBeenCalledTimes(1);
  const [scene,cages,count] = publish.mock.calls[0];
  expect(count).toBe(1);
  expect(scene[0].positions).toEqual(preview.meshes[0].positions);
  expect(cages.get("a").vertices.slice(1)).toEqual(cage.vertices.slice(1));
  expect(cages.get("a").vertices[0][2]).toBe(cage.vertices[0][2]+2);
});

it("does not publish after a lock, cage replacement, selection change or zero move", () => {
  const {state,plan,publish,reject,cage} = fixture();
  plan.move.finish({translate:[0,0,0]});
  state.eligible.clear();
  plan.move.finish({translate:[1,0,0]});
  state.eligible.add("a");
  state.cages.set("a",{...cage});
  plan.move.finish({translate:[1,0,0]});
  state.cages.set("a",cage);
  state.picks = [];
  plan.move.finish({translate:[1,0,0]});
  expect(reject).toHaveBeenCalledTimes(4);
  expect(publish).not.toHaveBeenCalled();
});

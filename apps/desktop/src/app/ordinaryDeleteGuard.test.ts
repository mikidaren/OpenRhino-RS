import { expect, it } from "vitest";
import { stageOrdinaryDelete } from "./ordinaryDeleteGuard";
import { stageBlockDeletion } from "./blockDeletion";
import type { Tomo3DBlockInstance } from "../core/projectIO";

const empty = {
  hiddenMeshIds:[], lockedMeshIds:[], hiddenCurveIds:[], lockedCurveIds:[], layers:[],
};
const ids = (...selected:string[]) => new Set(selected);
const instance:Tomo3DBlockInstance = {
  id:"door", blockName:"D", objectIds:["left","right"], insertion:[0,0,0], angleDeg:0, scale:1,
};

it.each(["hiddenMeshIds","lockedMeshIds","hiddenCurveIds","lockedCurveIds"] as const)(
  "refuses one blocked ordinary member plus one editable member (%s)", key => {
    const selected = ids("protected","editable");
    // The old guard only understood block ownership and authorized both loose IDs.
    expect(stageBlockDeletion([],selected,ids("protected")).ok).toBe(true);
    expect(stageOrdinaryDelete(selected,{...empty,[key]:["protected"]})).toEqual({ok:false});
    expect([...selected]).toEqual(["protected","editable"]);
  },
);

it("uses the specific layer mask IDs and allows other members of the same partially masked layer", () => {
  const mask = {...empty,layers:[{
    name:"Current", color:[0,0,0] as [number,number,number],
    layerHidden:{meshIds:["hidden-m"],curveIds:["hidden-c"]},
    layerLocked:{meshIds:["locked-m"],curveIds:["locked-c"]},
  }]};
  for (const id of ["hidden-m","hidden-c","locked-m","locked-c"])
    expect(stageOrdinaryDelete(ids(id,"editable"),mask)).toEqual({ok:false});
  expect(stageOrdinaryDelete(ids("editable"),mask).ok).toBe(true);
  expect(stageOrdinaryDelete(ids(),mask).ok).toBe(true);
});

it("retains complete-only block validation after permission checks", () => {
  const selected = ids("left");
  const partial = stageOrdinaryDelete(selected,empty);
  if (!partial.ok) throw Error("unmasked selection was rejected");
  expect(stageBlockDeletion([instance],selected,partial.unavailable).ok).toBe(false);
  const both = ids("left","right"), complete = stageOrdinaryDelete(both,empty);
  if (!complete.ok) throw Error("full visible block was rejected");
  expect(stageBlockDeletion([instance],both,complete.unavailable)).toEqual({ok:true,instances:[]});
  expect(stageOrdinaryDelete(both,{...empty,lockedCurveIds:["right"]})).toEqual({ok:false});
});

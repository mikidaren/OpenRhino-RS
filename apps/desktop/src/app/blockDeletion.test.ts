import { expect, it } from "vitest";
import { DocumentHistory } from "./documentHistory";
import { restoreBlockLinks, type BlockScene } from "./blockTransaction";
import { stageBlockDeletion } from "./blockDeletion";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import type { CurveData } from "../types/blueprint";

const fixture = (): BlockScene => {
  const line = (id:string):CurveData => ({
    id, kind:"Line", closed:false, points:[{x:0,y:0,z:0},{x:1,y:0,z:0}],
  });
  return {
    blocks:[{ name:"W", basePoint:[0,0,0], meshes:[], curves:[line("x"),line("y")] }],
    blockInstances:["a","b"].map(id => ({
      id, instanceId:id, blockName:"W", insertion:[0,0,0], scale:1, angleDeg:0,
      objectIds:[id+"1",id+"2"], memberIds:[id+"1",id+"2"],
    })),
    sceneMeshes:[], sceneCurves:["a1","a2","b1","b2","loose"].map(line),
  };
};
const ids = (...values:string[]) => new Set(values);

it("refuses partial and locked members without affecting another block or a loose selection", () => {
  const scene = fixture(), before = structuredClone(scene);
  expect(stageBlockDeletion(scene.blockInstances,ids("a1","loose"),ids()).ok).toBe(false);
  expect(stageBlockDeletion(scene.blockInstances,ids("a1","a2"),ids("a2")).ok).toBe(false);
  const loose = stageBlockDeletion(scene.blockInstances,ids("loose"),ids());
  expect(loose).toEqual({ok:true,instances:scene.blockInstances});
  expect(scene).toEqual(before);
});

it("removes the complete owner atomically, then Undo/Redo and save/reopen preserve surviving links", () => {
  const before = fixture(), selected = ids("a1","a2");
  const next = stageBlockDeletion(before.blockInstances,selected,ids());
  if (!next.ok) throw Error("full visible block refused");
  const rest = before.sceneCurves.filter(c => !selected.has(c.id ?? ""));
  expect(restoreBlockLinks({...before,sceneCurves:rest}).ok).toBe(false); // old Delete
  const after = {...before,sceneCurves:rest,blockInstances:next.instances};
  expect(restoreBlockLinks(after).ok).toBe(true);
  expect(next.instances).toEqual([before.blockInstances[1]]);
  expect(after.sceneCurves.map(c=>c.id)).toEqual(["b1","b2","loose"]);

  let live = before;
  const history = new DocumentHistory<BlockScene>();
  const read = () => live, set = (snapshot:BlockScene) => { live = snapshot; };
  history.commit(read, () => set(after), "record");
  expect(history.undo(read,set)).toBe(true);
  expect(live).toEqual(before);
  expect(restoreBlockLinks(live).ok).toBe(true);
  expect(history.redo(read,set)).toBe(true);
  expect(live).toEqual(after);
  const reopened = deserializeTomo3DProject(serializeTomo3DProjectStrict({
    blocks:live.blocks, blockInstances:live.blockInstances, meshes:live.sceneMeshes, curves:live.sceneCurves,
  }));
  if (!reopened.ok) throw Error(reopened.error);
  const p = reopened.project;
  expect(p.blockInstances).toEqual(next.instances);
  expect(p.blocks).toEqual(before.blocks);
  expect(restoreBlockLinks({
    blocks:p.blocks!, blockInstances:p.blockInstances!, sceneCurves:p.curves, sceneMeshes:p.meshes,
  }).ok).toBe(true);
});

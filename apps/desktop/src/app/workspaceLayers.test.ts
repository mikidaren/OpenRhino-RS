import { expect, it, vi } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import type { CurveData } from "../types/blueprint";
import { collectWorkspaceLayers, createLayerPanelActions, inspectWorkspaceLayers } from "./workspaceLayers";

const model = () => {
  const mesh = {...makeBox(2,3,4,{x:0,y:0,z:0}),id:"mesh",layer:"Frame"};
  const curve: CurveData = {id:"path",kind:"Line",closed:false,layer:"Frame",points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]};
  const layers = [
    {name:"Default",color:[12,34,56] as [number,number,number]},
    {name:"Frame",color:[56,34,12] as [number,number,number]},
  ];
  const scene = {layers, activeLayer:"Frame", sceneMeshes:[mesh], sceneCurves:[curve],
    hiddenMeshIds:[] as string[], hiddenCurveIds:[] as string[], lockedMeshIds:[] as string[], lockedCurveIds:[] as string[]};
  const run = {commit:vi.fn(),applyMasks:vi.fn(),refuseLayerDeletion:vi.fn(()=>false),log:vi.fn()};
  return {scene,run};
};
const actions = ({scene,run}:ReturnType<typeof model>)=>{
  const info=collectWorkspaceLayers(scene.layers,scene.sceneMeshes,scene.sceneCurves);
  return createLayerPanelActions(scene, info, inspectWorkspaceLayers(info), "en", run);
};

it("projects stored layers first, then discovered display objects without inventing a revision",()=>{
  const {scene}=model();
  const extras={...scene.sceneMeshes[0]!,id:"readonly-overlay",layer:"Referenced"};
  const info=collectWorkspaceLayers(scene.layers,[...scene.sceneMeshes,extras],scene.sceneCurves);
  expect(info.map(l=>[l.name,l.meshIds,l.curveIds])).toEqual([
    ["Default",[],[]],["Frame",["mesh"],["path"]],["Referenced",["readonly-overlay"],[]],
  ]);
  expect(scene.layers.map(l=>l.name)).toEqual(["Default","Frame"]);
});

it("does not take ownership of already-hidden members, or select a protected object",()=>{
  const m=model();
  m.scene.hiddenMeshIds.push("mesh");
  m.scene.hiddenCurveIds.push("path");
  const a=actions(m);
  a.toggleLayerVisible("Frame");
  a.selectLayerObjects("Frame");
  expect(m.run.applyMasks).not.toHaveBeenCalled();
  expect(m.run.commit).not.toHaveBeenCalled();
  m.scene.hiddenCurveIds.length=0;
  a.selectLayerObjects("Frame");
  expect(m.run.commit).toHaveBeenCalledWith({selectedMeshIds:[],selectedCurveIds:["path"]});
});

it("recovers the Default layer in a single editable-layer deletion and reuses original geometry",()=>{
  const m=model();
  const mesh=m.scene.sceneMeshes[0]!;
  actions(m).deleteLayer("Frame");
  const [patch]=m.run.commit.mock.calls[0]!;
  expect(m.run.commit).toHaveBeenCalledTimes(1);
  expect(patch).toMatchObject({layers:[m.scene.layers[0]],activeLayer:"Default",sceneMeshes:[{layer:"Default"}]});
  expect(patch.sceneMeshes[0].positions).toBe(mesh.positions);
  expect(mesh.layer).toBe("Frame");
  const refused=model();
  refused.run.refuseLayerDeletion.mockReturnValue(true);
  actions(refused).deleteLayer("Frame");
  expect(refused.run.commit).not.toHaveBeenCalled();
});

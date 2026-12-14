import {expect, it, vi} from "vitest";
import {DocumentHistory} from "../app/documentHistory";
import type {LayerState} from "../app/types";
import {executeWorkflowCommandR69 as run} from "../rhino/workflowCommandsR69";
import type {CurveData} from "../types/blueprint";

const A: LayerState = {name:"A", color:[1,2,3]};
const line: CurveData = {id:"line", layer:"A", kind:"Line", closed:false,
  points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]};

it.each(["changelayer","copytolayer"])("%s: empty selection cannot create a layer or erase redo", command => {
  const history = new DocumentHistory<LayerState[]>();
  let layers = [A];
  const capture = () => structuredClone(layers);
  const restore = (next: LayerState[]) => { layers = next; };
  history.commit(capture, () => restore([A,{...A,name:"prior"}]));
  history.undo(capture,restore);
  const before = [history.marker,history.revision];
  const write = vi.fn(), log = vi.fn();
  const selectedMeshIds: string[] = [], selectedCurveIds: string[] = [];
  run(command,"Layer=New",{
    options:{Layer:"New"}, activeLayer:"A", layers:()=>layers, curves:[line],
    selectedMeshIds, selectedCurveIds, log,
    setLayers: next => history.commit(capture,()=>restore(next)),
    selectMeshes:write, selectCurves:write, setActiveLayer:write, addMeshes:write,
    addCurves:write, updateCurve:write, updateMesh:write, clearUndo:write,
  });
  expect(log).toHaveBeenCalledWith("error",expect.stringContaining("nothing selected"));
  expect(write).not.toHaveBeenCalled();
  expect([selectedMeshIds,selectedCurveIds]).toEqual([[],[]]);
  expect(layers).toEqual([A]);
  expect([history.marker,history.revision]).toEqual(before);
  expect(history.redo(capture,restore)).toBe(true);
  expect(layers.map(l=>l.name)).toEqual(["A","prior"]);
});

it.each(["changelayer","copytolayer","changetocurrentlayer"])("%s: valid selection keeps its target", command => {
  const setLayers = vi.fn(), setActiveLayer = vi.fn();
  const results: CurveData[] = [];
  const current = command === "changetocurrentlayer";
  run(command,current ? "" : "Layer=New",{
    options:current ? {} : {Layer:"New"}, activeLayer:"B", layers:[A,{...A,name:"B"}],
    selectedCurves:[line], setLayers, setActiveLayer,
    updateCurve:c=>results.push(c), addCurves:cs=>results.push(...cs),
  });
  expect(results.map(c=>c.layer)).toEqual([current ? "B" : "New"]);
  expect(setLayers).toHaveBeenCalledTimes(current ? 0 : 1);
  expect(setActiveLayer).not.toHaveBeenCalled();
  expect(line.layer).toBe("A");
});

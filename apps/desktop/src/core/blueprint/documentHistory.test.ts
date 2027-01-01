import { describe, expect, it } from "vitest";
import type { BlueprintGraph } from "../../types/blueprint";
import {
  createBlueprintEditorHistory, pushEditorSnapshot, stepEditorHistory, removeDeletedGroupMembers,
  type BlueprintCommentGroup,
} from "./documentHistory";

const graph = (ids: string[]): BlueprintGraph => ({
  version: "1.0", name: "Building graph", description: "",
  nodes: ids.map((id, i) => ({ id, kind: "input.float_slider", position:[i*100,20], params:{}, label:id })),
  wires:[],
});
const group = (id:string, nodeIds:string[]): BlueprintCommentGroup => ({
  id, label:`建筑：${id}`, nodeIds, x:-10, y:8, width:400, height:200, color:"#27685c",
});

describe("Blueprint document edit history", () => {
  it("undoes and redoes creating a frame without publishing geometry", () => {
    const g=graph(["a"]), groups=[group("rooms",["a"])];
    const history=pushEditorSnapshot(createBlueprintEditorHistory(),g,[],"groups");
    const undo=stepEditorHistory(history,g,groups,"undo");
    expect(undo.state.graph).toBeNull();
    expect(undo.state.groups).toEqual([]);
    const redo=stepEditorHistory(undo.history,g,undo.state.groups,"redo");
    expect(redo.state.graph).toBeNull();
    expect(redo.state.groups).toEqual(groups);
  });
  it("undoes and redoes removing only a frame, preserving every node and other frames",()=>{
    const g=graph(["a","b"]), original=[group("rooms",["a"]),group("floor",["b"])];
    const history=pushEditorSnapshot(createBlueprintEditorHistory(),g,original,"groups");
    const undo=stepEditorHistory(history,g,[original[1]],"undo");
    expect(undo.state.graph).toBeNull();
    expect(undo.state.groups).toEqual(original);
    expect(stepEditorHistory(undo.history,g,original,"redo").state.groups).toEqual([original[1]]);
  });
  it("prunes only deleted IDs across overlaps and removes emptied groups; undo restores IDs and positions atomically",()=>{
    const g=graph(["a","b","c"]), original=[group("rooms",["a","b"]),group("floor",["a"]),group("keep",["c"])];
    const groups=removeDeletedGroupMembers(original,new Set(["a"]));
    expect(groups).toEqual([{...original[0],nodeIds:["b"]},original[2]]);
    expect(groups[1]).toBe(original[2]);
    const later=graph(["b","c"]);
    const history=pushEditorSnapshot(createBlueprintEditorHistory(),g,original,"graph");
    const undo=stepEditorHistory(history,later,groups,"undo");
    expect(undo.state).toEqual({graph:g,groups:original});
    expect(stepEditorHistory(undo.history,g,original,"redo").state).toEqual({graph:later,groups});
  });
  it("keeps metadata and geometry operations in the same chronological stack",()=>{
    const before=graph(["a"]), after=graph(["a","b"]), all=[group("room",["a"])];
    let history=pushEditorSnapshot(createBlueprintEditorHistory(),before,[],"graph");
    history=pushEditorSnapshot(history,after,[],"groups");
    const undoGroup=stepEditorHistory(history,after,all,"undo");
    expect(undoGroup.state).toEqual({graph:null,groups:[]});
    const undoGraph=stepEditorHistory(undoGroup.history,after,[],"undo");
    expect(undoGraph.state).toEqual({graph:before,groups:[]});
    const redoGraph=stepEditorHistory(undoGraph.history,before,[],"redo");
    expect(redoGraph.state).toEqual({graph:after,groups:[]});
    const redoGroup=stepEditorHistory(redoGraph.history,after,[],"redo");
    expect(redoGroup.state).toEqual({graph:null,groups:all});
  });
  it("does not rewrite unrelated metadata or create history for no-op steps",()=>{
    const g=graph(["a"]), groups=[group("old-file",["a","old-stale-id"])];
    expect(removeDeletedGroupMembers(groups,new Set(["unrelated"]))).toBe(groups);
    const history=createBlueprintEditorHistory();
    expect(stepEditorHistory(history,g,groups,"undo").history).toBe(history);
  });
});

import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../core/projectIO";
import {restoreBlockLinks} from "./blockTransaction";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import type { CurveData } from "../types/blueprint";
import type { DocSnapshot } from "./types";
import { blockMemberIndex } from "../core/projectRelations";
import { DocumentStore } from "./documentStore";
import { useGroupBlockController } from "./useGroupBlockController";
import { groupInspectorSummary, useGroupEditGestures } from "./groupEditGestures";
import { useObjectClipboard } from "./useObjectClipboard";
import { stageGroupGumballRelations } from "./groupGumballRelations";

const ref = <T,>(current: T) => ({current});
const curve = (id: string, x = 0, y = 0): CurveData => ({
  kind: "Line", closed: false, id, name:id, layer: "Default",
  points: [{x,y,z:0},{x:x+1,y,z:0}],
});
function mount<T>(read: () => T): T {
  let value!: T;
  function Host() { value = read(); return null; }
  renderToStaticMarkup(createElement(Host));
  return value;
}
function fixture() {
  const store = new DocumentStore<Partial<DocSnapshot>>();
  const groupBlock = mount(useGroupBlockController);
  const capture = () => structuredClone({
    groups: groupBlock.groupsRef.current, blocks: groupBlock.blocksRef.current,
    blockInstances: groupBlock.blockInstancesRef.current, historyLinks: [...groupBlock.historyLinksRef.current],
  });
  const restore = (saved: Partial<DocSnapshot>) =>
    groupBlock.restoreRelations(saved, blockMemberIndex(saved.blockInstances ?? []));
  const commit = (patch: Partial<DocSnapshot>, mode: "record" | "replace" | "update" = "record") =>
    store.commit(patch, capture, () => groupBlock.applyRelations(patch,
      patch.blockInstances ? blockMemberIndex(patch.blockInstances) : undefined), mode);
  const src = curve("rail", 2, 3);
  expect(commit({exactRegistry:null,sceneMeshes:[],sceneCurves: [src], groups:[{name:"Pair",ids:["rail","hidden"]}],
    blocks:[{name:"Module",basePoint:[1,2,0],meshes:[],curves:[src]}],
    blockInstances:[{id:"first",blockName:"Module",objectIds:["rail"],insertion:[20,0,0],scale:2,angleDeg:90},
      {id:"sibling",blockName:"Module",objectIds:[],insertion:[0,30,0],scale:3,angleDeg:180}],
    historyLinks:[["rail","parent"]]}, "replace")).toBe(true);
  const last = ref<string[]>([]);
  const log = vi.fn();
  const ports = {
    documentStore: store, groupBlock, sceneMeshesRef:store.refs.sceneMeshesRef, sceneCurvesRef:store.refs.sceneCurvesRef,
    archPropsMapRef:ref({}), activeLayerRef:ref("Default"), hiddenMeshIdsRef:ref<string[]>([]),
    selectedMeshIdsRef:ref<string[]>([]), lastCreatedIdsRef:last, subdCagesRef:ref(new Map()),
    resolveSelected: () => [], resolveSelectedCurves: () => [src], refuseRectangleLegacyEdit: () => false,
    bakeTransformed: () => { throw Error("unexpected mesh bake"); }, commit,
    uniqueCurveName:(name: string)=>name, uniqueMeshName:(name: string)=>name, log,
  };
  const clipboard = () => mount(() => useObjectClipboard(ports));
  return {store, groupBlock, commit, capture, restore, src, last, log, ports, clipboard};
}

it("uses the editable subset on mixed group entry, preserves ownership, and clears local selection on exit", () => {
  const f = fixture(), select = vi.fn(), clear = vi.fn();
  const gestures = mount(() => useGroupEditGestures(f.groupBlock, () => ({
    meshes:[{id:"hidden"}],curves:[f.src],hiddenMeshes:["hidden"],lockedMeshes:[],deletedMeshes:[],hiddenCurves:[],lockedCurves:[],
  }), select, clear, f.log));
  gestures.enterInspector("Pair");
  expect(f.groupBlock.groupEditCtxRef.current).toEqual({kind:"group",name:"Pair",memberIds:["rail","hidden"]});
  expect(select).toHaveBeenLastCalledWith([], ["rail"]);
  gestures.sketchupGroupEdit.current = true;
  gestures.handleDoubleClickMesh(null);
  expect(select).toHaveBeenLastCalledWith([], []);
  expect(clear).toHaveBeenCalledTimes(1);
  expect(f.groupBlock.groupEditCtxRef.current).toBeNull();
  expect(groupInspectorSummary(f.groupBlock, ["rail"])).toMatchObject({
    selectedGroupForInspector:{name:"Pair",memberCount:2},
    selectedBlockForInspector:{instanceId:"first",instanceCount:2,memberCount:1},
  });
});

it("composes edited instance inverse, definition basepoint and sibling placement exactly once", () => {
  const f = fixture(), g = f.groupBlock;
  g.groupEditCtxRef.current={kind:"block",instanceId:"first",blockName:"Module",memberIds:["rail"]};
  // Edited world [20,4,0] -> edited local [2,0,0] -> sibling world [-6,30,0].
  const input = curve("new",20,4);
  const {extraCurves,patch} = g.attachAndSyncNewBlockObjects([], [input]);
  expect(f.commit({...patch,sceneCurves:[f.src,input,...extraCurves]})).toBe(true);
  expect(extraCurves).toHaveLength(1);
  expect(extraCurves[0].points[0].x).toBeCloseTo(-6);
  expect(extraCurves[0].points[0].y).toBeCloseTo(30);
  expect(g.blockObjectMapRef.current.get("new")).toBe("first");
  expect(g.blockObjectMapRef.current.get(extraCurves[0].id!)).toBe("sibling");
  const local = g.blocksRef.current[0].curves[1].points[0];
  expect(local.x).toBeCloseTo(3); expect(local.y).toBeCloseTo(2);
  expect(input.points[0]).toEqual({x:20,y:4,z:0});
});

it("pastes the detached geometry and link in one edit; Undo/Redo restore the same placement and indexes", () => {
  const f = fixture(), api = f.clipboard(), g = f.groupBlock;
  api.copySelectionToClipboard();
  const before = f.store.revision;
  api.pasteClipboard();
  expect(f.store.revision).toBe(before+1);
  const id=f.last.current[0], owner=g.blockObjectMapRef.current.get(id);
  expect(f.store.getSnapshot().sceneCurves.slice(-1)[0]?.points[0]).toEqual({x:12,y:3,z:0});
  expect(g.blockInstancesRef.current.slice(-1)[0]).toEqual({id:owner,blockName:"Module",objectIds:[id],
    insertion:[30,0,0],scale:2,angleDeg:90});
  expect(f.store.undo(f.capture, f.restore)).toBe(true);
  expect(f.store.getSnapshot().sceneCurves.map(c=>c.id)).toEqual(["rail"]);
  expect(g.blockObjectMapRef.current.has(id)).toBe(false);
  expect([...g.historyLinksRef.current]).toEqual([["rail","parent"]]);
  expect(f.store.redo(f.capture,f.restore)).toBe(true);
  expect(f.store.getSnapshot().sceneCurves.map(c=>c.id)).toEqual(["rail",id]);
  expect(g.blockObjectMapRef.current.get(id)).toBe(owner);
});

it("rejects a paste callback pending across New; a fresh paste carries buffers but never foreign links", async () => {
  const f=fixture(), old=f.clipboard();
  old.copySelectionToClipboard();
  const pending=Promise.resolve().then(old.pasteClipboard);
  expect(f.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:[],blockInstances:[],groups:[],blocks:[{
    name:"Module",basePoint:[0,0,0],meshes:[],curves:[],
  }]}, "replace")).toBe(true);
  const revision=f.store.revision;
  await pending;
  expect(f.store.revision).toBe(revision);
  expect(f.last.current).toEqual([]);
  f.clipboard().pasteClipboard();
  expect(f.store.getSnapshot().sceneCurves).toHaveLength(1);
  expect(f.groupBlock.blockInstancesRef.current).toEqual([]);
  expect(f.groupBlock.blockObjectMapRef.current.size).toBe(0);
});

it("publishes no new selection or owners if the destination rejects the paste", () => {
  const f=fixture(), api=mount(()=>useObjectClipboard({...f.ports,commit:()=>false}));
  api.copySelectionToClipboard(); api.pasteClipboard();
  expect(f.groupBlock.blockInstancesRef.current).toHaveLength(2);
  expect(f.groupBlock.blockObjectMapRef.current.size).toBe(1);
  expect(f.last.current).toEqual([]);
  expect(f.log.mock.calls.some(([,msg]) => msg.startsWith("Paste:"))).toBe(false);
});

it("stages complete mixed-group copies without mutating original owners or linking partial groups", () => {
  const f=fixture(), g=f.groupBlock;
  const delta={mode:"translate" as const,translate:[5,0,0] as [number,number,number],
    scale:[2,2,2] as [number,number,number],rotateDeg:[0,0,90] as [number,number,number],
    pivot:[0,0,0] as [number,number,number],copy:true};
  const patch=stageGroupGumballRelations(g,delta,["hidden","rail"],[{id:"hidden"}],["mesh-new"],
    [f.src],["curve-new"],()=>"linked-new");
  expect(patch.groups?.slice(-1)[0]?.ids).toEqual(["curve-new","mesh-new"]);
  const copiedInst=patch.blockInstances?.slice(-1)[0];
  expect(copiedInst).toMatchObject({objectIds:["curve-new"],scale:4,angleDeg:180});
  expect(copiedInst!.insertion[0]).toBeCloseTo(5);
  expect(copiedInst!.insertion[1]).toBeCloseTo(40);
  expect(copiedInst!.insertion[2]).toBeCloseTo(0);
  expect(g.groupsRef.current).toHaveLength(1);
  expect(g.blockInstancesRef.current).toHaveLength(2);
  expect(stageGroupGumballRelations(g,delta,["rail"],[],[],[f.src],["other"],()=>"other-block").groups).toBeUndefined();
});

it("never installs staged linked additions in the pre-edit history frame or on a rejected commit", () => {
  const f=fixture(), g=f.groupBlock, before=f.capture();
  g.groupEditCtxRef.current={kind:"block",instanceId:"first",blockName:"Module",memberIds:["rail"]};
  const added=curve("created",20,4);
  const synced=g.attachAndSyncNewBlockObjects([], [added]);
  const publication={...synced.patch,sceneCurves:[f.src,added,...synced.extraCurves]};
  // The store refuses group relations in a restricted bake-scene transaction.
  const rejectedPublish=vi.fn();
  expect(f.store.commit(publication,f.capture,rejectedPublish,"record","bake-scene")).toBe(false);
  expect(rejectedPublish).not.toHaveBeenCalled();
  expect(f.capture()).toEqual(before);
  expect(g.groupEditCtxRef.current.memberIds).toEqual(["rail"]);
  expect(f.store.getSnapshot().sceneCurves.map(c=>c.id)).toEqual(["rail"]);
  expect(f.commit(publication)).toBe(true);
  const sibling=synced.extraCurves[0].id!;
  expect(g.groupEditCtxRef.current.memberIds).toEqual(["rail","created"]);
  expect(f.store.undo(f.capture,f.restore)).toBe(true);
  expect(f.store.getSnapshot().sceneCurves.map(c=>c.id)).toEqual(["rail"]);
  expect(g.blockInstancesRef.current[0].objectIds).toEqual(["rail"]);
  expect(g.blockObjectMapRef.current.has(sibling)).toBe(false);
  expect(f.capture()).toEqual(before);
  expect(f.store.redo(f.capture,f.restore)).toBe(true);
  expect(f.store.getSnapshot().sceneCurves.map(c=>c.id)).toEqual(["rail","created",sibling]);
  expect(g.blockObjectMapRef.current.get("created")).toBe("first");
  expect(g.blockObjectMapRef.current.get(sibling)).toBe("sibling");
  expect(g.blocksRef.current[0].curves).toHaveLength(2);
});

it("pastes a current instance when its definition gains members after Copy",()=>{
  const f=fixture(), api=f.clipboard(), g=f.groupBlock;
  api.copySelectionToClipboard();
  g.groupEditCtxRef.current={kind:"block",instanceId:"first",blockName:"Module",memberIds:["rail"]};
  const added=curve("new",20,4);
  const synced=g.attachAndSyncNewBlockObjects([], [added]);
  expect(f.commit({...synced.patch,sceneCurves:[f.src,added,...synced.extraCurves]})).toBe(true);
  const revision = f.store.revision;
  api.pasteClipboard();
  expect(f.store.revision).toBe(revision+1);
  const pasted=g.blockInstancesRef.current.slice(-1)[0]!;
  expect(pasted.blockName).toBe("Module");
  expect(pasted.objectIds).toEqual(f.last.current);
  expect(pasted.objectIds).toHaveLength(2);
  expect(f.store.getSnapshot().sceneCurves.slice(-1)[0]?.points[0]).toEqual({x:30,y:4,z:0});
});

it("does not label a mixed unrelated selection as a Group or Block",()=>{
  const f=fixture();
  expect(groupInspectorSummary(f.groupBlock,["rail","unrelated"])).toEqual({
    selectedGroupForInspector:null,selectedBlockForInspector:null,
  });
});

it("keeps aliases valid after Ctrl+V, Alt copy and addition to a genuinely reopened block",()=>{
  const f=fixture(),g=f.groupBlock;
  const loaded=deserializeTomo3DProject(serializeTomo3DProjectStrict({
    curves:[f.src],meshes:[],blocks:[{name:"Module",basePoint:[0,0,0],meshes:[],curves:[f.src]}],
    blockInstances:[{id:"first",blockName:"Module",objectIds:["rail"],insertion:[0,0,0],scale:1,angleDeg:0}],
  }));
  if(!loaded.ok)throw Error(loaded.error);
  const {curves,blocks,blockInstances}=loaded.project;
  expect(blockInstances?.[0]).toMatchObject({instanceId:"first",memberIds:["rail"]});
  expect(f.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:curves,blocks,blockInstances,groups:[]}, "replace")).toBe(true);
  const clipboard=f.clipboard(); clipboard.copySelectionToClipboard();clipboard.pasteClipboard();
  const copy=g.blockInstancesRef.current[1]!;
  expect(copy).toMatchObject({instanceId:copy.id,memberIds:copy.objectIds});
  const delta={mode:"translate" as const,copy:true,translate:[2,0,0] as [number,number,number],scale:[1,1,1] as [number,number,number],
    rotateDeg:[0,0,0] as [number,number,number],pivot:[0,0,0] as [number,number,number]};
  const alt=stageGroupGumballRelations(g,delta,["rail"],[],[],[f.src],["alt-rail"],()=>"alt-block");
  expect(alt.blockInstances?.[2]).toMatchObject({id:"alt-block",instanceId:"alt-block",objectIds:["alt-rail"],memberIds:["alt-rail"]});
  g.groupEditCtxRef.current={kind:"block",instanceId:"first",blockName:"Module",memberIds:["rail"]};
  const added=curve("added",1,2),prop=g.attachAndSyncNewBlockObjects([], [added]);
  expect(restoreBlockLinks({blocks:prop.patch.blocks!,blockInstances:prop.patch.blockInstances!,
    sceneMeshes:[],sceneCurves:[...f.store.getSnapshot().sceneCurves,added,...prop.extraCurves]}).ok).toBe(true);
});

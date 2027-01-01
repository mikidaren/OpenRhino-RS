import {useLayoutEffect,useRef} from "react";
import {findNativeLayerV2} from "./exactLayerCreationV2";
import type {ExactDocumentGraphV2,ExactLayerPanelActionV2} from "./exactDocumentEditV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {exactLooseLayerMembersV2,type NativeLayerSelectionV2} from "./exactLayerSelectionV2";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { LayerStateEntry } from "../rhino/layerStates";
import type { DocSnapshot, LayerState } from "./types";
import { LAYER_PALETTE } from "./constants";
import { rgbCss } from "./sceneHelpers";

export function inspectWorkspaceLayers(info: readonly LayerInfo[]): LayerStateEntry[] {
  return info.map(layer => ({
    name: layer.name, color: rgbCss(layer.color), visible: !layer.layerHidden, locked: !!layer.layerLocked,
  }));
}

type LayerInfo = LayerState & { meshIds: string[]; curveIds: string[] };
type LayerScene = Pick<DocSnapshot,
  "layers" | "activeLayer" | "sceneMeshes" | "sceneCurves" |
  "hiddenMeshIds" | "lockedMeshIds" | "hiddenCurveIds" | "lockedCurveIds"
>;
interface LayerPorts {
  commit: (patch: Partial<DocSnapshot>) => boolean | void;
  applyMasks: (entries: LayerStateEntry[], only: "visibility" | "lock") => void;
  refuseLayerDeletion: (name: string) => boolean;
  log: (kind: "info" | "error" | "result", text: string) => void;
  onLayerAdded?: () => void;
  selectExact?: (ids:readonly string[])=>NativeLayerSelectionV2|undefined;
  tryExactLayer?: (action:ExactLayerPanelActionV2) => boolean;
}

export function collectWorkspaceLayers(layers: readonly LayerState[], committedMeshes: readonly TriMeshData[], sceneCurves: readonly CurveData[], exact?:KernelReadProjectionV2, deletedMeshIds?:ReadonlySet<string>) {
    const map = new Map<string, LayerState & { meshIds: string[]; curveIds: string[] }>();
    for (const l of layers) map.set(l.name, { ...l, meshIds: [], curveIds: [] });
    for (const m of committedMeshes) {
      if(deletedMeshIds?.has(m.id))continue;
      const name = m.layer || "Default";
      let info = map.get(name);
      if (!info) {
        info = { name, color: m.color, meshIds: [], curveIds: [] };
        map.set(name, info);
      }
      info.meshIds.push(m.id);
    }
    for (const c of sceneCurves) {
      if (!c.id) continue;
      const name = c.layer || "Default";
      if (!map.has(name)) map.set(name,{name,color:c.color ?? [170,182,194],meshIds:[],curveIds:[]});
      map.get(name)!.curveIds.push(c.id);
    }
    if(exact?.documentGraph?.status==="ready")appendNativeLayerRows(map,exact.documentGraph,exact);
    else if(exact&&!exact.documentGraph){
      const loose=exactLooseLayerMembersV2(exact);
      if(loose.meshIds.length||loose.curveIds.length){
        const entry:LayerInfo=map.get("Default")??{name:"Default",color:[150,160,175],meshIds:[],curveIds:[]};
        entry.meshIds.push(...loose.meshIds);entry.curveIds.push(...loose.curveIds);map.set("Default",entry);
      }
    }
    return Array.from(map.values());
}

export function workspaceLayerObjectCounts(layerInfos: readonly LayerInfo[], exact?: KernelReadProjectionV2): Record<string, number> {
  const counts = Object.fromEntries(layerInfos.map((info) => [info.name, info.meshIds.length + info.curveIds.length]));
  if (exact && exact.documentGraph?.status !== "ready") {
    const defaultLayer=layerInfos.find(layer=>layer.name==="Default"),loose=exactLooseLayerMembersV2(exact);
    const ids=new Set([...(defaultLayer?.meshIds??[]),...(defaultLayer?.curveIds??[]),...loose.meshIds,...loose.curveIds]);
    if(ids.size>0)counts.Default=ids.size;
  }
  return counts;
}


function appendNativeLayerRows(map:Map<string,LayerInfo>, graph:ExactDocumentGraphV2, exact:KernelReadProjectionV2) {
  const native=new Map<string,LayerInfo>(), curveIds=new Set([...(exact.curveCaches??[]),...(exact.pointCaches??[])].map(c=>c.entityId));
  for(const l of graph.layers){
    const pending={name:l.name,color:[l.color[0],l.color[1],l.color[2]] as [number,number,number],meshIds:[],curveIds:[]};
    const prior=map.get(l.name);
    const row:LayerInfo=prior?{...pending,meshIds:prior.meshIds,curveIds:prior.curveIds}:pending;
    if(!l.visible)row.layerHidden={meshIds:row.meshIds,curveIds:row.curveIds};
    if(l.locked)row.layerLocked={meshIds:row.meshIds,curveIds:row.curveIds};
    map.set(l.name,row);
    native.set(l.id,row);
  }
  for(const o of graph.objects)if(o.owner.kind==="model"){
    const layer=native.get(o.layer);
    if(layer)(curveIds.has(o.entityId)?layer.curveIds:layer.meshIds).push(o.entityId);
  }
  for(const o of graph.instances)if(o.owner.kind==="model")native.get(o.layer)?.meshIds.push(o.id);
}

export function createLayerPanelActions(
  scene: LayerScene,
  layerInfos: readonly LayerInfo[],
  layersForInspector: readonly LayerStateEntry[],
  lang: string,
  ports: LayerPorts,
  newLayerName = "",
) {
  const { layers, activeLayer, sceneMeshes, sceneCurves, hiddenMeshIds, lockedMeshIds, hiddenCurveIds, lockedCurveIds } = scene;
  const { commit, applyMasks: applyLayerStateEntries, refuseLayerDeletion, log } = ports;
  const toggleLayerMask = (name: string, only: "visibility" | "lock") => {
    const entry = layersForInspector.find(l => l.name === name);
    if (!entry) return;
    const hide = only === "visibility";
    if(ports.tryExactLayer?.({kind:only,name,value:hide?!entry.visible:!entry.locked}))return;
    const members = layerInfos.find(l => l.name === name)!;
    if ((hide ? entry.visible : !entry.locked) &&
        members.meshIds.every(id => (hide ? hiddenMeshIds : lockedMeshIds).includes(id)) &&
        members.curveIds.every(id => (hide ? hiddenCurveIds : lockedCurveIds).includes(id))) {
      log("info", `Layer ${name}: no current members to change. Individual hides and locks are preserved.`);
      return;
    }
    applyLayerStateEntries([{ ...entry, visible: !entry.visible, locked: !entry.locked }], only);
    const action = hide ? (entry.visible ? "hidden" : "shown") : (entry.locked ? "unlocked" : "locked");
    log("result", `Layer ${name}: ${action} for current members only. Individual hides and locks are preserved.`);
  };
  const toggleLayerVisible = (name: string) => toggleLayerMask(name, "visibility");
  const toggleLayerLock = (name: string) => toggleLayerMask(name, "lock");

  const parseHexColor = (hex: string): [number, number, number] | null => {
    const m = hex.trim().match(/^#([0-9a-f]{6})$/i);
    if (!m) return null;
    const n = Number.parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  };

  const changeLayerColor = (name: string, hex: string) => {
    const color = parseHexColor(hex);
    if (!color) return;
    const shell=layers.find(layer=>layer.name===name);
    if(ports.tryExactLayer?.({kind:"color",name,color,...(shell?{shell:{visible:!shell.layerHidden,locked:!!shell.layerLocked}}:{})}))return;
    commit({
      layers: layers.some((l) => l.name === name)
        ? layers.map((l) => (l.name === name ? { ...l, color } : l))
        : [...layers, { name, color }],
    });
  };

  const addLayer = (requestedName?: string) => {
    const taken = new Set(layerInfos.map((l) => l.name));
    let name = (requestedName ?? newLayerName).trim();
    if (!name) {
      let n = 1;
      while (taken.has(`Layer ${n}`)) n += 1;
      name = `Layer ${n}`;
    }
    if (taken.has(name)) {
      log("error", `Layer “${name}” already exists.`);
      return;
    }
    const color = LAYER_PALETTE[layers.length % LAYER_PALETTE.length] as [number, number, number];
    if(ports.tryExactLayer?.({kind:"add",name,color})){ports.onLayerAdded?.();return;}
    commit({ layers: [...layers, { name, color }], activeLayer: name });
    ports.onLayerAdded?.();
    log("result", `Created layer “${name}” and made it current. New objects will land on it.`);
  };

  const deleteLayer = (name: string) => {
    if(ports.tryExactLayer?.({kind:"delete",name,activeLayer,legacyLayer:layers.some(l=>l.name.trim().toLowerCase()===name.trim().toLowerCase())}))return;
    if (name === "Default" || layers.length <= 1 || !layers.some((l) => l.name === name)) return;
    if(refuseLayerDeletion(name)) return;
    const hasDefault = layers.some((l) => l.name === "Default");
    const fallbackColor: [number, number, number] = [150, 160, 175];
    const nextLayers = layers.filter((l) => l.name !== name);
    if (!hasDefault) nextLayers.unshift({ name: "Default", color: fallbackColor });
    commit({
      layers: nextLayers,
      activeLayer: activeLayer === name ? "Default" : activeLayer,
      sceneMeshes: sceneMeshes.map((m) => (m.layer === name ? { ...m, layer: "Default" } : m)),
      sceneCurves: sceneCurves.map((c) => (c.layer === name ? { ...c, layer: "Default" } : c)),
    });
    log("result", `Deleted layer “${name}”. Its objects moved to “Default”.`);
  };

  const showAllLayers = () => {
    if(ports.tryExactLayer?.({kind:"show_all"}))return;
    applyLayerStateEntries(layersForInspector.map(l=>({...l,visible:true})), "visibility");
    log("result", "All layers shown. Individual hides preserved.");
  };

  const unlockAllLayers = () => {
    if(ports.tryExactLayer?.({kind:"unlock_all"}))return;
    applyLayerStateEntries(layersForInspector.map(l=>({...l,locked:false})), "lock");
    log("result", "All layers unlocked. Individual locks preserved.");
  };

  const selectLayerObjects = (name: string) => {
    const info = layerInfos.find((l) => l.name === name);
    if (!info) return;
    const meshIds = info.meshIds.filter(id => !hiddenMeshIds.includes(id) && !lockedMeshIds.includes(id));
    const curveIds = info.curveIds.filter(id => !hiddenCurveIds.includes(id) && !lockedCurveIds.includes(id));
    const exact = ports.selectExact?.([...meshIds,...curveIds]);
    const committedMeshes = new Set(sceneMeshes.map(mesh=>mesh.id));
    const committedCurves = new Set(sceneCurves.map(curve=>curve.id));
    const selectedMeshIds = meshIds.filter(id=>committedMeshes.has(id));
    const selectedCurveIds = curveIds.filter(id=>committedCurves.has(id));
    const unchanged = () => log("info", lang === "zh-CN"
      ? `图层“${name}”没有可选对象，已保留原选择。`
      : `No visible, unlocked objects on layer “${name}”. Selection unchanged.`);
    // A stale native renderer must not turn its IDs into a legacy selection.
    if (exact?.kind==="unchanged") { unchanged(); return; }
    const legacyCount=selectedMeshIds.length+selectedCurveIds.length;
    const count=(exact?.count??0)+(legacyCount&&commit({selectedMeshIds,selectedCurveIds})!==false?legacyCount:0);
    if (!count) { if(!legacyCount)unchanged(); return; }
    log("result", lang === "zh-CN"
      ? `已选择图层“${name}”中的 ${count} 个对象。`
      : `Selected ${count} object(s) on layer “${name}”.`);
  };

  const moveLayer = (name: string, direction: -1 | 1): boolean => {
    const index = layers.findIndex(layer => layer.name === name);
    const target = index + direction;
    if (index < 0 || target < 0 || target >= layers.length) return false;
    const next = [...layers];
    [next[index], next[target]] = [next[target]!, next[index]!];
    return commit({ layers: next }) !== false;
  };

  return { toggleLayerVisible, toggleLayerLock, changeLayerColor, addLayer, deleteLayer,
    showAllLayers, unlockAllLayers, selectLayerObjects, moveLayer };
}

/** The quick chooser must not make an inherited hidden or locked layer current.
 * Keep inherited masks out of the layer panel's local visibility controls. */
export function quickWorkspaceLayers(entries:readonly LayerStateEntry[], graph:KernelReadProjectionV2["documentGraph"]) {
  if(graph?.status!=="ready")return entries;
  const byId=new Map(graph.layers.map(layer=>[layer.id,layer]));
  return entries.map(entry=>{
    const matches=graph.layers.filter(layer=>layer.name===entry.name);
    if(matches.length===0)return entry;
    if(matches.length!==1)return {...entry,locked:true};
    let layer:ExactDocumentGraphV2["layers"][number]|undefined=matches[0];
    let visible=entry.visible,locked=entry.locked;
    for(let depth=0;layer&&depth<65;depth++,layer=byId.get(layer.parent??"")){
      visible&&=layer.visible; locked||=layer.locked;
    }
    return {...entry,visible,locked};
  });
}


/** Undo can remove a native-only layer without changing the shell layer list.
 * Retire a vanished current-layer label only when a preceding committed read
 * proves it belonged to this document; keep ordinary shell-layer selections. */
export function reconcileNativeCurrentLayerV2(previous:KernelReadProjectionV2|undefined,current:KernelReadProjectionV2|undefined,
    shell:readonly LayerState[],active:string):string|undefined {
  if(!previous||!current||previous.documentId!==current.documentId||previous.revision>=current.revision||
    previous.documentGraph?.status!=="ready"||current.documentGraph?.status==="unavailable"||
    !previous.documentGraph.layers.some(layer=>layer.name===active)||shell.some(layer=>layer.name===active))return;
  const graph=current.documentGraph;
  if(graph?.status==="ready"&&graph.layers.some(layer=>layer.name===active))return;
  const chooserRows=quickWorkspaceLayers(inspectWorkspaceLayers(collectWorkspaceLayers(shell,[],[],current)),graph);
  const nativeNames=new Set(graph?.layers.map(layer=>layer.name.trim().toLowerCase()));
  const isNative=(row:LayerStateEntry)=>nativeNames.has(row.name.trim().toLowerCase());
  const rows=chooserRows.filter(row=>!isNative(row)||graph&&!!findNativeLayerV2(graph,row.name));
  const native=rows.filter(isNative);
  const writable=(row:LayerStateEntry)=>row.visible&&!row.locked;
  return (native.find(row=>row.name==="Default"&&writable(row))??native.find(writable)??
    rows.find(row=>row.name==="Default"&&writable(row))??rows.find(writable)??native[0]??rows[0])?.name;
}

export function useNativeCurrentLayerV2(session:object,view:KernelReadProjectionV2|undefined,shell:readonly LayerState[],
    active:string,choose:(name:string)=>void) {
  const prior=useRef<{session:object;view:KernelReadProjectionV2|undefined}>();
  useLayoutEffect(()=>{
    const previous=prior.current;
    if(view?.documentGraph?.status!=="unavailable")prior.current={session,view};
    if(previous?.session!==session)return;
    const next=reconcileNativeCurrentLayerV2(previous.view,view,shell,active);
    if(next)choose(next);
  },[session,view,shell,active,choose]);
}

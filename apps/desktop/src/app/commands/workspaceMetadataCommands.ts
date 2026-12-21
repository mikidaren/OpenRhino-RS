import { releaseLayerIsolation, type LayerIsolationState } from "../../cad/layerIsolation";
import type { CommandLogEntry } from "../../types/blueprint";
import type { ObjectGroup } from "../appHelpers";
import { findOptString } from "../sceneHelpers";
import type { DocSnapshot } from "../types";

type Log = (kind: CommandLogEntry["kind"], message: string) => void;
type MeshIdentity = { id: string };
type CurveIdentity = { id?: string };
interface VisibilityHost {
  snapshot: () => Pick<DocSnapshot, "layers" | "selectedMeshIds" | "selectedCurveIds" |
    "hiddenMeshIds" | "hiddenCurveIds" | "lockedMeshIds" | "lockedCurveIds"> & {
    session: object;
    lang: string;
    layerIsolation: LayerIsolationState | null;
  };
  isolateRestore: { current: { hiddenMeshes: string[]; hiddenCurves: string[] } | null };
  meshes: () => readonly MeshIdentity[];
  curves: () => readonly CurveIdentity[];
  commit: (patch: Partial<DocSnapshot>) => boolean | void;
  log: Log;
}

export function applyVisibilityCommand(name: string, host: VisibilityHost): boolean {
  const {isolateRestore, meshes, curves, commit, log} = host;
  const {selectedMeshIds: meshSelection, selectedCurveIds: curveSelection, layers, hiddenMeshIds,
    hiddenCurveIds, lockedMeshIds, lockedCurveIds, layerIsolation: activeLayerIsolation, session, lang} = host.snapshot();
  if (name === "Hide") {
    const selected = meshSelection;
    const selectedCurves = curveSelection;
    if (layers.some(l => l.layerHidden?.meshIds.some(id => selected.includes(id)) ||
        l.layerHidden?.curveIds.some(id => selectedCurves.includes(id)))) {
      log("error", "Hide: selection already hidden by a layer. Release the layer first.");
      return true;
    }
    if (selected.length === 0 && selectedCurves.length === 0) {
      log("error", "Hide: nothing selected.");
      return true;
    }
    const owner = activeLayerIsolation;
    // An explicit Hide promotes these temporary hides to independent
    // hides, so leaving the isolation cannot reveal them again.
    const layerIsolation = owner?.session === session
      ? {...owner,...releaseLayerIsolation(owner,{meshIds:selected,curveIds:selectedCurves})}
      : undefined;
    commit({
      layerIsolation,
      hiddenMeshIds: Array.from(new Set([...hiddenMeshIds, ...selected])),
      hiddenCurveIds: Array.from(new Set([...hiddenCurveIds, ...selectedCurves])),
      selectedMeshIds: [],
      selectedCurveIds: [],
    });
    log("result", `Hide: ${selected.length + selectedCurves.length} object(s) hidden. Run Show to bring them back.`);
    return true;
  }
  if (name === "Show") {
    const hidden = new Set(hiddenMeshIds);
    const hiddenCurves = new Set(hiddenCurveIds);
    const selectedHidden = meshSelection.filter((id) => hidden.has(id));
    const selectedHiddenCurves = curveSelection.filter((id) => hiddenCurves.has(id));
    if (selectedHidden.length > 0 || selectedHiddenCurves.length > 0) {
      commit({
        hiddenMeshIds: hiddenMeshIds.filter((id) => !selectedHidden.includes(id)),
        hiddenCurveIds: hiddenCurveIds.filter((id) => !selectedHiddenCurves.includes(id)),
      });
      log("result", `Show: ${selectedHidden.length + selectedHiddenCurves.length} selected object(s) shown.`);
    } else {
      commit({ hiddenMeshIds: [], hiddenCurveIds: [] });
      log("result", "Show: all hidden objects shown.");
    }
    return true;
  }
  if (name === "Isolate") {
    if (activeLayerIsolation?.session === session) {
      log("info", lang === "zh-CN"
        ? "请先用 LayUniso 退出图层隔离。" : "Exit layer isolation with LayUniso first.");
      return true;
    }
    const selected = new Set([...meshSelection, ...curveSelection]);
    if (selected.size === 0) {
      log("error", "Isolate: select the object(s) to keep visible first.");
      return true;
    }
    const ids = meshes()
      .filter((m) => !selected.has(m.id))
      .map((m) => m.id);
    const curveIds = curves()
      .filter((c) => !selected.has(c.id ?? ""))
      .map((c) => c.id as string);
    isolateRestore.current = {
      hiddenMeshes: [...hiddenMeshIds],
      hiddenCurves: [...hiddenCurveIds],
    };
    commit({
      hiddenMeshIds: Array.from(new Set([...hiddenMeshIds, ...ids])),
      hiddenCurveIds: Array.from(new Set([...hiddenCurveIds, ...curveIds])),
    });
    log("result", `Isolate: ${selected.size} object(s) kept, ${ids.length + curveIds.length} hidden.`);
    return true;
  }
  if (name === "Lock") {
    const selected = meshSelection.filter(id=>!lockedMeshIds.includes(id) && !hiddenMeshIds.includes(id) && meshes().some(m=>m.id===id));
    const selectedCurves = curveSelection.filter(id=>!lockedCurveIds.includes(id) && !hiddenCurveIds.includes(id) && curves().some(c=>c.id===id));
    if (selected.length !== meshSelection.length || selectedCurves.length !== curveSelection.length ||
        layers.some(l=>l.layerHidden?.meshIds.some(id=>selected.includes(id)) || l.layerHidden?.curveIds.some(id=>selectedCurves.includes(id)))) {
      log("error", "Lock: selection contains unavailable objects. No locks changed."); return true;
    }
    if (layers.some(l => l.layerLocked?.meshIds.some(id => selected.includes(id)) ||
        l.layerLocked?.curveIds.some(id => selectedCurves.includes(id)))) {
      log("error", "Lock: selection already locked by a layer. Release the layer first.");
      return true;
    }
    if (selected.length === 0 && selectedCurves.length === 0) {
      log("error", "Lock: nothing selected.");
      return true;
    }
    const selSet = new Set(selected);
    const curveSet = new Set(selectedCurves);
    if (commit({
      lockedMeshIds: Array.from(new Set([...lockedMeshIds, ...selected])),
      lockedCurveIds: Array.from(new Set([...lockedCurveIds, ...selectedCurves])),
      selectedMeshIds: meshSelection.filter((id) => !selSet.has(id)),
      selectedCurveIds: curveSelection.filter((id) => !curveSet.has(id)),
    }) === false) return true;
    log("result", `Lock: ${selected.length + selectedCurves.length} object(s) locked (excluded from picking/editing).`);
    return true;
  }
  if (name === "Unlock" || name === "UnlockAll") {
    // Effective arrays include IDs owned by the layer lock. Removing those
    // would also trim the owning layer records during document publication.
    const layerMeshes = new Set(layers.flatMap(layer=>layer.layerLocked?.meshIds ?? []));
    const layerCurves = new Set(layers.flatMap(layer=>layer.layerLocked?.curveIds ?? []));
    const nextMeshes = lockedMeshIds.filter(id=>layerMeshes.has(id));
    const nextCurves = lockedCurveIds.filter(id=>layerCurves.has(id));
    const count = lockedMeshIds.length + lockedCurveIds.length - nextMeshes.length - nextCurves.length;
    if (!count) { log("info", "Unlock: no object-level locks to release."); return true; }
    if (commit({ lockedMeshIds: nextMeshes, lockedCurveIds: nextCurves }) !== false)
      log("result", `Unlock: ${count} object-level lock(s) released. Layer locks are unchanged.`);
    return true;
  }
  if (name === "ShowSelected" || name === "UnlockSelected") {
    const hide = name === "ShowSelected";
    const meshMask = hide ? hiddenMeshIds : lockedMeshIds;
    const curveMask = hide ? hiddenCurveIds : lockedCurveIds;
    const meshLive = new Set(meshes().map(m=>m.id)), curveLive = new Set(curves().map(c=>c.id));
    const layerMasks = layers.map(l=>hide ? l.layerHidden : l.layerLocked);
    const selectedMeshes = new Set(meshSelection.filter(id=>meshLive.has(id) && meshMask.includes(id) &&
      !layerMasks.some(mask=>mask?.meshIds.includes(id))));
    const selectedCurves = new Set(curveSelection.filter(id=>curveLive.has(id) && curveMask.includes(id) &&
      !layerMasks.some(mask=>mask?.curveIds.includes(id))));
    const count = selectedMeshes.size + selectedCurves.size;
    if (!count) {
      log("info", `${name}: no selected objects with an independent ${hide?"hide":"lock"} state. Layer overrides are unchanged.`);
      return true;
    }
    const nextMeshes = meshMask.filter(id=>!selectedMeshes.has(id));
    const nextCurves = curveMask.filter(id=>!selectedCurves.has(id));
    if (commit(hide ? {hiddenMeshIds:nextMeshes,hiddenCurveIds:nextCurves}
      : {lockedMeshIds:nextMeshes,lockedCurveIds:nextCurves}) !== false)
      log("result", `${name}: ${count} object(s) ${hide?"shown":"unlocked"}.`);
    return true;
  }
  if (name === "Unisolate") {
    if (activeLayerIsolation?.session === session) {
      log("info", lang === "zh-CN"
        ? "请先用 LayUniso 退出图层隔离。" : "Exit layer isolation with LayUniso first.");
      return true;
    }
    const restore = isolateRestore.current;
    if (!restore) {
      log("info", lang === "zh-CN"
        ? "没有可解除的对象隔离，现有隐藏状态不变。若要显示全部隐藏对象，请使用 Show。"
        : "No object isolation to restore. Existing visibility is unchanged. Use Show to reveal all hidden objects.");
      return true;
    }
    isolateRestore.current = null;
    commit({ hiddenMeshIds: restore.hiddenMeshes, hiddenCurveIds: restore.hiddenCurves });
    log("result", "Unisolate: restored the pre-Isolate visibility.");
    return true;
  }
  if (name === "HideSwap" || name === "LockSwap") {
    const allMeshIds = meshes().map((m) => m.id);
    const allCurveIds = curves()
      .map((c) => c.id)
      .filter((id): id is string => !!id);
    if (name === "HideSwap") {
      const hidden = new Set(hiddenMeshIds);
      const hiddenCurves = new Set(hiddenCurveIds);
      const nextHidden = allMeshIds.filter((id) => !hidden.has(id));
      const nextHiddenCurves = allCurveIds.filter((id) => !hiddenCurves.has(id));
      commit({
        hiddenMeshIds: nextHidden,
        hiddenCurveIds: nextHiddenCurves,
        selectedMeshIds: [],
        selectedCurveIds: [],
      });
      log(
        "result",
        `HideSwap: ${hidden.size + hiddenCurves.size} shown, ${nextHidden.length + nextHiddenCurves.length} hidden.`,
      );
    } else {
      const locked = new Set(lockedMeshIds);
      const lockedCurves = new Set(lockedCurveIds);
      const nextLocked = allMeshIds.filter((id) => !locked.has(id));
      const nextLockedCurves = allCurveIds.filter((id) => !lockedCurves.has(id));
      commit({
        lockedMeshIds: nextLocked,
        lockedCurveIds: nextLockedCurves,
        selectedMeshIds: [],
        selectedCurveIds: [],
      });
      log(
        "result",
        `LockSwap: ${locked.size + lockedCurves.size} unlocked, ${nextLocked.length + nextLockedCurves.length} locked.`,
      );
    }
    return true;
  }
  return false;
}

interface GroupHost {
  groups: readonly ObjectGroup[];
  meshSelection: readonly string[];
  curveSelection: readonly string[];
  lang: string;
  visibleMeshes: () => readonly MeshIdentity[];
  visibleCurves: () => readonly CurveIdentity[];
  applySelection: (meshIds: string[], curveIds: string[], label: string) => void;
  setGroupsLive: (groups: ObjectGroup[]) => boolean | void;
  refuseRectangleLegacyEdit: (name: string, ids: string[]) => boolean;
  log: Log;
}
export function applyGroupCommand(name: string, options: Record<string,string>, host: GroupHost): boolean {
  const {groups, meshSelection, curveSelection, lang, visibleMeshes, visibleCurves,
    applySelection, setGroupsLive, refuseRectangleLegacyEdit, log} = host;
  if (name === "Group") {
    const selected = [...new Set([...meshSelection, ...curveSelection])];
    if (refuseRectangleLegacyEdit(name,selected)) return true;
    const visible = new Set([...visibleMeshes(),...visibleCurves()].map(item=>item.id));
    if (selected.some(id=>!visible.has(id))) {
      log("error", "Group: selection contains an unavailable object. Group membership is unchanged.");
      return true;
    }
    if (selected.length < 2) {
      log("error", "Group: select at least two distinct objects.");
      return true;
    }
    const requested = (findOptString(options, ["Name", "Group"]) ?? "").trim();
    let gname = requested;
    if (!gname) {
      let n = groups.length + 1;
      while (groups.some((g) => g.name === `Group ${String(n).padStart(2, "0")}`)) n += 1;
      gname = `Group ${String(n).padStart(2, "0")}`;
    }
    const existing = groups.find((g) => g.name.toLowerCase() === gname.toLowerCase());
    const next = existing
      ? groups.map((g) =>
          g === existing ? { ...g, ids: Array.from(new Set([...g.ids, ...selected])) } : g,
        )
      : [...groups, { name: gname, ids: selected }];
    if (setGroupsLive(next) === false) return true;
    log("result", `Group: ${selected.length} object(s) in “${gname}”${existing ? " (merged)" : ""}.`);
    return true;
  }
  if (name === "Ungroup") {
    const selected = new Set([...meshSelection, ...curveSelection]);
    if (selected.size === 0) {
      log("error", "Ungroup: nothing selected.");
      return true;
    }
    if (refuseRectangleLegacyEdit(name,[...selected])) return true;
    const visible = new Set([...visibleMeshes(),...visibleCurves()].map(item=>item.id));
    if ([...selected].some(id=>!visible.has(id))) {
      log("error", "Ungroup: selection contains an unavailable object. Group membership is unchanged.");
      return true;
    }
    const before = groups.length;
    const next = groups
      .map((g) => ({ ...g, ids: g.ids.filter((id) => !selected.has(id)) }))
      .filter((g) => g.ids.length > 0);
    if (!next.some((g,i)=>g.ids.length !== groups[i]?.ids.length) && next.length === before) {
      log("info", "Ungroup: the selected objects do not belong to a group.");
      return true;
    }
    if (setGroupsLive(next) === false) return true;
    log("result", `Ungroup: removed the selection from groups (${before - next.length} empty group(s) dissolved).`);
    return true;
  }
  if (name === "AddToGroup" || name === "RemoveFromGroup") {
    const selected = [...meshSelection, ...curveSelection];
    if (name==="AddToGroup" && refuseRectangleLegacyEdit(name,selected)) return true;
    if (selected.length === 0) {
      log("error", `${name}: nothing selected.`);
      return true;
    }
    const requested = (findOptString(options, ["Name", "Group"]) ?? "").trim();
    if (!requested) {
      log(
        "error",
        `${name}: enter Name=GroupName (${groups.map((g) => g.name).join(", ") || "no groups yet"}).`,
      );
      return true;
    }
    const group = groups.find((g) => g.name.toLowerCase() === requested.toLowerCase());
    if (!group) {
      log("error", `${name}: group “${requested}” not found.`);
      return true;
    }
    const selectedSet = new Set(selected);
    const next = groups
      .map((g) =>
        g.name !== group.name
          ? g
          : name === "AddToGroup"
            ? { ...g, ids: Array.from(new Set([...g.ids, ...selected])) }
            : { ...g, ids: g.ids.filter((id) => !selectedSet.has(id)) },
      )
      .filter((g) => g.ids.length > 0 || g.name !== group.name);
    if (setGroupsLive(next) === false) return true;
    log(
      "result",
      `${name}: ${selected.length} object(s) ${name === "AddToGroup" ? "added to" : "removed from"} “${group.name}”.`,
    );
    return true;
  }
  if (name === "SelGroup") {
    const requested = (findOptString(options, ["Name", "Group"]) ?? "").trim();
    const selected = new Set([...meshSelection, ...curveSelection]);
    const targets = requested
      ? groups.filter((g) => g.name.toLowerCase() === requested.toLowerCase())
      : groups.filter((g) => g.ids.some((id) => selected.has(id)));
    if (targets.length === 0) {
      log(
        "info",
        `SelGroup: no matching group${requested ? ` “${requested}”` : " for the selection"} (${groups.length} group(s) exist).`,
      );
      return true;
    }
    const ids = Array.from(new Set(targets.flatMap((g) => g.ids)));
    // Layer masks own specific object IDs; a partially masked layer may
    // still contain editable objects. Use the same effective masks as Move.
    const visibleMeshIds = new Set(visibleMeshes().map((m) => m.id));
    const visibleCurveIds = new Set(visibleCurves().map((c) => c.id));
    const meshIds = ids.filter((id) => visibleMeshIds.has(id));
    const curveIds = ids.filter((id) => visibleCurveIds.has(id));
    const label = `SelGroup ${targets.map((g) => g.name).join(", ")}`;
    if (!meshIds.length && !curveIds.length) {
      log("info", lang === "zh-CN"
        ? `${label}：没有可选成员。请显示并解锁相关图层或对象；原选区未变。`
        : `${label}: no visible, unlocked group members. Show or unlock the relevant layers or objects. Existing selection unchanged.`);
      return true;
    }
    applySelection(meshIds, curveIds, label);
    return true;
  }
  return false;
}

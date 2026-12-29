/* Pre-seeded verbatim UTF-8 slice from App.tsx L11023-L11656. */
/* eslint-disable @typescript-eslint/no-explicit-any */
import { clone, findOptString, fmt2, uid } from "../sceneHelpers";
import { defaultArchProps } from "../../rhino/arch";
import type { CurveData, TriMeshData, Vec3 } from "../../types/blueprint";
import type { Pt } from "../types";
import type { ClippingPlaneConfig } from "../../viewport/controlPoints";
import type { ClippingSectionState } from "../../viewport/rhino8";
import type { NamedViewBookmark } from "../../components/NamedViewsPopover";

export type WaveLAndR8CommandContext = Record<string, any>;

export async function executeWaveLAndR8Command(ctx: WaveLAndR8CommandContext, name: string, rawArgs: string, options: Record<string, string>): Promise<boolean> {
  const { activeLayerRef, allMeshesNow, archPropsMapRef, boundsOfPoints, clippingPlaneRef, clippingSectionPlane, clippingSectionsRef, commit, computeAutoCPlane, createClippingSection, createClippingSectionFromAxis, extractClippingSliceMeshes, finishCreatedMesh, hiddenCurveIdsRef, log, NAMED_VIEWS_STORAGE_KEY, namedCplanesRef, namedViewSeqRef, namedViewsRef, num, planeToCPlaneState, refuseRectangleLegacyEdit, replaceResult, resolveSelected, resultRef, saveNamedCPlanes, sceneCurvesRef, sceneMeshesRef, selectedClippingSectionIdRef, selectedCurveIdsRef, selectedMeshIdsRef, setClippingPlane, setClippingSections, setCPlaneLive, setNamedCplanes, setNamedViews, setPointsOn, setRestoreCameraSignal, setSelectedClippingSectionId, setSelectedCurveIds, setSelectedMeshIds, setTurntable, shrinkWrapMeshes, subdCagesRef, subObjectRef, turntableRef, updateClippingSectionDrawing, vec } = ctx;
  /* ---- Wave L: PointsOn / ClippingPlane / Turntable / SetMaterial / SlicePlane ---- */
  const axisIndex: Record<ClippingPlaneConfig["axis"], number> = { x: 0, y: 1, z: 2 };
  const axisFromNormal = (n: Pt): ClippingPlaneConfig["axis"] => {
    const ax = Math.abs(n[0]);
    const ay = Math.abs(n[1]);
    const az = Math.abs(n[2]);
    return ax >= ay && ax >= az ? "x" : ay >= az ? "y" : "z";
  };
  const sceneAxisMidpoint = (axis: ClippingPlaneConfig["axis"]): number => {
    const idx = axisIndex[axis];
    let min = Infinity;
    let max = -Infinity;
    let found = false;
    for (const m of allMeshesNow()) {
      for (const p of m.positions) {
        const v = p[idx];
        if (!Number.isFinite(v)) continue;
        found = true;
        if (v < min) min = v;
        if (v > max) max = v;
      }
    }
    return found ? (min + max) / 2 : axis === "z" ? 15 : 0;
  };
  if (name === "PointsOn") {
    setPointsOn(true);
    const hiddenCurves = new Set(hiddenCurveIdsRef.current);
    const resultCurves = resultRef.current?.curves ?? [];
    const combined: Array<{ curve: CurveData; source: "result" | "scene"; index: number }> = [
      ...resultCurves.map((curve: any, index: number) => ({ curve, source: "result" as const, index })),
      ...sceneCurvesRef.current.map((curve: any, index: number) => ({ curve, source: "scene" as const, index })),
    ];
    const visible = combined.filter((e, idx) =>
      !hiddenCurves.has(e.curve.id || `curve_${idx}`),
    );
    let selCurveIds = [...selectedCurveIdsRef.current];
    let selMeshIds = [...selectedMeshIdsRef.current];
    if (selCurveIds.length === 0 && selMeshIds.length === 0) {
      const firstVisible = visible[0];
      const firstSubD = [...subdCagesRef.current.entries()].find(([id]) =>
        allMeshesNow().some((m: any) => m.id === id),
      );
      if (firstVisible) {
        selCurveIds = [firstVisible.curve.id || "curve_0"];
      } else if (firstSubD) {
        selMeshIds = [firstSubD[0]];
      }
      if (selCurveIds.length > 0) {
        selectedCurveIdsRef.current = selCurveIds;
        setSelectedCurveIds(selCurveIds);
      }
      if (selMeshIds.length > 0) {
        selectedMeshIdsRef.current = selMeshIds;
        setSelectedMeshIds(selMeshIds);
      }
    }
    const curveByOverlayId = new Map<string, CurveData>();
    visible.forEach((e, idx) => curveByOverlayId.set(e.curve.id || `curve_${idx}`, e.curve));
    let cpCount = 0;
    for (const id of selCurveIds) {
      const curve = curveByOverlayId.get(id) ?? combined.find((e) => e.curve.id === id)?.curve;
      if (curve) cpCount += curve.points.length;
    }
    for (const id of selMeshIds) {
      const cage = subdCagesRef.current.get(id);
      if (cage) cpCount += cage.vertices.length;
    }
    log(
      cpCount > 0 ? "result" : "info",
      cpCount > 0
        ? `PointsOn: ${cpCount} control point(s) visible — drag a white grip to deform live (PointsOff hides them).`
        : "PointsOn: no curve or SubD object to show control points for — create or select a curve/SubD first.",
    );
    return true;
  }
  if (name === "PointsOff") {
    setPointsOn(false);
    log("result", "PointsOff: control points hidden (PointsOn shows them again).");
    return true;
  }
  if (name === "ClippingPlane") {
    const prevClip = clippingPlaneRef.current;
    const axisRaw = (findOptString(options, ["Axis"]) ?? "").trim().toLowerCase();
    const axis: ClippingPlaneConfig["axis"] =
      axisRaw === "x" || axisRaw === "y" || axisRaw === "z"
        ? axisRaw
        : axisFromNormal(vec(["Normal", "Direction"], [0, 0, 1]));
    const idx = axisIndex[axis];
    const positionOpt = num(["Position", "Distance", "Offset"], Number.NaN);
    const pointVec = vec(["Point", "Center", "Origin"], [0, 0, 0]);
    let position = prevClip.position;
    if (Number.isFinite(positionOpt)) {
      position = positionOpt;
    } else if (pointVec[idx] !== 0) {
      position = pointVec[idx];
    } else if (!prevClip.enabled) {
      position = sceneAxisMidpoint(axis);
    }
    const flipRaw = (findOptString(options, ["Flip"]) ?? "").trim().toLowerCase();
    const flip =
      flipRaw === "true" || flipRaw === "1" || flipRaw === "yes"
        ? true
        : flipRaw === "false" || flipRaw === "0" || flipRaw === "no"
          ? false
          : (prevClip.flip ?? false);
    const hasExplicitParams =
      axisRaw !== "" ||
      Number.isFinite(positionOpt) ||
      pointVec[0] !== 0 || pointVec[1] !== 0 || pointVec[2] !== 0 ||
      flipRaw !== "";
    const nextClip: ClippingPlaneConfig = {
      ...prevClip,
      enabled: hasExplicitParams ? true : !prevClip.enabled,
      axis,
      position,
      flip,
    };
    clippingPlaneRef.current = nextClip;
    setClippingPlane(nextClip);
    log(
      "result",
      nextClip.enabled
        ? `ClippingPlane: ON — sectional cut axis=${axis} position=${fmt2(position)}${flip ? " (flipped)" : ""} (re-run to toggle off).`
        : "ClippingPlane: OFF — section cut removed.",
    );
    return true;
  }
  if (name === "Turntable") {
    const nextTurntable = !turntableRef.current;
    turntableRef.current = nextTurntable;
    setTurntable(nextTurntable);
    log(
      "result",
      `Turntable: ${nextTurntable ? "ON — viewport orbits continuously for presentation" : "OFF — orbit stopped"}.`,
    );
    return true;
  }
  if (name === "SetMaterial") {
    const rawR = num(["r", "Red"], 0.8);
    const rawG = num(["g", "Green"], 0.8);
    const rawB = num(["b", "Blue"], 0.8);
    const use255 = rawR > 1.001 || rawG > 1.001 || rawB > 1.001;
    const channel = (v: number): number => {
      const scaled = use255 ? v : v * 255;
      return Math.round(Math.min(255, Math.max(0, Number.isFinite(scaled) ? scaled : 0)));
    };
    const color: [number, number, number] = [channel(rawR), channel(rawG), channel(rawB)];
    const clamp01 = (v: number): number => Math.min(1, Math.max(0, v));
    const opacity = clamp01(num(["opacity"], 1));
    const roughness = clamp01(num(["roughness"], 0.4));
    const metalness = clamp01(num(["metalness"], 0));
    const patch: {
      color: [number, number, number];
      opacity: number;
      roughness: number;
      metalness: number;
    } = { color, opacity, roughness, metalness };
    const selected = resolveSelected();
    const targets = selected.length > 0 ? selected : allMeshesNow().slice(-1);
    if(refuseRectangleLegacyEdit(name,targets.map((mesh: any)=>mesh.id))) return true;
    if (targets.length === 0) {
      log("error", "SetMaterial: no mesh in scene — create geometry first.");
      return true;
    }
    // Stage once: committing only the inspector fields after a live PBR
    // update would have put the new colour into the undo snapshot.
    const ids = new Set(targets.map((m: any)=>m.id));
    const applied = ids.size;
    const hex = `#${color.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
    const archPropsMap = {...archPropsMapRef.current};
    for (const m of targets) archPropsMap[m.id] = {
      ...(archPropsMap[m.id] ?? defaultArchProps(m)),
      customColor:hex, customOpacity:opacity, customRoughness:roughness, customMetalness:metalness,
    };
    const paint = (m:TriMeshData) => ids.has(m.id) ? {...m,...patch} : m;
    const scene = sceneMeshesRef.current;
    const cages = new Map(subdCagesRef.current);
    for (const id of ids) {
      const cage = cages.get(id);
      if (cage) cages.set(id,{...cage,color:[...color]});
    }
    commit({
      archPropsMap,
      ...(scene.some((m: any)=>ids.has(m.id)) ? {sceneMeshes:scene.map(paint)} : {}),
      ...(targets.some((m: any)=>cages.has(m.id)) ? {subdCages:[...cages]} : {}),
    });
    const evaluated = resultRef.current;
    if (evaluated?.meshes.some((m: any)=>ids.has(m.id)))
      replaceResult({...evaluated,meshes:evaluated.meshes.map(paint)});
    log(
      "result",
      `SetMaterial: ${applied} mesh(es) → rgb(${color[0]}, ${color[1]}, ${color[2]}) opacity ${fmt2(opacity)} roughness ${fmt2(roughness)} metalness ${fmt2(metalness)} (live in viewport).`,
    );
    return true;
  }
  if (name === "SlicePlane") {
    const axis = axisFromNormal(vec(["Normal", "Direction"], [0, 0, 1]));
    const idx = axisIndex[axis];
    const pointVec = vec(["Point", "Center", "Origin"], [0, 0, 0]);
    const position = pointVec[idx] !== 0 ? pointVec[idx] : sceneAxisMidpoint(axis);
    const prevClip = clippingPlaneRef.current;
    const nextClip: ClippingPlaneConfig = { ...prevClip, enabled: true, axis, position };
    clippingPlaneRef.current = nextClip;
    setClippingPlane(nextClip);
    const selectedCount = resolveSelected().length;
    log(
      "info",
      `SlicePlane: browser viewport cannot split solids — opened ClippingPlane section cut (axis=${axis}, position=${fmt2(position)})` +
        `${selectedCount > 0 ? ` for ${selectedCount} selected mesh(es)` : ""}; re-run ClippingPlane to toggle it off.`,
    );
    return true;
  }
  
  /* ---- Wave R8-1B: ShrinkWrap / ClippingSections / AutoCPlane ---- */
  {
    const syncClippingSections = (next: ClippingSectionState[]) => {
      clippingSectionsRef.current = next;
      setClippingSections(next);
    };
    const syncSelectedClippingSection = (id: string | null) => {
      selectedClippingSectionIdRef.current = id;
      setSelectedClippingSectionId(id);
    };
    const sectionBoolOpt = (aliases: string[], fallback: boolean): boolean => {
      const raw = (findOptString(options, aliases) ?? "").trim().toLowerCase();
      if (raw === "true" || raw === "1" || raw === "yes" || raw === "on") return true;
      if (raw === "false" || raw === "0" || raw === "no" || raw === "off") return false;
      return fallback;
    };
    const targetClippingSections = (nameOpt: string): ClippingSectionState[] => {
      const all = clippingSectionsRef.current;
      if (all.length === 0) return [];
      const wanted = nameOpt.trim().toLowerCase();
      if (wanted) {
        const byName = all.filter((s: any) => s.name.toLowerCase() === wanted);
        if (byName.length > 0) return byName;
      }
      const selId = selectedClippingSectionIdRef.current;
      const selected = selId ? all.filter((s: any) => s.id === selId) : [];
      return selected.length > 0 ? selected : all;
    };
    const refreshClippingSections = (
      sections: ClippingSectionState[],
      meshesForDraw: TriMeshData[],
    ): ClippingSectionState[] =>
      sections.map((s) => {
        const updated = updateClippingSectionDrawing(s, meshesForDraw);
        return { ...updated, selected: s.selected, visible: s.visible, enabled: s.enabled };
      });
    const withRefreshedSections = (refreshed: ClippingSectionState[]): ClippingSectionState[] => {
      const byId = new Map(refreshed.map((s) => [s.id, s]));
      return clippingSectionsRef.current.map((s: any) => byId.get(s.id) ?? s);
    };
    /* Replace curves previously extracted from refreshed sections (same ids). */
    const syncExtractedClippingCurves = (refreshed: ClippingSectionState[]): CurveData[] => {
      let nextCurves = sceneCurvesRef.current;
      for (const sec of refreshed) {
        if (sec.extractedCurveIds.length === 0) continue;
        const rebuilt = sec.cutCurves.map((curve, index) => {
          const stored = clone(curve);
          stored.id = sec.extractedCurveIds[index] ?? uid("crv");
          stored.name = `${sec.name} Drawing ${index + 1}`;
          stored.layer = activeLayerRef.current;
          stored.color = curve.color ?? ([255, 90, 90] as [number, number, number]);
          return stored;
        });
        const oldIds = new Set(sec.extractedCurveIds);
        nextCurves = [
          ...nextCurves.filter((c: any) => !oldIds.has(c.id ?? "")),
          ...rebuilt,
        ];
        sec.extractedCurveIds = rebuilt.map((c) => c.id as string);
      }
      return nextCurves;
    };
  
    if (name === "ShrinkWrap") {
      const sources = resolveSelected().length > 0 ? resolveSelected() : allMeshesNow();
      if (sources.length === 0) {
        log("error", "ShrinkWrap: no mesh in the scene — create geometry first.");
        return true;
      }
      const edgeLenRaw = num(["EdgeLength", "EdgeLen", "Edge"], 0);
      const edgeLen = edgeLenRaw > 0 ? edgeLenRaw : undefined;
      const offset = num(["Offset"], 0);
      const mesh = shrinkWrapMeshes(sources, edgeLen, offset);
      if (mesh.positions.length === 0 || mesh.indices.length === 0) {
        log("error", "ShrinkWrap: could not build a wrap mesh from the source geometry.");
        return true;
      }
      mesh.name = "ShrinkWrap";
      finishCreatedMesh(mesh, "ShrinkWrap");
      log(
        "result",
        `ShrinkWrap: wrapped ${sources.length} mesh(es) — ${mesh.positions.length} verts, ` +
          `${mesh.indices.length / 3} triangles, edge ${edgeLen !== undefined ? fmt2(edgeLen) : "auto"}, offset ${fmt2(offset)}.`,
      );
      return true;
    }
  
    if (name === "ClippingSections") {
      const requestedName = (findOptString(options, ["Name"]) ?? "").trim();
      const axisRaw = (findOptString(options, ["Axis"]) ?? "").trim().toLowerCase();
      const positionRaw = num(["Position"], Number.NaN);
      const flip = sectionBoolOpt(["Flip"], false);
      let section: ClippingSectionState;
      if (
        (axisRaw === "x" || axisRaw === "y" || axisRaw === "z") &&
        Number.isFinite(positionRaw)
      ) {
        section = createClippingSectionFromAxis(
          axisRaw,
          positionRaw,
          flip,
          requestedName || undefined,
        );
      } else {
        const originPt = vec(["Origin", "Point", "Center"], [0, 0, 0]);
        const normalPt = vec(["Normal", "Direction"], [0, 0, 1]);
        let origin: Vec3 = { x: originPt[0], y: originPt[1], z: originPt[2] };
        if (
          (axisRaw === "x" || axisRaw === "y" || axisRaw === "z") &&
          originPt[0] === 0 &&
          originPt[1] === 0 &&
          originPt[2] === 0
        ) {
          const mid = sceneAxisMidpoint(axisRaw);
          origin =
            axisRaw === "x"
              ? { x: mid, y: 0, z: 0 }
              : axisRaw === "y"
                ? { x: 0, y: mid, z: 0 }
                : { x: 0, y: 0, z: mid };
        }
        section = createClippingSection(
          origin,
          { x: normalPt[0], y: normalPt[1], z: normalPt[2] },
          requestedName || undefined,
        );
        section.flip = flip;
      }
      section.enabled = true;
      section.visible = true;
      section.selected = true;
      syncClippingSections([
        ...clippingSectionsRef.current.map((s: any) => ({ ...s, selected: false })),
        section,
      ]);
      syncSelectedClippingSection(section.id);
      /* Keep the legacy single-plane viewport cut in sync when the
         section normal is axis-dominant (the common case). */
      const legacyAxis = axisFromNormal([section.normal.x, section.normal.y, section.normal.z]);
      const originComponents: Record<ClippingPlaneConfig["axis"], number> = {
        x: section.origin.x,
        y: section.origin.y,
        z: section.origin.z,
      };
      const legacyNext: ClippingPlaneConfig = {
        ...clippingPlaneRef.current,
        enabled: true,
        axis: legacyAxis,
        position: originComponents[legacyAxis],
        flip: section.flip,
      };
      clippingPlaneRef.current = legacyNext;
      setClippingPlane(legacyNext);
      log(
        "result",
        `ClippingSections: created “${section.name}” at (${fmt2(section.origin.x)}, ${fmt2(section.origin.y)}, ${fmt2(section.origin.z)}) ` +
          `normal (${fmt2(section.normal.x)}, ${fmt2(section.normal.y)}, ${fmt2(section.normal.z)})${section.flip ? " (flipped)" : ""} — sectioning ON.`,
      );
      return true;
    }
  
    if (name === "ClippingDrawings" || name === "UpdateClippingDrawings") {
      if (clippingSectionsRef.current.length === 0) {
        log("info", `${name}: no clipping sections — run ClippingSections first.`);
        return true;
      }
      const meshesForDraw = allMeshesNow();
      const refreshed = refreshClippingSections(clippingSectionsRef.current, meshesForDraw);
      syncClippingSections(refreshed);
      const nextCurves = syncExtractedClippingCurves(refreshed);
      if (nextCurves !== sceneCurvesRef.current) {
        commit({ sceneCurves: nextCurves }, false);
      }
      const curveCount = refreshed.reduce((n, s) => n + s.cutCurves.length, 0);
      log(
        "result",
        `${name}: ${refreshed.length} section(s) refreshed — ${curveCount} cut curve(s) ` +
          `across ${meshesForDraw.length} mesh(es)${name === "ClippingDrawings" ? " (live drawings shown in viewport)" : ""}.`,
      );
      return true;
    }
  
    if (name === "ExtractClippingSections") {
      if (clippingSectionsRef.current.length === 0) {
        log("info", "ExtractClippingSections: no clipping sections — run ClippingSections first.");
        return true;
      }
      const nameOpt = findOptString(options, ["Name"]) ?? "";
      const targets = targetClippingSections(nameOpt);
      const refreshed = refreshClippingSections(targets, allMeshesNow());
      syncClippingSections(withRefreshedSections(refreshed));
      const previousIds = new Set(refreshed.flatMap((s) => s.extractedCurveIds));
      const added: CurveData[] = [];
      for (const sec of refreshed) {
        const newIds: string[] = [];
        for (const curve of sec.cutCurves) {
          const stored = clone(curve);
          stored.id = uid("crv");
          stored.name = `${sec.name} Section`;
          stored.layer = activeLayerRef.current;
          stored.color = curve.color ?? ([255, 90, 90] as [number, number, number]);
          added.push(stored);
          newIds.push(stored.id);
        }
        sec.extractedCurveIds = newIds;
      }
      if (added.length === 0) {
        log("info", "ExtractClippingSections: the section plane does not cut any mesh.");
        return true;
      }
      commit({
        sceneCurves: [
          ...sceneCurvesRef.current.filter((c: any) => !previousIds.has(c.id ?? "")),
          ...added,
        ],
        selectedCurveIds: added.map((c) => c.id as string),
      });
      log(
        "result",
        `ExtractClippingSections: ${added.length} cut curve(s) extracted from ${refreshed.length} section(s).`,
      );
      return true;
    }
  
    if (name === "ExtractClippingSlices") {
      if (clippingSectionsRef.current.length === 0) {
        log("info", "ExtractClippingSlices: no clipping sections — run ClippingSections first.");
        return true;
      }
      const nameOpt = findOptString(options, ["Name"]) ?? "";
      const targets = targetClippingSections(nameOpt);
      const meshesForDraw = allMeshesNow();
      const refreshed = refreshClippingSections(targets, meshesForDraw);
      syncClippingSections(withRefreshedSections(refreshed));
      const createdSlices: TriMeshData[] = [];
      const usedNames = new Set(sceneMeshesRef.current.map((m: TriMeshData) => m.name));
      for (const sec of refreshed) {
        const slices = extractClippingSliceMeshes(
          meshesForDraw,
          sec.origin,
          sec.normal,
          `${sec.name} Slice`,
        );
        for (const slice of slices) {
          const baseName = slice.name || `${sec.name} Slice`;
          let uniqueName = baseName;
          let idx = 2;
          while (usedNames.has(uniqueName)) {
            uniqueName = `${baseName} ${idx++}`;
          }
          usedNames.add(uniqueName);
          createdSlices.push({
            ...slice,
            id: uid("mesh"),
            name: uniqueName,
            layer: activeLayerRef.current,
          });
        }
      }
      if (createdSlices.length === 0) {
        log("info", "ExtractClippingSlices: no closed cut loops to slice (open sections produce no slice meshes).");
        return true;
      }
      const sliceIds = createdSlices.map((m) => m.id);
      const archPropsMap = { ...archPropsMapRef.current };
      for (const s of createdSlices) {
        archPropsMap[s.id] = defaultArchProps(s);
      }
      if (ctx.lastCreatedIdsRef) {
        ctx.lastCreatedIdsRef.current = { meshIds: sliceIds, curveIds: [] };
      }
      commit({
        sceneMeshes: [...sceneMeshesRef.current, ...createdSlices],
        selectedMeshIds: sliceIds,
        archPropsMap,
      });
      log("result", `ExtractClippingSlices: ${createdSlices.length} slice mesh(es) created.`);
      return true;
    }
  
    if (name === "ClearClippingSections") {
      const count = clippingSectionsRef.current.length;
      syncClippingSections([]);
      syncSelectedClippingSection(null);
      const legacyNext: ClippingPlaneConfig = { ...clippingPlaneRef.current, enabled: false };
      clippingPlaneRef.current = legacyNext;
      setClippingPlane(legacyNext);
      log(
        "result",
        count > 0
          ? `ClearClippingSections: removed ${count} clipping section(s) (extracted curves/meshes stay in the scene).`
          : "ClearClippingSections: no clipping sections to clear.",
      );
      return true;
    }
  
    if (name === "SaveClippingSectionViews") {
      const all = clippingSectionsRef.current;
      if (all.length === 0) {
        log("info", "SaveClippingSectionViews: no clipping sections — run ClippingSections first.");
        return true;
      }
      const bounds = boundsOfPoints(allMeshesNow().flatMap((m: any) => m.positions));
      const diag = bounds
        ? Math.hypot(bounds.max[0] - bounds.min[0], bounds.max[1] - bounds.min[1], bounds.max[2] - bounds.min[2])
        : 60;
      const dist = Math.max(20, diag * 1.2);
      const bookmarks: NamedViewBookmark[] = all.map((s: any) => ({
        id: uid("nv"),
        name: `${s.name} View`,
        position: [
          s.origin.x - s.normal.x * dist,
          s.origin.y - s.normal.y * dist,
          s.origin.z - s.normal.z * dist,
        ],
        target: [s.origin.x, s.origin.y, s.origin.z],
        createdAt: Date.now(),
      }));
      const nextViews = [...namedViewsRef.current, ...bookmarks];
      namedViewsRef.current = nextViews;
      setNamedViews(nextViews);
      try {
        window.localStorage.setItem(NAMED_VIEWS_STORAGE_KEY, JSON.stringify(nextViews));
      } catch {
        /* persistence is best-effort */
      }
      const last = bookmarks[bookmarks.length - 1] as NamedViewBookmark;
      namedViewSeqRef.current += 1;
      setRestoreCameraSignal({
        seq: namedViewSeqRef.current,
        position: last.position,
        target: last.target,
      });
      log(
        "result",
        `SaveClippingSectionViews: saved ${bookmarks.length} named view(s) (${bookmarks.map((b) => b.name).join(", ")}) — viewing the last one.`,
      );
      return true;
    }
  
    if (name === "SaveClippingSectionCPlanes") {
      const all = clippingSectionsRef.current;
      if (all.length === 0) {
        log("info", "SaveClippingSectionCPlanes: no clipping sections — run ClippingSections first.");
        return true;
      }
      const nextNamed = { ...namedCplanesRef.current };
      for (const sec of all) {
        const cplaneName = `${sec.name} CPlane`;
        nextNamed[cplaneName] = planeToCPlaneState(clippingSectionPlane(sec), cplaneName);
      }
      namedCplanesRef.current = nextNamed;
      setNamedCplanes(nextNamed);
      saveNamedCPlanes(nextNamed);
      const activeSec =
        all.find((s: any) => s.id === selectedClippingSectionIdRef.current) ?? (all[all.length - 1] as ClippingSectionState);
      setCPlaneLive(
        planeToCPlaneState(clippingSectionPlane(activeSec), `${activeSec.name} CPlane`),
        `clipping section “${activeSec.name}”`,
      );
      log(
        "result",
        `SaveClippingSectionCPlanes: saved ${all.length} named CPlane(s) (${all.map((s: any) => `${s.name} CPlane`).join(", ")}).`,
      );
      return true;
    }
  
    if (name === "ViewClippingSections") {
      if (clippingSectionsRef.current.length === 0) {
        log("info", "ViewClippingSections: no clipping sections — run ClippingSections first.");
        return true;
      }
      const nameOpt = findOptString(options, ["Name"]) ?? "";
      const targets = targetClippingSections(nameOpt);
      const targetIds = new Set(targets.map((s) => s.id));
      const visibleRaw = (findOptString(options, ["Visible", "Show"]) ?? "").trim().toLowerCase();
      const nextVisible =
        visibleRaw === "true" || visibleRaw === "1" || visibleRaw === "yes" || visibleRaw === "on"
          ? true
          : visibleRaw === "false" || visibleRaw === "0" || visibleRaw === "no" || visibleRaw === "off"
            ? false
            : targets.some((s) => !s.visible);
      syncClippingSections(
        clippingSectionsRef.current.map((s: any) =>
          targetIds.has(s.id) ? { ...s, visible: nextVisible } : s,
        ),
      );
      log(
        "result",
        `ViewClippingSections: ${targets.length} section(s) ${nextVisible ? "shown" : "hidden"} in the viewport.`,
      );
      return true;
    }
  
    if (name === "AutoCPlane") {
      const target = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
      if (!target) {
        log("error", "AutoCPlane: no mesh in the scene — create or select a face first.");
        return true;
      }
      const faceIndexRaw = num(["FaceIndex", "Triangle", "Tri"], -1);
      let triIndex: number | undefined = faceIndexRaw >= 0 ? Math.trunc(faceIndexRaw) : undefined;
      if (triIndex === undefined) {
        const sub = subObjectRef.current;
        if (sub && sub.meshId === target.id && sub.triangleIndices[0] !== undefined) {
          triIndex = sub.triangleIndices[0];
        }
      }
      const plane = computeAutoCPlane(target, triIndex);
      setCPlaneLive(
        planeToCPlaneState(plane, `AutoCPlane: ${target.name}`),
        `AutoCPlane on ${target.name}${triIndex !== undefined ? ` face ${triIndex}` : ""}`,
      );
      return true;
    }
  
    if (name === "SelClippingPlane") {
      const all = clippingSectionsRef.current;
      if (all.length === 0) {
        log("info", "SelClippingPlane: no clipping sections — run ClippingSections first.");
        return true;
      }
      const nameOpt = (findOptString(options, ["Name"]) ?? "").trim().toLowerCase();
      let chosen: ClippingSectionState | undefined;
      if (nameOpt) {
        chosen = all.find((s: any) => s.name.toLowerCase() === nameOpt);
        if (!chosen) {
          log("error", `SelClippingPlane: no section named “${nameOpt}”.`);
          return true;
        }
      } else {
        const currentIndex = all.findIndex((s: any) => s.id === selectedClippingSectionIdRef.current);
        chosen = all[(currentIndex + 1) % all.length] as ClippingSectionState;
      }
      syncClippingSections(all.map((s: any) => ({ ...s, selected: s.id === chosen.id })));
      syncSelectedClippingSection(chosen.id);
      log(
        "result",
        `SelClippingPlane: selected “${chosen.name}” at (${fmt2(chosen.origin.x)}, ${fmt2(chosen.origin.y)}, ${fmt2(chosen.origin.z)}) ` +
          `normal (${fmt2(chosen.normal.x)}, ${fmt2(chosen.normal.y)}, ${fmt2(chosen.normal.z)}) (${all.indexOf(chosen) + 1}/${all.length}).`,
      );
      return true;
    }
  }
  
  return false;
}

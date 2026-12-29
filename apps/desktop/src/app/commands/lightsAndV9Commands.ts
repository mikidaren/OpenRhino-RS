/* Pre-seeded verbatim UTF-8 slice from App.tsx L11657-L12165. */
/* eslint-disable @typescript-eslint/no-explicit-any */
import { createSceneLight } from "../../viewport/lights";
import type { SceneLight, SceneLightKind } from "../../viewport/lights";
import type { UvMappingMode } from "../../viewport/uvMapping";
import { tomoAiCommandPrompt } from "../../ai/commandPrompt";
import { drawingInputNotice, usesLocalDrawingCandidate } from "../../ai/drawingIntent";
import { clone, findOptString, fmt2, fmtVec, uid } from "../sceneHelpers";
import type { Pt } from "../types";
import type { TriMeshData, Vec3 } from "../../types/blueprint";

export type LightsAndV9CommandContext = Record<string, any>;

export async function executeLightsAndV9Command(ctx: LightsAndV9CommandContext, name: string, rawArgs: string, options: Record<string, string>): Promise<boolean> {
  const {
    activeLayerRef, allMeshesNow, applyToSubD, commit, documentStore, fillMeshHoles, finishCreatedCurve,
    finishCreatedMesh, hiddenMeshIdsRef, lastCurveRef, lightNameSeqRef, log, mappingWidgetVisibleRef,
    namedViewSeqRef, namedViewsRef, num, pushHistory, resolveSelected, resolveSelectedCurve,
    resolveSelectedCurves, resolveSubDEntries, resultRef, rhinoOptionsRef, sceneCurvesRef,
    sceneLightsRef, sceneMeshesRef, selectedLightIdRef, selectedMeshIdsRef, setCaptureSignal,
    setMappingWidgetVisible, setRestoreCameraSignal, setSceneLights, setSelectedLightId,
    setTomoAIOpen, setTomoAISignal, setUvMappings, slideSubDR7, softTransformR7, tomoAISignalSeqRef,
    uniqueCurveName, uniqueMeshName, uvMappingsRef, vec,
  } = ctx;
  /* ---- Wave R6-6B1: Rhino 6 scene lights + UV texture mapping ---- */
  {
    const lightKindByCommand: Record<string, SceneLightKind> = {
      PointLight: "PointLight",
      Spotlight: "Spotlight",
      DirectionalLight: "DirectionalLight",
      LinearLight: "LinearLight",
      RectangularLight: "RectangularLight",
    };
    const boolOpt = (aliases: string[], fallback: boolean): boolean => {
      const raw = (findOptString(options, aliases) ?? "").trim().toLowerCase();
      if (raw === "true" || raw === "1" || raw === "yes" || raw === "on") return true;
      if (raw === "false" || raw === "0" || raw === "no" || raw === "off") return false;
      return fallback;
    };
    if (lightKindByCommand[name]) {
      const kind = lightKindByCommand[name] as SceneLightKind;
      lightNameSeqRef.current += 1;
      const requestedName = (findOptString(options, ["Name"]) ?? "").trim();
      const light = createSceneLight(kind, {
        name: requestedName || `${kind} ${lightNameSeqRef.current}`,
        position: vec(["Position", "Point"], [0, 0, 30]),
        target: vec(["Target"], [0, 0, 0]),
        color: (findOptString(options, ["Color"]) ?? "").trim() || undefined,
        intensity: Math.max(0, num(["Intensity"], kind === "PointLight" ? 1.2 : 2)),
        distance: findOptString(options, ["Distance"]) !== undefined ? Math.max(0, num(["Distance"], 0)) : undefined,
        angleDeg: num(["Angle", "AngleDeg"], 45),
        enabled: boolOpt(["Enabled"], true),
        castShadow: boolOpt(["CastShadow", "Shadow"], kind === "Spotlight" || kind === "DirectionalLight"),
      });
      const next = [...sceneLightsRef.current, light];
      sceneLightsRef.current = next;
      setSceneLights(next);
      selectedLightIdRef.current = light.id;
      setSelectedLightId(light.id);
      log(
        "result",
        `${kind}: created “${light.name}” at (${fmt2(light.position[0])}, ${fmt2(light.position[1])}, ${fmt2(light.position[2])}) ` +
          `intensity ${fmt2(light.intensity)}${light.enabled ? "" : " (disabled)"} — gizmo shown in viewport (SelLight / ClearLights).`,
      );
      return true;
    }
    if (name === "Lights") {
      const list = sceneLightsRef.current;
      if (list.length === 0) {
        log("info", "Lights: no scene lights yet — PointLight / Spotlight / DirectionalLight / LinearLight / RectangularLight creates one.");
      } else {
        log(
          "result",
          `Lights (${list.length}): ${list
            .map((l: any) => `${l.name} [${l.kind}, intensity ${fmt2(l.intensity)}${l.enabled ? "" : ", off"}]`)
            .join("; ")}`,
        );
      }
      return true;
    }
    if (name === "SelLight") {
      const list = sceneLightsRef.current;
      if (list.length === 0) {
        log("info", "SelLight: no scene lights to select — create one first (e.g. PointLight).");
        return true;
      }
      const requested = (findOptString(options, ["Name"]) ?? "").trim().toLowerCase();
      let picked: SceneLight | undefined;
      if (requested) {
        picked = list.find((l: any) => l.name.toLowerCase() === requested || l.id.toLowerCase() === requested);
        if (!picked) {
          log("info", `SelLight: no light named “${requested}” — lights: ${list.map((l: any) => l.name).join(", ")}.`);
          return true;
        }
      } else {
        const idx = list.findIndex((l: any) => l.id === selectedLightIdRef.current);
        picked = list[(idx + 1) % list.length] ?? list[0];
      }
      if (!picked) return true;
      selectedLightIdRef.current = picked.id;
      setSelectedLightId(picked.id);
      log("result", `SelLight: selected “${picked.name}” (${picked.kind}, intensity ${fmt2(picked.intensity)}${picked.enabled ? "" : ", off"}) — its gizmo is highlighted.`);
      return true;
    }
    if (name === "ClearLights") {
      const count = sceneLightsRef.current.length;
      sceneLightsRef.current = [];
      setSceneLights([]);
      selectedLightIdRef.current = null;
      setSelectedLightId(null);
      log("result", count > 0 ? `ClearLights: removed ${count} scene light(s).` : "ClearLights: no scene lights to clear.");
      return true;
    }
  
    const uvModeByCommand: Record<string, UvMappingMode> = {
      ApplyBoxMapping: "box",
      ApplyPlanarMapping: "planar",
      ApplyCylindricalMapping: "cylindrical",
      ApplySphericalMapping: "spherical",
      ApplySurfaceMapping: "surface",
    };
    if (uvModeByCommand[name]) {
      const mode = uvModeByCommand[name] as UvMappingMode;
      const selected = resolveSelected();
      const targets = selected.length > 0 ? selected : allMeshesNow();
      if (targets.length === 0) {
        log("error", `${name}: no mesh in scene — create geometry first.`);
        return true;
      }
      const next: Record<string, UvMappingMode> = { ...uvMappingsRef.current };
      for (const m of targets) next[m.id] = mode;
      uvMappingsRef.current = next;
      setUvMappings(next);
      mappingWidgetVisibleRef.current = true;
      setMappingWidgetVisible(true);
      log(
        "result",
        `${name}: ${mode} UV mapping applied to ${targets.length} mesh(es)${selected.length > 0 ? " (selection)" : " (all objects)"} — mapping widget shown (MappingWidgetOff hides it, ClearMapping removes it).`,
      );
      return true;
    }
    if (name === "MappingWidget") {
      mappingWidgetVisibleRef.current = true;
      setMappingWidgetVisible(true);
      const count = Object.keys(uvMappingsRef.current).length;
      log(
        count > 0 ? "result" : "info",
        count > 0
          ? `MappingWidget: ON — widget shown on ${count} mapped object(s).`
          : "MappingWidget: ON — no UV mapping assigned yet (run ApplyBoxMapping etc. first).",
      );
      return true;
    }
    if (name === "MappingWidgetOff") {
      mappingWidgetVisibleRef.current = false;
      setMappingWidgetVisible(false);
      log("result", "MappingWidgetOff: mapping widget hidden.");
      return true;
    }
    if (name === "ClearMapping") {
      const selected = resolveSelected();
      const next: Record<string, UvMappingMode> = { ...uvMappingsRef.current };
      let removed = 0;
      if (selected.length > 0) {
        for (const m of selected) {
          if (next[m.id] !== undefined) {
            delete next[m.id];
            removed += 1;
          }
        }
      } else {
        removed = Object.keys(next).length;
        for (const key of Object.keys(next)) delete next[key];
      }
      uvMappingsRef.current = next;
      setUvMappings(next);
      log(
        removed > 0 ? "result" : "info",
        removed > 0
          ? `ClearMapping: UV mapping removed from ${removed} object(s).`
          : "ClearMapping: no UV mapping assigned to clear.",
      );
      return true;
    }
  }
  
  /* ---- Wave R9-1B: Rhino 9 V9 commands ---- */
  {
    const commitEditedMeshes = (edited: Map<string, TriMeshData>): number => {
      if (edited.size === 0) return 0;
      let nextScene = sceneMeshesRef.current.map((mesh: any) => edited.get(mesh.id) ?? mesh);
      const resultIds = new Set((resultRef.current?.meshes ?? []).map((mesh: any) => mesh.id));
      const additions: TriMeshData[] = [];
      const hiddenOriginals: string[] = [];
      for (const [id, mesh] of edited) {
        if (nextScene.some((candidate: any) => candidate.id === id)) continue;
        if (!resultIds.has(id)) continue;
        additions.push({ ...mesh, id: uid("mesh") });
        hiddenOriginals.push(id);
      }
      nextScene = [...nextScene, ...additions];
      const hidden =
        hiddenOriginals.length > 0
          ? Array.from(new Set([...hiddenMeshIdsRef.current, ...hiddenOriginals]))
          : hiddenMeshIdsRef.current;
      commit({
        sceneMeshes: nextScene,
        hiddenMeshIds: hidden,
        selectedMeshIds: additions.length > 0 ? additions.map((mesh) => mesh.id) : selectedMeshIdsRef.current,
      });
      return edited.size;
    };
    const curveCentroid = (points: Vec3[]): Pt => {
      if (points.length === 0) return [0, 0, 0];
      const sum = points.reduce(
        (acc, p) => [acc[0] + p.x, acc[1] + p.y, acc[2] + p.z] as Pt,
        [0, 0, 0] as Pt,
      );
      return [sum[0] / points.length, sum[1] / points.length, sum[2] / points.length];
    };
  
    if (name === "TomoAI") {
      const promptText = tomoAiCommandPrompt(rawArgs,
        findOptString(options, ["Prompt", "Text", "Description"]) ?? "");
      if (promptText === null) {
        log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? "TomoAI：请用一对引号括住完整提示词，或在面板里输入。"
          : "TomoAI: enclose the whole prompt in matching quotes, or enter it in the panel.");
        return true;
      }
      tomoAISignalSeqRef.current += 1;
      setTomoAISignal({ seq: tomoAISignalSeqRef.current, prompt: promptText, session: documentStore.session });
      setTomoAIOpen(true);
      const drawingNotice = drawingInputNotice(promptText, rhinoOptionsRef.current.appearance.language === "zh-CN");
      log(
        drawingNotice ? "info" : "result",
        drawingNotice && usesLocalDrawingCandidate(promptText) ? (rhinoOptionsRef.current.appearance.language==="zh-CN"
          ? "TomoAI：已打开本地图纸候选面板，未提交任何操作。"
          : "TomoAI: local drawing candidate panel opened. No edit submitted.") : drawingNotice ?? (promptText
          ? `TomoAI: panel opened. Review the local plan before applying it.`
          : "TomoAI: assistant panel opened — describe CAD in words, then Run."),
      );
      return true;
    }
  
    if (name === "GlobalEdgeContinuity") {
      const creaseDeg = num(["Angle", "CreaseAngle", "SharpAngle"], 30);
      const selected = resolveSelected();
      const meshes = selected.length > 0 ? selected : allMeshesNow();
      if (meshes.length === 0) {
        log("info", "GlobalEdgeContinuity: no objects in the scene yet.");
        return true;
      }
      let totalEdges = 0;
      let naked = 0;
      let nonManifold = 0;
      let sharp = 0;
      let smooth = 0;
      for (const mesh of meshes) {
        const tris = mesh.indices.length > 0 ? mesh.indices : mesh.positions.map((_: any, i: number) => i);
        const faceCount = Math.floor(tris.length / 3);
        const normals: Pt[] = [];
        for (let f = 0; f < faceCount; f += 1) {
          const ia = tris[f * 3] as number;
          const ib = tris[f * 3 + 1] as number;
          const ic = tris[f * 3 + 2] as number;
          const a = mesh.positions[ia];
          const b = mesh.positions[ib];
          const c = mesh.positions[ic];
          if (!a || !b || !c) {
            normals.push([0, 0, 1]);
            continue;
          }
          const ux = b[0] - a[0];
          const uy = b[1] - a[1];
          const uz = b[2] - a[2];
          const vx = c[0] - a[0];
          const vy = c[1] - a[1];
          const vz = c[2] - a[2];
          const nx = uy * vz - uz * vy;
          const ny = uz * vx - ux * vz;
          const nz = ux * vy - uy * vx;
          const len = Math.hypot(nx, ny, nz) || 1;
          normals.push([nx / len, ny / len, nz / len]);
        }
        const edgeFaces = new Map<string, number[]>();
        const addEdge = (i: number, j: number, f: number) => {
          const key = i < j ? `${i}_${j}` : `${j}_${i}`;
          const list = edgeFaces.get(key);
          if (list) list.push(f);
          else edgeFaces.set(key, [f]);
        };
        for (let f = 0; f < faceCount; f += 1) {
          const ia = tris[f * 3] as number;
          const ib = tris[f * 3 + 1] as number;
          const ic = tris[f * 3 + 2] as number;
          addEdge(ia, ib, f);
          addEdge(ib, ic, f);
          addEdge(ic, ia, f);
        }
        for (const faces of edgeFaces.values()) {
          totalEdges += 1;
          if (faces.length === 1) {
            naked += 1;
          } else if (faces.length > 2) {
            nonManifold += 1;
          } else {
            const n1 = normals[faces[0] as number] as Pt;
            const n2 = normals[faces[1] as number] as Pt;
            const dot = Math.max(-1, Math.min(1, n1[0] * n2[0] + n1[1] * n2[1] + n1[2] * n2[2]));
            const angleDeg = (Math.acos(dot) * 180) / Math.PI;
            if (angleDeg <= creaseDeg) smooth += 1;
            else sharp += 1;
          }
        }
      }
      log(
        "result",
        `GlobalEdgeContinuity: ${meshes.length} object(s) · ${totalEdges} edges · ` +
          `${smooth} smooth (≤${fmt2(creaseDeg)}°) · ${sharp} sharp creases · ${naked} naked · ${nonManifold} non-manifold.`,
      );
      return true;
    }
  
    if (name === "Elmo") {
      const vertex = Math.round(num(["Vertex", "VertexIndex", "Index"], 0));
      const delta = vec(["Delta", "Vector", "Direction"], [0, 0, 1]);
      applyToSubD(
        name,
        (c: any) => slideSubDR7(c, vertex, delta),
        (c: any) => `Elmo: slid edge-loop vertex ${vertex} of ${c.name} by ${fmtVec(delta)} along the surface.`,
      );
      return true;
    }
  
    if (name === "InflateCrv") {
      const src = resolveSelectedCurve();
      if (!src || src.points.length === 0) {
        log("info", "InflateCrv: select a curve first.");
        return true;
      }
      const dist = num(["Distance", "Amount", "Inflate"], 1);
      const centre = vec(["Center", "Centre", "Point"], curveCentroid(src.points));
      const inflated = clone(src);
      inflated.id = uid("crv");
      inflated.name = uniqueCurveName("InflatedCrv");
      inflated.layer = activeLayerRef.current;
      inflated.points = src.points.map((p: any) => {
        const dx = p.x - centre[0];
        const dy = p.y - centre[1];
        const dz = p.z - centre[2];
        const len = Math.hypot(dx, dy, dz);
        if (len < 1e-6) return { x: p.x + dist, y: p.y, z: p.z };
        return { x: p.x + (dx / len) * dist, y: p.y + (dy / len) * dist, z: p.z + (dz / len) * dist };
      });
      commit({
        sceneCurves: [...sceneCurvesRef.current, inflated],
        selectedCurveIds: [inflated.id as string],
      });
      lastCurveRef.current = inflated;
      log("result", `InflateCrv: inflated ${src.name ?? "curve"} outward by ${fmt2(dist)} -> ${inflated.name}.`);
      return true;
    }
  
    if (name === "StretchCrv") {
      const src = resolveSelectedCurve();
      if (!src || src.points.length === 0) {
        log("info", "StretchCrv: select a curve first.");
        return true;
      }
      const factor = num(["Factor", "Scale"], 1.5);
      const axisRaw = vec(["Axis", "Direction"], [1, 0, 0]);
      const axisLen = Math.hypot(axisRaw[0], axisRaw[1], axisRaw[2]) || 1;
      const axis: Pt = [axisRaw[0] / axisLen, axisRaw[1] / axisLen, axisRaw[2] / axisLen];
      const centre = vec(["Center", "Centre", "Point", "Origin"], curveCentroid(src.points));
      const stretched = clone(src);
      stretched.points = src.points.map((p: any) => {
        const t =
          (p.x - centre[0]) * axis[0] + (p.y - centre[1]) * axis[1] + (p.z - centre[2]) * axis[2];
        const k = t * (factor - 1);
        return { x: p.x + axis[0] * k, y: p.y + axis[1] * k, z: p.z + axis[2] * k };
      });
      const inScene = src.id !== undefined && sceneCurvesRef.current.some((c: any) => c.id === src.id);
      if (inScene) {
        commit({
          sceneCurves: sceneCurvesRef.current.map((c: any) => (c.id === src.id ? stretched : c)),
          selectedCurveIds: [src.id as string],
        });
        lastCurveRef.current = stretched;
        log("result", `StretchCrv: stretched ${src.name ?? "curve"} by ×${fmt2(factor)} along ${fmtVec(axis)} about ${fmtVec(centre)}.`);
      } else {
        stretched.id = uid("crv");
        stretched.name = uniqueCurveName("StretchedCrv");
        stretched.layer = activeLayerRef.current;
        commit({
          sceneCurves: [...sceneCurvesRef.current, stretched],
          selectedCurveIds: [stretched.id],
        });
        lastCurveRef.current = stretched;
        log("result", `StretchCrv: stretched copy by ×${fmt2(factor)} along ${fmtVec(axis)} -> ${stretched.name}.`);
      }
      return true;
    }
  
    if (name === "BatchRenderNamedViews") {
      const views = [...namedViewsRef.current];
      if (views.length === 0) {
        log("info", "BatchRenderNamedViews: no named views yet — save one with NamedView first.");
        return true;
      }
      views.forEach((view, i) => {
        window.setTimeout(() => {
          namedViewSeqRef.current += 1;
          setRestoreCameraSignal({
            seq: namedViewSeqRef.current,
            position: view.position,
            target: view.target,
          });
          setCaptureSignal((s: any) => s + 1);
        }, i * 600);
      });
      log("result", `BatchRenderNamedViews: capturing ${views.length} named view(s) to PNG in sequence (${views.map((v) => v.name).join(", ")}).`);
      return true;
    }
  
    if (name === "FillSubD") {
      const selected = resolveSelected();
      const subdMeshes = resolveSubDEntries()
        .map((e: any) => allMeshesNow().find((m: any) => m.id === e.id))
        .filter((m: any): m is TriMeshData => Boolean(m));
      const pool = selected.length > 0 ? selected : subdMeshes;
      if (pool.length === 0) {
        log("info", "FillSubD: select a SubD object first (or run SubDBox/SubDSphere).");
        return true;
      }
      const edited = new Map<string, TriMeshData>();
      const summaries: string[] = [];
      for (const source of pool) {
        const edit = fillMeshHoles(source, Math.round(num(["MaxEdges", "Edges"], 1024)));
        if (edit.mesh.positions.length === 0) {
          summaries.push(`${source.name}: ${edit.summary} (skipped empty result)`);
          continue;
        }
        edited.set(source.id, edit.mesh);
        summaries.push(`${source.name}: ${edit.summary}`);
      }
      if (commitEditedMeshes(edited) === 0) {
        summaries.forEach((line) => log("error", line));
      } else {
        summaries.forEach((line) => log("result", `FillSubD ${line}`));
      }
      return true;
    }
  
    if (name === "SoftTransformSrf") {
      const centre = vec(["Center", "Centre", "Point"], [0, 0, 5]);
      const delta = vec(["Delta", "Vector", "Direction"], [0, 0, 5]);
      const radius = num(["Radius", "Falloff"], 10);
      if (resolveSubDEntries().length > 0) {
        applyToSubD(
          name,
          (c: any) => softTransformR7(c, { center: centre, delta, radius }),
          (c: any) =>
            `SoftTransformSrf: soft-moved surface ${c.name} around ${fmtVec(centre)} by ${fmtVec(delta)} (radius ${fmt2(radius)}).`,
        );
        return true;
      }
      const selected = resolveSelected();
      const pool = selected.length > 0 ? selected : allMeshesNow().slice(-1);
      if (pool.length === 0) {
        log("info", "SoftTransformSrf: select a surface first (or run SubDBox/SubDSphere).");
        return true;
      }
      const edited = new Map<string, TriMeshData>();
      for (const source of pool) {
        const mesh = clone(source);
        mesh.positions = mesh.positions.map((p: any) => {
          const d = Math.hypot(p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]);
          if (d >= radius || radius <= 0) return [p[0], p[1], p[2]] as [number, number, number];
          const t = 1 - d / radius;
          const w = t * t * (3 - 2 * t);
          return [p[0] + delta[0] * w, p[1] + delta[1] * w, p[2] + delta[2] * w] as [number, number, number];
        });
        /* Recompute smooth vertex normals for the displaced surface. */
        const tris = mesh.indices.length > 0 ? mesh.indices : mesh.positions.map((_: any, i: number) => i);
        const acc = mesh.positions.map(() => [0, 0, 0] as [number, number, number]);
        for (let f = 0; f + 2 < tris.length; f += 3) {
          const ia = tris[f] as number;
          const ib = tris[f + 1] as number;
          const ic = tris[f + 2] as number;
          const a = mesh.positions[ia];
          const b = mesh.positions[ib];
          const c = mesh.positions[ic];
          if (!a || !b || !c) continue;
          const ux = b[0] - a[0];
          const uy = b[1] - a[1];
          const uz = b[2] - a[2];
          const vx = c[0] - a[0];
          const vy = c[1] - a[1];
          const vz = c[2] - a[2];
          const nx = uy * vz - uz * vy;
          const ny = uz * vx - ux * vz;
          const nz = ux * vy - uy * vx;
          for (const idx of [ia, ib, ic]) {
            const slot = acc[idx] as [number, number, number];
            slot[0] += nx;
            slot[1] += ny;
            slot[2] += nz;
          }
        }
        mesh.normals = acc.map((n: any, i: number) => {
          const len = Math.hypot(n[0], n[1], n[2]);
          if (len < 1e-9) {
            const old = source.normals?.[i];
            return old ? [old[0], old[1], old[2]] as [number, number, number] : [0, 0, 1] as [number, number, number];
          }
          return [n[0] / len, n[1] / len, n[2] / len] as [number, number, number];
        });
        edited.set(source.id, mesh);
      }
      const changed = commitEditedMeshes(edited);
      if (changed === 0) {
        log("info", "SoftTransformSrf: no surface could be updated.");
      } else {
        log(
          "result",
          `SoftTransformSrf: soft-moved ${changed} surface(s) around ${fmtVec(centre)} by ${fmtVec(delta)} (radius ${fmt2(radius)}).`,
        );
      }
      return true;
    }
  }
  
  return false;
}

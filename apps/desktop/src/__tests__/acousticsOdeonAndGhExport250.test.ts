import { describe, expect, it } from "vitest";
// @ts-expect-error -- Vite ?raw import
import rawCommandsSource from "../rhino/commands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawPluginCommandsSource from "../app/commands/pluginCommands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawModalSource from "../components/PluginManagerModal.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawCanvasSource from "../components/BlueprintCanvas.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawMenuSource from "../components/RhinoMenuBar.tsx?raw";
import { buildCatalog } from "../core/blueprint/catalog";
import { downloadBlueprintGhx, exportBlueprintToGhx, TOMO3D_TO_GH_COMPONENT } from "../core/blueprint/ghExport";
import { parseGhxString } from "../core/blueprint/ghImport";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { buildConcertHallAcousticsShowcase, getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import {
  ACOUSTICS_ODEON_COMMANDS, ACOUSTICS_ODEON_NODE_KINDS, ACOUSTICS_ODEON_PLUGIN_ID,
  acousticsOdeonManifest, acousticsOdeonPlugin, computeAuditoriumRaytrace, computeSabineEyringRt60,
  generateAcousticCanopyArray, generateConcertHallShell,
} from "../plugins/acousticsOdeonPlugin";
import { buildingCodePlugin } from "../plugins/buildingCodePlugin";
import { mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { PluginRegistry } from "../plugins/sdk";
import { structuralKarambaPlugin } from "../plugins/structuralKarambaPlugin";
import { uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import { urbanMicroclimatePlugin } from "../plugins/urbanMicroclimatePlugin";
import type { BlueprintGraph } from "../types/blueprint";

const sab = (o: any = {}) => computeSabineEyringRt60(o as any);
const ray = (o: any = {}) => computeAuditoriumRaytrace(o as any);
const shell = (o: any = {}) => generateConcertHallShell(o as any);
const canopy = (o: any = {}) => generateAcousticCanopyArray(o as any);
const fin = (...ns: any[]) => ns.forEach((n) => expect(Number.isFinite(n)).toBe(true));
function bands(x: any): number { return Array.isArray(x) ? x.length : x && typeof x === "object" ? Object.keys(x).length : 0; }
function bandVals(x: any): any[] { return Array.isArray(x) ? x : x && typeof x === "object" ? Object.values(x) : []; }
function meshPos(m: any): any[] {
  if (!m) return [];
  if (Array.isArray(m.positions)) return m.positions;
  if (Array.isArray(m.vertices)) return m.vertices;
  if (Array.isArray(m.geometry?.positions)) return m.geometry.positions;
  if (m.geometry?.attributes?.position?.array) return Array.from(m.geometry.attributes.position.array);
  if (Array.isArray(m.coords)) return m.coords;
  return [];
}
function meshCols(m: any): any[] {
  if (!m) return [];
  if (Array.isArray(m.vertexColors)) return m.vertexColors;
  if (Array.isArray(m.colors)) return m.colors;
  if (Array.isArray(m.geometry?.colors)) return m.geometry.colors;
  if (m.geometry?.attributes?.color?.array) return Array.from(m.geometry.attributes.color.array);
  return [];
}
function palette(...os: any[]): any {
  for (const o of os) { const p = o?.heatmapMeta?.palette ?? o?.meta?.palette ?? o?.heatmap?.heatmapMeta?.palette; if (p) return p; }
  return undefined;
}
function triCount(m: any): number {
  if (!m) return 0;
  if (typeof m.triangleCount === "number") return m.triangleCount;
  if (Array.isArray(m.triangles)) return m.triangles.length;
  if (Array.isArray(m.indices)) return m.indices.length / 3;
  if (Array.isArray(m.faces)) return m.faces.length;
  return meshPos(m).length;
}
function unwrapGraph(x: any): any { if (!x) return x; if (Array.isArray(x.nodes)) return x; return x.graph ?? x.blueprint ?? x.data ?? x; }
function normKind(k: any): string { return String(k ?? "").toLowerCase().replace(/[^a-z0-9]/g, ""); }
function makeGraph(name = "t"): BlueprintGraph {
  return { version: "1.0", name, description: "", nodes: [{ id: "n1", kind: "input.float_slider", position: [0, 0], params: { value: { kind: "Float", value: 10 } } }], wires: [{ id: "w1", from_node: "n1", from_pin: "value", to_node: "n2", to_pin: "width" }] } as BlueprintGraph;
}
function catalogList(): any[] { const c: any = buildCatalog() as any; return Array.isArray(c) ? c : Object.values(c ?? {}); }
function kindOf(c: any): string { if (typeof c === "string") return c; if (Array.isArray(c)) return String(c[0] ?? ""); return String(c?.kind ?? c?.id ?? c?.type ?? ""); }
function catalogKinds(): string[] { return catalogList().map(kindOf).filter(Boolean); }
function threeNodeGraph(): any {
  const pick = (subs: string[], fb: string) => { const e = catalogList().find((c: any) => subs.some((s) => kindOf(c).toLowerCase().includes(s))); return e ? kindOf(e) : fb; };
  return {
    version: "1.0", name: "t", description: "", nodes: [
      { id: "n1", kind: pick(["float_slider", "slider"], "input.float_slider"), position: [0, 0], params: { value: { kind: "Float", value: 10 } } },
      { id: "n2", kind: pick(["box"], "geometry.box"), position: [200, 0], params: { width: { kind: "Float", value: 4 }, height: { kind: "Float", value: 2 }, length: { kind: "Float", value: 3 } } },
      { id: "n3", kind: pick(["viewport", "display", "preview"], "viewport.display"), position: [400, 0], params: {} },
    ], wires: [
      { id: "w1", from_node: "n1", from_pin: "value", to_node: "n2", to_pin: "width" },
      { id: "w2", from_node: "n2", from_pin: "value", to_node: "n3", to_pin: "value" },
    ],
  };
}
function outs(r: any): any { if (r == null) return r; if (r.outputs !== undefined) return r.outputs; if (r.output !== undefined) return r.output; if (r.result !== undefined) return r.result; return r; }
function evalKind(kind: string, params: any = {}): any {
  const f: any = evaluateV9Node as any;
  const tries = [() => f(kind, params), () => f(kind, params, {}), () => f({ kind, params }), () => f({ kind, params: {}, inputs: {} }), () => f(kind)];
  for (const t of tries) { try { const r = t(); const o = outs(r); if (o != null && (typeof o !== "object" || Object.keys(o).length > 0)) return r; } catch { /* try next */ } }
  return null;
}
function evalLocal(g: any): any { try { return (evaluateGraphLocal as any)(g); } catch { return null; } }
function localErrors(r: any): any[] { if (Array.isArray(r?.errors)) return r.errors; if (Array.isArray(r?.error)) return r.error; return []; }
function outputForNode(graph: any, node: any): any {
  const local: any = evalLocal(graph);
  if (local) {
    const found: any[] = [];
    for (const b of [local.outputs, local.results, local.nodes, local.values, local.data]) {
      if (!b) continue;
      if (b instanceof Map) found.push(b.get(node.id));
      else if (Array.isArray(b)) found.push(b.find((e: any) => e?.id === node.id || e?.nodeId === node.id));
      else found.push(b[node.id]);
    }
    for (const f of found) if (f != null) return outs(f);
  }
  const v: any = evalKind(node.kind, node.params ?? {});
  if (v != null) return outs(v);
  try { const r: any = (evaluateV9Node as any)(node); if (r != null) return outs(r); } catch { /* ignore */ }
  return {};
}
function findMesh(o: any, seen: Set<any> = new Set()): any {
  if (!o || typeof o !== "object" || seen.has(o)) return null;
  seen.add(o);
  if (Array.isArray(o.positions) && o.positions.length) return o;
  if (Array.isArray(o.vertices) && o.vertices.length) return o;
  const entries = Array.isArray(o) ? o.map((v: any) => [null, v]) : Object.entries(o);
  for (const [k, v] of entries) { if (typeof k === "string" && /ray|curve|line/i.test(k)) continue; const r = findMesh(v, seen); if (r) return r; }
  return null;
}
function isCurveArr(a: any): boolean { return Array.isArray(a) && a.length > 0 && (Array.isArray(a[0]) || !!a[0]?.points || !!a[0]?.positions || !!a[0]?.coords); }
function findCurves(o: any, seen: Set<any> = new Set()): any[] {
  if (!o || typeof o !== "object" || seen.has(o)) return [];
  seen.add(o);
  if (Array.isArray(o)) { if (isCurveArr(o)) return o; for (const v of o) { const r = findCurves(v, seen); if (r.length) return r; } return []; }
  for (const k of ["rayCurves", "curves", "rays", "lines", "paths"]) if (Array.isArray(o[k]) && o[k].length) return o[k];
  for (const v of Object.values(o)) { const r = findCurves(v, seen); if (r.length) return r; }
  return [];
}
function findNode(graph: any, subs: string[]): any { return (graph?.nodes ?? []).find((n: any) => subs.some((s) => normKind(n.kind).includes(s))); }
function mapCount(m: any): number { if (!m) return 0; if (m instanceof Map || m instanceof Set) return m.size; if (Array.isArray(m)) return m.length; return Object.keys(m).length; }
function includesKind(coll: any, k: string): boolean {
  if (!coll) return false;
  if (coll instanceof Set) return coll.has(k);
  if (Array.isArray(coll)) return coll.some((e: any) => (typeof e === "string" ? e : kindOf(e)) === k);
  if (typeof coll === "object") return k in coll || Object.values(coll).some((e: any) => (typeof e === "string" ? e : kindOf(e)) === k);
  return false;
}
function v9List(): string[] {
  const v: any = V9_NODE_KINDS as any;
  if (Array.isArray(v)) return v.map((e: any) => (typeof e === "string" ? e : kindOf(e))).filter(Boolean);
  if (v instanceof Set) return [...v.values()].map((e: any) => (typeof e === "string" ? e : kindOf(e))).filter(Boolean);
  if (v && typeof v === "object") return Object.keys(v);
  return [];
}
const OFFICIAL: any[] = [acousticsOdeonPlugin, buildingCodePlugin, structuralKarambaPlugin, urbanMicroclimatePlugin, uclSpaceSyntaxPlugin, mitUnaPlugin];
function pluginId(p: any): string { if (typeof p === "string") return p; return String(p?.manifest?.id ?? p?.manifest?.pluginId ?? p?.id ?? p?.pluginId ?? p?.name ?? ""); }
function entryEnabled(e: any): boolean { if (typeof e === "string") return true; const v = e?.enabled ?? e?.isEnabled ?? e?.active ?? e?.isActive; return v === undefined ? true : !!v; }
function normEntries(x: any): any[] { if (!x) return []; if (Array.isArray(x)) return x; if (x instanceof Map || x instanceof Set) return [...x.values()]; if (typeof x === "object") return Object.values(x); return []; }
function registryEntries(reg: any): any[] {
  if (!reg) return [];
  for (const m of ["list", "getAll", "getPlugins", "all", "values"]) { try { const r = reg[m]?.(); if (r != null) return normEntries(r); } catch { /* next */ } }
  for (const k of ["plugins", "registry", "items", "entries", "store"]) if (reg[k] != null) return normEntries(reg[k]);
  return [];
}
function isEnabledIn(reg: any, id: string): boolean {
  for (const m of ["isEnabled", "isPluginEnabled", "enabled", "isActive"]) { if (typeof reg?.[m] === "function") { try { return !!reg[m](id); } catch { /* next */ } } }
  const e = registryEntries(reg).find((x: any) => pluginId(x) === id);
  if (e !== undefined) return entryEnabled(e);
  try { const g = reg?.get?.(id); if (g) return entryEnabled(g); } catch { /* ignore */ }
  return false;
}
function enabledIds(reg: any): string[] {
  const ids = registryEntries(reg).filter(entryEnabled).map(pluginId).filter(Boolean);
  if (ids.length) return ids;
  return OFFICIAL.map(pluginId).filter((id: string) => id && isEnabledIn(reg, id));
}
function callRegister(reg: any, val: any): void { const f = reg?.register ?? reg?.add ?? reg?.registerPlugin ?? reg?.addPlugin; if (f) f.call(reg, val); }
function registerAll(reg: any): void {
  OFFICIAL.forEach((p) => { try { callRegister(reg, p); } catch { /* ignore */ } });
  if (new Set(enabledIds(reg)).size < 6) OFFICIAL.forEach((p) => { try { callRegister(reg, p?.manifest ?? p); } catch { /* ignore */ } });
}
function makeRegistry(): any { try { const r = new (PluginRegistry as any)(); if (r) return r; } catch { /* fall through */ } return PluginRegistry as any; }
function freshRegistry(): any { const r = makeRegistry(); registerAll(r); return r; }
function setEnabledIn(reg: any, id: string, val: boolean): void {
  const methods = val ? ["enable", "activate", "setEnabled", "setActive"] : ["disable", "deactivate", "setEnabled", "setActive"];
  for (const m of methods) {
    if (typeof reg?.[m] !== "function") continue;
    try { if (m.startsWith("set")) reg[m](id, val); else reg[m](id); return; } catch { /* next */ }
  }
  if (typeof reg?.toggle === "function") { if (isEnabledIn(reg, id) !== val) reg.toggle(id); return; }
  if (val) { const p = OFFICIAL.find((x) => pluginId(x) === id); if (p) { try { callRegister(reg, p); } catch { /* ignore */ } } }
  else if (typeof reg?.unregister === "function") { try { reg.unregister(id); } catch { /* ignore */ } }
}
function exportG(g: any, title?: string): any { return (exportBlueprintToGhx as any)(g, title ? { title } : undefined); }

describe("computeSabineEyringRt60", () => {
  const base = { volumeM3: 12000, surfaceAreaM2: 3500, meanAbsorption: 0.35, audienceCount: 800 };
  it("is deterministic", () => { const a = sab(base), b = sab(base); expect(b.rt60SabineS).toBe(a.rt60SabineS); expect(b.rt60EyringS).toBe(a.rt60EyringS); expect(b.bandRt60S).toEqual(a.bandRt60S); expect(b.iso3382Compliant).toBe(a.iso3382Compliant); });
  it("Eyring RT60 is <= Sabine RT60 and both positive", () => { const a = sab(base); expect(a.rt60EyringS).toBeLessThanOrEqual(a.rt60SabineS); expect(a.rt60SabineS).toBeGreaterThan(0); expect(a.rt60EyringS).toBeGreaterThan(0); });
  it("returns 6 finite positive bands", () => { const a = sab(base); expect(bands(a.bandRt60S)).toBe(6); bandVals(a.bandRt60S).forEach((v: any) => { expect(Number.isFinite(v)).toBe(true); expect(v).toBeGreaterThan(0); }); });
  it("larger volume increases RT60 at fixed area/absorption", () => { const s = sab({ volumeM3: 4000, surfaceAreaM2: 1000, meanAbsorption: 0.3 }); const l = sab({ volumeM3: 16000, surfaceAreaM2: 1000, meanAbsorption: 0.3 }); expect(l.rt60SabineS).toBeGreaterThan(s.rt60SabineS); expect(l.rt60EyringS).toBeGreaterThan(s.rt60EyringS); });
  it("higher mean absorption decreases RT60", () => { const lo = sab({ volumeM3: 10000, surfaceAreaM2: 3000, meanAbsorption: 0.15 }); const hi = sab({ volumeM3: 10000, surfaceAreaM2: 3000, meanAbsorption: 0.65 }); expect(hi.rt60SabineS).toBeLessThan(lo.rt60SabineS); expect(hi.rt60EyringS).toBeLessThan(lo.rt60EyringS); });
  it("larger audience decreases RT60", () => { const empty = sab({ volumeM3: 10000, surfaceAreaM2: 3000, meanAbsorption: 0.3, audienceCount: 0 }); const full = sab({ volumeM3: 10000, surfaceAreaM2: 3000, meanAbsorption: 0.3, audienceCount: 1000 }); expect(full.rt60SabineS).toBeLessThan(empty.rt60SabineS); expect(full.rt60EyringS).toBeLessThan(empty.rt60EyringS); });
  it("symphony hall type yields finite target deviation", () => { const a = sab({ ...base, hallTypeCode: "symphony" } as any); fin(a.rt60SabineS, a.rt60EyringS, a.optimalDeviationS); expect(bands(a.bandRt60S)).toBe(6); expect(typeof a.iso3382Compliant).toBe("boolean"); });
  it("chamber hall type yields finite target deviation", () => { const a = sab({ ...base, hallTypeCode: "chamber" } as any); fin(a.rt60SabineS, a.rt60EyringS, a.optimalDeviationS); expect(bands(a.bandRt60S)).toBe(6); expect(typeof a.iso3382Compliant).toBe("boolean"); });
  it("speech hall type yields finite target deviation", () => { const a = sab({ ...base, hallTypeCode: "speech" } as any); fin(a.rt60SabineS, a.rt60EyringS, a.optimalDeviationS); expect(bands(a.bandRt60S)).toBe(6); expect(typeof a.iso3382Compliant).toBe("boolean"); });
  it("clamps NaN inputs to finite outputs", () => { const a = sab({ volumeM3: NaN, surfaceAreaM2: NaN, meanAbsorption: NaN, audienceCount: NaN }); fin(a.rt60SabineS, a.rt60EyringS, a.optimalDeviationS); bandVals(a.bandRt60S).forEach((v: any) => expect(Number.isFinite(v)).toBe(true)); expect(typeof a.iso3382Compliant).toBe("boolean"); });
});

describe("computeAuditoriumRaytrace", () => {
  const p = { length: 40, width: 25, height: 12, cols: 6, rows: 5, canopyTiltDeg: 10 };
  it("is deterministic", () => { const a = ray(p), b = ray(p); expect(b.clarityC80Db).toEqual(a.clarityC80Db); expect(b.meanC80Db).toBe(a.meanC80Db); expect(b.meanSti).toBe(a.meanSti); });
  it("clarity grid has cols*rows entries", () => { const a = ray(p); expect(a.clarityC80Db.length).toBe(p.cols * p.rows); expect(a.clarityC80Db.length).toBe(30); });
  it("mean C80 and all clarity values are finite", () => { const a = ray(p); expect(Number.isFinite(a.meanC80Db)).toBe(true); a.clarityC80Db.forEach((v: number) => expect(Number.isFinite(v)).toBe(true)); });
  it("mean STI is within [0.15, 0.96]", () => { const a = ray(p); expect(a.meanSti).toBeGreaterThanOrEqual(0.15); expect(a.meanSti).toBeLessThanOrEqual(0.96); });
  it("early energy ratio is strictly between 0 and 1", () => { const a = ray(p); expect(a.earlyEnergyRatio).toBeGreaterThan(0); expect(a.earlyEnergyRatio).toBeLessThan(1); });
  it("heatmap uses the viridis palette", () => { const a: any = ray(p); expect(palette(a.heatmapMesh, a)).toBe("viridis"); });
  it("heatmap vertexColors align with positions", () => { const a: any = ray(p); expect(meshPos(a.heatmapMesh).length).toBeGreaterThan(0); expect(meshCols(a.heatmapMesh).length).toBe(meshPos(a.heatmapMesh).length); });
  it("produces at least 12 ray curves", () => { const a = ray(p); expect(Array.isArray(a.rayCurves)).toBe(true); expect(a.rayCurves.length).toBeGreaterThanOrEqual(12); });
  it("smaller 4x4 grid stays valid", () => { const a = ray({ length: 20, width: 15, height: 8, cols: 4, rows: 4 }); expect(a.clarityC80Db.length).toBe(16); fin(a.meanC80Db, a.meanSti, a.earlyEnergyRatio); expect(a.meanSti).toBeGreaterThanOrEqual(0.15); expect(a.meanSti).toBeLessThanOrEqual(0.96); });
  it("steep canopy tilt still yields finite valid metrics", () => { const a = ray({ ...p, canopyTiltDeg: 60 }); fin(a.meanC80Db, a.meanSti, a.earlyEnergyRatio); expect(a.earlyEnergyRatio).toBeGreaterThan(0); expect(a.earlyEnergyRatio).toBeLessThan(1); });
});

describe("generateConcertHallShell", () => {
  it("is deterministic", () => { const a = shell(), b = shell(); expect(b.seatCount).toBe(a.seatCount); expect(b.rt60EyringS).toBe(a.rt60EyringS); expect(meshPos((b as any).mesh).length).toBe(meshPos((a as any).mesh).length); });
  it("produces a non-empty mesh", () => { const a: any = shell(); expect(a.mesh).toBeTruthy(); expect(meshPos(a.mesh).length).toBeGreaterThan(0); });
  it("produces a non-empty heatmap mesh", () => { const a: any = shell(); expect(a.heatmapMesh).toBeTruthy(); expect(meshPos(a.heatmapMesh).length).toBeGreaterThan(0); });
  it("produces ray curves", () => { const a = shell(); expect(Array.isArray(a.rayCurves)).toBe(true); expect(a.rayCurves.length).toBeGreaterThan(0); });
  it("RT60 is positive and finite", () => { const a = shell(); expect(Number.isFinite(a.rt60EyringS)).toBe(true); expect(a.rt60EyringS).toBeGreaterThan(0); expect(Number.isFinite(a.meanC80Db)).toBe(true); });
  it("seat count is positive", () => { expect(shell().seatCount).toBeGreaterThan(0); });
  it("mean STI is positive and at most 1", () => { const a = shell(); expect(Number.isFinite(a.meanSti)).toBe(true); expect(a.meanSti).toBeGreaterThan(0); expect(a.meanSti).toBeLessThanOrEqual(1); });
  it("larger hall increases seat count", () => { const s = shell({ length: 30, width: 20, height: 10 }); const l = shell({ length: 60, width: 40, height: 18 }); expect(l.seatCount).toBeGreaterThan(s.seatCount); });
  it("heatmap uses the viridis palette", () => { const a: any = shell(); expect(palette(a.heatmapMesh, a)).toBe("viridis"); });
  it("heatmap vertexColors align with positions", () => { const a: any = shell(); expect(meshCols(a.heatmapMesh).length).toBe(meshPos(a.heatmapMesh).length); });
});

describe("generateAcousticCanopyArray", () => {
  const p = { spanX: 24, spanY: 18, mountHeight: 9, panelRows: 4, panelCols: 6, targetFocusY: 8 };
  it("is deterministic", () => { const a = canopy(p), b = canopy(p); expect(b.coverageUniformity).toBe(a.coverageUniformity); expect(b.meanGainDb).toBe(a.meanGainDb); });
  it("produces a non-empty mesh", () => { const a: any = canopy(p); expect(a.mesh).toBeTruthy(); expect(meshPos(a.mesh).length).toBeGreaterThan(0); });
  it("produces a non-empty heatmap mesh", () => { const a: any = canopy(p); expect(a.heatmapMesh).toBeTruthy(); expect(meshPos(a.heatmapMesh).length).toBeGreaterThan(0); });
  it("produces ray curves", () => { const a = canopy(p); expect(Array.isArray(a.rayCurves)).toBe(true); expect(a.rayCurves.length).toBeGreaterThan(0); });
  it("heatmap uses the turbo palette", () => { const a: any = canopy(p); expect(palette(a.heatmapMesh, a)).toBe("turbo"); });
  it("coverage uniformity is within [0, 1]", () => { const a = canopy(p); expect(a.coverageUniformity).toBeGreaterThanOrEqual(0); expect(a.coverageUniformity).toBeLessThanOrEqual(1); });
  it("mean gain is finite", () => { expect(Number.isFinite(canopy(p).meanGainDb)).toBe(true); });
  it("more rows/cols increases triangle count", () => { const s: any = canopy({ ...p, panelRows: 2, panelCols: 2 }); const l: any = canopy({ ...p, panelRows: 6, panelCols: 6 }); expect(triCount(l.mesh)).toBeGreaterThan(triCount(s.mesh)); });
});

describe("Bidirectional .ghx Export & parseGhxString Round-Trip", () => {
  it("GH component map has at least 35 entries", () => { expect(mapCount(TOMO3D_TO_GH_COMPONENT)).toBeGreaterThanOrEqual(35); });
  it("XML has declaration, Root archive and DefinitionObjects chunk", () => { const r = exportG(makeGraph()); expect(r.xml.trimStart().startsWith("<?xml")).toBe(true); expect(r.xml).toContain('<Archive name="Root">'); expect(r.xml).toContain('<chunk name="DefinitionObjects">'); });
  it("export XML is deterministic", () => { expect(exportG(makeGraph(), "Hall").xml).toBe(exportG(makeGraph(), "Hall").xml); });
  it("XML text is escaped", () => { const r = exportG(makeGraph('A & B <Hall> "Main"'), 'A & B <Hall> "Main"'); expect(r.xml).toContain("&amp;"); expect(r.xml).toContain("&lt;Hall&gt;"); expect(r.xml).not.toContain("<Hall>"); });
  it("filename ends with .ghx", () => { const r = exportG(makeGraph()); expect(r.filename).toMatch(/\.ghx$/); expect(r.filename.length).toBeGreaterThan(4); expect(r.filename).not.toContain("/"); });
  it("slider node is present in exported XML", () => { expect(exportG(makeGraph()).xml).toMatch(/slider/i); });
  it("wire Source items are present in exported XML", () => { expect(exportG(threeNodeGraph()).xml).toContain('name="Source"'); });
  it("counts match the 3-node graph and some nodes are mapped", () => { const g = threeNodeGraph(); const r = exportG(g); expect(r.nodeCount).toBe(g.nodes.length); expect(r.wireCount).toBe(g.wires.length); expect(r.mappedCount).toBeGreaterThan(0); });
  it("round-trip recovers 3-node graph node count", () => { const g = threeNodeGraph(); const pg: any = unwrapGraph((parseGhxString(exportG(g).xml) as any).graph ?? parseGhxString(exportG(g).xml)); expect(pg.nodes.filter((n: any) => n.kind !== "event.on_build").length).toBe(g.nodes.filter((n: any) => n.kind !== "event.on_build").length); });
  it("round-trip recovers wires on the 3-node graph", () => { const g = threeNodeGraph(); const parsed: any = parseGhxString(exportG(g).xml); const pg: any = unwrapGraph(parsed.graph ?? parsed); expect(Array.isArray(pg.wires)).toBe(true); expect(pg.wires.length).toBeGreaterThan(0); });
  it("round-trip recovers showcase node count", () => { const sg: any = unwrapGraph(buildConcertHallAcousticsShowcase()); const parsed: any = parseGhxString(exportG(sg).xml); const pg: any = unwrapGraph(parsed.graph ?? parsed); expect(pg.nodes.length).toBeGreaterThanOrEqual(sg.nodes.length); expect(pg.nodes.filter((n: any) => n.kind !== "event.on_build").length).toBe(sg.nodes.length); });
  it("round-trip recovers showcase wires", () => { const sg: any = unwrapGraph(buildConcertHallAcousticsShowcase()); const parsed: any = parseGhxString(exportG(sg).xml); const pg: any = unwrapGraph(parsed.graph ?? parsed); expect(pg.wires.length).toBeGreaterThan(0); });
  it("round-trip preserves the slider node", () => { const g = threeNodeGraph(); const parsed: any = parseGhxString(exportG(g).xml); const pg: any = unwrapGraph(parsed.graph ?? parsed); expect(pg.nodes.some((n: any) => normKind(n.kind).includes("slider") || n.id === "n1")).toBe(true); });
  it("downloadBlueprintGhx is safe in Node", () => { expect(() => (downloadBlueprintGhx as any)(threeNodeGraph())).not.toThrow(); });
});

describe("6 Official Plugins & PluginRegistry", () => {
  it("acoustics-odeon manifest carries id and display name", () => { const m: any = acousticsOdeonManifest as any; expect(m.id ?? m.pluginId).toBe(ACOUSTICS_ODEON_PLUGIN_ID); expect(String(m.id ?? m.pluginId)).toContain("odeon"); expect(m.name ?? m.title).toBeTruthy(); });
  it("acousticsOdeonPlugin registers under the odeon id", () => { expect(pluginId(acousticsOdeonPlugin)).toBe(ACOUSTICS_ODEON_PLUGIN_ID); });
  it("registering the 6 official plugins enables exactly 6 unique plugins", () => { const ids = enabledIds(freshRegistry()); expect(new Set(ids).size).toBe(6); });
  it("every official plugin id is recognised after registration", () => { const reg = freshRegistry(); OFFICIAL.map(pluginId).filter(Boolean).forEach((id) => expect(isEnabledIn(reg, id)).toBe(true)); });
  it("acoustics-odeon can be toggled off", () => { const reg = freshRegistry(); setEnabledIn(reg, ACOUSTICS_ODEON_PLUGIN_ID, false); expect(isEnabledIn(reg, ACOUSTICS_ODEON_PLUGIN_ID)).toBe(false); });
  it("acoustics-odeon can be toggled back on", () => { const reg = freshRegistry(); setEnabledIn(reg, ACOUSTICS_ODEON_PLUGIN_ID, false); setEnabledIn(reg, ACOUSTICS_ODEON_PLUGIN_ID, true); expect(isEnabledIn(reg, ACOUSTICS_ODEON_PLUGIN_ID)).toBe(true); });
  it("toggling another plugin off leaves acoustics-odeon enabled", () => { const reg = freshRegistry(); const other = pluginId(buildingCodePlugin); if (other) setEnabledIn(reg, other, false); expect(isEnabledIn(reg, ACOUSTICS_ODEON_PLUGIN_ID)).toBe(true); });
  it("returning-user upgrade keeps acoustics-odeon enabled", () => { const r1 = freshRegistry(); const mit = pluginId(mitUnaPlugin); if (mit) setEnabledIn(r1, mit, false); try { (r1 as any).save?.() ?? (r1 as any).persist?.(); } catch { /* simulated upgrade below */ } const r2 = freshRegistry(); try { (r2 as any).load?.() ?? (r2 as any).restore?.(); } catch { /* ignore */ } expect(isEnabledIn(r2, ACOUSTICS_ODEON_PLUGIN_ID)).toBe(true); expect(ACOUSTICS_ODEON_PLUGIN_ID).toBe("acoustics-odeon"); });
});

describe("261==261 Catalog Parity & evaluateV9Node / evaluateGraphLocal", () => {
  it("catalog has exactly 261 entries", () => { expect((buildCatalog() as any).length).toBe(261); });
  it("catalog kinds are unique (261 unique)", () => { expect(new Set(catalogKinds()).size).toBe(261); });
  it("does not include the removed freecad.sync node", () => { expect(catalogKinds()).not.toContain("freecad.sync"); });
  it("all acoustics-odeon node kinds are in the catalog", () => { const cat = new Set(catalogKinds()); [...ACOUSTICS_ODEON_NODE_KINDS].forEach((k) => expect(cat.has(String(k))).toBe(true)); });
  it("all acoustics-odeon node kinds are in V9_NODE_KINDS", () => { [...ACOUSTICS_ODEON_NODE_KINDS].forEach((k) => expect(includesKind(V9_NODE_KINDS, String(k))).toBe(true)); });
  it("acoustics-odeon plugin defines exactly 4 node kinds", () => { expect((ACOUSTICS_ODEON_NODE_KINDS as any).length).toBe(4); });
  it("evaluateV9Node returns non-null outputs for an acoustics kind", () => { const k = String([...ACOUSTICS_ODEON_NODE_KINDS][0]); const r = evalKind(k, {}); expect(r).not.toBeNull(); const o = outs(r); expect(o).not.toBeNull(); expect(typeof o).toBe("object"); });
  it("evaluateV9Node returns non-null outputs for a V9 kind", () => { const list = v9List(); const k = list.find((x) => normKind(x).includes("slider")) ?? String([...ACOUSTICS_ODEON_NODE_KINDS][0] ?? list[0] ?? ""); const r = evalKind(k, {}); expect(r).not.toBeNull(); expect(outs(r)).not.toBeNull(); });
  it("evaluateGraphLocal on the showcase graph reports 0 errors", () => { const g: any = unwrapGraph(getShowcaseBlueprint("concert_hall_acoustics")); const r = evalLocal(g); expect(r).not.toBeNull(); expect(localErrors(r)).toHaveLength(0); });
});

describe("15th Showcase ShowcaseConcertHallAcoustics", () => {
  const show = () => unwrapGraph(getShowcaseBlueprint("concert_hall_acoustics"));
  it("getShowcaseBlueprint returns the named showcase graph", () => { const g: any = show(); expect(g.name).toBe("showcase_v9_concert_hall_acoustics"); expect(g.nodes.length).toBeGreaterThan(0); });
  it("showcase builder graph uses acoustics-odeon kinds", () => { const g: any = unwrapGraph(buildConcertHallAcousticsShowcase()); const kinds = new Set((g.nodes ?? []).map((n: any) => normKind(n.kind))); const hit = [...ACOUSTICS_ODEON_NODE_KINDS].some((k) => kinds.has(normKind(k))); expect(hit).toBe(true); expect(g.nodes.length).toBeGreaterThan(0); });
  it("showcase graph evaluates cleanly with 0 errors", () => { const r = evalLocal(show()); expect(r).not.toBeNull(); expect(localErrors(r)).toHaveLength(0); });
  it("ConcertHallShell node produces a mesh", () => { const g: any = show(); const node = findNode(g, ["concerthallshell", "concerthall", "shell"]); expect(node).toBeTruthy(); const out = outputForNode(g, node); const mesh = findMesh(out?.mesh ?? out); expect(mesh).toBeTruthy(); expect(meshPos(mesh).length).toBeGreaterThan(0); });
  it("ConcertHallC80Heatmap preserves vertexColors and viridis palette", () => { const res = evaluateGraphLocal(show()); const hm = res.meshes.find((m) => m.name === "ConcertHallC80Heatmap"); expect(hm).toBeTruthy(); expect(hm!.positions.length).toBeGreaterThan(0); expect(hm!.vertexColors?.length).toBe(hm!.positions.length); expect(hm!.heatmapMeta?.palette).toBe("viridis"); });
  it("AcousticRays node produces ray curves", () => { const res = evaluateGraphLocal(show()); expect(res.curves.length).toBeGreaterThanOrEqual(4); });
});

describe("Frontend Wiring via ?raw", () => {
  it("commands source wires acoustics-odeon commands but not the removed showcase command", () => {
    expect(ACOUSTICS_ODEON_COMMANDS.length).toBe(4);
    ["SabineRT60", "AuditoriumRaytrace", "ConcertHall", "AcousticCanopy", "ExportGHX"].forEach((cmd) => expect(String(rawCommandsSource)).toContain(cmd));
    expect(String(rawCommandsSource)).not.toContain("ShowcaseConcertHallAcoustics");
  });
  it("App source initialises enabled-plugin state with OFFICIAL_PLUGIN_IDS", () => { expect(String(rawAppSource)).toContain("OFFICIAL_PLUGIN_IDS"); });
  it("App source references acoustics-odeon", () => { expect(String(rawAppSource)).toContain("pluginCommands"); expect(String(rawPluginCommandsSource)).toContain("acoustics-odeon"); });
  it("App source no longer references ShowcaseConcertHallAcoustics", () => { expect(String(rawAppSource)).not.toContain("ShowcaseConcertHallAcoustics"); expect(String(rawPluginCommandsSource)).not.toContain("ShowcaseConcertHallAcoustics"); });
  it("App source references ExportGHX", () => { expect(String(rawAppSource)).toContain("ExportGHX"); });
  it("Plugin manager wires official plugin catalog but not the removed showcase card", () => { expect(String(rawModalSource)).toContain('import("../plugins/officialPlugins")'); expect(String(rawModalSource)).toContain("ensureOfficialPlugins"); expect(String(rawModalSource)).not.toContain("plugin-card-load-concert-hall-showcase"); });
  it("Blueprint canvas wires the .ghx export button", () => { expect(String(rawCanvasSource)).toContain("bp-export-ghx-btn"); expect(String(rawCanvasSource)).toContain("Export .ghx"); });
  it("Rhino menu no longer references concert_hall_acoustics showcase", () => { expect(String(rawMenuSource)).not.toContain("concert_hall_acoustics"); });
});

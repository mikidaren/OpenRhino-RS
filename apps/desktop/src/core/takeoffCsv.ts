/*
 * Architectural quantity takeoff (Wave Q-19B) — pure TypeScript, zero
 * Three.js (and zero Tauri) dependency: every quantity is computed
 * directly from the plain `TriMeshData` positions/indices plus the
 * architectural props map. Model units are metres (matching the rest of
 * the app); reported lengths/areas/volumes are converted into the
 * requested display `units`.
 */
import type { SubDCage } from "./geometry/subd";
import { triangleMetrics } from "./geometry/triangleMetrics";
import { canMeasureVolume } from "./meshVolumeGate";
import type { ArchObjectProps, RhinoUnitSystem, TriMeshData } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Types                                                               */
/* ------------------------------------------------------------------ */

export interface TakeoffRow {
  id: string;
  name: string;
  layer: string;
  category: string;
  level: string;
  mark: string;
  material: string;
  triangles: number;
  vertices: number;
  /** Bounding-box dimensions, in display units. */
  width: number;
  depth: number;
  height: number;
  baseElevation: number;
  /** Bounding-box footprint area (X span x Y span), in display area units. */
  footprintArea: number;
  /** Summed triangle surface area, in display area units. */
  surfaceArea: number;
  /** Absolute signed-tetrahedron volume in display units; null for unverified closure. */
  volume: number | null;
}

export interface TakeoffGroup {
  key: string;
  count: number;
  measuredCount: number;
  triangles: number;
  footprintArea: number;
  surfaceArea: number;
  volume: number | null;
}

export interface TakeoffSummary {
  units: RhinoUnitSystem;
  rows: TakeoffRow[];
  /** Per-layer subtotals, sorted by layer key. */
  byLayer: TakeoffGroup[];
  /** Per-category subtotals, sorted by category key. */
  byCategory: TakeoffGroup[];
  totals: TakeoffGroup;
  /** Alias of `totals` (the Grand Total row). */
  grandTotal: TakeoffGroup;
  objectCount: number;
  totalTriangles: number;
  totalFootprintArea: number;
  totalSurfaceArea: number;
  totalVolume: number | null;
}

/* ------------------------------------------------------------------ */
/* Unit conversion (model metres -> display units, mirrors rhino/arch) */
/* ------------------------------------------------------------------ */

const UNIT_TO_DISPLAY: Record<RhinoUnitSystem, number> = {
  mm: 1000,
  cm: 100,
  m: 1,
  ft: 1 / 0.3048,
  in: 1 / 0.0254,
};

/* ------------------------------------------------------------------ */
/* Pure mesh quantities                                                */
/* ------------------------------------------------------------------ */

interface MeshQuantities {
  triangles: number;
  width: number;
  depth: number;
  height: number;
  baseElevation: number;
  footprintArea: number;
  surfaceArea: number;
  volume: number;
}

function isFinitePoint(p: readonly number[] | undefined): p is [number, number, number] {
  return !!p && Number.isFinite(Number(p[0])) && Number.isFinite(Number(p[1])) && Number.isFinite(Number(p[2]));
}

function meshQuantities(mesh: TriMeshData, areaFactor: number, volFactor: number, factor: number): MeshQuantities {
  const positions = Array.isArray(mesh?.positions) ? mesh.positions : [];
  let minX = Infinity;
  let minY = Infinity;
  let minZ = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let maxZ = -Infinity;
  let hasNonFinite = false;
  for (const p of positions) {
    if (!isFinitePoint(p)) {
      hasNonFinite = true;
      continue;
    }
    const x = Number(p[0]);
    const y = Number(p[1]);
    const z = Number(p[2]);
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
    if (z < minZ) minZ = z;
    if (z > maxZ) maxZ = z;
  }
  if (minX === Infinity) {
    minX = 0; minY = 0; minZ = 0; maxX = 0; maxY = 0; maxZ = 0;
  }
  const indices = Array.isArray(mesh?.indices) && mesh.indices.length ? mesh.indices : null;
  let metricPositions = positions;
  let metricIndices = indices;
  if (hasNonFinite) {
    const compacted: TriMeshData["positions"] = [];
    const count = indices ? indices.length : positions.length;
    for (let i = 0; i + 2 < count; i += 3) {
      const a = positions[indices ? indices[i]! : i];
      const b = positions[indices ? indices[i + 1]! : i + 1];
      const c = positions[indices ? indices[i + 2]! : i + 2];
      if (!isFinitePoint(a) || !isFinitePoint(b) || !isFinitePoint(c)) continue;
      compacted.push(a, b, c);
    }
    metricPositions = compacted;
    metricIndices = null;
  }
  const { validTriangles: triangles, surfaceArea, signedVolume } = triangleMetrics(
    metricPositions, metricIndices, areaFactor,
  );
  const widthM = maxX - minX;
  const depthM = maxY - minY;
  return {
    triangles,
    width: widthM * factor,
    depth: depthM * factor,
    height: (maxZ - minZ) * factor,
    baseElevation: minZ * factor,
    footprintArea: widthM * depthM * areaFactor,
    surfaceArea,
    volume: Math.abs(signedVolume) * volFactor,
  };
}

function groupRows(rows: TakeoffRow[], keyOf: (row: TakeoffRow) => string): TakeoffGroup[] {
  const map = new Map<string, TakeoffGroup>();
  for (const row of rows) {
    const key = keyOf(row);
    const group = map.get(key) ?? {
      key, count: 0, measuredCount: 0, triangles: 0, footprintArea: 0, surfaceArea: 0, volume: 0,
    };
    group.count += 1;
    group.triangles += row.triangles;
    group.footprintArea += row.footprintArea;
    group.surfaceArea += row.surfaceArea;
    if (row.volume !== null) {
      group.measuredCount++;
      group.volume = (group.volume ?? 0) + row.volume;
    } else if (!group.measuredCount) group.volume = null;
    map.set(key, group);
  }
  return [...map.values()].sort((a, b) => a.key.localeCompare(b.key));
}

/**
 * Compute the quantity takeoff for every mesh: one row per object with
 * its layer/category/level/mark/material (from `archPropsMap`, falling
 * back to Generic/default arch props) and converted quantities, plus
 * subtotal groups by Layer and by Category and the grand totals.
 */
export function computeQuantityTakeoff(
  meshes: TriMeshData[],
  archPropsMap: Record<string, ArchObjectProps>,
  units: RhinoUnitSystem,
  cages?: ReadonlyMap<string, SubDCage>,
  blockOwners?: ReadonlyMap<string,string>,
): TakeoffSummary {
  const factor = Number.isFinite(UNIT_TO_DISPLAY[units]) ? UNIT_TO_DISPLAY[units] : 1;
  const areaFactor = factor * factor;
  const volFactor = areaFactor * factor;
  const safeMeshes = Array.isArray(meshes) ? meshes.filter((m) => m && typeof m === "object") : [];
  const safeProps = archPropsMap && typeof archPropsMap === "object" ? archPropsMap : {};
  const rows: TakeoffRow[] = safeMeshes.map((mesh) => {
    const props = Object.prototype.hasOwnProperty.call(safeProps, mesh.id) ? safeProps[mesh.id] : undefined;
    const cage = cages?.get(mesh.id);
    const q = meshQuantities(mesh, areaFactor, volFactor, factor);
    return {
      id: mesh.id,
      name: mesh.name || mesh.id,
      layer: mesh.layer || "Default",
      category: props?.category || "Generic",
      level: props?.level || "",
      mark: props?.mark || "",
      // A block can inherit physical RGB/PBR without a named material assignment.
      material: props?.materialId || (blockOwners?.has(mesh.id) ? "unassigned" : "default"),
      triangles: q.triangles,
      vertices: Array.isArray(mesh.positions) ? mesh.positions.length : 0,
      width: q.width,
      depth: q.depth,
      height: q.height,
      baseElevation: q.baseElevation,
      footprintArea: q.footprintArea,
      surfaceArea: q.surfaceArea,
      volume: canMeasureVolume(mesh,q.volume,cage) ? q.volume : null,
    };
  });
  const measured = rows.filter(r => r.volume !== null);
  const totals: TakeoffGroup = {
    key: "Grand Total",
    count: rows.length,
    measuredCount: measured.length,
    triangles: rows.reduce((s, r) => s + r.triangles, 0),
    footprintArea: rows.reduce((s, r) => s + r.footprintArea, 0),
    surfaceArea: rows.reduce((s, r) => s + r.surfaceArea, 0),
    volume: rows.length && !measured.length ? null : measured.reduce((s,r) => s + (Number.isFinite(r.volume) ? r.volume! : 0), 0),
  };
  return {
    units,
    rows,
    byLayer: groupRows(rows, (r) => r.layer),
    byCategory: groupRows(rows, (r) => r.category),
    totals,
    grandTotal: totals,
    objectCount: rows.length,
    totalTriangles: totals.triangles,
    totalFootprintArea: totals.footprintArea,
    totalSurfaceArea: totals.surfaceArea,
    totalVolume: totals.volume,
  };
}

/* ------------------------------------------------------------------ */
/* CSV formatting (RFC 4180)                                           */
/* ------------------------------------------------------------------ */

function csvField(value: string | number | null): string {
  if (value === null) return "N/A";
  let text = typeof value === "number"
    ? (Number.isFinite(value) ? String(Math.round(value * 10000) / 10000) : "0")
    : value;
  if (typeof value === "string" && /^\s*[=+@-]/.test(text) && !/^\s*[+-]?\d+(?:\.\d+)?\s*$/.test(text)) {
    text = `'${text}`;
  }
  if (/[",\r\n]/.test(text)) {
    return `"${text.replace(/"/g, '""')}"`;
  }
  return text;
}

function csvLine(fields: Array<string | number | null>): string {
  return fields.map(csvField).join(",");
}

/**
 * Format the takeoff as RFC-4180 CSV (CRLF line breaks, fields containing
 * commas/quotes/newlines are quoted with embedded quotes doubled):
 * one detail row per object, then Summary by Layer and Summary by
 * Category subtotal sections, then the Grand Total row.
 */
export function formatTakeoffCsv(summary: TakeoffSummary): string {
  const lines: string[] = [];
  const groupVolume = (g:TakeoffGroup) => g.measuredCount && g.measuredCount < g.count
    ? csvField(g.volume) + " (measured only " + g.measuredCount + "/" + g.count + ")" : g.volume;
  lines.push(csvLine([
    "Name", "Layer", "Category", "Level", "Mark", "Material",
    "Triangles", "Vertices", "Width", "Depth", "Height", "Base Elevation",
    "Footprint Area", "Surface Area", "Volume",
  ]));
  for (const row of summary.rows) {
    lines.push(csvLine([
      row.name, row.layer, row.category, row.level, row.mark, row.material,
      row.triangles, row.vertices, row.width, row.depth, row.height, row.baseElevation,
      row.footprintArea, row.surfaceArea, row.volume,
    ]));
  }
  lines.push("");
  lines.push(csvLine(["Summary by Layer"]));
  lines.push(csvLine(["Layer", "Count", "Triangles", "Footprint Area", "Surface Area", "Volume"]));
  for (const group of summary.byLayer) {
    lines.push(csvLine([group.key, group.count, group.triangles, group.footprintArea, group.surfaceArea, groupVolume(group)]));
  }
  lines.push("");
  lines.push(csvLine(["Summary by Category"]));
  lines.push(csvLine(["Category", "Count", "Triangles", "Footprint Area", "Surface Area", "Volume"]));
  for (const group of summary.byCategory) {
    lines.push(csvLine([group.key, group.count, group.triangles, group.footprintArea, group.surfaceArea, groupVolume(group)]));
  }
  lines.push("");
  const total = summary.grandTotal;
  lines.push(csvLine([
    "Grand Total", total.count, total.triangles,
    total.footprintArea, total.surfaceArea, groupVolume(total),
  ]));
  return lines.join("\r\n");
}

/* ------------------------------------------------------------------ */
/* Browser download                                                    */
/* ------------------------------------------------------------------ */

/**
 * Download the formatted takeoff CSV in the browser. No-ops outside a
 * DOM environment (e.g. unit tests). `filename` defaults to
 * `quantity-takeoff.csv`; a `.csv` extension is appended when missing.
 */
export function downloadTakeoffCsv(summary: TakeoffSummary, filename = "quantity-takeoff.csv"): void {
  if (typeof document === "undefined" || typeof URL === "undefined") return;
  const name = /\.csv$/i.test(filename) ? filename : `${filename}.csv`;
  const text = formatTakeoffCsv(summary);
  const blob = new Blob([text], { type: "text/csv;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  try {
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = name;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
  } finally {
    URL.revokeObjectURL(url);
  }
}

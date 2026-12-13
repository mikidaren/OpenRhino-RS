/*
 * Architectural quantity takeoff (Wave Q-19B) — pure TypeScript, zero
 * Three.js (and zero Tauri) dependency: every quantity is computed
 * directly from the plain `TriMeshData` positions/indices plus the
 * architectural props map. Model units are metres (matching the rest of
 * the app); reported lengths/areas/volumes are converted into the
 * requested display `units`.
 */
import type { SubDCage } from "./geometry/subd";
import { hasClosedSubDCage } from "../app/subDClosure";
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
  /** Absolute signed-tetrahedron volume in display units; null for unverified SubD closure. */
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

function meshQuantities(mesh: TriMeshData, areaFactor: number, volFactor: number, factor: number): MeshQuantities {
  const positions = mesh.positions;
  let minX = Infinity;
  let minY = Infinity;
  let minZ = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let maxZ = -Infinity;
  for (const p of positions) {
    if ((p[0] as number) < minX) minX = p[0] as number;
    if ((p[0] as number) > maxX) maxX = p[0] as number;
    if ((p[1] as number) < minY) minY = p[1] as number;
    if ((p[1] as number) > maxY) maxY = p[1] as number;
    if ((p[2] as number) < minZ) minZ = p[2] as number;
    if ((p[2] as number) > maxZ) maxZ = p[2] as number;
  }
  if (positions.length === 0) {
    minX = 0; minY = 0; minZ = 0; maxX = 0; maxY = 0; maxZ = 0;
  }
  const indices = mesh.indices.length > 0
    ? mesh.indices
    : positions.map((_, i) => i);
  let triangles = 0;
  let surfaceArea = 0;
  let volume6 = 0;
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = positions[indices[i] as number];
    const b = positions[indices[i + 1] as number];
    const c = positions[indices[i + 2] as number];
    if (!a || !b || !c) continue;
    triangles += 1;
    const ux = (b[0] as number) - (a[0] as number);
    const uy = (b[1] as number) - (a[1] as number);
    const uz = (b[2] as number) - (a[2] as number);
    const vx = (c[0] as number) - (a[0] as number);
    const vy = (c[1] as number) - (a[1] as number);
    const vz = (c[2] as number) - (a[2] as number);
    const cx = uy * vz - uz * vy;
    const cy = uz * vx - ux * vz;
    const cz = ux * vy - uy * vx;
    surfaceArea += (Math.hypot(cx, cy, cz) / 2) * areaFactor;
    volume6 += (a[0] as number) * ((b[1] as number) * (c[2] as number) - (b[2] as number) * (c[1] as number))
      - (a[1] as number) * ((b[0] as number) * (c[2] as number) - (b[2] as number) * (c[0] as number))
      + (a[2] as number) * ((b[0] as number) * (c[1] as number) - (b[1] as number) * (c[0] as number));
  }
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
    volume: Math.abs(volume6 / 6) * volFactor,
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
  const factor = UNIT_TO_DISPLAY[units] ?? 1;
  const areaFactor = factor * factor;
  const volFactor = areaFactor * factor;
  const rows: TakeoffRow[] = meshes.map((mesh) => {
    const props = archPropsMap[mesh.id];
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
      vertices: mesh.positions.length,
      width: q.width,
      depth: q.depth,
      height: q.height,
      baseElevation: q.baseElevation,
      footprintArea: q.footprintArea,
      surfaceArea: q.surfaceArea,
      volume: cage && (!hasClosedSubDCage(cage) || !Number.isFinite(q.volume)) ? null : q.volume,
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
    volume: rows.length && !measured.length ? null : measured.reduce((s,r) => s + r.volume!, 0),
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
  const text = typeof value === "number"
    ? (Number.isFinite(value) ? String(Math.round(value * 10000) / 10000) : "0")
    : value;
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

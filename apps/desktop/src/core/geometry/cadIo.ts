/*
 * CAD serializers & parsers (STL / OBJ / STEP / IGES) and browser downloads
 * for the browser-preview fallback. Extracted verbatim from
 * `apps/desktop/src/api/bridge.ts` (Sprint 6 modularization).
 */
import type { CurveData, TriMeshData } from "../../types/blueprint";
import {
  addPt,
  copyPt,
  crossPt,
  emptyMeshData,
  normalizePt,
  subPt,
  toPt,
} from "./math";
import type { Pt } from "./math";

/* Wave R6-6B2 multi-format I/O (DXF / glTF+GLB / PLY / SVG / PDF / .3dm). */
export {
  downloadBytes,
  meshesAndCurvesToDxf,
  meshesAndCurvesTo3dmBytes,
  meshesToGlbBytes,
  meshesToGltfJson,
  meshesToPly,
  parseDxf,
  parsePly,
  sceneToPdf2DBytes,
  sceneToSvg2D,
} from "./cadIoR6";

export function ensureExtension(name: string, ext: string): string {
  const base = displayName(name, `openrhino_export${ext}`);
  return base.toLowerCase().endsWith(ext) ? base : `${base}${ext}`;
}

/** Basename of a path typed by the user (handles both / and \\ separators). */
export function displayName(path: string, fallback: string): string {
  const clean = path.trim().split(/[\\/]/).filter((s) => s.length > 0).pop();
  return clean && clean.trim() ? clean.trim() : fallback;
}

export function downloadText(filename: string, content: string, mime: string): string {
  if (typeof document === "undefined") {
    throw new Error("Browser download is not available in this environment.");
  }
  const name = displayName(filename, "openrhino_export");
  const blob = new Blob([content], { type: `${mime};charset=utf-8` });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  return name;
}

export function formatNumber(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Number.parseFloat(value.toFixed(6));
  return String(rounded);
}

/* ===================================================================== */
/* Browser exporters (OBJ genuine; STEP/IGES lightweight fallbacks)       */
/* ===================================================================== */

export function meshTriangles(mesh: TriMeshData): [number, number, number][] {
  const triangles: [number, number, number][] = [];
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      triangles.push([mesh.indices[i], mesh.indices[i + 1], mesh.indices[i + 2]]);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) {
      triangles.push([i, i + 1, i + 2]);
    }
  }
  return triangles;
}

export function meshesToStl(meshes: TriMeshData[]): string {
  const lines: string[] = ["solid OpenRhinoRS"];
  meshes.forEach((mesh) => {
    meshTriangles(mesh).forEach(([a, b, c]) => {
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (!pa || !pb || !pc) return;
      const n = normalizePt(crossPt(subPt(pb, pa), subPt(pc, pa)), [0, 0, 0]);
      lines.push(` facet normal ${formatNumber(n[0])} ${formatNumber(n[1])} ${formatNumber(n[2])}`);
      lines.push("  outer loop");
      [pa, pb, pc].forEach((p) => {
        lines.push(`   vertex ${formatNumber(p[0])} ${formatNumber(p[1])} ${formatNumber(p[2])}`);
      });
      lines.push("  endloop");
      lines.push(" endfacet");
    });
  });
  lines.push("endsolid OpenRhinoRS");
  return `${lines.join("\n")}\n`;
}

export function meshesToObj(meshes: TriMeshData[]): string {
  const lines: string[] = [
    "# OpenRhino-RS OBJ export",
    "# Written by the browser-preview bridge (the Tauri desktop app writes the same format via Rust).",
  ];
  let offset = 0;
  meshes.forEach((mesh, meshIndex) => {
    const label = mesh.name || mesh.id || `mesh_${meshIndex}`;
    lines.push(`o ${label.replace(/\s+/g, "_")}`);
    if (mesh.layer) lines.push(`g ${mesh.layer.replace(/\s+/g, "_")}`);
    mesh.positions.forEach((p) => {
      lines.push(`v ${formatNumber(p[0])} ${formatNumber(p[1])} ${formatNumber(p[2])}`);
    });
    const hasNormals = mesh.normals.length === mesh.positions.length && mesh.positions.length > 0;
    if (hasNormals) {
      mesh.normals.forEach((n) => {
        lines.push(`vn ${formatNumber(n[0])} ${formatNumber(n[1])} ${formatNumber(n[2])}`);
      });
    }
    meshTriangles(mesh).forEach(([a, b, c]) => {
      if (hasNormals) {
        lines.push(
          `f ${a + 1 + offset}//${a + 1 + offset} ${b + 1 + offset}//${b + 1 + offset} ${c + 1 + offset}//${c + 1 + offset}`,
        );
      } else {
        lines.push(`f ${a + 1 + offset} ${b + 1 + offset} ${c + 1 + offset}`);
      }
    });
    offset += mesh.positions.length;
  });
  return `${lines.join("\n")}\n`;
}

/**
 * Lightweight STEP AP214 text for browser preview: every triangle and curve
 * becomes a POLYLINE of CARTESIAN_POINTs inside a GEOMETRIC_CURVE_SET.
 * The desktop (Rust) exporter writes full faceted AP214 solids.
 */
export function meshesToStep(meshes: TriMeshData[], curves: CurveData[]): string {
  const entities: string[] = [];
  const pointIds = new Map<string, number>();
  const nextId = (): number => entities.length + 1;
  const pointId = (p: Pt): number => {
    const key = `${p[0].toFixed(6)},${p[1].toFixed(6)},${p[2].toFixed(6)}`;
    const existing = pointIds.get(key);
    if (existing !== undefined) return existing;
    const id = nextId();
    entities.push(
      `#${id}=CARTESIAN_POINT('',(${formatNumber(p[0])},${formatNumber(p[1])},${formatNumber(p[2])}));`,
    );
    pointIds.set(key, id);
    return id;
  };
  const itemIds: number[] = [];
  const addPolyline = (points: Pt[]): void => {
    if (points.length < 2) return;
    const refs = points.map((p) => `#${pointId(p)}`).join(",");
    const id = nextId();
    entities.push(`#${id}=POLYLINE('',(${refs}));`);
    itemIds.push(id);
  };
  meshes.forEach((mesh) => {
    meshTriangles(mesh).forEach(([a, b, c]) => {
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (pa && pb && pc) addPolyline([pa, pb, pc, pa]);
    });
  });
  curves.forEach((curve) => {
    const points = curve.points.map(toPt);
    if (curve.closed && points.length > 2) points.push(points[0]);
    addPolyline(points);
  });
  if (itemIds.length > 0) {
    const id = nextId();
    entities.push(`#${id}=GEOMETRIC_CURVE_SET('',(${itemIds.map((i) => `#${i}`).join(",")}));`);
  }
  return [
    "ISO-10303-21;",
    "HEADER;",
    "FILE_DESCRIPTION(('OpenRhino-RS browser-preview STEP export'),'2;1');",
    "FILE_NAME('openrhino_export.step','','OpenRhino-RS','OpenRhino-RS','','','');",
    "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 }'));",
    "ENDSEC;",
    "DATA;",
    ...entities,
    "ENDSEC;",
    "END-ISO-10303-21;",
    "",
  ].join("\n");
}

function igesField(value: string | number, rightAlign = true): string {
  const text = String(value);
  return rightAlign ? text.padStart(8) : text.padEnd(8);
}

function igesLine(content: string, section: string, sequence: number): string {
  return `${content.padEnd(72).slice(0, 72)}${section}${String(sequence).padStart(7)}`;
}

/**
 * Lightweight IGES text for browser preview: line-segment entities (type
 * 110) for every mesh edge and curve segment. The desktop (Rust) exporter
 * writes the full IGES exchange file.
 */
export function meshesToIges(meshes: TriMeshData[], curves: CurveData[]): string {
  const segments: { a: Pt; b: Pt; label: string }[] = [];
  meshes.forEach((mesh) => {
    const label = (mesh.name || mesh.id || "mesh").slice(0, 8);
    for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
      segments.push({ a: mesh.edges[i], b: mesh.edges[i + 1], label });
    }
  });
  curves.forEach((curve) => {
    const points = curve.points.map(toPt);
    const count = curve.closed && points.length > 2 ? points.length : points.length - 1;
    for (let i = 0; i < count; i += 1) {
      segments.push({ a: points[i], b: points[(i + 1) % points.length], label: curve.kind.slice(0, 8) });
    }
  });

  const paramLines: string[] = [];
  const directoryLines: string[] = [];
  const paramPointers: number[] = [];
  segments.forEach((segment) => {
    const data =
      `110,${formatNumber(segment.a[0])},${formatNumber(segment.a[1])},${formatNumber(segment.a[2])},` +
      `${formatNumber(segment.b[0])},${formatNumber(segment.b[1])},${formatNumber(segment.b[2])};`;
    const chunks: string[] = [];
    for (let i = 0; i < data.length; i += 64) chunks.push(data.slice(i, i + 64));
    paramPointers.push(paramLines.length + 1);
    chunks.forEach((chunk) => paramLines.push(chunk.padEnd(64)));
  });
  segments.forEach((segment, index) => {
    const data =
      `110,${formatNumber(segment.a[0])},${formatNumber(segment.a[1])},${formatNumber(segment.a[2])},` +
      `${formatNumber(segment.b[0])},${formatNumber(segment.b[1])},${formatNumber(segment.b[2])};`;
    const chunkCount = Math.max(1, Math.ceil(data.length / 64));
    directoryLines.push(
      igesField(110) + igesField(paramPointers[index]) + igesField(0) + igesField(0) +
        igesField(0) + igesField(0) + igesField(0) + igesField(0) + igesField("00000000"),
    );
    directoryLines.push(
      igesField(110) + igesField(0) + igesField(0) + igesField(chunkCount) +
        igesField(0) + igesField(0) + igesField(0) + igesField(segment.label, false) + igesField(0),
    );
  });
  // Patch the directory-entry pointer (cols 65-72) into each parameter line.
  const paramSection = paramLines.map((line, i) => {
    // Find owning directory entry: pointers are the first line of each entity.
    let deNumber = 1;
    paramPointers.forEach((pointer, entityIndex) => {
      if (i + 1 >= pointer) deNumber = (entityIndex + 1) * 2 - 1;
    });
    return line + String(deNumber).padStart(8);
  });

  const startSection = [igesLine("OpenRhino-RS browser-preview IGES export;", "S", 1)];
  const globalSection = [igesLine("1H,,0,1H,,0,0,0,0,0,0,1,0.0,0;", "G", 1)];
  const directorySection = directoryLines.map((line, i) => igesLine(line, "D", i + 1));
  const parameterSection = paramSection.map((line, i) => igesLine(line, "P", i + 1));
  const terminate = igesLine(
    `S${String(startSection.length).padStart(7)}G${String(globalSection.length).padStart(7)}` +
      `D${String(directorySection.length).padStart(7)}P${String(parameterSection.length).padStart(7)}`,
    "T", 1,
  );
  return [
    ...startSection,
    ...globalSection,
    ...directorySection,
    ...parameterSection,
    terminate,
    "",
  ].join("\n");
}

/* ===================================================================== */
/* Browser OBJ import (http(s) URLs only)                                 */
/* ===================================================================== */

export function parseObjText(text: string, sourceName: string): TriMeshData[] {
  const meshes: TriMeshData[] = [];
  let current = emptyMeshData(sourceName.replace(/\.[^.]*$/, "") || "imported");
  let currentNormals: Pt[] = [];
  const flush = (): void => {
    if (current.positions.length === 0) return;
    // Smooth normals when the file did not carry usable vertex normals.
    if (currentNormals.length !== current.positions.length) {
      const accumulated: Pt[] = current.positions.map(() => [0, 0, 0]);
      meshTriangles(current).forEach(([a, b, c]) => {
        const pa = current.positions[a];
        const pb = current.positions[b];
        const pc = current.positions[c];
        if (!pa || !pb || !pc) return;
        const normal = crossPt(subPt(pb, pa), subPt(pc, pa));
        accumulated[a] = addPt(accumulated[a], normal);
        accumulated[b] = addPt(accumulated[b], normal);
        accumulated[c] = addPt(accumulated[c], normal);
      });
      current.normals = accumulated.map((n) => normalizePt(n, [0, 0, 1]));
    } else {
      current.normals = currentNormals.map(copyPt);
    }
    current.id = current.name || `imported_${meshes.length}`;
    // Feature edges from face sides (deduplicated).
    const seen = new Set<string>();
    meshTriangles(current).forEach(([a, b, c]) => {
      const pairs: [number, number][] = [[a, b], [b, c], [c, a]];
      pairs.forEach(([x, y]) => {
        const key = x < y ? `${x}_${y}` : `${y}_${x}`;
        if (!seen.has(key)) {
          seen.add(key);
          const px = current.positions[x];
          const py = current.positions[y];
          if (px && py) {
            current.edges.push(copyPt(px), copyPt(py));
          }
        }
      });
    });
    meshes.push(current);
  };
  const newMesh = (name: string): void => {
    flush();
    current = emptyMeshData(name);
    currentNormals = [];
  };

  text.split(/\r?\n/).forEach((rawLine) => {
    const line = rawLine.trim();
    if (line.startsWith("o ") || line.startsWith("g ")) {
      const name = line.slice(2).trim();
      if (name && (current.positions.length > 0 || meshes.length === 0)) {
        if (line.startsWith("o ") && current.positions.length > 0) newMesh(name);
        else if (!current.name || current.name === "imported") current.name = name;
      }
    } else if (line.startsWith("v ")) {
      const parts = line.slice(2).trim().split(/\s+/).map(Number);
      if (parts.length >= 3 && parts.slice(0, 3).every(Number.isFinite)) {
        current.positions.push([parts[0], parts[1], parts[2]]);
      }
    } else if (line.startsWith("vn ")) {
      const parts = line.slice(3).trim().split(/\s+/).map(Number);
      if (parts.length >= 3) currentNormals.push([parts[0], parts[1], parts[2]]);
    } else if (line.startsWith("f ")) {
      const tokens = line.slice(2).trim().split(/\s+/).filter(Boolean);
      const resolveIndex = (token: string): number => {
        const vertexPart = Number.parseInt(token.split("/")[0], 10);
        if (!Number.isFinite(vertexPart) || vertexPart === 0) return -1;
        return vertexPart > 0 ? vertexPart - 1 : current.positions.length + vertexPart;
      };
      const indices = tokens.map(resolveIndex).filter((i) => i >= 0);
      for (let i = 1; i + 1 < indices.length; i += 1) {
        // Append a flat-shaded copy of this triangle's three vertices so the
        // resulting mesh can use per-face positions/normals directly.
        const corners = [indices[0], indices[i], indices[i + 1]]
          .map((vertexIndex) => current.positions[vertexIndex])
          .filter((p): p is Pt => p !== undefined);
        if (corners.length !== 3) continue;
        const base = current.positions.length;
        corners.forEach((corner) => current.positions.push(copyPt(corner)));
        current.indices.push(base, base + 1, base + 2);
      }
    }
  });
  flush();
  meshes.forEach((mesh, index) => {
    if (!mesh.id) mesh.id = `${mesh.name || "imported"}_${index}`;
  });
  return meshes;
}

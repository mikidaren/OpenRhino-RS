import { invoke } from "@tauri-apps/api/core";
import { decodeDxfImport } from "./decodeDxfImport";
import { insunitsLabel, largeCadCoordinates, resolveCadAutoUnit } from "./cadUnits";
import { aciToRgb } from "./tomoCad";
import type { CadBlock, CadEntity, CadLayerSummary, CadParsedDocument } from "./tomoCad";
import { parseDxfText } from "./tomoCad";

export interface DetectedDwgConverter {
  kind: "odaFileConverter" | "libreDwg";
  name: string;
  path: string;
}

export interface DwgReadSuccess {
  ok: true;
  doc: CadParsedDocument;
  engine: "native" | "converter";
  converterName?: string;
  detectedConverters: DetectedDwgConverter[];
  warnings: string[];
}

export interface DwgReadFailure {
  ok: false;
  error: string;
  detectedConverters: DetectedDwgConverter[];
}

export type DwgReadResult = DwgReadSuccess | DwgReadFailure;

type P3 = [number, number, number];

export interface RustCadDocument {
  acad_version?: string;
  units?: string;
  layers?: Array<{
    name: string;
    aci_color: number;
    rgb: [number, number, number];
    color_hex: string;
    visible: boolean;
    frozen: boolean;
    locked: boolean;
    linetype: string;
    entity_count: number;
  }>;
  blocks?: Record<
    string,
    {
      name: string;
      flags?: number;
      base_point: P3;
      entities: RustCadEntity[];
    }
  >;
  entities?: RustCadEntity[];
  bounds?: { min: P3; max: P3; valid: boolean };
  warnings?: string[];
  groups?: Array<{ name: string; entity_indices: number[] }>;
  codepage?: number | null;
  dim_scale_factor?: number | null;
  dim_post?: string | null;
  measurement?: number | null;
}

type RustCadEntity =
  | { kind: "line"; layer: string; aci?: number | null; start: P3; end: P3 }
  | { kind: "polyline"; layer: string; aci?: number | null; points: P3[]; closed: boolean }
  | { kind: "circle"; layer: string; aci?: number | null; center: P3; radius: number }
  | { kind: "arc"; layer: string; aci?: number | null; center: P3; radius: number; start_deg: number; end_deg: number }
  | { kind: "ellipse"; layer: string; aci?: number | null; center: P3; major_axis: P3; minor_ratio: number; start_param: number; end_param: number }
  | { kind: "spline"; layer: string; aci?: number | null; control_points: P3[]; fit_points: P3[]; closed: boolean; degree: number }
  | { kind: "point"; layer: string; aci?: number | null; position: P3 }
  | { kind: "text"; layer: string; aci?: number | null; position: P3; text: string; height: number; rotation_deg: number }
  | { kind: "face3_d" | "face3d"; layer: string; aci?: number | null; vertices: [P3, P3, P3, P3]; is_triangle: boolean }
  | {
      kind: "insert";
      layer: string;
      aci?: number | null;
      block_name: string;
      insertion: P3;
      scale: P3;
      rotation_deg: number;
      insert_array?: { columns: number; rows: number; column_spacing: number; row_spacing: number } | null;
    }
  | { kind: "hatch"; layer: string; aci?: number | null; pattern_name: string; solid: boolean; loops: P3[][] };

const UNITS_TO_INSUNITS: Record<string, number> = {
  Unitless: 0,
  Inches: 1,
  Feet: 2,
  Miles: 3,
  Millimeters: 4,
  Centimeters: 5,
  Meters: 6,
  Kilometers: 7,
  UsSurveyFeet: 21,
};

/** Decode `\X+HH` escaped raw legacy bytes from R2000/R2004 DWGs using GBK when appropriate. */
function decodeEscapedText(text: string, codepage?: number | null): string {
  if (!text.includes("\\X+")) return text;
  const gbk = codepage === 28 || codepage === 31;
  const bytes: number[] = [];
  for (let i = 0; i < text.length; ) {
    if (text.startsWith("\\X+", i) && i + 5 <= text.length) {
      const hex = text.slice(i + 3, i + 5);
      if (/^[0-9a-fA-F]{2}$/.test(hex)) {
        bytes.push(parseInt(hex, 16));
        i += 5;
        continue;
      }
    }
    const ch = text.codePointAt(i) ?? 0;
    const enc = new TextEncoder().encode(String.fromCodePoint(ch));
    for (const b of enc) bytes.push(b);
    i += ch > 0xffff ? 2 : 1;
  }
  try {
    return new TextDecoder(gbk ? "gbk" : "utf-8", { fatal: false }).decode(new Uint8Array(bytes));
  } catch {
    return text;
  }
}

function mapEntity(e: RustCadEntity, codepage?: number | null): CadEntity | null {
  if (!e || typeof e !== "object") return null;
  const layer = decodeEscapedText(e.layer || "0", codepage);
  const aci = typeof e.aci === "number" ? e.aci : 256;
  switch (e.kind) {
    case "line":
      return { kind: "LINE", layer, aci, start: e.start, end: e.end };
    case "polyline":
      return {
        kind: "LWPOLYLINE",
        layer,
        aci,
        vertices: (Array.isArray(e.points) ? e.points : []).map((p) => ({ p, bulge: 0 })),
        closed: e.closed,
      };
    case "circle":
      return { kind: "CIRCLE", layer, aci, center: e.center, radius: e.radius };
    case "arc":
      return {
        kind: "ARC",
        layer,
        aci,
        center: e.center,
        radius: e.radius,
        startAngle: (e.start_deg * Math.PI) / 180,
        endAngle: (e.end_deg * Math.PI) / 180,
      };
    case "ellipse":
      return {
        kind: "ELLIPSE",
        layer,
        aci,
        center: e.center,
        majorAxis: e.major_axis,
        minorRatio: e.minor_ratio,
        startAngle: e.start_param,
        endAngle: e.end_param,
      };
    case "spline":
      return {
        kind: "SPLINE",
        layer,
        aci,
        controlPoints: Array.isArray(e.control_points) ? e.control_points : [],
        fitPoints: Array.isArray(e.fit_points) ? e.fit_points : [],
        closed: e.closed,
        degree: e.degree,
      };
    case "point":
      return { kind: "POINT", layer, aci, position: e.position };
    case "text":
      return {
        kind: "TEXT",
        layer,
        aci,
        position: e.position,
        text: decodeEscapedText(e.text, codepage),
        height: e.height,
        rotation: e.rotation_deg,
      };
    case "face3_d":
    case "face3d": {
      const verts = Array.isArray(e.vertices) ? e.vertices : [];
      const [a, b, c, d] = verts;
      const triangles: Array<[P3, P3, P3]> = [[a, b, c]];
      if (!e.is_triangle) triangles.push([a, c, d]);
      return { kind: "3DFACE", layer, aci, triangles };
    }
    case "insert":
      return {
        kind: "INSERT",
        layer,
        aci,
        blockName: decodeEscapedText(e.block_name, codepage),
        insertion: e.insertion,
        scale: Array.isArray(e.scale) ? e.scale : [1, 1, 1],
        insertRotation: e.rotation_deg,
        ...(e.insert_array
          ? {
              insertArray: {
                columns: e.insert_array.columns,
                rows: e.insert_array.rows,
                columnSpacing: e.insert_array.column_spacing,
                rowSpacing: e.insert_array.row_spacing,
              },
            }
          : {}),
      };
    case "hatch":
      return {
        kind: "HATCH",
        layer,
        aci,
        hatchLoops: Array.isArray(e.loops) ? e.loops : [],
      };
    default:
      return null;
  }
}

/** Convert a Rust `tomo_cad::CadDocument` JSON payload to frontend `CadParsedDocument`. */
export function rustCadDocumentToParsedDoc(raw: RustCadDocument): CadParsedDocument {
  if (!raw || typeof raw !== "object") raw = {} as RustCadDocument;
  const cp = raw.codepage ?? null;
  const insunits = UNITS_TO_INSUNITS[raw.units ?? "Unitless"] ?? 0;
  const entities = (Array.isArray(raw.entities) ? raw.entities : []).map((e) => mapEntity(e, cp)).filter(Boolean) as CadEntity[];

  const blocks: Record<string, CadBlock> = Object.create(null);
  for (const [k, b] of Object.entries(raw.blocks ?? {})) {
    const name = decodeEscapedText(b?.name || k, cp);
    blocks[name] = {
      name,
      basePoint: Array.isArray(b?.base_point) ? b.base_point : [0, 0, 0],
      entities: (Array.isArray(b?.entities) ? b.entities : []).map((e) => mapEntity(e, cp)).filter(Boolean) as CadEntity[],
    };
  }

  const layers: CadLayerSummary[] = (Array.isArray(raw.layers) ? raw.layers : []).map((l) => {
    const rgb = l.rgb ?? aciToRgb(l.aci_color || 7);
    return {
      name: decodeEscapedText(l.name || "0", cp),
      aciColor: l.aci_color,
      rgb,
      colorHex: l.color_hex || "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join(""),
      visible: l.visible,
      frozen: l.frozen,
      locked: l.locked,
      linetype: l.linetype || "CONTINUOUS",
      entityCount: l.entity_count,
    };
  });
  if (!layers.length) {
    const rgb = aciToRgb(7);
    layers.push({
      name: "0",
      aciColor: 7,
      rgb,
      colorHex: "#e6eaf0",
      visible: true,
      frozen: false,
      locked: false,
      linetype: "CONTINUOUS",
      entityCount: entities.length,
    });
  }

  const entityBreakdown: Record<string, number> = {};
  for (const e of entities) {
    entityBreakdown[e.kind] = (entityBreakdown[e.kind] ?? 0) + 1;
  }

  const b = raw.bounds ?? { min: [0, 0, 0] as P3, max: [0, 0, 0] as P3, valid: false };
  const groups = (Array.isArray(raw.groups) ? raw.groups : []).map((g) => ({
    name: decodeEscapedText(g?.name, cp),
    entityIndices: Array.isArray(g?.entity_indices) ? g.entity_indices : [],
  }));

  const dimScaleFactor =
    typeof raw.dim_scale_factor === "number" && Number.isFinite(raw.dim_scale_factor)
      ? raw.dim_scale_factor
      : undefined;
  const dimPost = typeof raw.dim_post === "string" && raw.dim_post.length > 0 ? raw.dim_post : undefined;
  const measurement = typeof raw.measurement === "number" ? raw.measurement : undefined;
  const unitLabel = insunitsLabel(insunits);
  const autoUnit = resolveCadAutoUnit({
    insunits,
    unitLabel,
    dimScaleFactor,
    dimPost,
    measurement,
    bounds: b,
    entities,
  });

  return {
    acadVersion: raw.acad_version ?? "",
    insunits,
    unitLabel,
    ...(dimScaleFactor !== undefined ? { dimScaleFactor } : {}),
    ...(dimPost !== undefined ? { dimPost } : {}),
    ...(measurement !== undefined ? { measurement } : {}),
    layers,
    blocksCount: Object.keys(blocks).length,
    entityCount: entities.length,
    entityBreakdown,
    bounds: {
      min: b.min,
      max: b.max,
      valid: b.valid,
      isGeoreferenced: b.valid && largeCadCoordinates(b, autoUnit.scale),
    },
    warnings: (raw.warnings ?? []).slice(),
    entities,
    blocks,
    ...(groups.length ? { groups } : {}),
  };
}

export const DWG_CONVERTER_STORAGE_KEY = "tomo3d.dwgConverterPath";

export function loadSavedDwgConverterPath(): string {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(DWG_CONVERTER_STORAGE_KEY) ?? "" : "";
  } catch {
    return "";
  }
}

export function saveDwgConverterPath(path: string): void {
  try {
    if (typeof localStorage !== "undefined") {
      if (path.trim()) localStorage.setItem(DWG_CONVERTER_STORAGE_KEY, path.trim());
      else localStorage.removeItem(DWG_CONVERTER_STORAGE_KEY);
    }
  } catch {
    // ignore storage errors
  }
}

/**
 * Read a `.dwg` file using Plan 1 (pure-Rust native parser via Tauri or WASM)
 * and automatically falling back on Desktop to Plan 2 (local ODA File Converter
 * or LibreDWG `dwg2dxf`) when native parsing fails or yields no entities.
 */
export async function readDwgWithBestEngine(
  bytes: Uint8Array,
  opts: { isTauri: boolean; converterPath?: string; preferConverter?: boolean },
): Promise<DwgReadResult> {
  const { isTauri, converterPath, preferConverter } = opts;
  if (!bytes || bytes.length === 0) {
    return { ok: false, error: "DWG reader: empty file.", detectedConverters: [] };
  }
  let detectedConverters: DetectedDwgConverter[] = [];
  if (isTauri) {
    try {
      detectedConverters = await invoke<DetectedDwgConverter[]>("cad_detect_dwg_converters");
    } catch {
      detectedConverters = [];
    }
  }

  const runConverter = async (): Promise<DwgReadResult> => {
    try {
      const reply = await invoke<{
        dxfBytes: number[];
        converterName: string;
        converterKind: "odaFileConverter" | "libreDwg";
        warnings: string[];
      }>("cad_convert_dwg_to_dxf", {
        bytes: Array.from(bytes),
        converterPath: converterPath?.trim() || null,
      });
      if (!reply || !Array.isArray(reply.dxfBytes) || reply.dxfBytes.length === 0) {
        throw new Error("DWG converter returned no DXF data.");
      }
      const text = decodeDxfImport(new Uint8Array(reply.dxfBytes));
      const doc = parseDxfText(text);
      if (reply.warnings?.length) doc.warnings.push(...reply.warnings);
      return {
        ok: true,
        doc,
        engine: "converter",
        converterName: reply.converterName,
        detectedConverters,
        warnings: doc.warnings,
      };
    } catch (e) {
      return {
        ok: false,
        error: e instanceof Error ? e.message : String(e),
        detectedConverters,
      };
    }
  };

  if (isTauri && preferConverter) {
    return runConverter();
  }

  // Try Plan 1: pure-Rust native DWG parser.
  let nativeError = "";
  try {
    if (isTauri) {
      const raw = await invoke<RustCadDocument>("cad_parse_dwg", {
        bytes: Array.from(bytes),
      });
      if (!raw) throw new Error("Native parser returned no document.");
      const doc = rustCadDocumentToParsedDoc(raw);
      if (doc.entityCount > 0 || !detectedConverters.length && !converterPath?.trim()) {
        return { ok: true, doc, engine: "native", detectedConverters, warnings: doc.warnings };
      }
      nativeError = "Native parser returned 0 entities.";
    } else {
      const wasm = await import("tomo-body-wasm");
      await wasm.default();
      const reply = JSON.parse(wasm.parse_dwg_v1(bytes)) as
        | { ok: true; document: RustCadDocument }
        | { ok: false; error: string };
      if (!reply.ok) throw new Error(reply.error);
      if (!reply.document) throw new Error("Native parser returned no document.");
      const doc = rustCadDocumentToParsedDoc(reply.document);
      return { ok: true, doc, engine: "native", detectedConverters, warnings: doc.warnings };
    }
  } catch (e) {
    nativeError = e instanceof Error ? e.message : String(e);
  }

  // Automatic fallback to Plan 2 on Desktop if a converter is configured or auto-detected.
  if (isTauri && (converterPath?.trim() || detectedConverters.length > 0)) {
    const conv = await runConverter();
    if (conv.ok) return conv;
    return {
      ok: false,
      error: `${nativeError} (converter fallback: ${conv.error})`,
      detectedConverters,
    };
  }

  return {
    ok: false,
    error: nativeError || "Unable to decode this DWG file.",
    detectedConverters,
  };
}

import { num, insunitsToMeters, insunitsLabel, largeCadCoordinates } from "./cadUnits";
export { insunitsToMeters, insunitsLabel, largeCadCoordinates, type CadUnitCode } from "./cadUnits";
export { inspectDwgBytes, isBinaryDwg, type DwgHeaderInfo } from "./dwgHeader";
import { MixedDxfTokenAudit, type MixedDxfInventory } from "./mixedDxfTokenAudit";
import { readSolidHatch, triangulateHatchLoops } from "./dxfSolidHatch";
import type { Tomo3DBlockDef, Tomo3DBlockInstance, Tomo3DObjectGroup } from "../core/projectIO";
import { checkGbkFields, decodeGbkEvidence, requireGbkHeader, requireUtf8FormatWithAnsiTag } from "./gbkEvidence";
import { dimensionKind, dimensionMeasurement, dimensionNotices, dimensionTextMode } from "./dimensionNotices";
import { circularAxes, circularSamples, ocsBasis } from "./dxfCircularSamples";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { addEdge, addTri } from "../core/geometry/meshBufferIo";
import { crossPt, emptyMeshData, scalePt, subPt } from "../core/geometry/math";
import {normalizeTextStyle} from "../viewport/textAnnotation";
import {isCPlaneState,normalizeCPlane,cplaneZAxis} from "../viewport/cplane";
import type { DraftingAnnotation } from "../viewport/drafting";

/* ============================================================
 * Wave C-1C — Pure-TypeScript Native CAD Engine + Rust Tauri Bridge
 * Self-contained: ACI palette, DWG header inspection, ASCII DXF
 * R12..R2018+ parse/export, unit handling, layer helpers.
 * No Math.random() anywhere — all IDs are deterministic.
 * ============================================================ */

type P3 = [number, number, number];
type Token = { code: number; value: string; gbkLine?: number };
type Rgb = [number, number, number];

/* ------------------------- small math helpers ------------------------- */

const DEG2RAD = Math.PI / 180;
const RAD2DEG = 180 / Math.PI;
const TAU = Math.PI * 2;

function clamp01(v: number): number {
  return v < 0 ? 0 : v > 1 ? 1 : v;
}

function hsvToRgb(h: number, s: number, v: number): Rgb {
  h = ((h % 1) + 1) % 1;
  s = clamp01(s);
  v = clamp01(v);
  const i = Math.floor(h * 6);
  const f = h * 6 - i;
  const p = v * (1 - s);
  const q = v * (1 - f * s);
  const t = v * (1 - (1 - f) * s);
  let r = 0, g = 0, b = 0;
  switch (i % 6) {
    case 0: r = v; g = t; b = p; break;
    case 1: r = q; g = v; b = p; break;
    case 2: r = p; g = v; b = t; break;
    case 3: r = p; g = q; b = v; break;
    case 4: r = t; g = p; b = v; break;
    default: r = v; g = p; b = q; break;
  }
  return [Math.round(r * 255), Math.round(g * 255), Math.round(b * 255)];
}

function toP3(v: any, zDefault = 0): P3 {
  if (Array.isArray(v)) {
    return [num(v[0]), num(v[1]), v.length > 2 ? num(v[2]) : zDefault];
  }
  if (v && typeof v === "object") {
    const x = num(v.x ?? v[0]);
    const y = num(v.y ?? v[1]);
    const z = v.z !== undefined ? num(v.z) : v[2] !== undefined ? num(v[2]) : zDefault;
    return [x, y, z];
  }
  return [0, 0, zDefault];
}

function pad4(n: number): string {
  return String(n).padStart(5, "0");
}

/* ============================================================
 * 1. AutoCAD ACI 256-color palette
 * ============================================================ */

const ACI_STANDARD: Record<number, Rgb> = {
  1: [255, 0, 0],
  2: [255, 255, 0],
  3: [0, 255, 0],
  4: [0, 255, 255],
  5: [0, 0, 255],
  6: [255, 0, 255],
  7: [230, 234, 240],
  8: [128, 128, 128],
  9: [192, 192, 192],
};

export function aciToRgb(aci: number): Rgb {
  let a = Math.abs(Math.round(num(aci)));
  if (a === 7) return [230, 234, 240];
  if (a === 0) return [0, 0, 0];
  if (a <= 9) return (ACI_STANDARD[a] ?? [255, 255, 255]).slice() as Rgb;
  if (a >= 250) {
    const g = Math.round(((a - 250) * 255) / 5);
    return [g, g, g];
  }
  // 10..249: 24 hue bands x 10 shade levels.
  const i = a - 10;
  const band = Math.floor(i / 10);
  const shade = i % 10;
  const hue = (band * 15) % 360;
  const lightLevels = [0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.0, 1.0];
  const satLevels = [1, 1, 1, 1, 1, 1, 1, 1, 0.75, 0.5];
  return hsvToRgb(hue / 360, satLevels[shade] ?? 1, lightLevels[shade] ?? 1);
}

export function aciToHex(aci: number): string {
  const [r, g, b] = aciToRgb(aci);
  return (
    "#" +
    [r, g, b]
      .map((v) => Math.max(0, Math.min(255, v)).toString(16).padStart(2, "0"))
      .join("")
  );
}

export function rgbToAci(rgb: Rgb | number[]): number {
  const [r, g, b] = toP3(rgb, 0);
  let best = 7;
  let bestDist = Infinity;
  for (let a = 1; a <= 255; a++) {
    const c = aciToRgb(a);
    const d = (c[0] - r) ** 2 + (c[1] - g) ** 2 + (c[2] - b) ** 2;
    if (d < bestDist) {
      bestDist = d;
      best = a;
    }
  }
  return best;
}

export function trueColorToRgb(code420: number): Rgb {
  const c = Math.max(0, Math.min(0xffffff, Math.round(num(code420))));
  return [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff];
}

function hexToRgb(s: string): Rgb | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(s ?? "").trim());
  if (!m) return null;
  const v = parseInt(m[1], 16);
  return [(v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff];
}

function colorToAciAndTrue(color: string | Rgb | number[] | undefined): { aci: number; trueColor?: number } {
  if (color === undefined || color === null) return { aci: 7 };
  if (typeof color === "string") {
    const rgb = hexToRgb(color);
    if (!rgb) return { aci: 7 };
    const tc = (rgb[0] << 16) | (rgb[1] << 8) | rgb[2];
    return { aci: rgbToAci(rgb), trueColor: tc };
  }
  const rgb: Rgb = [num(color[0]), num(color[1]), num(color[2])];
  const tc = (rgb[0] << 16) | (rgb[1] << 8) | rgb[2];
  return { aci: rgbToAci(rgb), trueColor: tc };
}

/* ============================================================
 * 3. CAD public types
 * ============================================================ */

export interface CadLayerSummary {
  name: string;
  aciColor: number;
  rgb: Rgb;
  colorHex: string;
  visible: boolean;
  frozen: boolean;
  locked: boolean;
  linetype: string;
  entityCount: number;
}

export interface CadBounds {
  min: P3;
  max: P3;
  valid: boolean;
  isGeoreferenced: boolean;
}

export interface CadEntity {
  kind: string;
  layer: string;
  aci: number;
  truecolor?: number;
  start?: P3;
  end?: P3;
  vertices?: Array<{ p: P3; bulge: number }>;
  // Non-default elevated LWPOLYLINE: keep vertices local until bulges are sampled.
  lwPlane?: { origin: P3; u: P3; v: P3 };
  closed?: boolean;
  center?: P3;
  arcAxes?: [P3, P3];
  radius?: number;
  startAngle?: number;
  endAngle?: number;
  majorAxis?: P3;
  minorRatio?: number;
  ellipseSinAxis?: P3;
  controlPoints?: P3[];
  fitPoints?: P3[];
  degree?: number;
  position?: P3;
  text?: string;
  height?: number;
  rotation?: number;
  hatch?: { positions: P3[]; edges: P3[]; fallbackLoops?: P3[][] };
  hatchLoops?: P3[][];
  handle?: string;
  triangles?: Array<[P3, P3, P3]>;
  blockName?: string;
  insertion?: P3;
  scale?: P3;
  insertRotation?: number;
  insertArray?: { columns:number; rows:number; columnSpacing:number; rowSpacing:number };
  nonWorldXY?: boolean;
}

export interface CadBlock {
  /** Present only when every source record in this definition is an ordinary LINE. */
  rawLineRecordCount?: number;
  name: string;
  basePoint: P3;
  entities: CadEntity[];
}

export interface CadParsedDocument {
  /** Present only when explicitly audited by the normal DXF reader. */
  mixedSnapInventory?:MixedDxfInventory;
  /** Optional `$DIMLFAC` linear dimension scale factor from header. */
  dimScaleFactor?: number;
  /** Optional `$DIMPOST` dimension suffix/prefix from header. */
  dimPost?: string;
  /** Optional `$MEASUREMENT` flag (0 = imperial, 1 = metric) from header. */
  measurement?: number;
  acadVersion: string;
  insunits: number;
  unitLabel: string;
  layers: CadLayerSummary[];
  blocksCount: number;
  skippedPaperSpace?: boolean;
  invalidUnitDeclaration?: boolean;
  entityCount: number;
  entityBreakdown: Record<string, number>;
  /** Top-level model-space records the ordinary reader did not interpret.
   * Does not describe block contents or certify the remaining geometry. */
  unreadModelRecords?: Readonly<{total:number; types: readonly {kind:string; count:number}[]}>;
  bounds: CadBounds;
  warnings: string[];
  skippedMInsert?: true;
  entities: CadEntity[];
  blocks: Record<string, CadBlock>;
  groups?: Array<{ name: string; entityIndices: number[] }>;
}

export interface CadImportOptions {
  unitScaleOverride?: number;
  centerToOrigin?: boolean;
  includeLayers?: string[];
  curveSegments?: number;
}

export interface CadSceneImportResult {
  curves: CurveData[];
  meshes: TriMeshData[];
  annotations: DraftingAnnotation[];
  layers: CadLayerSummary[];
  originOffset: P3;
  stats: {
    curves: number;
    meshes: number;
    annotations: number;
    layers: number;
    scaleApplied: number;
  };
  warnings: string[];
  skippedMInsert?: true;
  importedBlocks?: Tomo3DBlockDef[];
  importedBlockInstances?: Tomo3DBlockInstance[];
  importedGroups?: Tomo3DObjectGroup[];
}

/* ============================================================
 * 4. ASCII DXF tokenizer / parser
 * ============================================================ */

function tokenizeDxf(dxfText: string, trackGbk = false, mixedAudit?:MixedDxfTokenAudit): Token[] {
  // Consume code/value pairs without materializing two strings per token
  // in a file-sized split array. A trailing newline still yields an empty line.
  const text = String(dxfText ?? "");
  let cursor = 0;
  function readLine(): string {
    const start = cursor;
    while (cursor < text.length && text[cursor] !== "\n" && text[cursor] !== "\r") cursor++;
    const line = text.slice(start, cursor);
    const crlf = text[cursor] === "\r" && text[cursor + 1] === "\n";
    cursor += crlf ? 2 : 1;
    return line;
  }

  const tokens: Token[] = [];
  let entity = "";
  for (let valueLine = 2; cursor < text.length; valueLine += 2) {
    const codeText=readLine().trim();
    const code = parseInt(codeText, 10);
    if(mixedAudit&&!/^\d+$/.test(codeText))mixedAudit.invalidate();
    if (cursor > text.length) {if(codeText)mixedAudit?.invalidate();break;} // unpaired code at EOF
    const raw = readLine();
    if (!Number.isFinite(code)) continue;
    if (code === 0) entity = raw.trim().toUpperCase();
    // Spaces at chunk boundaries belong to the text, not the DXF record.
    // A single blank is an explicit text suppression on DIMENSION.
    const preserve = (entity === "MTEXT" && (code === 3 || code === 1)) || (entity === "DIMENSION" && code === 1);
    const token: Token = { code, value: preserve ? raw : raw.trim() };
    if (trackGbk && /[^\x00-\x7f]/.test(raw)) token.gbkLine = valueLine;
    tokens.push(token);
    mixedAudit?.token(code,token.value);
  }
  return tokens;
}

function splitSections(tokens: Token[], strict = false) {
  let repeatedHeader = false;
  const sections: Record<string, Token[]> = {};
  let current = "";
  let buffer: Token[] = [];
  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i];
    if (t.code === 0 && t.value.toUpperCase() === "SECTION") {
      if (strict && current) throw Error("INVALID_DXF");
      const nameTok = tokens[i + 1];
      current = nameTok && nameTok.code === 2 ? nameTok.value.toUpperCase() : "";
      buffer = [];
      i++;
      continue;
    }
    if (t.code === 0 && t.value.toUpperCase() === "ENDSEC") {
      if (current === "HEADER" && sections.HEADER) repeatedHeader = true;
      if (strict && sections[current]) throw Error("AMBIGUOUS_SECTION");
      if (current) sections[current] = buffer.slice();
      current = "";
      buffer = [];
      continue;
    }
    if (current) buffer.push(t);
  }
  if (strict && current) throw Error("INVALID_DXF");
  return { sections, repeatedHeader };
}

function codeValues(tokens: Token[], code: number): string[] {
  const out: string[] = [];
  for (const t of tokens) if (t.code === code) out.push(t.value);
  return out;
}

function firstValue(tokens: Token[], code: number, def = ""): string {
  const v = codeValues(tokens, code);
  return v.length ? v[0] : def;
}

function numValue(tokens: Token[], code: number, def = 0): number {
  return num(firstValue(tokens, code, ""), def);
}

/** Value of a HEADER variable (code 9 name followed by its value token). */
function headerValue(header: Token[], name: string): string {
  const target = name.toUpperCase();
  for (let i = 0; i + 1 < header.length; i++) {
    if (header[i].code === 9 && header[i].value.toUpperCase() === target) {
      return header[i + 1].value;
    }
  }
  return "";
}

function splitByCode0(tokens: Token[]): Array<{ name: string; tokens: Token[] }> {
  const groups: Array<{ name: string; tokens: Token[] }> = [];
  let cur: { name: string; tokens: Token[] } | null = null;
  for (const t of tokens) {
    if (t.code === 0) {
      cur = { name: t.value.toUpperCase(), tokens: [] };
      groups.push(cur);
    } else if (cur) {
      cur.tokens.push(t);
    }
  }
  return groups;
}

// Legacy DXF strings can escape characters absent from their code page.
// Consume doubled slashes as literals; never rescan decoded text as escapes.
function decodeLegacyDxfString(value: string): string {
  if (!value.includes("\\U+")) return value;
  return value.replace(/\\\\|\\U\+([0-9a-fA-F]{4})/g, (raw, hex?: string) => {
    if (!hex) return raw;
    const n = parseInt(hex, 16);
    if (n < 32 || (n >= 127 && n <= 159) || (n >= 0xd800 && n <= 0xdfff)) return raw;
    return String.fromCharCode(n);
  });
}

function baseEntity(kind: string, tokens: Token[]): CadEntity {
  const handle = firstValue(tokens, 5, "").trim().toUpperCase();
  return {
    kind,
    layer: firstValue(tokens, 8, "0") || "0",
    aci: numValue(tokens, 62, 7),
    truecolor: codeValues(tokens, 420).length ? numValue(tokens, 420, 0) : undefined,
    ...(handle ? { handle } : {}),
  };
}

/** Remove MTEXT/TEXT formatting codes and translate AutoCAD %% escapes. */
export function stripMtextFormatting(input: string): string {
  let s = String(input ?? "");
  s = s.replace(/\\P/gi, "\n");
  s = s.replace(/\{\\[Ff][^;]*;([\s\S]*?)\}/g, "$1");
  s = s.replace(/\{\\[Hh][^;]*;([\s\S]*?)\}/g, "$1");
  s = s.replace(/\{\\[Cc][^;]*;([\s\S]*?)\}/g, "$1");
  s = s.replace(/\\[Ff][^;]*;/g, "");
  s = s.replace(/\\[Hh][^;]*;/g, "");
  s = s.replace(/\\[Cc][^;]*;/g, "");
  s = s.replace(/\\Q[^;]*;/g, "");
  s = s.replace(/\\W[^;]*;/g, "");
  s = s.replace(/\\A\d?;?/g, "");
  s = s.replace(/[{}]/g, "");
  s = s.replace(/%%[cC]/g, "Ø").replace(/%%[dD]/g, "°").replace(/%%[pP]/g, "±");
  s = s.replace(/\\~/g, " ");
  return s.trim();
}

function parseVertexToken(tokens: Token[]): { p: P3; bulge: number } {
  return {
    p: [numValue(tokens, 10), numValue(tokens, 20), numValue(tokens, 30)],
    bulge: numValue(tokens, 42, 0),
  };
}

// DXF TEXT, ARC and CIRCLE store group 10 in the object's coordinate system. Resolve the
// arbitrary axes before scaling or expanding INSERTs. POINT and MTEXT use WCS.
function ocsPoint(tokens: Token[], point: P3): P3 {
  const nx = numValue(tokens, 210), ny = numValue(tokens, 220), nz = numValue(tokens, 230, 1);
  if (nx === 0 && ny === 0 && nz >= 0) return point;
  const length = Math.hypot(nx, ny, nz);
  const x = nx / length, y = ny / length, z = nz / length;
  const [a,b] = ocsBasis([x,y,z]);
  const [u,v,w] = point;
  return [u*a[0]+v*b[0]+w*x, u*a[1]+v*b[1]+w*y, u*a[2]+v*b[2]+w*z];
}

function parseEntity(name: string, tokens: Token[]): CadEntity | null {
  const e = baseEntity(name, tokens);
  if (name === "TEXT" || name === "MTEXT" || name === "INSERT" || name === "ELLIPSE") {
    if (numValue(tokens,210) || numValue(tokens,220) || numValue(tokens,230,1) <= 0 ||
        (name === "MTEXT" && numValue(tokens,31))) e.nonWorldXY = true;
  }
  switch (name) {
    case "LINE": {
      e.start = [numValue(tokens, 10), numValue(tokens, 20), numValue(tokens, 30)];
      e.end = [numValue(tokens, 11), numValue(tokens, 21), numValue(tokens, 31)];
      return e;
    }
    case "LWPOLYLINE": {
      const z = codeValues(tokens, 38).length ? numValue(tokens, 38) : codeValues(tokens, 30).length ? numValue(tokens, 30) : 0;
      const n: P3 = [0, 0, 1];
      let hasZ = false;
      // Group 42 is optional per vertex and describes its outgoing edge.
      // Start a fresh record on each 10 so omitted zeroes cannot shift arcs.
      e.vertices = [];
      for (const { code, value } of tokens) {
        if (code === 210 || code === 220 || code === 230) {
          if (code === 230) hasZ = true;
          n[(code - 210) / 10] = value.trim() ? Number(value) : NaN;
        }
        if (code === 10) {
          e.vertices.push({ p: [num(value), 0, z], bulge: 0 });
          continue;
        }
        const vertex = e.vertices[e.vertices.length - 1];
        if (!vertex) continue;
        if (code === 20) vertex.p[1] = num(value);
        if (code === 42) vertex.bulge = num(value);
      }
      const length = Math.hypot(...n);
      if (!Number.isFinite(length) || !length || (!hasZ && (n[0] || n[1]))) {
        throw new Error("Invalid LWPOLYLINE extrusion direction");
      }
      if (n[0] || n[1] || n[2] < 0) {
        if (codeValues(tokens, 30).length) throw new Error("Unsupported LWPOLYLINE vertex Z with non-default extrusion");
        const elevation = firstValue(tokens, 38, "0").trim();
        if (!elevation || !Number.isFinite(Number(elevation))) throw new Error("Invalid LWPOLYLINE elevation");
        const normal: P3 = [n[0]/length, n[1]/length, n[2]/length];
        const [u,v] = ocsBasis(normal);
        e.lwPlane = { origin: scalePt(normal, z), u, v };
      }
      e.closed = (numValue(tokens, 70, 0) & 1) !== 0;
      return e;
    }
    case "POLYLINE": {
      e.vertices = [];
      e.closed = (numValue(tokens, 70, 0) & 1) !== 0;
      return e;
    }
    case "CIRCLE":
    case "ARC": {
      e.center = ocsPoint(tokens, [numValue(tokens, 10), numValue(tokens, 20), numValue(tokens, 30)]);
      e.radius = Math.max(0, numValue(tokens, 40));
      if (numValue(tokens, 210) || numValue(tokens, 220) || numValue(tokens, 230, 1) < 0) {
        e.arcAxes = [ocsPoint(tokens, [1,0,0]), ocsPoint(tokens, [0,1,0])];
      }
      if (name === "ARC") {
        e.startAngle = numValue(tokens, 50) * DEG2RAD;
        e.endAngle = numValue(tokens, 51) * DEG2RAD;
      }
      return e;
    }
    case "ELLIPSE": {
      e.center = [numValue(tokens, 10), numValue(tokens, 20), numValue(tokens, 30)];
      e.majorAxis = [numValue(tokens, 11), numValue(tokens, 21), numValue(tokens, 31)];
      e.minorRatio = numValue(tokens, 40, 1);
      if (e.nonWorldXY) {
        // ELLIPSE supplies a WCS major vector; its normal sets the positive sweep.
        const normal: P3 = [numValue(tokens, 210), numValue(tokens, 220), numValue(tokens, 230, 1)];
        const length = Math.hypot(...normal);
        if (length > 0) e.ellipseSinAxis = scalePt(crossPt(normal, e.majorAxis), Math.abs(e.minorRatio) / length);
      }
      e.startAngle = numValue(tokens, 41, 0);
      e.endAngle = numValue(tokens, 42, TAU);
      e.closed = Math.abs(e.endAngle - e.startAngle) >= TAU - 1e-6;
      return e;
    }
    case "SPLINE": {
      const cx = codeValues(tokens, 10).map((v) => num(v));
      const cy = codeValues(tokens, 20).map((v) => num(v));
      const cz = codeValues(tokens, 30).map((v) => num(v));
      e.controlPoints = cx.map((x, i) => [x, cy[i] ?? 0, cz[i] ?? 0] as P3);
      const fx = codeValues(tokens, 11).map((v) => num(v));
      const fy = codeValues(tokens, 21).map((v) => num(v));
      const fz = codeValues(tokens, 31).map((v) => num(v));
      e.fitPoints = fx.map((x, i) => [x, fy[i] ?? 0, fz[i] ?? 0] as P3);
      e.closed = (numValue(tokens, 70, 0) & 1) !== 0;
      e.degree = Math.max(1, numValue(tokens, 71, 3));
      return e;
    }
    case "POINT": {
      e.position = [numValue(tokens, 10), numValue(tokens, 20), numValue(tokens, 30)];
      return e;
    }
    case "TEXT":
    case "MTEXT": {
      e.position = [numValue(tokens, 10), numValue(tokens, 20), numValue(tokens, 30)];
      if (name === "TEXT") {
        // DXF TEXT: preserve the justification anchor, not glyph layout. Aligned/Fit use two points.
        const h = numValue(tokens, 72), v = numValue(tokens, 73);
        if ((h === 1 || h === 2 || h === 4 || (h === 0 && v !== 0)) &&
            firstValue(tokens, 11) && firstValue(tokens, 21)) {
          e.position = [numValue(tokens, 11), numValue(tokens, 21), numValue(tokens, 31)];
        }
        e.position = ocsPoint(tokens, e.position);
      }
      // Long MTEXT uses 250-character group 3 chunks and a final group 1.
      // A paragraph escape can straddle the split, so strip only after joining.
      const parts = name === "MTEXT"
        ? codeValues(tokens, 3).concat(codeValues(tokens, 1))
        : codeValues(tokens, 1).concat(codeValues(tokens, 3));
      e.text = stripMtextFormatting(parts.join(""));
      e.height = Math.abs(numValue(tokens, 40, 2.5));
      e.rotation = numValue(tokens, 50, 0);
      if (name === "MTEXT" && !e.nonWorldXY) {
        // Resolve direction before either standalone import or INSERT rotation; last representation wins.
        const x = numValue(tokens, 11), y = numValue(tokens, 21);
        const codes = tokens.map(t => t.code);
        if ((x || y) && codes.lastIndexOf(11) > codes.lastIndexOf(50)) {
          e.rotation = Math.atan2(y, x) * RAD2DEG;
        }
      }
      return e;
    }
    case "3DFACE":
    case "SOLID": {
      const xs = [10, 11, 12, 13].map((c) => numValue(tokens, c));
      const ys = [20, 21, 22, 23].map((c) => numValue(tokens, c));
      const zs = [30, 31, 32, 33].map((c) => numValue(tokens, c));
      const p = [0, 1, 2, 3].map((i) => [xs[i], ys[i], zs[i]] as P3);
      const tris: Array<[P3, P3, P3]> = [];
      const eq = (a: P3, b: P3) => a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
      if (name === "SOLID") {
        // Autodesk DXF "Object Coordinate Systems": SOLID uses OCS; 3DFACE uses WCS.
        for (let i = 0; i < p.length; i++) p[i] = ocsPoint(tokens, p[i]);
        // SOLID stores two rows (A B / C D), not 3DFACE perimeter order.
        tris.push([p[0], p[1], p[3]]);
        if (!eq(p[2], p[3])) tris.push([p[0], p[3], p[2]]);
      } else {
        tris.push([p[0], p[1], p[2]]);
        if (!eq(p[2], p[3]) && !eq(p[3], p[0])) tris.push([p[0], p[2], p[3]]);
      }
      e.triangles = tris;
      return e;
    }
    case "INSERT": {
      e.blockName = firstValue(tokens, 2, "");
      e.insertion = [numValue(tokens, 10), numValue(tokens, 20), numValue(tokens, 30)];
      e.scale = [numValue(tokens, 41, 1), numValue(tokens, 42, 1), numValue(tokens, 43, 1)];
      e.insertRotation = numValue(tokens, 50, 0);
      // Missing counts default to 1. A present malformed count must not
      // silently turn into an ordinary single INSERT.
      const arrayNumber = (code:number, fallback:number) => {
        const raw = tokens.find(token => token.code === code)?.value.trim();
        return raw === undefined ? fallback : raw ? Number(raw) : NaN;
      };
      const columns = arrayNumber(70,1), rows = arrayNumber(71,1);
      if (columns !== 1 || rows !== 1) {
        e.insertArray = {columns,rows,columnSpacing:arrayNumber(44,0),rowSpacing:arrayNumber(45,0)};
        e.insertion = [arrayNumber(10,0),arrayNumber(20,0),arrayNumber(30,0)];
        e.scale = [arrayNumber(41,1),arrayNumber(42,1),arrayNumber(43,1)];
        e.insertRotation = arrayNumber(50,0);
      }
      return e;
    }
    default:
      return null;
  }
}

function parseEntityGroups(
  groups: ReturnType<typeof splitByCode0>, warnings: string[],
  block?: string, onUnread?: (kind:string)=>void,
): CadEntity[] {
  const out: CadEntity[] = [];
  let skipped = 0, surfaces = 0;
  for (let i = 0; i < groups.length; i++) {
    const g = groups[i];
    if (g.name === "HATCH") {
      const hatch = readSolidHatch(g.tokens);
      if (!hatch) { skipped++; onUnread?.(g.name); }
      else {
        out.push({ ...baseEntity(g.name, g.tokens), hatch });
        surfaces++;
      }
      continue;
    }
    if (g.name === "POLYLINE") {
      const poly = parseEntity("POLYLINE", g.tokens);
      if (poly) {
        // In a horizontal 2D POLYLINE, elevation belongs to the header.
        // Leave 3D/mesh vertices and older vertex-only files untouched.
        const flags = numValue(g.tokens, 70);
        const horizontal = !numValue(g.tokens, 210) && !numValue(g.tokens, 220) && numValue(g.tokens, 230, 1) > 0;
        const elevation = horizontal && !(flags & (8 | 16 | 64)) ? numValue(g.tokens, 30) : 0;
        poly.vertices = poly.vertices ?? [];
        while (i + 1 < groups.length && groups[i + 1].name === "VERTEX") {
          const vertex = parseVertexToken(groups[i + 1].tokens);
          if (elevation) vertex.p[2] = elevation;
          poly.vertices.push(vertex);
          i++;
        }
        if (i + 1 < groups.length && groups[i + 1].name === "SEQEND") i++;
        // A bulge can use the local XY plane only at a single elevation.
        if (block) {
          const reason = flags & (16 | 64) ? "mesh" : flags & (2 | 4) ? "fit" :
            !(flags & 8) && !horizontal ? "tilted OCS" :
            poly.vertices.some(v => v.bulge) &&
            ((flags & 8) || poly.vertices.some(v => v.p[2] !== poly.vertices![0].p[2])) ? "bulge" : "";
          if (reason) {
            warnings.push(`Skipped unsupported POLYLINE ${reason} in block "${block}".`);
            continue;
          }
        }
        out.push(poly);
      } else onUnread?.(g.name);
      continue;
    }
    if (g.name === "VERTEX" || g.name === "SEQEND") continue;
    const e = parseEntity(g.name, g.tokens);
    if (e) out.push(e);
    else onUnread?.(g.name);
  }
  if (skipped) warnings.push(`Skipped ${skipped} unsupported or invalid HATCH records${block ? " in block " + block : ""}.`);
  if (surfaces) warnings.push(`${surfaces} SOLID HATCH records read as open triangle surfaces, not solids or editable fills.`);
  return out;
}

function parseLayers(tables: Token[]): CadLayerSummary[] {
  const layers: CadLayerSummary[] = [];
  const groups = splitByCode0(tables);
  let inLayerTable = false;
  for (const g of groups) {
    if (g.name === "TABLE") {
      inLayerTable = firstValue(g.tokens, 2, "").toUpperCase() === "LAYER";
      continue;
    }
    if (g.name === "ENDTAB") {
      inLayerTable = false;
      continue;
    }
    if (inLayerTable && g.name === "LAYER") {
      const rawAci = numValue(g.tokens, 62, 7);
      const flags = numValue(g.tokens, 70, 0);
      const name = firstValue(g.tokens, 2, "") || "0";
      const trueColor = codeValues(g.tokens, 420).length ? numValue(g.tokens, 420, 0) : undefined;
      const rgb = trueColor !== undefined ? trueColorToRgb(trueColor) : aciToRgb(rawAci);
      layers.push({
        name,
        aciColor: rawAci,
        rgb,
        colorHex: "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join(""),
        visible: rawAci >= 0,
        frozen: (flags & 1) !== 0,
        locked: (flags & 4) !== 0,
        linetype: firstValue(g.tokens, 6, "CONTINUOUS") || "CONTINUOUS",
        entityCount: 0,
      });
    }
  }
  return layers;
}

function parseBlocks(blocksSection: Token[], warnings: string[]): Record<string, CadBlock> {
  const blocks: Record<string, CadBlock> = Object.create(null);
  const groups = splitByCode0(blocksSection);
  let curName = "";
  let base: P3 = [0, 0, 0];
  let members: typeof groups = [];
  const flush = () => {
    if (curName) blocks[curName] = {
      name: curName, basePoint: base, entities: parseEntityGroups(members, warnings, curName),
      ...(members.length > 0 && members.every(member => member.name === "LINE")
        ? { rawLineRecordCount:members.length } : {}),
    };
    curName = "";
    members = [];
    base = [0, 0, 0];
  };
  for (const g of groups) {
    if (g.name === "BLOCK") {
      flush();
      curName = firstValue(g.tokens, 2, "");
      base = [numValue(g.tokens, 10), numValue(g.tokens, 20), numValue(g.tokens, 30)];
    } else if (g.name === "ENDBLK") {
      flush();
    } else if (curName) {
      members.push(g);
    }
  }
  flush();
  return blocks;
}

function transformEntity(e: CadEntity, fn: (p: P3) => P3, direction: (v: P3) => P3): CadEntity {
  const out: CadEntity = { ...e };
  const t = (p?: P3) => (p ? fn(p) : p);
  out.start = t(e.start);
  out.end = t(e.end);
  out.center = t(e.center);
  if (e.kind === "ARC" || e.kind === "CIRCLE") {
    // Horizontal entities omit their axes, but INSERT rotates them too.
    const [x,y] = e.arcAxes ?? [[1,0,0],[0,1,0]];
    out.arcAxes = [direction(x), direction(y)];
  }
  if (e.majorAxis) out.majorAxis = direction(e.majorAxis);
  if (e.ellipseSinAxis) out.ellipseSinAxis = direction(e.ellipseSinAxis);
  out.position = t(e.position);
  out.insertion = t(e.insertion);
  if (e.lwPlane) {
    const { origin, u, v } = e.lwPlane;
    out.lwPlane = { origin: fn(origin), u: direction(u), v: direction(v) };
  } else if ((e.kind === "LWPOLYLINE" || e.kind === "POLYLINE") && e.vertices?.some(v => v.bulge)) {
    // A bulge describes a circular arc in block space. Reconstructing it
    // from mapped endpoints reverses mirrored arcs and loses unequal scale.
    out.lwPlane = {
      origin: fn([0, 0, e.vertices[0].p[2]]),
      u: direction([1, 0, 0]),
      v: direction([0, 1, 0]),
    };
  } else if (e.vertices) out.vertices = e.vertices.map((v) => ({ p: fn(v.p), bulge: v.bulge }));
  if (e.controlPoints) out.controlPoints = e.controlPoints.map(fn);
  if (e.fitPoints) out.fitPoints = e.fitPoints.map(fn);
  if (e.hatch) {
    out.hatch = {
      positions: e.hatch.positions.map(fn),
      edges: e.hatch.edges.map(fn),
      ...(e.hatch.fallbackLoops ? { fallbackLoops: e.hatch.fallbackLoops.map((loop) => loop.map(fn)) } : {}),
    };
  }
  if (e.hatchLoops) out.hatchLoops = e.hatchLoops.map((loop) => loop.map(fn));
  if (e.triangles) out.triangles = e.triangles.map((tri) => [fn(tri[0]), fn(tri[1]), fn(tri[2])] as [P3, P3, P3]);
  return out;
}

function xformInsert(p: P3, insertion: P3, scale: P3, rotDeg: number, base: P3): P3 {
  const dx = (p[0] - base[0]) * scale[0];
  const dy = (p[1] - base[1]) * scale[1];
  const dz = (p[2] - base[2]) * scale[2];
  const a = rotDeg * DEG2RAD;
  const ca = Math.cos(a);
  const sa = Math.sin(a);
  return [insertion[0] + dx * ca - dy * sa, insertion[1] + dx * sa + dy * ca, insertion[2] + dz];
}

// Layer 0 inside a block inherits the nearest named INSERT. Never mutate
// a shared definition: two references can resolve to different layers.
function onInsertLayer(member: CadEntity, layer: string): CadEntity {
  return member.layer === "0" ? { ...member, layer } : member;
}

// Only these INSERTs can be composed here without introducing reflection,
// shear or an arbitrary OCS. Z is independent of the in-plane similarity.
function composableInsert(e: CadEntity): boolean {
  const [x,y,z] = e.scale ?? [1,1,1];
  return !e.nonWorldXY && x > 0 && x === y && z > 0;
}

// Narrow exception to the nested similarity path: after a world-XY unit
// X mirror, the only allowed child is a translated LINE-only leaf. A
// child rotation, scale, tilted OCS, or array still needs general composition.
function isUnitXMirror(e: CadEntity): boolean {
  const [x,y,z] = e.scale ?? [1,1,1];
  return !e.nonWorldXY && !e.insertArray && x === -1 && y === 1 && z === 1 &&
    Number.isFinite(e.insertRotation ?? 0) && (e.insertion ?? []).every(Number.isFinite);
}

function isTranslatedLineLeaf(e: CadEntity, blocks: Record<string,CadBlock>): boolean {
  if (e.nonWorldXY || e.insertArray || (e.insertRotation ?? 0) !== 0 ||
      !(e.scale ?? [1,1,1]).every(v => v === 1) || !(e.insertion ?? []).every(Number.isFinite)) return false;
  const block = e.blockName ? blocks[e.blockName] : undefined;
  return !!block?.rawLineRecordCount && block.rawLineRecordCount === block.entities.length;
}

const MAX_INSERT_DEPTH = 32;
const MAX_INSERT_VISITS = 100_000;
export const CAD_INSERT_BUDGET_ERROR = "CAD_INSERT_BUDGET_EXCEEDED";

interface Affine3 {
  x: P3;
  y: P3;
  z: P3;
  t: P3;
}
const AFFINE_ID: Affine3 = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1], t: [0, 0, 0] };
const affineDir = (m: Affine3, v: P3): P3 => [
  m.x[0] * v[0] + m.y[0] * v[1] + m.z[0] * v[2],
  m.x[1] * v[0] + m.y[1] * v[1] + m.z[1] * v[2],
  m.x[2] * v[0] + m.y[2] * v[1] + m.z[2] * v[2],
];
const affinePt = (m: Affine3, p: P3): P3 => {
  const d = affineDir(m, p);
  return [d[0] + m.t[0], d[1] + m.t[1], d[2] + m.t[2]];
};
function composeInsert(parent: Affine3, insertion: P3, scale: P3, rotDeg: number, base: P3): Affine3 {
  const a = rotDeg * DEG2RAD;
  const ca = Math.cos(a), sa = Math.sin(a);
  const lx: P3 = [scale[0] * ca, scale[0] * sa, 0];
  const ly: P3 = [-scale[1] * sa, scale[1] * ca, 0];
  const lz: P3 = [0, 0, scale[2]];
  const lt: P3 = [
    insertion[0] - (lx[0] * base[0] + ly[0] * base[1]),
    insertion[1] - (lx[1] * base[0] + ly[1] * base[1]),
    insertion[2] - lz[2] * base[2],
  ];
  return {
    x: affineDir(parent, lx),
    y: affineDir(parent, ly),
    z: affineDir(parent, lz),
    t: affinePt(parent, lt),
  };
}

function mInsertGrid(e: CadEntity) {
  const array = e.insertArray;
  if (!array) return undefined;
  const {columns,rows,columnSpacing,rowSpacing} = array;
  if (!Number.isSafeInteger(columns) || !Number.isSafeInteger(rows) || columns < 1 || rows < 1 ||
      !composableInsert(e) || ![...e.scale ?? [], ...e.insertion ?? [], e.insertRotation ?? 0,
        columnSpacing, rowSpacing, (columns - 1) * columnSpacing, (rows - 1) * rowSpacing].every(Number.isFinite))
    return null;
  // Equal offsets are the same placement, not overlapping authored copies.
  return {...array, columns:columnSpacing===0 ? 1 : columns, rows:rowSpacing===0 ? 1 : rows};
}

const SKIPPED_MINSERT = "已跳过参数无效或变换不受支持的阵列块。Skipped MINSERT with invalid dimensions or unsupported transform.";
function warnMInsert(warnings:string[]) {
  if (!warnings.includes(SKIPPED_MINSERT)) warnings.push(SKIPPED_MINSERT);
}

function insertPositions(e:CadEntity, warnings:string[], budget:{remaining:number}): P3[] {
  const base=e.insertion ?? [0,0,0];
  const grid=mInsertGrid(e);
  if (!grid) {
    if (grid === null) warnMInsert(warnings);
    return grid === null ? [] : [base];
  }
  const count=grid.columns * grid.rows;
  // Parent traversal already paid for the base placement. Reserve the other
  // positions before allocation; all geometry leaves still cost a visit.
  if (!Number.isSafeInteger(count) || (budget.remaining -= count - 1) < 0) throw Error(CAD_INSERT_BUDGET_ERROR);
  const rot=e.insertRotation ?? 0;
  const positions:P3[] = [], unique = new Set<string>();
  for (let row=0;row<grid.rows;row++) for (let column=0;column<grid.columns;column++) {
    // DXF spacing is between insertions: rotate it but do not scale it
    // by this reference's scale. Parent transforms were composed earlier.
    const p=xformInsert([column*grid.columnSpacing,row*grid.rowSpacing,0],base,[1,1,1],rot,[0,0,0]);
    const key=p.join(",");
    if (p.some(x => !Number.isFinite(x)) || unique.has(key)) {
      warnMInsert(warnings);
      return [];
    }
    unique.add(key);
    positions.push(p);
  }
  return positions;
}

function expandInserts(
  entities: CadEntity[],
  blocks: Record<string, CadBlock>,
  depth: number,
  warnings: string[],
  budget: { remaining: number },
  out: CadEntity[],
  pose: Affine3 = AFFINE_ID,
  inheritedLayer?: string,
  positiveScale = true,
): void {
  for (const raw of entities) {
    if (depth === 0 && --budget.remaining < 0) throw Error(CAD_INSERT_BUDGET_ERROR);
    const e = inheritedLayer ? onInsertLayer(raw, inheritedLayer) : raw;
    if (e.kind !== "INSERT") {
      if (depth === 0) {
        out.push(e);
      } else {
        const member = transformEntity(e, (p) => affinePt(pose, p), (v) => affineDir(pose, v));
        // Under unequal scale the two parametric axes need not stay orthogonal.
        // Map the original sine vector directly through the composed affine pose.
        if (!e.nonWorldXY && e.kind === "ELLIPSE" && e.majorAxis && !e.majorAxis[2]) {
          const [ex, ey] = e.majorAxis;
          const r = Math.abs(e.minorRatio ?? 1);
          member.ellipseSinAxis = affineDir(pose, [-ey * r, ex * r, 0]);
        }
        if (!e.nonWorldXY && (e.kind === "TEXT" || e.kind === "MTEXT")) {
          const sx = Math.hypot(pose.x[0], pose.x[1]);
          const sy = Math.hypot(pose.y[0], pose.y[1]);
          const det = pose.x[0] * pose.y[1] - pose.x[1] * pose.y[0];
          const dot = pose.x[0] * pose.y[0] + pose.x[1] * pose.y[1];
          const eps = 1e-9 * Math.max(sx, sy, 1);
          if (positiveScale && det > 0 && pose.x[2] === 0 && pose.y[2] === 0 && Math.abs(sx - sy) <= eps && Math.abs(dot) <= eps) {
            if (e.height !== undefined) member.height = e.height * sx;
            const rot = Math.atan2(pose.x[1], pose.x[0]) * RAD2DEG;
            member.rotation = (e.rotation ?? 0) + rot;
          }
        }
        out.push(member);
      }
      continue;
    }
    if (depth > MAX_INSERT_DEPTH) {
      warnings.push(`INSERT depth guard (>${MAX_INSERT_DEPTH}) reached for block ${e.blockName ?? "?"}.`);
      continue;
    }
    const block = e.blockName ? blocks[e.blockName] : undefined;
    if (!block) {
      warnings.push(`INSERT references missing block ${e.blockName ?? "?"}.`);
      continue;
    }
    for (const insertion of insertPositions(e, warnings, budget)) {
      const scale = e.scale ?? [1, 1, 1];
      const rot = e.insertRotation ?? 0;
      const nextPose = composeInsert(pose, insertion, scale, rot, block.basePoint);
      if ((budget.remaining -= block.entities.length) < 0) throw Error(CAD_INSERT_BUDGET_ERROR);
      const children = e.nonWorldXY
        ? block.entities.map((be) => ({ ...be, nonWorldXY: true }))
        : block.entities;
      expandInserts(children, blocks, depth + 1, warnings, budget, out, nextPose, e.layer,
        positiveScale && scale[0] > 0 && scale[1] > 0 && !e.nonWorldXY);
    }
  }
}

function lwWorld({ origin, u, v }: NonNullable<CadEntity["lwPlane"]>, [x, y]: P3): P3 {
  return [
    origin[0] + u[0]*x + v[0]*y,
    origin[1] + u[1]*x + v[1]*y,
    origin[2] + u[2]*x + v[2]*y,
  ];
}

function entityPoints(e: CadEntity): P3[] {
  const pts: P3[] = [];
  if (e.start) pts.push(e.start);
  if (e.end) pts.push(e.end);
  if (e.vertices) for (const v of e.vertices) pts.push(e.lwPlane ? lwWorld(e.lwPlane, v.p) : v.p);
  if (e.center) {
    if (e.radius !== undefined) {
      const c = e.center;
      const r = e.radius;
      const arcPt = (a: number): P3 => {
        const u = r * Math.cos(a), v = r * Math.sin(a);
        if (e.arcAxes) {
          const [x, y] = e.arcAxes;
          return [c[0] + u * x[0] + v * y[0], c[1] + u * x[1] + v * y[1], c[2] + u * x[2] + v * y[2]];
        }
        return [c[0] + u, c[1] + v, c[2]];
      };
      if (e.kind === "ARC") {
        const a0 = e.startAngle ?? 0;
        const a1 = e.endAngle ?? TAU;
        let sweep = a1 - a0;
        if (sweep <= 0) sweep += TAU;
        if (sweep >= TAU - 1e-9) {
          for (let q = 0; q < 4; q++) pts.push(arcPt(q * Math.PI * 0.5));
        } else {
          pts.push(arcPt(a0));
          pts.push(arcPt(a0 + sweep));
          for (let q = 0; q < 4; q++) {
            const cardinal = q * Math.PI * 0.5;
            const delta = ((cardinal - a0) % TAU + TAU) % TAU;
            if (delta > 0 && delta < sweep) pts.push(arcPt(cardinal));
          }
        }
      } else if (e.arcAxes) {
        for (let q = 0; q < 4; q++) pts.push(arcPt(q * Math.PI * 0.5));
      } else {
        pts.push([c[0] - r, c[1] - r, c[2]]);
        pts.push([c[0] + r, c[1] + r, c[2]]);
      }
    } else {
      pts.push(e.center);
    }
  }
  if (e.majorAxis) {
    pts.push([e.center![0] + e.majorAxis[0], e.center![1] + e.majorAxis[1], e.center![2] + (e.majorAxis[2] ?? 0)]);
    pts.push([e.center![0] - e.majorAxis[0], e.center![1] - e.majorAxis[1], e.center![2] - (e.majorAxis[2] ?? 0)]);
  }
  if (e.controlPoints) pts.push(...e.controlPoints);
  if (e.fitPoints) pts.push(...e.fitPoints);
  if (e.position) pts.push(e.position);
  if (e.insertion) pts.push(e.insertion);
  if (e.hatch) {
    pts.push(...e.hatch.positions);
    if (e.hatch.fallbackLoops) for (const loop of e.hatch.fallbackLoops) pts.push(...loop);
  }
  if (e.hatchLoops) for (const loop of e.hatchLoops) pts.push(...loop);
  if (e.triangles) for (const tri of e.triangles) pts.push(...tri);
  return pts;
}

function computeBounds(entities: CadEntity[], metresPerUnit: number): CadBounds {
  let min: P3 = [Infinity, Infinity, Infinity];
  let max: P3 = [-Infinity, -Infinity, -Infinity];
  let any = false;
  for (const e of entities) {
    for (const p of entityPoints(e)) {
      any = true;
      for (let k = 0; k < 3; k++) {
        if (p[k] < min[k]) min[k] = p[k];
        if (p[k] > max[k]) max[k] = p[k];
      }
    }
  }
  if (!any) return { min: [0, 0, 0], max: [0, 0, 0], valid: false, isGeoreferenced: false };
  const bounds = { min, max, valid: true };
  return { ...bounds, isGeoreferenced: largeCadCoordinates(bounds, metresPerUnit) };
}

/** Explicit source query only. Never included in parseDxfText, worker messages or the scene.
 * suppliedRevision identifies the caller's source; it is not derived from or verified against the file.
 */
export function lookupDimension(
  source: string | Uint8Array, suppliedRevision: string, handle: string, encoding: "utf-8" | "gbk" = "utf-8",
) {
  if (!suppliedRevision.trim() || suppliedRevision.length > 96 || /[\x00-\x1f]/.test(suppliedRevision)) {
    throw Error("INVALID_REVISION");
  }
  const key = (s: string) => /^[0-9a-f]{1,16}$/i.test(s) ? s.toUpperCase().replace(/^0+/, "") : "";
  const wanted = key(handle);
  if (!wanted) throw Error("INVALID_HANDLE");
  let dxfText: string;
  if (encoding === "gbk") {
    if (typeof source === "string") throw Error("INVALID_GBK");
    dxfText = decodeGbkEvidence(source);
  } else {
    try {
      dxfText = typeof source === "string" ? source : new TextDecoder("utf-8", { fatal: true }).decode(source);
    } catch {
      throw Error("INVALID_UTF8");
    }
  }
  const { sections } = splitSections(tokenizeDxf(dxfText, encoding === "gbk"), true);
  const header = sections.HEADER ?? [];
  if (encoding === "gbk") requireGbkHeader(header);
  if (!sections.ENTITIES) throw Error("INVALID_DXF");
  let match: {name: string; tokens: Token[]} | undefined;
  for (const group of splitByCode0(sections.ENTITIES)) {
    if (!group.tokens.some(t => t.code === 5 && key(t.value) === wanted)) continue;
    if (match) throw Error("AMBIGUOUS_HANDLE");
    match = group;
  }
  if (!match) throw Error("NOT_FOUND");
  const fields = match.tokens;
  const lines = new Set<number>();
  function read(token?: Token) {
    if (token?.gbkLine) lines.add(token.gbkLine);
    return token?.value ?? null;
  }
  function field(code: number) {
    const values = fields.filter(t => t.code === code);
    if (values.length > 1) throw Error("AMBIGUOUS_FIELD");
    if (values[0]?.value.length > (code === 1 || code === 8 ? 256 : 64)) throw Error("FIELD_TOO_LONG");
    return read(values[0]);
  }
  const kind = dimensionKind(field(70) ?? "");
  if (match.name !== "DIMENSION" || !kind) throw Error("UNSUPPORTED_ENTITY");
  // Do not guess when legacy input happens to also form valid UTF-8 sequences.
  const page = headerValue(header, "$DWGCODEPAGE");
  if (encoding !== "gbk" && page && !/^(UTF-?8|ANSI_65001)$/i.test(page) && /[^\x00-\x7f]/.test(dxfText)) {
    requireUtf8FormatWithAnsiTag(header);
  }
  if (header.filter(t => t.code === 9 && t.value.toUpperCase() === "$INSUNITS").length > 1) {
    throw Error("AMBIGUOUS_UNITS");
  }
  const index = header.findIndex(t => t.code === 9 && t.value.toUpperCase() === "$INSUNITS");
  if (index >= 0 && header[index + 1]?.code !== 70) throw Error("INVALID_UNITS");
  const raw = index < 0 ? null : read(header[index + 1]);
  if (raw && raw.length > 16) throw Error("FIELD_TOO_LONG");
  const unit = raw && /^\d+$/.test(raw) ? Number(raw) : null;
  const label = unit === null ? null : insunitsLabel(unit);
  const known = label !== null && label !== "Unitless";
  const value = field(42), text = field(1);
  const evidence = {
    schema: "dxf-dimension-v1", suppliedRevision, handle: field(5), layer: field(8), kind,
    units: {
      raw, status: known ? "declared" : unit === 0 ? "unitless" : raw === null ? "missing" : "unknown",
      label: known ? label : null,
    },
    measurement42: { raw: value, status: dimensionMeasurement(value) },
    text1: { raw: text, mode: dimensionTextMode(text ?? "") },
    wcs13: [field(13), field(23), field(33)], wcs14: [field(14), field(24), field(34)],
  };
  if (encoding === "gbk" && typeof source !== "string") checkGbkFields(source, lines);
  return evidence;
}

// A malformed unit must never become a valid one by rounding or prefix parsing.
// null requires a deliberate override; missing and explicit 0 retain the unitless contract.
function drawingUnits(header: Token[]): number | null {
  let unit: number | undefined;
  for (let i = 0; i < header.length; i++) {
    if (header[i].code !== 9 || header[i].value.toUpperCase() !== "$INSUNITS") continue;
    const field = header[++i];
    if (field?.code !== 70 || !/^\d+$/.test(field.value)) return null;
    const value = Number(field.value);
    if (!Number.isSafeInteger(value) || (unit !== undefined && value !== unit)) return null;
    unit = value;
    while (header[i+1]?.code === 999) i++;
    if (header[i+1] && header[i+1].code !== 9) return null;
  }
  return unit ?? 0;
}

// Fixed labels only: a custom record discriminator can itself contain drawing
// data. Unrecognized extensions are counted without echoing the identifier.
const UNREAD_DXF_LABELS=new Set([
  "3DFACE","3DSOLID","ACAD_PROXY_ENTITY","ATTDEF","ATTRIB","BODY","DIMENSION",
  "HATCH","HELIX","IMAGE","LEADER","LIGHT","MESH","MLINE","MLEADER","OLE2FRAME",
  "PDFUNDERLAY","POINT","POLYFACE","RAY","REGION","RTEXT","SHAPE","SOLID",
  "SURFACE","TABLE","TOLERANCE","TRACE","VIEWPORT","WIPEOUT","XLINE",
]);

export function parseDxfText(dxfText: string, auditMixed=false): CadParsedDocument {
  const warnings: string[] = [];
  const auditor=auditMixed&&dxfText.length<=8*1024*1024?new MixedDxfTokenAudit():undefined;
  const tokens = tokenizeDxf(dxfText,false,auditor);
  const { sections, repeatedHeader } = splitSections(tokens);
  const header = sections.HEADER ?? [];
  const tables = sections.TABLES ?? [];
  const blocksSection = sections.BLOCKS ?? [];
  const entitiesSection = sections.ENTITIES ?? [];

  const acadVersion = headerValue(header, "$ACADVER") || firstValue(header, 1, "");
  const dimLfacRaw = Number(headerValue(header, "$DIMLFAC"));
  const dimScaleFactor = Number.isFinite(dimLfacRaw) && dimLfacRaw > 0 ? dimLfacRaw : undefined;
  const dimPostRaw = headerValue(header, "$DIMPOST").trim();
  const dimPost = dimPostRaw.length > 0 ? dimPostRaw : undefined;
  const measRaw = headerValue(header, "$MEASUREMENT").trim();
  const measurement = measRaw === "0" ? 0 : measRaw === "1" ? 1 : undefined;
  const declared = repeatedHeader ? null : drawingUnits(header);
  const insunits = declared ?? 0;
  const invalidUnitDeclaration = declared === null || (insunits !== 0 && insunitsLabel(insunits) === "Unitless");
  if (invalidUnitDeclaration) warnings.push(
    "$INSUNITS 声明冲突、无效或未知，请核实后手选原图单位。Invalid, conflicting or unknown $INSUNITS. Verify and select the drawing unit.",
  );
  const layers = parseLayers(tables);
  const layerMap = new Map<string, CadLayerSummary>();
  const declaredNames = new Map<string, string | null>();
  const legacy = /^AC(?:1009|1012|1014|1015|1018)$/.test(headerValue(header, "$ACADVER"));
  for (const l of layers) {
    if (legacy) l.name = decodeLegacyDxfString(l.name);
    layerMap.set(l.name, l);
    const key = l.name.toLowerCase();
    const prior = declaredNames.get(key);
    declaredNames.set(key, prior === undefined || prior === l.name ? l.name : null);
  }

  const blocks = parseBlocks(blocksSection, warnings);
  // INSERT entities stay in the document (blockName/insertion/scale/rotation);
  // block contents are expanded later by cadDocumentToScene.
  const groups = splitByCode0(entitiesSection);
  // DXF common group 67: only explicit 1 denotes paper space. Do not
  // infer from layout names (410) or filter the shared BLOCKS definitions.
  // Keep legacy POLYLINE vertices with their header; parseEntityGroups
  // ignores orphan vertices and SEQEND when the header was skipped.
  let kept = 0;
  for (const group of groups) {
    if (group.name !== "VERTEX" && group.name !== "SEQEND" &&
        Number(group.tokens.find(t => t.code === 67)?.value) === 1) continue;
    groups[kept++] = group;
  }
  const skippedPaperSpace = kept < groups.length;
  groups.length = kept;
  const unreadKinds=new Map<string,number>();
  const entities = parseEntityGroups(groups, warnings, undefined, name=>{
    // Type labels only, never source attributes, layer names, or arbitrary text.
    const kind=UNREAD_DXF_LABELS.has(name) ? name : "OTHER";
    unreadKinds.set(kind,(unreadKinds.get(kind)??0)+1);
  });
  const unreadTotal=[...unreadKinds.values()].reduce((a,b)=>a+b,0);
  const unreadTypes=[...unreadKinds].map(([kind,count])=>({kind,count}))
    .sort((a,b)=>b.count-a.count || (a.kind<b.kind ? -1 : a.kind>b.kind ? 1 : 0)).slice(0,8);
  // Source evidence must not inherit a guessed/conversion unit from the scene.
  const unit = insunitsLabel(insunits);
  warnings.push(...dimensionNotices(groups, unit, legacy ? decodeLegacyDxfString : s => s));
  // DXF block names are case-insensitive. Resolve once so layer counts and
  // scene expansion use the same definition, including nested references.
  const blockNames = new Map<string, string | null>();
  for (const name of Object.keys(blocks)) {
    const key = name.toUpperCase();
    blockNames.set(key, blockNames.has(key) ? null : name);
  }
  const ambiguous = new Set<string>();
  const resolveNames = (items: CadEntity[]) => {
    let kept = 0;
    for (const e of items) {
      if (e.blockName && !blocks[e.blockName]) {
        e.blockName = blockNames.get(e.blockName.toUpperCase()) ?? e.blockName;
      }
      if (legacy) {
        e.layer = decodeLegacyDxfString(e.layer);
        if ((e.kind === "TEXT" || e.kind === "MTEXT") && e.text) e.text = decodeLegacyDxfString(e.text);
      }
      // Match before counting or expanding. An ambiguous spelling must
      // not turn a frozen layer into an undeclared, visible one.
      if (!layerMap.has(e.layer)) {
        const name = declaredNames.get(e.layer.toLowerCase());
        if (name === null) {
          ambiguous.add(e.layer);
          continue;
        }
        if (name !== undefined) e.layer = name;
      }
      items[kept++] = e;
    }
    items.length = kept;
  };
  resolveNames(entities);
  for (const block of Object.values(blocks)) resolveNames(block.entities);
  for (const name of ambiguous) warnings.push(`Ambiguous layer "${name}" matches multiple declarations; affected entities skipped.`);

  const entityBreakdown: Record<string, number> = {};
  function registerLayer(e: CadEntity, count: number) {
    let layer = layerMap.get(e.layer);
    if (!layer) {
      const rgb = e.truecolor !== undefined ? trueColorToRgb(e.truecolor) : aciToRgb(7);
      layer = {
        name: e.layer,
        aciColor: 7,
        rgb,
        colorHex: "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join(""),
        visible: true,
        frozen: false,
        locked: false,
        linetype: "CONTINUOUS",
        entityCount: 0,
      };
      layerMap.set(e.layer, layer);
      warnings.push(`Layer "${e.layer}" was not declared in TABLES; registered with default ACI 7.`);
    }
    // Empty paths produce no curve in cadDocumentToScene, even in a referenced block.
    if ((e.kind === "POLYLINE" || e.kind === "LWPOLYLINE") && !e.vertices?.length) return;
    if (e.kind === "SPLINE" && (e.controlPoints?.length ?? 0) < 2 && !e.fitPoints?.length) return;
    // Collinear source surfaces cannot yield a triangle after an INSERT or units transform.
    if (e.triangles && !e.triangles.some(([a,b,c]) => {
      const n = crossPt(subPt(b,a), subPt(c,a));
      return n.every(Number.isFinite) && n.some(v => v !== 0);
    })) return;
    layer.entityCount += count;
  }

  // The picker filters expanded leaf layers, not INSERT names. Count references
  // per depth without building transformed geometry or visiting unused blocks.
  type Copies = { total: number; composable: number; unitXMirror: number };
  type References = Map<string, Map<string, Copies>>;
  let skippedNested = false;
  let refs: References = new Map();
  function countReference(target: References, e: CadEntity, copies: number) {
    if (!e.blockName) return;
    const byLayer = target.get(e.blockName) ?? new Map<string, Copies>();
    const count = byLayer.get(e.layer) ?? { total: 0, composable: 0, unitXMirror: 0 };
    const grid=mInsertGrid(e);
    if (grid === null) { warnMInsert(warnings); return; }
    if (grid) copies = Math.min(MAX_INSERT_VISITS+1, copies * grid.columns * grid.rows);
    count.total = Math.min(MAX_INSERT_VISITS+1, count.total + copies);
    if (composableInsert(e)) count.composable = Math.min(MAX_INSERT_VISITS+1, count.composable + copies);
    if (isUnitXMirror(e)) count.unitXMirror = Math.min(MAX_INSERT_VISITS+1, count.unitXMirror + copies);
    byLayer.set(e.layer, count);
    target.set(e.blockName, byLayer);
  }
  for (const e of entities) {
    entityBreakdown[e.kind] = (entityBreakdown[e.kind] ?? 0) + 1;
    registerLayer(e, e.kind === "INSERT" ? 0 : 1);
    if (e.kind === "INSERT") countReference(refs, e, 1);
  }
  for (let depth = 0; refs.size && depth <= MAX_INSERT_DEPTH; depth++) {
    const next: References = new Map();
    for (const [name, byLayer] of refs) {
      for (const [layer, copies] of byLayer) {
        for (const member of blocks[name]?.entities ?? []) {
          const e = onInsertLayer(member, layer);
          if (e.kind === "INSERT") {
            countReference(next, e, copies.total);
          } else registerLayer(e, copies.total);
        }
      }
    }
    refs = next;
  }
  void skippedNested;

  // Missing references have no geometry; their nominal anchors must not
  // skew survey warnings or opt-in origin relocation. Keep them in entities
  // so scene conversion still reports each missing reference.
  const bounds = computeBounds(entities.filter(e => e.kind !== "INSERT" ||
    (mInsertGrid(e) !== null && e.blockName && Object.prototype.hasOwnProperty.call(blocks, e.blockName))), insunitsToMeters(insunits));
  const mixedSnapInventory=auditor?.finish(entities);
  // Parse DXF OBJECTS section GROUP / ACAD_GROUP entries into named entity index lists.
  const parsedGroups: Array<{ name: string; entityIndices: number[] }> = [];
  if (sections.OBJECTS?.length) {
    const handleToIdx = new Map<string, number>();
    entities.forEach((ent, idx) => {
      if (ent.handle) handleToIdx.set(ent.handle.toUpperCase(), idx);
    });
    const objGroups = splitByCode0(sections.OBJECTS);
    const groupNames = new Map<string, string>();
    for (const og of objGroups) {
      if (og.name !== "DICTIONARY") continue;
      let pendingName = "";
      for (const tok of og.tokens) {
        if (tok.code === 3) pendingName = tok.value.trim();
        else if (tok.code === 350 && pendingName) {
          groupNames.set(tok.value.trim().toUpperCase(), pendingName);
          pendingName = "";
        }
      }
    }
    let unnamedSeq = 0;
    for (const og of objGroups) {
      if (og.name !== "GROUP") continue;
      const gHandle = firstValue(og.tokens, 5, "").trim().toUpperCase();
      const desc = firstValue(og.tokens, 300, "").trim();
      const entityIndices: number[] = [];
      for (const tok of og.tokens) {
        if (tok.code === 340) {
          const idx = handleToIdx.get(tok.value.trim().toUpperCase());
          if (idx !== undefined) entityIndices.push(idx);
        }
      }
      if (entityIndices.length) {
        const name = groupNames.get(gHandle) || desc || `Group ${++unnamedSeq}`;
        parsedGroups.push({ name, entityIndices });
      }
    }
  }
  return {
    acadVersion,
    ...(mixedSnapInventory?{mixedSnapInventory}:{}),
    insunits,
    unitLabel: insunitsLabel(insunits),
    ...(dimScaleFactor !== undefined ? { dimScaleFactor } : {}),
    ...(dimPost !== undefined ? { dimPost } : {}),
    ...(measurement !== undefined ? { measurement } : {}),
    layers: Array.from(layerMap.values()),
    blocksCount: Object.keys(blocks).length,
    ...(invalidUnitDeclaration ? { invalidUnitDeclaration } : {}),
    ...(skippedPaperSpace ? { skippedPaperSpace } : {}),
    entityCount: entities.length,
    entityBreakdown,
    ...(unreadTotal ? {unreadModelRecords:{total:unreadTotal,types:unreadTypes}} : {}),
    bounds,
    warnings,
    ...(warnings.includes(SKIPPED_MINSERT) ? { skippedMInsert:true as const } : {}),
    entities,
    blocks,
    ...(parsedGroups.length ? { groups: parsedGroups } : {}),
  };
}

/* ============================================================
 * 4b. Tessellation helpers
 * ============================================================ */

/** Equal axis lengths and a right angle are both needed to
 * preserve a circle after affine placement. Compare the normalized basis
 * so tiny and large INSERT scales are treated alike. */
function isCircularArcPlane(axes: CadEntity["arcAxes"]): boolean {
  if (!axes) return true;
  const [u,v] = axes;
  const a = Math.hypot(...u), b = Math.hypot(...v);
  const largest = Math.max(a,b);
  if (!Number.isFinite(largest) || a <= 0 || b <= 0) return false;
  const eps = 64 * Number.EPSILON;
  const dot = (u[0]/a)*(v[0]/b) + (u[1]/a)*(v[1]/b) + (u[2]/a)*(v[2]/b);
  return Math.abs(a-b)/largest <= eps && Math.abs(dot) <= eps;
}

function tessellateArc(c: P3, r: number, a0: number, a1: number, segments: number, forceFull: boolean, closed: boolean, axes?: [P3, P3]): P3[] {
  let sweep = a1 - a0;
  if (sweep <= 0) sweep += TAU;
  if (forceFull || closed || Math.abs(sweep - TAU) < 1e-6) sweep = TAU;
  const n = Math.max(2, Math.round(segments));
  const out: P3[] = [];
  // Closed curves already wrap from last to first. The extra 2π sample
  // biases the fallback center snap and creates a zero-length closing edge.
  for (let i = 0; i < n + (closed ? 0 : 1); i++) {
    const a = a0 + (sweep * i) / n;
    const u = r * Math.cos(a), v = r * Math.sin(a);
    if (axes) {
      const [x, y] = axes;
      out.push([c[0]+u*x[0]+v*y[0], c[1]+u*x[1]+v*y[1], c[2]+u*x[2]+v*y[2]]);
    } else {
      out.push([c[0]+u, c[1]+v, c[2]]);
    }
  }
  return out;
}

function tessellateEllipse(e: CadEntity, segments: number): P3[] {
  const c = e.center ?? [0, 0, 0];
  const ax = e.majorAxis ?? [1, 0, 0];
  const ratio = Math.abs(e.minorRatio ?? 1);
  const sinAxis = e.ellipseSinAxis ?? [-ax[1]*ratio, ax[0]*ratio, 0];
  let a0 = e.startAngle ?? 0;
  let a1 = e.endAngle ?? TAU;
  let sweep = a1 - a0;
  if (sweep <= 0) sweep += TAU;
  const full = e.closed || Math.abs(sweep - TAU) < 1e-6;
  if (full) sweep = TAU;
  const n = Math.max(2, Math.round(segments));
  const out: P3[] = [];
  for (let i = 0; i <= n; i++) {
    const a = a0 + (sweep * i) / n;
    const ca = Math.cos(a), sa = Math.sin(a);
    out.push([c[0] + ax[0]*ca + sinAxis[0]*sa, c[1] + ax[1]*ca + sinAxis[1]*sa, c[2] + ax[2]*ca + sinAxis[2]*sa]);
  }
  return out;
}

function catmullRom(p0: P3, p1: P3, p2: P3, p3: P3, t: number): P3 {
  const t2 = t * t;
  const t3 = t2 * t;
  const f = (a: number, b: number, c: number, d: number) =>
    0.5 * (2 * b + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3);
  return [f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1]), f(p0[2], p1[2], p2[2], p3[2])];
}

function tessellateSpline(e: CadEntity, segments: number): P3[] {
  const src = e.controlPoints && e.controlPoints.length >= 2 ? e.controlPoints : e.fitPoints ?? [];
  if (src.length < 2) return src.slice();
  const closed = !!e.closed;
  const pts: P3[] = [];
  const count = closed ? src.length : src.length - 1;
  const per = Math.max(2, Math.round(segments / count));
  for (let i = 0; i < count; i++) {
    const p0 = src[(i - 1 + src.length) % src.length];
    const p1 = src[i];
    const p2 = src[(i + 1) % src.length];
    const p3 = src[(i + 2) % src.length];
    for (let j = 0; j < per; j++) pts.push(catmullRom(p0, p1, p2, p3, j / per));
  }
  if (closed) pts.push(pts[0].slice() as P3);
  else pts.push(src[src.length - 1].slice() as P3);
  return pts;
}

function bulgeArcPoints(p1: P3, p2: P3, bulge: number, segments: number): P3[] {
  const b = bulge;
  const dx = p2[0] - p1[0];
  const dy = p2[1] - p1[1];
  const chord = Math.hypot(dx, dy);
  if (chord < 1e-12 || Math.abs(b) < 1e-12) return [];
  // b = tan(sweep / 4). For |b| > 1 the center crosses the chord.
  const sweep = 4 * Math.atan(b);
  const offset = (1 / b - b) / 4;
  const cx = (p1[0] + p2[0]) / 2 - dy * offset;
  const cy = (p1[1] + p2[1]) / 2 + dx * offset;
  const radius = Math.hypot(chord / 2, chord * offset);
  const a1 = Math.atan2(p1[1] - cy, p1[0] - cx);
  const n = Math.max(2, Math.round(segments));
  const out: P3[] = [];
  for (let i = 1; i < n; i++) {
    const a = a1 + (sweep * i) / n;
    out.push([cx + radius * Math.cos(a), cy + radius * Math.sin(a), p1[2]]);
  }
  return out;
}

function polylinePoints(e: CadEntity, segments: number): P3[] {
  const verts = e.vertices ?? [];
  if (!verts.length) return [];
  const out: P3[] = [];
  const n = verts.length;
  const last = e.closed ? n : n - 1;
  for (let i = 0; i < last; i++) {
    const a = verts[i];
    const b = verts[(i + 1) % n];
    out.push(a.p.slice() as P3);
    if (a.bulge) out.push(...bulgeArcPoints(a.p, b.p, a.bulge, segments));
  }
  if (!e.closed) out.push(verts[n - 1].p.slice() as P3);
  else out.push(out[0].slice() as P3);
  const plane = e.lwPlane;
  return plane ? out.map(p => lwWorld(plane, p)) : out;
}

/* ============================================================
 * 4c. Document -> Scene conversion
 * ============================================================ */

export function cadDocumentToScene(doc: CadParsedDocument, options?: CadImportOptions, maxInsertVisits = MAX_INSERT_VISITS): CadSceneImportResult {
  const opts = options ?? {};
  const warnings: string[] = doc.warnings ? doc.warnings.slice() : [];
  const segments = Math.max(2, Math.round(opts.curveSegments ?? 32));
  if (doc.invalidUnitDeclaration && !(Number.isFinite(opts.unitScaleOverride) && opts.unitScaleOverride! > 0)) {
    throw Error("A confirmed drawing unit is required.");
  }
  const scale = opts.unitScaleOverride !== undefined ? num(opts.unitScaleOverride, 1) : insunitsToMeters(doc.insunits);
  const includeSet = opts.includeLayers ? new Set(opts.includeLayers) : null;

  // INSERT entities reference blocks; expand them (with rotation/scale/translation)
  // before tessellating so block geometry reaches the scene. Track top-level entity
  // ownership so blocks and groups remain selectable as cohesive units.
  const topEntities = doc.entities ?? [];
  const sceneEntities: CadEntity[] = [];
  const sceneOwners: number[] = [];
  const topInsertIndices = new Set<number>();
  const limit = Number.isSafeInteger(maxInsertVisits) && maxInsertVisits >= 0
    ? Math.min(maxInsertVisits, MAX_INSERT_VISITS) : MAX_INSERT_VISITS;
  const budget = { remaining: limit };
  for (let i = 0; i < topEntities.length; i++) {
    const e = topEntities[i];
    if (e.kind === "INSERT") {
      topInsertIndices.add(i);
      const expanded: CadEntity[] = [];
      expandInserts([e], doc.blocks ?? {}, 0, warnings, budget, expanded);
      for (const leaf of expanded) {
        sceneEntities.push(leaf);
        sceneOwners.push(i);
      }
    } else {
      sceneEntities.push(e);
      sceneOwners.push(i);
    }
  }

  let originOffset: P3 = [0, 0, 0];
  if (opts.centerToOrigin) {
    // Use the already-expanded source once, before any layer filter.
    const bounds = doc.entityBreakdown.INSERT ? computeBounds(sceneEntities, scale) : doc.bounds;
    if (bounds.valid) originOffset = [
      (bounds.min[0] + bounds.max[0]) / 2, (bounds.min[1] + bounds.max[1]) / 2, bounds.min[2],
    ];
  }
  const ox = originOffset[0], oy = originOffset[1], oz = originOffset[2];
  const tp = (p: P3): P3 => [(p[0] - ox) * scale, (p[1] - oy) * scale, (p[2] - oz) * scale];

  const curves: CurveData[] = [];
  const meshes: TriMeshData[] = [];
  const annotations: DraftingAnnotation[] = [];
  let crvN = 0, meshN = 0, annN = 0;

  const layerSummary = new Map<string, CadLayerSummary>();
  for (const l of doc.layers) layerSummary.set(l.name, l);
  const includedLayers = doc.layers.filter((l) => !includeSet || includeSet.has(l.name));

  const layerRgb = (layerName: string, e: CadEntity): Rgb => {
    const l = layerSummary.get(layerName);
    return l ? l.rgb : e.truecolor !== undefined ? trueColorToRgb(e.truecolor) : aciToRgb(e.aci);
  };

  const pushCurve = (points: P3[], layerName: string, closed: boolean, e: CadEntity): string | null => {
    if (!points.length) return null;
    const rgb = layerRgb(layerName, e);
    const id = `cad-crv-${pad4(++crvN)}`;
    const transformed = points.map(tp);
    const curve: CurveData = {
      id,
      points: transformed.map(([x,y,z]) => ({ x, y, z })),
      layer: layerName,
      color: rgb,
      closed,
      kind: e.kind === "LINE" ? "Line" : e.kind === "CIRCLE" ? "Circle" :
        // A deformed arc keeps its exact sampled path but must not advertise a circular center.
        e.kind === "ARC" ? "Arc" : "Polyline",
      ...(e.kind === "ARC" && !isCircularArcPlane(e.arcAxes) ? { cadNonCircularArc:true as const } : {}),
      name: id,
    };
    // A stretched full circle remains editable and closed; symmetric samples
    // preserve its actual center without fitting a false circle.
    if (e.kind === "CIRCLE" && !circularAxes(e.arcAxes)) curve.kind = "Polyline";
    curves.push(curve);
    return id;
  };

  const curvePoints = (e: CadEntity): { points: P3[]; closed: boolean } | null => {
    switch (e.kind) {
      case "LINE":
        return e.start && e.end ? { points: [e.start, e.end], closed: false } : null;
      case "LWPOLYLINE":
      case "POLYLINE":
        return { points: polylinePoints(e, segments), closed: !!e.closed };
      case "CIRCLE":
        return e.center !== undefined
          ? { points: tessellateArc(e.center, e.radius ?? 0, 0, TAU, segments * 2, true, true, e.arcAxes), closed: true }
          : null;
      case "ARC":
        return e.center !== undefined
          ? { points: tessellateArc(e.center, e.radius ?? 0, e.startAngle ?? 0, e.endAngle ?? TAU, segments, false, false, e.arcAxes), closed: false }
          : null;
      case "ELLIPSE":
        return { points: tessellateEllipse(e, segments), closed: !!e.closed };
      case "SPLINE": {
        const pts = tessellateSpline(e, segments);
        return { points: pts, closed: !!e.closed };
      }
      default:
        return null;
    }
  };

  const ownerObjectIds = new Map<number, string[]>();
  const recordOwnerId = (idx: number, id: string | null) => {
    if (!id) return;
    let list = ownerObjectIds.get(idx);
    if (!list) {
      list = [];
      ownerObjectIds.set(idx, list);
    }
    list.push(id);
  };

  for (let si = 0; si < sceneEntities.length; si++) {
    const e = sceneEntities[si];
    const ownerIdx = sceneOwners[si];
    if (includeSet && !includeSet.has(e.layer)) continue;
    const hatchData = e.hatch ?? (e.hatchLoops?.length ? triangulateHatchLoops(e.hatchLoops) : null);
    if (hatchData) {
      if (hatchData.positions.length >= 3) {
        const mesh = emptyMeshData("");
        const { positions, edges } = hatchData;
        for (let i = 0; i < positions.length; i += 3) {
          addTri(mesh, tp(positions[i]), tp(positions[i+1]), tp(positions[i+2]));
        }
        if (mesh.positions.length > 0) {
          mesh.edges = edges.map(tp);
          mesh.layer = e.layer;
          mesh.color = layerRgb(e.layer, e);
          mesh.name = mesh.id = `cad-mesh-${pad4(++meshN)}`;
          meshes.push(mesh);
          recordOwnerId(ownerIdx, mesh.id);
          continue;
        }
      }
      if (hatchData.fallbackLoops?.length) {
        for (const loop of hatchData.fallbackLoops) {
          if (loop.length >= 2) {
            recordOwnerId(ownerIdx, pushCurve(loop, e.layer, true, { ...e, kind: "LWPOLYLINE" }));
          }
        }
        continue;
      }
      if (e.hatchLoops?.length) {
        for (const loop of e.hatchLoops) {
          if (loop.length >= 2) {
            recordOwnerId(ownerIdx, pushCurve(loop, e.layer, true, { ...e, kind: "LWPOLYLINE" }));
          }
        }
        continue;
      }
    }
    const cp = curvePoints(e);
    if (cp) {
      recordOwnerId(ownerIdx, pushCurve(cp.points, e.layer, cp.closed, e));
      continue;
    }
    if (e.kind === "TEXT" || e.kind === "MTEXT" || e.kind === "POINT") {
      const p = e.position ?? [0, 0, 0];
      const id = `cad-ann-${pad4(++annN)}`;
      const rgb = layerRgb(e.layer, e);
      const [x,y,z] = tp(p);
      const metadata = { id, layer: e.layer, color: rgb, name: id, visible: true };
      if (e.kind === "POINT") {
        // POINT has no physical radius. Use the drafting renderer's minimum marker.
        annotations.push({ ...metadata, kind: "dot", position: {x,y,z}, radius: 0.01 });
      } else {
        const label = { ...metadata, rotation: e.rotation ?? 0 };
        annotations.push({
          ...label, kind: "text", insertion: {x,y,z},
          value: e.text ?? "", height: (e.height ?? 2.5) * scale,
        });
      }
    }
  }

  // Keep each layer as flat-shaded surface triangles, never infer a solid.
  // Surface entities owned by top-level INSERTs or GROUPs are emitted separately
  // so blocks/groups containing SOLID/TRACE/3DFACE remain selectable as cohesive units.
  const surfaces = new Map<string,TriMeshData>();
  const ownedSurfaceBuckets = new Map<string, { ownerIdx: number; mesh: TriMeshData }>();
  const groupedTopIndices = new Set<number>();
  for (const g of doc.groups ?? []) {
    for (const idx of g.entityIndices) groupedTopIndices.add(idx);
  }
  const addQuadEdges = (mesh: TriMeshData, start: number) => {
    const count = mesh.positions.length - start;
    if (!count) return;
    const [a,b,c] = mesh.positions.slice(start,start+3);
    addEdge(mesh,a,b);
    addEdge(mesh,b,c);
    if (count === 6) {
      const d = mesh.positions[start+5];
      addEdge(mesh,c,d);
      addEdge(mesh,d,a);
    } else {
      addEdge(mesh,c,a);
    }
  };
  for (let si = 0; si < sceneEntities.length; si++) {
    const e = sceneEntities[si];
    const ownerIdx = sceneOwners[si];
    if (!e.triangles?.length || (includeSet && !includeSet.has(e.layer))) continue;
    const isOwned = topInsertIndices.has(ownerIdx) || groupedTopIndices.has(ownerIdx);
    let mesh: TriMeshData | undefined;
    if (isOwned) {
      const key = `${ownerIdx}\0${e.layer}`;
      let bucket = ownedSurfaceBuckets.get(key);
      if (!bucket) {
        mesh = emptyMeshData("");
        mesh.layer = e.layer;
        mesh.color = layerRgb(e.layer, e);
        bucket = { ownerIdx, mesh };
        ownedSurfaceBuckets.set(key, bucket);
      } else {
        mesh = bucket.mesh;
      }
    } else {
      mesh = surfaces.get(e.layer);
      if (!mesh) {
        mesh = emptyMeshData("");
        mesh.layer = e.layer;
        mesh.color = layerRgb(e.layer,e);
        surfaces.set(e.layer,mesh);
      }
    }
    const start = mesh.positions.length;
    for (const [a,b,c] of e.triangles) addTri(mesh,tp(a),tp(b),tp(c));
    addQuadEdges(mesh, start);
  }
  for (const mesh of surfaces.values()) {
    if (!mesh.indices.length) continue;
    mesh.name = mesh.id = `cad-mesh-${pad4(++meshN)}`;
    meshes.push(mesh);
  }
  for (const { ownerIdx, mesh } of ownedSurfaceBuckets.values()) {
    if (!mesh.indices.length) continue;
    mesh.name = mesh.id = `cad-mesh-${pad4(++meshN)}`;
    meshes.push(mesh);
    recordOwnerId(ownerIdx, mesh.id);
  }

  // Build selectable block instances & definitions for top-level INSERTs.
  const importedBlockInstances: Tomo3DBlockInstance[] = [];
  const importedBlocksMap = new Map<string, Tomo3DBlockDef>();
  const meshById = new Map<string, TriMeshData>(meshes.map((m) => [m.id, m]));
  const curveById = new Map<string, CurveData>(curves.map((c) => [c.id!, c]));
  let blkN = 0;
  for (const idx of topInsertIndices) {
    const e = topEntities[idx];
    const objIds = ownerObjectIds.get(idx);
    if (!e || !e.blockName || !objIds?.length) continue;
    const id = `cad-blk-${pad4(++blkN)}`;
    const insertion = tp(e.insertion ?? [0, 0, 0]);
    const s = e.scale ?? [1, 1, 1];
    const avgScale = (Math.abs(s[0]) + Math.abs(s[1]) + Math.abs(s[2])) / 3 || 1;
    importedBlockInstances.push({
      id,
      instanceId: id,
      blockName: e.blockName,
      insertion,
      scale: avgScale,
      angleDeg: e.insertRotation ?? 0,
      objectIds: objIds.slice(),
      memberIds: objIds.slice(),
    });
    if (!importedBlocksMap.has(e.blockName)) {
      const defMeshes = objIds.map((oid) => meshById.get(oid)).filter((m): m is TriMeshData => !!m);
      const defCurves = objIds.map((oid) => curveById.get(oid)).filter((c): c is CurveData => !!c);
      importedBlocksMap.set(e.blockName, {
        name: e.blockName,
        basePoint: insertion,
        meshes: defMeshes,
        curves: defCurves,
      });
    }
  }

  // Build selectable groups from doc.groups.
  const importedGroups: Tomo3DObjectGroup[] = [];
  for (const g of doc.groups ?? []) {
    const ids: string[] = [];
    const seen = new Set<string>();
    for (const idx of g.entityIndices) {
      for (const oid of ownerObjectIds.get(idx) ?? []) {
        if (!seen.has(oid)) {
          seen.add(oid);
          ids.push(oid);
        }
      }
    }
    if (ids.length >= 1) {
      importedGroups.push({ name: g.name, ids, memberIds: ids });
    }
  }

  return {
    curves,
    meshes,
    annotations,
    layers: includedLayers,
    originOffset,
    stats: {
      curves: curves.length,
      meshes: meshes.length,
      annotations: annotations.length,
      layers: includedLayers.length,
      scaleApplied: scale,
    },
    warnings,
    ...(warnings.includes(SKIPPED_MINSERT) ? { skippedMInsert:true as const } : {}),
    ...(importedBlocksMap.size ? { importedBlocks: [...importedBlocksMap.values()] } : {}),
    ...(importedBlockInstances.length ? { importedBlockInstances } : {}),
    ...(importedGroups.length ? { importedGroups } : {}),
  };
}

/* ============================================================
 * 5. AutoCAD R2000 ASCII / R2007 UTF-8 DXF exporter
 * ============================================================ */

export interface CadExportOptions {
  insunits?: number;
  unitScale?: number;
  selectedOnly?: boolean;
  visibleLayersOnly?: boolean;
  selectedMeshIds?: ReadonlySet<string>;
  selectedCurveIds?: ReadonlySet<string>;
  selectedAnnotationIds?: ReadonlySet<string>;
  hiddenLayers?: ReadonlySet<string>;
  originOffset?: P3;
  layerColors?: Record<string, string | Rgb | number[]>;
}

interface DxfWriter {
  out: string[];
  p: (code: number, value: string | number) => void;
}

function createWriter(): DxfWriter {
  const out: string[] = [];
  return {
    out,
    p(code: number, value: string | number) {
      out.push(String(code));
      out.push(String(value));
    },
  };
}

export function exportSceneToDxf(
  params: {
    curves: CurveData[];
    meshes: TriMeshData[];
    annotations?: DraftingAnnotation[];
    layers?: Array<{ name: string; color?: string | Rgb | number[]; visible?: boolean; locked?: boolean }>;
  },
  options?: CadExportOptions,
): string {
  const opts = options ?? {};
  const w = createWriter();
  const scale = opts.unitScale ?? 1;
  const offset: P3 = opts.originOffset ?? [0, 0, 0];
  const layerColors = opts.layerColors ?? {};
  const hidden = new Set<string>(opts.hiddenLayers ?? []);
  const ox = offset[0], oy = offset[1], oz = offset[2];
  const ep = (p: P3): P3 => [p[0] * scale + ox, p[1] * scale + oy, p[2] * scale + oz];
  const toIdSet = (ids?: ReadonlySet<string>): Set<string> | undefined => (ids ? new Set<string>(ids) : undefined);
  const selectedMeshes = toIdSet(opts.selectedMeshIds);
  const selectedCurves = toIdSet(opts.selectedCurveIds);
  const selectedOnly = !!opts.selectedOnly;

  const layerArr = params.layers ?? [];

  if (opts.visibleLayersOnly) {
    for (const l of layerArr) if (l.visible === false) hidden.add(l.name);
  }

  const annArr = (params.annotations ?? []).filter(a => {
    if (hidden.has(String((a as any).layer ?? "0"))) return false;
    return !selectedOnly || (a.id && opts.selectedAnnotationIds?.has(a.id) && (a.kind === "text" || a.kind === "dot"));
  });

  // selectedOnly exports exactly the selected curves/meshes/text/points (and the layers they use).
  const curveArr = (params.curves ?? []).filter((c) => {
    const anyC = c as any;
    if (hidden.has(String(anyC.layer ?? "0"))) return false;
    return !selectedOnly || !!selectedCurves?.has(String(anyC.id ?? ""));
  });
  const meshArr = (params.meshes ?? []).filter((m) => {
    const anyM = m as any;
    if (hidden.has(String(anyM.layer ?? "0"))) return false;
    return !selectedOnly || !!selectedMeshes?.has(String(anyM.id ?? ""));
  });

  const layerMeta = new Map<string, { color?: string | Rgb | number[]; visible?: boolean; locked?: boolean }>();
  for (const l of layerArr) layerMeta.set(l.name, l);

  const layerNames = new Set<string>(["0"]);
  if (!selectedOnly) for (const l of layerArr) layerNames.add(l.name);
  for (const c of curveArr) layerNames.add(String((c as any).layer ?? "0"));
  for (const m of meshArr) layerNames.add(String((m as any).layer ?? "0"));
  for (const a of annArr) layerNames.add(String((a as any).layer ?? "0"));

  // HEADER
  w.p(0, "SECTION");
  w.p(2, "HEADER");
  w.p(9, "$ACADVER");
  const versionIndex = w.out.length + 1;
  w.p(1, "AC1015");
  w.p(9, "$INSUNITS");
  w.p(70, Math.round(num(opts.insunits, scale === 1 ? 6 : 0)));
  w.p(0, "ENDSEC");

  // TABLES
  w.p(0, "SECTION");
  w.p(2, "TABLES");
  w.p(0, "TABLE");
  w.p(2, "LTYPE");
  w.p(70, 1);
  w.p(0, "LTYPE");
  w.p(2, "CONTINUOUS");
  w.p(70, 0);
  w.p(3, "Solid line");
  w.p(72, 65);
  w.p(73, 0);
  w.p(40, 0);
  w.p(0, "ENDTAB");
  w.p(0, "TABLE");
  w.p(2, "LAYER");
  w.p(70, layerNames.size);
  for (const name of layerNames) {
    const meta = layerMeta.get(name) ?? {};
    let color = layerColors[name] ?? meta.color;
    let aci = 7;
    let trueColor: number | undefined;
    if (color !== undefined) {
      const r = colorToAciAndTrue(color as any);
      aci = r.aci;
      trueColor = r.trueColor;
    }
    w.p(0, "LAYER");
    w.p(2, name);
    w.p(70, meta.locked ? 4 : 0);
    w.p(62, hidden.has(name) ? -aci : aci);
    w.p(6, "CONTINUOUS");
    if (trueColor !== undefined) w.p(420, trueColor);
  }
  w.p(0, "ENDTAB");
  w.p(0, "ENDSEC");

  // ENTITIES
  w.p(0, "SECTION");
  w.p(2, "ENTITIES");

  const emitPoly = (samples: P3[], layer: string, closed: boolean) => {
    // The closed flag supplies the return segment. Omit only exact copies
    // of the first vertex, retaining at least three vertices for a loop.
    let n = samples.length;
    while (closed && n > 3 && samples[0].every((v, i) => v === samples[n - 1][i])) n--;
    const pts = n === samples.length ? samples : samples.slice(0, n);
    if (pts.length < 2) return;
    const planar = pts.every((p) => p[2] === pts[0][2]);
    if (pts.length === 2) {
      const a = ep(pts[0]), b = ep(pts[1]);
      w.p(0, "LINE");
      w.p(8, layer);
      w.p(10, a[0]); w.p(20, a[1]); w.p(30, a[2]);
      w.p(11, b[0]); w.p(21, b[1]); w.p(31, b[2]);
      return;
    }
    if (planar) {
      w.p(0, "LWPOLYLINE");
      w.p(8, layer);
      w.p(100, "AcDbEntity");
      w.p(100, "AcDbPolyline");
      w.p(90, pts.length);
      w.p(70, closed ? 1 : 0);
      w.p(38, ep(pts[0])[2]);
      for (const src of pts) {
        const p = ep(src);
        w.p(10, p[0]);
        w.p(20, p[1]);
      }
    } else {
      w.p(0, "POLYLINE");
      w.p(100, "AcDbEntity");
      w.p(8, layer);
      w.p(100, "AcDb3dPolyline");
      w.p(66, 1);
      w.p(10, 0); w.p(20, 0); w.p(30, 0);
      w.p(70, closed ? 9 : 8); // 3D flag plus optional closed bit
      for (const src of pts) {
        const p = ep(src);
        w.p(0, "VERTEX");
        w.p(100, "AcDbEntity");
        w.p(8, layer);
        w.p(100, "AcDbVertex");
        w.p(100, "AcDb3dPolylineVertex");
        w.p(10, p[0]); w.p(20, p[1]); w.p(30, p[2]);
        w.p(70, 32);
      }
      w.p(0, "SEQEND");
      w.p(100, "AcDbEntity");
      w.p(8, layer);
    }
  };

  for (const c of curveArr) {
    const anyC = c as any;
    const layer = String(anyC.layer ?? "0");
    const raw = anyC.points ?? anyC.polyline ?? anyC.vertices ?? [];
    const pts: P3[] = Array.isArray(raw)
      ? raw.map((p: any) => toP3(p))
      : [];
    if (pts.length < 2) continue;
    const typed = (c.kind === "Circle" && c.closed) || (c.kind === "Arc" && !c.closed && !c.cadNonCircularArc);
    const circle = typed && scale > 0 ? circularSamples(pts, !!c.closed, ep) : null;
    if (circle) {
      const [x,y,z] = circle.origin;
      const [nx,ny,nz] = circle.normal;
      w.p(0, c.closed ? "CIRCLE" : "ARC");
      w.p(100, "AcDbEntity");
      w.p(8, layer);
      w.p(100, "AcDbCircle");
      w.p(10, x); w.p(20, y); w.p(30, z);
      w.p(40, circle.radius * scale);
      w.p(210, nx); w.p(220, ny); w.p(230, nz);
      if (!c.closed) {
        w.p(100, "AcDbArc");
        w.p(50, circle.start * RAD2DEG);
        w.p(51, circle.end * RAD2DEG);
      }
    } else {
      emitPoly(pts, layer, !!anyC.closed);
    }
  }

  for (const m of meshArr) {
    const anyM = m as any;
    const layer = String(anyM.layer ?? "0");
    const vertsRaw: any[] = anyM.vertices ?? anyM.positions ?? [];
    const verts = vertsRaw.map((p: any) => toP3(p));
    const tris: Array<[P3, P3, P3]> = [];
    const facesRaw: any[] = anyM.faces ?? anyM.indices ?? [];
    if (facesRaw.length && facesRaw.every((v: any) => typeof v === "number")) {
      for (let i = 0; i + 2 < facesRaw.length; i += 3) {
        const tri = [verts[facesRaw[i]], verts[facesRaw[i + 1]], verts[facesRaw[i + 2]]].filter(Boolean) as P3[];
        if (tri.length === 3) tris.push([tri[0], tri[1], tri[2]]);
      }
    } else {
      for (const f of facesRaw) {
        const ids: number[] = Array.isArray(f) ? f.map((v: any) => num(v)) : Array.isArray(f?.indices) ? f.indices.map((v: any) => num(v)) : [];
        if (ids.length < 3) continue;
        const tri = ids.slice(0, 3).map((i) => verts[i]).filter(Boolean) as P3[];
        if (tri.length === 3) tris.push([tri[0], tri[1], tri[2]]);
      }
    }
    const triRaw: any[] = Array.isArray(anyM.triangles) ? anyM.triangles : [];
    for (const t of triRaw) {
      if (!Array.isArray(t)) continue;
      if (t.length >= 9 && t.every((v: any) => typeof v === "number")) {
        tris.push([[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]]);
      } else if (t.length >= 3) {
        tris.push([toP3(t[0]), toP3(t[1]), toP3(t[2])]);
      }
    }
    for (const tri of tris) {
      w.p(0, "3DFACE");
      w.p(8, layer);
      const codes = [10, 11, 12, 13];
      const codesY = [20, 21, 22, 23];
      const codesZ = [30, 31, 32, 33];
      for (let i = 0; i < 3; i++) {
        const p = ep(tri[i]);
        w.p(codes[i], p[0]);
        w.p(codesY[i], p[1]);
        w.p(codesZ[i], p[2]);
      }
      const p2 = ep(tri[2]);
      w.p(codes[3], p2[0]);
      w.p(codesY[3], p2[1]);
      w.p(codesZ[3], p2[2]);
    }
  }

  for (const a of annArr) {
    const anyA = a as any;
    const layer = String(anyA.layer ?? "0");
    if (hidden.has(layer)) continue;
    const type = a.kind === "text" || a.kind === "dot" ? a.kind : anyA.type;
    const rawP = toP3(anyA.insertion ?? anyA.position ?? anyA.pos ?? [0, 0, 0]);
    const p = ep(rawP);
    if (type === "text") {
      const value = String(anyA.value ?? anyA.text ?? "");
      if(a.kind==="text" && a.textStyle){
        const style=normalizeTextStyle(a.textStyle);
        const plane=isCPlaneState(a.plane)?normalizeCPlane(a.plane):undefined;
        const col=style.horizontal==="left"?1:style.horizontal==="center"?2:3;
        const row=style.vertical==="top"?0:style.vertical==="middle"?1:2;
        w.p(0,"MTEXT");w.p(100,"AcDbEntity");w.p(8,layer);w.p(100,"AcDbMText");
        w.p(10,p[0]);w.p(20,p[1]);w.p(30,p[2]);w.p(40,a.height*scale);
        w.p(71,row*3+col);w.p(72,1);
        if(plane){
          const n=cplaneZAxis(plane);
          w.p(11,plane.xAxis[0]);w.p(21,plane.xAxis[1]);w.p(31,plane.xAxis[2]);
          w.p(210,n[0]);w.p(220,n[1]);w.p(230,n[2]);
        }
        const family=style.font.replace(/[\\;|{}\r\n]/g,"");
        const escaped=value.replace(/[\\{}]/g,character=>"\\"+character).replace(/\r\n?|\n/g,"\\P");
        const formatted="\\f"+(family||"Arial")+"|b"+Number(style.bold)+"|i"+Number(style.italic)+";"+escaped;
        const chars=Array.from(formatted);
        while(chars.length>250)w.p(3,chars.splice(0,250).join(""));
        w.p(1,chars.join(""));
        continue;
      }
      const multiline = /[\r\n]/.test(value);
      w.p(0, multiline ? "MTEXT" : "TEXT");
      if (multiline) w.p(100, "AcDbEntity");
      w.p(8, layer);
      if (multiline) w.p(100, "AcDbMText");
      w.p(10, p[0]); w.p(20, p[1]); w.p(30, p[2]);
      w.p(40, num(anyA.height ?? anyA.size ?? 2.5, 2.5) * scale);
      w.p(1, value.replace(/\r\n?|\n/g, "\\P"));
      w.p(50, num(anyA.rotation ?? 0));
    } else if (type === "dot") {
      w.p(0, "POINT");
      w.p(8, layer);
      w.p(10, p[0]); w.p(20, p[1]); w.p(30, p[2]);
    } else if (type === "dim_linear" || type === "dim_aligned" || type === "leader") {
      const end = toP3(anyA.end ?? anyA.endPoint ?? anyA.target ?? [rawP[0] + 1, rawP[1], rawP[2]]);
      const e2 = ep(end);
      w.p(0, "LINE");
      w.p(8, layer);
      w.p(10, p[0]); w.p(20, p[1]); w.p(30, p[2]);
      w.p(11, e2[0]); w.p(21, e2[1]); w.p(31, e2[2]);
    }
  }

  w.p(0, "ENDSEC");
  w.p(0, "EOF");
  // Downloads are UTF-8. R2007 signals that encoding; preserve R2000 for ASCII.
  if (w.out.some(value => /[^\x00-\x7f]/.test(value))) w.out[versionIndex] = "AC1021";
  return w.out.join("\n") + "\n";
}

/* ============================================================
 * 6. Layer selection / isolation helpers
 * ============================================================ */

export function selectIdsByLayer(
  layerName: string,
  meshes: TriMeshData[],
  curves: CurveData[],
): { meshIds: string[]; curveIds: string[] } {
  const meshIds: string[] = [];
  const curveIds: string[] = [];
  const target = String(layerName ?? "").toLowerCase();
  for (const m of meshes ?? []) if (String((m as any).layer ?? "0").toLowerCase() === target) meshIds.push(String((m as any).id ?? ""));
  for (const c of curves ?? []) if (String((c as any).layer ?? "0").toLowerCase() === target) curveIds.push(String((c as any).id ?? ""));
  return { meshIds, curveIds };
}

export { computeLayerIsolation } from "./layerIsolation";

/* ============================================================
 * 6b. Rust Tauri bridge (with pure-TS fallback)
 * ============================================================ */

export async function resolveTauriCadImport(dxfText: string, options?: CadImportOptions): Promise<CadSceneImportResult> {
  const g: any = typeof globalThis !== "undefined" ? globalThis : {};
  const win: any = g.window;
  const internals = (win && win.__TAURI_INTERNALS__) || g.__TAURI_INTERNALS__;
  const invoke = internals && (internals.invoke || (internals as any).tauri?.invoke);
  if (typeof invoke === "function") {
    try {
      const result = await invoke("cad_import_dxf", { dxfText, options });
      if (result && Array.isArray((result as any).curves) && Array.isArray((result as any).meshes)) {
        return result as CadSceneImportResult;
      }
    } catch {
      // Fall through to pure-TS parser on any IPC error.
    }
  }
  const doc = parseDxfText(dxfText);
  return cadDocumentToScene(doc, options);
}

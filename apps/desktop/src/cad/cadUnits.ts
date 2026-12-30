// CAD source units and bounds classification; no DXF reader or geometry dependencies.
export function num(v: unknown, def = 0): number {
  const fallback = Number.isFinite(def) ? def : 0;
  const n = typeof v === "number" ? v : parseFloat(String(v ?? ""));
  return Number.isFinite(n) ? n : fallback;
}

export type CadUnitCode = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7;

const US_SURVEY_FOOT_METERS = 1200 / 3937;

const INSUNITS_METERS: Record<number, number> = {
  0: 1, // unitless -> treat as meters (default)
  1: 0.0254, // inches
  2: 0.3048, // feet
  3: 1609.344, // miles
  4: 0.001, // millimeters
  5: 0.01, // centimeters
  6: 1, // meters
  7: 1000, // kilometers
  8: 2.54e-8, // microinches
  9: 2.54e-5, // mils
  10: 0.9144, // yards
  11: 1e-10, // angstroms
  12: 1e-9, // nanometers
  13: 1e-6, // microns
  14: 0.1, // decimeters
  15: 10, // decameters
  16: 100, // hectometers
  17: 1e9, // gigameters
  18: 149597870700, // astronomical units
  19: 9.4607304725808e15, // light years
  20: 3.085677581491367e16, // parsecs
  21: US_SURVEY_FOOT_METERS,
  22: US_SURVEY_FOOT_METERS / 12,
  23: US_SURVEY_FOOT_METERS * 3,
  24: US_SURVEY_FOOT_METERS * 5280,
};

export function insunitsToMeters(code: number): number {
  const factor = INSUNITS_METERS[Math.round(num(code))];
  return Number.isFinite(factor) && (factor as number) > 0 ? (factor as number) : 1;
}

export function insunitsLabel(code: number): string {
  const labels: Record<number, string> = {
    0: "Unitless",
    1: "Inches",
    2: "Feet",
    3: "Miles",
    4: "Millimeters",
    5: "Centimeters",
    6: "Meters",
    7: "Kilometers",
    8: "Microinches",
    9: "Mils",
    10: "Yards",
    11: "Angstroms",
    12: "Nanometers",
    13: "Microns",
    14: "Decimeters",
    15: "Decameters",
    16: "Hectometers",
    17: "Gigameters",
    18: "Astronomical units",
    19: "Light years",
    20: "Parsecs",
    21: "US survey feet",
    22: "US survey inches",
    23: "US survey yards",
    24: "US survey miles",
  };
  const label = labels[Math.round(num(code))];
  return typeof label === "string" && label.length > 0 ? label : "Unitless";
}

// Source bounds and originOffset stay in drawing units. Only the picker
// heuristic compares their XY centre with a physical distance in metres.
export function largeCadCoordinates({min, max, valid}: { min: readonly [number, number, number]; max: readonly [number, number, number]; valid: boolean }, metresPerUnit: number) {
  if (!valid) return false;
  if (!Array.isArray(min) || !Array.isArray(max) || min.length < 2 || max.length < 2) return false;
  if (!min.every(Number.isFinite) || !max.every(Number.isFinite)) return false;
  if (!Number.isFinite(metresPerUnit) || metresPerUnit <= 0) return false;
  const cx = (min[0] + max[0]) / 2;
  const cy = (min[1] + max[1]) / 2;
  const value = Math.max(Math.abs(cx), Math.abs(cy)) * metresPerUnit;
  return Number.isFinite(value) && value > 10_000;
}

export interface AutoUnitResolution {
  scale: number;
  unitCode: number;
  labelEn: string;
  labelZh: string;
  inferred: boolean;
  reasonZh?: string;
  reasonEn?: string;
}

const UNIT_LABEL_ZH: Record<number, string> = {
  0: "无单位",
  1: "英寸 (in)",
  2: "英尺 (ft)",
  3: "英里 (mi)",
  4: "毫米 (mm)",
  5: "厘米 (cm)",
  6: "米 (m)",
  7: "千米 (km)",
  21: "美制测量英尺",
};

function unitLabelZh(code: number): string {
  return UNIT_LABEL_ZH[Math.round(num(code))] ?? insunitsLabel(code);
}

/**
 * Resolve the best unit-to-meters scale for a CAD document without blocking import.
 * Uses declared `$INSUNITS` when present and valid; otherwise infers the most likely
 * unit from `$DIMLFAC`/`$DIMPOST`, `$MEASUREMENT`, coordinate span, and text height.
 */
export function resolveCadAutoUnit(doc: {
  insunits: number;
  unitLabel: string;
  invalidUnitDeclaration?: boolean;
  dimScaleFactor?: number;
  dimPost?: string;
  measurement?: number;
  bounds: { min: readonly [number, number, number]; max: readonly [number, number, number]; valid: boolean };
  entities?: readonly { kind: string; height?: number }[];
}): AutoUnitResolution {
  const code = Math.round(num((doc as { insunits?: unknown })?.insunits));
  const declaredLabel = insunitsLabel(code);
  const invalidUnitDeclaration = (doc as { invalidUnitDeclaration?: unknown }).invalidUnitDeclaration === true;
  if (code > 0 && !invalidUnitDeclaration && declaredLabel !== "Unitless") {
    return {
      scale: insunitsToMeters(code),
      unitCode: code,
      labelEn: declaredLabel,
      labelZh: unitLabelZh(code),
      inferred: false,
    };
  }

  // Signal 1 & 2: dimension scale factor paired with metric suffix or measurement.
  const dimLfac = (doc as { dimScaleFactor?: unknown }).dimScaleFactor;
  const dimPostRaw = (doc as { dimPost?: unknown }).dimPost;
  const dimPost = typeof dimPostRaw === "string" ? dimPostRaw : "";
  const measurement = (doc as { measurement?: unknown }).measurement;
  if (typeof dimLfac === "number" && Number.isFinite(dimLfac)) {
    if (dimLfac >= 0.0009 && dimLfac <= 0.0011 && (/m/i.test(dimPost) || measurement !== 0)) {
      return {
        scale: 0.001,
        unitCode: 4,
        labelEn: "Millimeters",
        labelZh: "毫米 (mm)",
        inferred: true,
        reasonZh: "按标注比例 ($DIMLFAC=0.001) 自动识别为毫米",
        reasonEn: "Inferred millimeters from dimension scale ($DIMLFAC=0.001)",
      };
    }
    if (dimLfac >= 0.009 && dimLfac <= 0.011 && /m/i.test(dimPost)) {
      return {
        scale: 0.01,
        unitCode: 5,
        labelEn: "Centimeters",
        labelZh: "厘米 (cm)",
        inferred: true,
        reasonZh: "按标注比例 ($DIMLFAC=0.01) 自动识别为厘米",
        reasonEn: "Inferred centimeters from dimension scale ($DIMLFAC=0.01)",
      };
    }
  }

  // Signal 3: coordinate span, coordinate magnitude, and median text height.
  const bounds = (doc as { bounds?: { min?: readonly [number, number, number]; max?: readonly [number, number, number]; valid?: boolean } }).bounds;
  const min = bounds?.min ?? [0, 0, 0];
  const max = bounds?.max ?? [0, 0, 0];
  const valid = bounds?.valid === true && Array.isArray(min) && Array.isArray(max) && min.every(Number.isFinite) && max.every(Number.isFinite);
  const maxSpan = valid ? Math.max(Math.abs(max[0] - min[0]), Math.abs(max[1] - min[1])) : 0;
  const maxCoord = valid
    ? Math.max(Math.abs(min[0]), Math.abs(max[0]), Math.abs(min[1]), Math.abs(max[1]))
    : 0;
  const textHeights: number[] = [];
  const entities = Array.isArray((doc as { entities?: unknown }).entities) ? (doc as { entities: readonly { kind: string; height?: number }[] }).entities : [];
  if (entities.length) {
    for (const e of entities) {
      if ((e.kind === "TEXT" || e.kind === "MTEXT") && typeof e.height === "number" && e.height > 0 && Number.isFinite(e.height)) {
        textHeights.push(e.height);
        if (textHeights.length >= 256) break;
      }
    }
  }
  let medianTextH = 0;
  if (textHeights.length > 0) {
    textHeights.sort((a, b) => a - b);
    medianTextH = textHeights[Math.floor(textHeights.length / 2)] ?? 0;
  }

  if (measurement === 0) {
    if (maxSpan >= 2000 || medianTextH >= 4) {
      return {
        scale: 0.0254,
        unitCode: 1,
        labelEn: "Inches",
        labelZh: "英寸 (in)",
        inferred: true,
        reasonZh: "原图未声明单位，按英制尺寸自动识别为英寸",
        reasonEn: "Unitless imperial drawing; inferred inches",
      };
    }
    return {
      scale: 0.3048,
      unitCode: 2,
      labelEn: "Feet",
      labelZh: "英尺 (ft)",
      inferred: true,
      reasonZh: "原图未声明单位，按英制尺寸自动识别为英尺",
      reasonEn: "Unitless imperial drawing; inferred feet",
    };
  }

  if (maxSpan >= 500 || maxCoord >= 5000 || medianTextH >= 20) {
    return {
      scale: 0.001,
      unitCode: 4,
      labelEn: "Millimeters",
      labelZh: "毫米 (mm)",
      inferred: true,
      reasonZh: "原图未声明单位，按坐标与字高自动换算为毫米 → 米",
      reasonEn: "Unitless drawing; inferred millimeters from extent/text size",
    };
  }

  return {
    scale: 1,
    unitCode: 6,
    labelEn: "Meters",
    labelZh: "米 (m)",
    inferred: true,
    reasonZh: "原图未声明单位，默认按米导入",
    reasonEn: "Unitless drawing; defaulting to meters",
  };
}

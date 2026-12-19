// CAD source units and bounds classification; no DXF reader or geometry dependencies.
export function num(v: unknown, def = 0): number {
  const n = typeof v === "number" ? v : parseFloat(String(v ?? ""));
  return Number.isFinite(n) ? n : def;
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
  return INSUNITS_METERS[Math.round(num(code))] ?? 1;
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
  return labels[Math.round(num(code))] ?? "Unitless";
}

// Source bounds and originOffset stay in drawing units. Only the picker
// heuristic compares their XY centre with a physical distance in metres.
export function largeCadCoordinates({min, max, valid}: { min: readonly [number, number, number]; max: readonly [number, number, number]; valid: boolean }, metresPerUnit: number) {
  if (!valid) return false;
  const cx = (min[0] + max[0]) / 2;
  const cy = (min[1] + max[1]) / 2;
  return Math.max(Math.abs(cx), Math.abs(cy)) * metresPerUnit > 10_000;
}

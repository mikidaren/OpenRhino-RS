/**
 * Dimension-aware formatting for measurements stored in metres.
 *
 * The DXF adapter and takeoff store metres (m for length, m² for area,
 * m³ for volume). Converting to a display unit must therefore scale by
 * the unit factor raised to the measurement's power: e.g. 1 m² is
 * 10,000 cm² and 1,000,000 mm², and 1 m³ is 1,000,000,000 mm³.
 * Display-unit factors mirror core/takeoffCsv.ts (UNIT_TO_DISPLAY):
 * ft and in are defined by their exact metre equivalents
 * (1 ft = 0.3048 m, 1 in = 0.0254 m).
 */
import type { RhinoUnitSystem } from '../types/blueprint';

export type MeasurementUnit = RhinoUnitSystem;

/** Display units per metre (not metres per unit): 1 m = 100 cm = 1000 mm. */
const UNITS_PER_METRE: Record<RhinoUnitSystem, number> = {
  m: 1,
  mm: 1000,
  cm: 100,
  ft: 1 / 0.3048,
  in: 1 / 0.0254,
};

function resolveUnit(unit: unknown): RhinoUnitSystem {
  const normalized = typeof unit === 'string' ? unit.trim().toLowerCase() : '';
  return normalized === 'mm' || normalized === 'cm' || normalized === 'ft' || normalized === 'in'
    ? (normalized as RhinoUnitSystem)
    : 'm';
}

/** Parse a direct length to internal metres. An explicit suffix overrides the document unit. */
export function parseModelLength(text: unknown, unit: RhinoUnitSystem = 'm'): number | null {
  if (typeof text !== 'string') return null;
  const trimmed = text.trim();
  if (!trimmed) return null;
  const match = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)\s*(mm|cm|m|ft|in)?$/i.exec(trimmed);
  if (!match || match[1] === undefined) return null;
  const suffix = match[2] ? match[2].toLowerCase() : undefined;
  const inputUnit = resolveUnit(suffix ?? unit);
  const value = Number(match[1]) / UNITS_PER_METRE[inputUnit];
  return Number.isFinite(value) ? value : null;
}

/** Format a converted value, preserving small values instead of rounding to 2 decimals. */
function formatConvertedValue(value: number): string {
  // Never render a non-finite value as zero: propagate NaN/Infinity.
  if (!Number.isFinite(value)) return String(value);
  if (value === 0) return '0';
  // 12 significant digits: enough for small values (where a fixed
  // 2-decimal format would collapse to 0.00) while trimming float noise
  // beyond that precision (e.g. 0.29 m -> 290 mm, not 289.999... mm).
  const text = value.toPrecision(12);
  if (text.includes('e')) {
    const [mantissa, exponent] = text.split('e');
    const trimmed = mantissa.includes('.') ? mantissa.replace(/\.?0+$/, '') : mantissa;
    return `${trimmed}e${exponent}`;
  }
  return text.includes('.') ? text.replace(/\.?0+$/, '') : text;
}

/**
 * Format `valueMetres` (a length in metres, area in m², or volume in m³,
 * according to `power`) in the requested display unit.
 */
export function formatMeasurement(
  valueMetres: number,
  power: 1 | 2 | 3,
  unit: RhinoUnitSystem = 'm',
): string {
  const safeUnit = resolveUnit(unit);
  const converted = valueMetres * (UNITS_PER_METRE[safeUnit] ** power);
  const suffix = power === 1 ? safeUnit : `${safeUnit}${power === 2 ? '²' : '³'}`;
  return `${formatConvertedValue(converted)} ${suffix}`;
}

/** Convert only the rendered readout; the cursor and modeling state remain in metres. */
export function formatStatusCoordinate(valueMetres: number, unit: RhinoUnitSystem): string {
  const value = valueMetres * UNITS_PER_METRE[resolveUnit(unit)];
  if (!Number.isFinite(value)) return "—";
  const rounded = value.toFixed(2);
  return rounded === "-0.00" ? "0.00" : rounded;
}

/**
 * Format a coordinate triple stored in metres in the display unit, so
 * coordinates are never shown in raw metres alongside converted lengths.
 */
export function formatCoordinateTriple(
  point: readonly number[],
  unit: RhinoUnitSystem = 'm',
): string {
  const safeUnit = resolveUnit(unit);
  const x = point[0] as number;
  const y = point[1] as number;
  const z = point[2] as number;
  return (
    `(${formatMeasurement(x, 1, safeUnit)}, ` +
    `${formatMeasurement(y, 1, safeUnit)}, ${formatMeasurement(z, 1, safeUnit)})`
  );
}

/** Alias for {@link formatCoordinateTriple}. */
export const formatPoint = formatCoordinateTriple;

/** Alias for {@link formatCoordinateTriple}. */
export const formatCoordinates = formatCoordinateTriple;

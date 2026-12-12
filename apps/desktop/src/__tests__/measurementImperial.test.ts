import { describe, expect, it } from 'vitest';
import { formatMeasurement } from '../core/measurement';

type ImperialCase = {
  label: string;
  metres: number;
  power: 1 | 2 | 3;
  unit: 'ft' | 'in';
  expected: number;
};

const cases: ImperialCase[] = [
  { label: '1 ft', metres: 0.3048, power: 1, unit: 'ft', expected: 1 },
  { label: '1 in', metres: 0.0254, power: 1, unit: 'in', expected: 1 },
  { label: '1 ft squared', metres: 0.3048 ** 2, power: 2, unit: 'ft', expected: 1 },
  { label: '1 in squared', metres: 0.0254 ** 2, power: 2, unit: 'in', expected: 1 },
  { label: '1 ft cubed', metres: 0.3048 ** 3, power: 3, unit: 'ft', expected: 1 },
  { label: '1 in cubed', metres: 0.0254 ** 3, power: 3, unit: 'in', expected: 1 },
  { label: '-1 ft', metres: -0.3048, power: 1, unit: 'ft', expected: -1 },
];

/**
 * Extracts the numeric prefix so tests assert the value and suffix
 * without coupling to decimal places, grouping separators, or spacing.
 */
function parseMeasurement(result: string): { value: number; suffix: string } {
  const normalised = result.replace(/−/g, '-').replace(/ /g, ' ');
  const match = normalised.match(
    /^\s*([+-]?(?:\d[\d,]*(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)\s*(.*?)\s*$/,
  );

  if (!match) {
    throw new Error(`Expected a leading number in measurement: ${JSON.stringify(result)}`);
  }

  return {
    value: Number(match[1].replace(/,/g, '')),
    suffix: match[2].toLowerCase(),
  };
}

function expectSuffix(suffix: string, unit: 'ft' | 'in', power: 1 | 2 | 3): void {
  expect(suffix.length).toBeGreaterThan(0);

  if (unit === 'ft') {
    expect(suffix).toMatch(/ft|feet|foot/);
  } else {
    expect(suffix).toMatch(/inch(?:es)?\b|in\b|in[²³23^]/);
  }

  if (power === 1) {
    expect(suffix).not.toMatch(/²|³|square|cubic|\bsq\b|\bcu\b|\^?[23](?![0-9])/);
  } else if (power === 2) {
    expect(suffix).toMatch(/²|square|\bsq\b|\^?2(?![0-9])/);
  } else {
    expect(suffix).toMatch(/³|cubic|\bcu\b|\^?3(?![0-9])/);
  }
}

describe('formatMeasurement (imperial)', () => {
  for (const { label, metres, power, unit, expected } of cases) {
    it(`converts ${label}`, () => {
      const result = formatMeasurement(metres, power, unit);

      expect(typeof result).toBe('string');

      const parsed = parseMeasurement(result);
      expect(parsed.value).toBeCloseTo(expected, 6);
      expectSuffix(parsed.suffix, unit, power);
    });
  }
});

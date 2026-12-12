/*
 * Independent coverage for `formatMeasurement` in `../core/measurement`.
 *
 * The input is a quantity already expressed in metres raised to the
 * requested power: a length in m, an area in m², or a volume in m³.
 * Converting the display unit must therefore scale by 1000^power for mm
 * and by 100^power for cm, not merely by the linear factor.
 *
 * These tests deliberately parse the numeric value and the physical
 * suffix instead of comparing whole strings. They do not lock in
 * whitespace, thousands separators, trailing zeros, or the exact
 * number of decimal places produced by the formatter.
 */
import { describe, expect, it } from "vitest";
import { formatMeasurement } from "../core/measurement";

type Power = 1 | 2 | 3;
type Unit = "m" | "mm" | "cm";

interface ParsedMeasurement {
  value: number;
  power: Power;
  unit: Unit;
}

function expectClose(actual: number, expected: number, label: string): void {
  const tolerance = Math.max(1e-9, Math.abs(expected) * 1e-6);
  expect(Math.abs(actual - expected), label).toBeLessThanOrEqual(tolerance);
}

/**
 * Parses outputs such as `1.00 m`, `1,000mm`, `1.00 m²`, `1 m^2`,
 * `1 sq m`, or exponent notation. The physical dimension in the suffix
 * is part of the assertion: an area rendered as plain `m`/`mm`/`cm`
 * parses as power 1 and fails the caller's expected power.
 */
function parseMeasurement(raw: string): ParsedMeasurement {
  expect(typeof raw).toBe("string");
  expect(raw.trim().length, "formatted measurement must not be empty").toBeGreaterThan(0);

  const compact = raw
    .replace(/[−–]/g, "-")
    .replace(/\s+/g, "")
    .replace(/²/g, "^2")
    .replace(/³/g, "^3")
    .toLowerCase();

  const match = compact.match(
    /^([+-]?(?:\d[\d,]*\.?\d*|\.\d+)(?:e[+-]?\d+)?)(.*)$/,
  );
  if (!match) {
    throw new Error(`Could not parse a leading number from measurement: ${JSON.stringify(raw)}`);
  }

  const value = Number((match[1] ?? "").replace(/,/g, ""));
  expect(Number.isFinite(value), `parsed value from ${JSON.stringify(raw)}`).toBe(true);

  const suffix = match[2] ?? "";

  // Recognise word forms (e.g. "sq m", "cubic metres") before removing them.
  let wordPower: Power | undefined;
  if (/square|squared|sq/.test(suffix)) {
    wordPower = 2;
  } else if (/cubic|cubed|cu/.test(suffix)) {
    wordPower = 3;
  }

  const normalizedSuffix = suffix
    .replace(/[*._]/g, "")
    .replace(/squared/g, "")
    .replace(/cubed/g, "")
    .replace(/square/g, "")
    .replace(/cubic/g, "")
    .replace(/sq/g, "")
    .replace(/cu/g, "")
    .replace(/millimetres?|millimeters?/g, "mm")
    .replace(/centimetres?|centimeters?/g, "cm")
    .replace(/metres?|meters?/g, "m");

  const suffixMatch = normalizedSuffix.match(/^(?:\^?([23]))?(mm|cm|m)(?:\^?([23]))?$/);
  if (!suffixMatch) {
    throw new Error(
      `Could not parse a recognised measurement suffix from: ${JSON.stringify(raw)}`,
    );
  }

  const digitPower = suffixMatch[3] ?? suffixMatch[1];
  const power = (digitPower ? Number(digitPower) : wordPower ?? 1) as Power;
  const unit = suffixMatch[2] as Unit;

  return { value, power, unit };
}

function expectMeasurement(
  label: string,
  raw: string,
  expectedValue: number,
  expectedPower: Power,
  expectedUnit: Unit,
): ParsedMeasurement {
  const parsed = parseMeasurement(raw);

  expect(parsed.unit, `${label}: unit in ${JSON.stringify(raw)}`).toBe(expectedUnit);
  expect(parsed.power, `${label}: power in ${JSON.stringify(raw)}`).toBe(expectedPower);

  if (expectedValue > 0) {
    expect(parsed.value, `${label}: positive value in ${JSON.stringify(raw)}`).toBeGreaterThan(0);
  } else if (expectedValue < 0) {
    expect(parsed.value, `${label}: negative value in ${JSON.stringify(raw)}`).toBeLessThan(0);
  }

  expectClose(parsed.value, expectedValue, `${label}: value in ${JSON.stringify(raw)}`);
  return parsed;
}

describe("formatMeasurement — default unit", () => {
  it("defaults to metres for length, area and volume", () => {
    const cases: ReadonlyArray<readonly [number, Power]> = [
      [2.5, 1],
      [2.5, 2],
      [2.5, 3],
    ];

    for (const [valueMetres, power] of cases) {
      const label = `default unit for ${valueMetres} at power ${power}`;
      const fromDefault = expectMeasurement(
        label,
        formatMeasurement(valueMetres, power),
        valueMetres,
        power,
        "m",
      );
      const fromExplicit = parseMeasurement(formatMeasurement(valueMetres, power, "m"));
      expect(fromExplicit.unit, `${label}: explicit m unit`).toBe(fromDefault.unit);
      expect(fromExplicit.power, `${label}: explicit m power`).toBe(fromDefault.power);
      expectClose(fromExplicit.value, fromDefault.value, `${label}: explicit m value`);
    }
  });
});

describe("formatMeasurement — physical dimensions in metres", () => {
  it("renders plain metres for power 1 and squared/cubed metres for powers 2 and 3", () => {
    expectMeasurement("metre length", formatMeasurement(4.5, 1, "m"), 4.5, 1, "m");
    expectMeasurement("metre area", formatMeasurement(4.5, 2, "m"), 4.5, 2, "m");
    expectMeasurement("metre volume", formatMeasurement(4.5, 3, "m"), 4.5, 3, "m");
  });

  it("keeps the correct dimension suffix for zero in every unit and power", () => {
    const units: ReadonlyArray<Unit> = ["m", "cm", "mm"];
    const powers: ReadonlyArray<Power> = [1, 2, 3];

    for (const unit of units) {
      for (const power of powers) {
        expectMeasurement(
          `zero ${unit} power ${power}`,
          formatMeasurement(0, power, unit),
          0,
          power,
          unit,
        );
      }
    }
  });
});

describe("formatMeasurement — realistic 1 m cube", () => {
  it("converts edge, face area and volume of a 1 m cube into m, cm and mm", () => {
    const edgeMetres = 1;
    const faceAreaSquareMetres = edgeMetres * edgeMetres;
    const volumeCubicMetres = faceAreaSquareMetres * edgeMetres;

    const cases: ReadonlyArray<{
      unit: Unit;
      length: number;
      area: number;
      volume: number;
    }> = [
      { unit: "m", length: 1, area: 1, volume: 1 },
      { unit: "cm", length: 100, area: 10_000, volume: 1_000_000 },
      { unit: "mm", length: 1_000, area: 1_000_000, volume: 1_000_000_000 },
    ];

    for (const { unit, length, area, volume } of cases) {
      expectMeasurement(
        `1 m cube edge in ${unit}`,
        formatMeasurement(edgeMetres, 1, unit),
        length,
        1,
        unit,
      );
      expectMeasurement(
        `1 m cube face area in ${unit}`,
        formatMeasurement(faceAreaSquareMetres, 2, unit),
        area,
        2,
        unit,
      );
      expectMeasurement(
        `1 m cube volume in ${unit}`,
        formatMeasurement(volumeCubicMetres, 3, unit),
        volume,
        3,
        unit,
      );
    }
  });

  it("converts a realistic room's length, footprint and volume", () => {
    const widthMetres = 4.5;
    const depthMetres = 3.2;
    const heightMetres = 2.7;
    const footprintSquareMetres = widthMetres * depthMetres;
    const volumeCubicMetres = footprintSquareMetres * heightMetres;

    // m: 4.5 / 14.4 / 38.88; cm scales by 100^power; mm by 1000^power.
    const cases: ReadonlyArray<{
      unit: Unit;
      length: number;
      area: number;
      volume: number;
    }> = [
      { unit: "m", length: 4.5, area: 14.4, volume: 38.88 },
      { unit: "cm", length: 450, area: 144_000, volume: 38_880_000 },
      { unit: "mm", length: 4_500, area: 14_400_000, volume: 38_880_000_000 },
    ];

    for (const { unit, length, area, volume } of cases) {
      expectMeasurement(
        `room width in ${unit}`,
        formatMeasurement(widthMetres, 1, unit),
        length,
        1,
        unit,
      );
      expectMeasurement(
        `room footprint in ${unit}`,
        formatMeasurement(footprintSquareMetres, 2, unit),
        area,
        2,
        unit,
      );
      expectMeasurement(
        `room volume in ${unit}`,
        formatMeasurement(volumeCubicMetres, 3, unit),
        volume,
        3,
        unit,
      );
    }
  });
});

describe("formatMeasurement — millimetre and centimetre powers", () => {
  it("scales millimetres by 1000^power", () => {
    const cases: ReadonlyArray<readonly [number, Power, number]> = [
      [1.5, 1, 1_500],
      [1.5, 2, 1_500_000],
      [1.5, 3, 1_500_000_000],
      [0.25, 1, 250],
      [0.25, 2, 250_000],
      [0.25, 3, 250_000_000],
      [2, 1, 2_000],
      [2, 2, 2_000_000],
      [2, 3, 2_000_000_000],
    ];

    for (const [valueMetres, power, expected] of cases) {
      expectMeasurement(
        `${valueMetres} at power ${power} in mm`,
        formatMeasurement(valueMetres, power, "mm"),
        expected,
        power,
        "mm",
      );
    }
  });

  it("scales centimetres by 100^power", () => {
    const cases: ReadonlyArray<readonly [number, Power, number]> = [
      [1.5, 1, 150],
      [1.5, 2, 15_000],
      [1.5, 3, 1_500_000],
      [0.25, 1, 25],
      [0.25, 2, 2_500],
      [0.25, 3, 250_000],
      [2, 1, 200],
      [2, 2, 20_000],
      [2, 3, 2_000_000],
    ];

    for (const [valueMetres, power, expected] of cases) {
      expectMeasurement(
        `${valueMetres} at power ${power} in cm`,
        formatMeasurement(valueMetres, power, "cm"),
        expected,
        power,
        "cm",
      );
    }
  });

  it("keeps cross-unit ratios at 1000^power (m to mm) and 100^power (m to cm)", () => {
    const powers: ReadonlyArray<Power> = [1, 2, 3];

    for (const power of powers) {
      const metres = parseMeasurement(formatMeasurement(2.5, power, "m"));
      const centimetres = parseMeasurement(formatMeasurement(2.5, power, "cm"));
      const millimetres = parseMeasurement(formatMeasurement(2.5, power, "mm"));

      expectClose(
        centimetres.value / metres.value,
        100 ** power,
        `power ${power}: cm/m ratio`,
      );
      expectClose(
        millimetres.value / centimetres.value,
        10 ** power,
        `power ${power}: mm/cm ratio`,
      );
      expectClose(
        millimetres.value / metres.value,
        1000 ** power,
        `power ${power}: mm/m ratio`,
      );
    }
  });
});

describe("formatMeasurement — sign", () => {
  it("preserves the sign of negative lengths, areas and volumes", () => {
    const cases: ReadonlyArray<readonly [number, Power, Unit, number]> = [
      [-2.5, 1, "m", -2.5],
      [-2.5, 1, "mm", -2_500],
      [-2.5, 2, "cm", -25_000],
      [-2.5, 3, "mm", -2_500_000_000],
      [-0.5, 2, "m", -0.5],
      [-0.5, 3, "m", -0.5],
      [-0.001, 1, "mm", -1],
    ];

    for (const [valueMetres, power, unit, expected] of cases) {
      expectMeasurement(
        `${valueMetres} at power ${power} in ${unit}`,
        formatMeasurement(valueMetres, power, unit),
        expected,
        power,
        unit,
      );
    }
  });

  it("does not turn positive values negative or drop a negative sign in any unit", () => {
    const units: ReadonlyArray<Unit> = ["m", "cm", "mm"];
    const powers: ReadonlyArray<Power> = [1, 2, 3];

    for (const unit of units) {
      for (const power of powers) {
        const positive = parseMeasurement(formatMeasurement(1.5, power, unit));
        const negative = parseMeasurement(formatMeasurement(-1.5, power, unit));

        expect(positive.value, `positive 1.5 power ${power} in ${unit}`).toBeGreaterThan(0);
        expect(negative.value, `negative -1.5 power ${power} in ${unit}`).toBeLessThan(0);
        expectClose(
          negative.value,
          -positive.value,
          `sign symmetry for power ${power} in ${unit}`,
        );
      }
    }
  });
});

describe("formatMeasurement — small values", () => {
  it("does not round small quantities to zero when expressed in mm or cm", () => {
    const cases: ReadonlyArray<readonly [number, Power, Unit, number]> = [
      // One millimetre / square millimetre / cubic millimetre, in SI inputs.
      [0.001, 1, "mm", 1],
      [1e-6, 2, "mm", 1],
      [1e-9, 3, "mm", 1],
      // One centimetre / square centimetre / cubic centimetre, in SI inputs.
      [0.01, 1, "cm", 1],
      [0.0001, 2, "cm", 1],
      [1e-6, 3, "cm", 1],
      // Half a displayed unit at each power, still cleanly representable.
      [0.0005, 1, "mm", 0.5],
      [5e-7, 2, "mm", 0.5],
      [5e-10, 3, "mm", 0.5],
      [0.005, 1, "cm", 0.5],
      [5e-5, 2, "cm", 0.5],
      [5e-7, 3, "cm", 0.5],
    ];

    for (const [valueMetres, power, unit, expected] of cases) {
      const parsed = expectMeasurement(
        `${valueMetres} at power ${power} in ${unit}`,
        formatMeasurement(valueMetres, power, unit),
        expected,
        power,
        unit,
      );
      expect(parsed.value, `${valueMetres} at power ${power} in ${unit}: non-zero`).not.toBe(0);
    }
  });

  it("renders small metre quantities that are exact at displayed precision", () => {
    const cases: ReadonlyArray<readonly [number, Power, number]> = [
      [0.01, 1, 0.01],
      [0.02, 2, 0.02],
      [0.03, 3, 0.03],
      [0.1, 1, 0.1],
      [0.12, 2, 0.12],
      [0.25, 3, 0.25],
    ];

    for (const [valueMetres, power, expected] of cases) {
      expectMeasurement(
        `small ${valueMetres} at power ${power} in m`,
        formatMeasurement(valueMetres, power, "m"),
        expected,
        power,
        "m",
      );
    }
  });
});

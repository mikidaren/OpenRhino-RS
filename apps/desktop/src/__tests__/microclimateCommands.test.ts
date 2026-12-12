import { describe, expect, it } from "vitest";
import { runMicroclimateCommand } from "../plugins/microclimateCommands";

type MicroclimateResult = NonNullable<ReturnType<typeof runMicroclimateCommand>>;

const optNumFrom =
  (values: Readonly<Record<string, number>>) =>
  (aliases: string[], fallback: number): number => {
    for (const [name, value] of Object.entries(values)) {
      if (aliases.includes(name)) {
        return value;
      }
    }
    return fallback;
  };

const unwrap = (
  result: ReturnType<typeof runMicroclimateCommand>,
): MicroclimateResult => {
  if (result === null) {
    throw new Error("Expected a microclimate command result.");
  }
  return result;
};

const run = (
  cmd: string,
  values: Readonly<Record<string, number>> = {},
): MicroclimateResult =>
  unwrap(runMicroclimateCommand(cmd, true, optNumFrom(values)));

const metricValue = (message: string, pattern: RegExp): number => {
  const match = pattern.exec(message);
  if (match === null) {
    throw new Error(`Missing metric in message: ${message}`);
  }
  const [, raw] = match;
  if (raw === undefined) {
    throw new Error(`Missing metric in message: ${message}`);
  }
  return Number(raw);
};

describe("runMicroclimateCommand", () => {
  it("generates SolarRadiation heatmap geometry", () => {
    const result = run("SolarRadiation");
    expect(result.disabled).toBe(false);
    expect(result.meshes).toHaveLength(1);
    expect(result.curves).toEqual([]);
    expect(result.message).toContain("SolarRadiation:");
    expect(result.message).toContain("20x16 grid");
    expect(result.message).toContain("kWh/m2/year");
    expect(result.meshes.every((mesh) => Object.keys(mesh).length > 0)).toBe(true);
  });

  it("generates WindCanyon heatmap, streamlines mesh, and curves", () => {
    const result = run("WindCanyon");
    expect(result.disabled).toBe(false);
    expect(result.meshes).toHaveLength(2);
    expect(result.curves.length).toBeGreaterThan(0);
    expect(result.curves.every((curve) => Object.keys(curve).length > 0)).toBe(true);
    expect(result.message).toContain("WindCanyon:");
    expect(result.message).toContain("20x16 grid");
    expect(result.message).toContain("mean wind");
    expect(result.message).toContain("m/s");
  });

  it("generates SolarCourtyard meshes", () => {
    const result = run("SolarCourtyard");
    expect(result.disabled).toBe(false);
    expect(result.meshes).toHaveLength(2);
    expect(result.curves).toEqual([]);
    expect(result.meshes.every((mesh) => Object.keys(mesh).length > 0)).toBe(true);
    expect(result.message).toContain("SolarCourtyard:");
    expect(result.message).toContain("achieved FAR");
    expect(result.message).toContain("PV yield");
    expect(result.message).toContain("MWh/year");
  });

  it("produces distinct outputs for the three commands", () => {
    const solar = run("solarradiation");
    const wind = run("windcanyon");
    const courtyard = run("solarcourtyard");
    const results = [solar, wind, courtyard];
    expect(new Set(results.map((result) => result.message)).size).toBe(3);
    expect(solar.message).toContain("SolarRadiation:");
    expect(wind.message).toContain("WindCanyon:");
    expect(courtyard.message).toContain("SolarCourtyard:");
    expect(solar.meshes).toHaveLength(1);
    expect(wind.meshes).toHaveLength(2);
    expect(courtyard.meshes).toHaveLength(2);
    expect(solar.curves).toEqual([]);
    expect(wind.curves.length).toBeGreaterThan(0);
    expect(courtyard.curves).toEqual([]);
  });

  it("reflects SolarRadiation grid options in the message and geometry size", () => {
    const small = run("solarradiation", { Cols: 8, Rows: 5 });
    const large = run("solarradiation", { Cols: 20, Rows: 16 });
    expect(small.message).toContain("8x5 grid");
    expect(large.message).toContain("20x16 grid");
    expect(JSON.stringify(large.meshes).length).toBeGreaterThan(
      JSON.stringify(small.meshes).length,
    );
  });

  it("reflects WindCanyon grid options in the message", () => {
    const result = run("windcanyon", { Cols: 12, Rows: 7 });
    expect(result.message).toContain("12x7 grid");
  });

  it("varies SolarRadiation mean solar metric with latitude", () => {
    const equatorial = run("solarradiation", { Latitude: 0 });
    const polar = run("solarradiation", { Latitude: 70 });
    const pattern = /mean ([0-9.]+) kWh\/m2\/year/;
    expect(metricValue(equatorial.message, pattern)).toBeGreaterThan(
      metricValue(polar.message, pattern),
    );
  });

  it("varies WindCanyon mean wind metric with wind speed", () => {
    const calm = run("windcanyon", { WindSpeed: 1.5 });
    const strong = run("windcanyon", { WindSpeed: 12 });
    const pattern = /mean wind ([0-9.]+) m\/s/;
    expect(metricValue(strong.message, pattern)).toBeGreaterThan(
      metricValue(calm.message, pattern),
    );
  });

  it("varies SolarCourtyard achieved FAR metric with target FAR", () => {
    const low = run("solarcourtyard", { Far: 1.2 });
    const high = run("solarcourtyard", { Far: 4 });
    const pattern = /achieved FAR ([0-9.]+)/;
    expect(metricValue(high.message, pattern)).toBeGreaterThan(
      metricValue(low.message, pattern),
    );
  });

  it("reports disabled state for all three commands without geometry", () => {
    const cases: ReadonlyArray<readonly [string, string]> = [
      ["solarradiation", "SolarRadiation"],
      ["windcanyon", "WindCanyon"],
      ["solarcourtyard", "SolarCourtyard"],
    ];
    for (const [cmd, canonical] of cases) {
      const result = unwrap(runMicroclimateCommand(cmd, false, optNumFrom({})));
      expect(result.disabled).toBe(true);
      expect(result.meshes).toEqual([]);
      expect(result.curves).toEqual([]);
      expect(result.message).toBe(
        `${canonical} is disabled; no geometry generated.`,
      );
    }
  });

  it("refuses unrelated command names", () => {
    expect(runMicroclimateCommand("unknown", true, optNumFrom({}))).toBeNull();
    expect(runMicroclimateCommand("solar", true, optNumFrom({}))).toBeNull();
    expect(runMicroclimateCommand("", true, optNumFrom({}))).toBeNull();
    expect(runMicroclimateCommand("windcanyon2", false, optNumFrom({}))).toBeNull();
  });
});

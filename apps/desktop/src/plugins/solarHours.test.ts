import { expect, it } from "vitest";
import { readParameters } from "./parameters";
import { solarFields, solarSchedule } from "./solarHours";

const run = (options: Record<string, string>) => solarSchedule(readParameters(solarFields, options));

it("uses the local civil dates of 300° and 270° apparent longitude", () => {
  const site = { Date: "2026-02-01", UTC: "8" };
  expect(run({ ...site, Period: "GreatCold" }).dates).toEqual(["2026-01-20"]);
  expect(run({ ...site, Period: "WinterSolstice" }).dates).toEqual(["2026-12-22"]);
  expect(run({ ...site, Period: "WinterSolstice", UTC: "0" }).dates).toEqual(["2026-12-21"]);
});

it("preserves altitude when rotating the model clockwise and samples at midpoints", () => {
  const site = { Date: "2026-03-20", Latitude: "0", Longitude: "0", UTC: "0", StepsPerHour: "1" };
  const a = run(site).schedule.weather;
  const b = run({ ...site, North: "90" }).schedule.weather;
  expect(a[6 * 4]).toBeGreaterThan(0.99);
  expect(a[12 * 4 + 2]).toBeGreaterThan(0.99);
  for (let h = 0; h < 96; h += 4) {
    expect(b[h]).toBeCloseTo(a[h+1], 6);
    expect(b[h+1]).toBeCloseTo(-a[h], 6);
    expect(b[h+2]).toBe(a[h+2]);
  }
});

it("integrates 24 h of polar daylight and excludes night even for constant forcing", () => {
  const polar = { Latitude: "90", DHI: "125" };
  expect([...run({ ...polar, Date: "2026-06-21" }).diffuse]).toEqual(Array(24).fill(0.125));
  expect([...run({ ...polar, Date: "2026-12-21" }).diffuse]).toEqual(Array(24).fill(0));
  const hourly = JSON.stringify(Array.from({ length: 24 }, (_, i) => [i*10, i*5]));
  const r = run({ ...polar, Date: "2026-06-21", Hourly: hourly });
  expect(r.diffuse[10]).toBeCloseTo(0.05);
  expect(r.schedule.weather[10*16+3]).toBe(100);
});

it("keeps leap day and conserves hourly sky energy when aggregating", () => {
  const opts = { Period: "Year", Date: "2024-05-01", StepsPerHour: "1", Cols: "1", Rows: "1" };
  const a = run(opts), b = run({ ...opts, AnnualOutput: "Hour" });
  expect(a.dates[59]).toBe("2024-02-29");
  expect(a.schedule.groupHours).toBe(8784);
  expect(b.groups).toBe(8784);
  expect(a.diffuse[0]).toBeCloseTo(b.diffuse.reduce((s, v) => s + v), 10);
});

it("rejects incomplete, invalid or oversized time grids", () => {
  for (const Hourly of ["null", "[[1,2]]", JSON.stringify(Array(24).fill([-1,0]))])
    expect(() => run({ Hourly })).toThrow();
  expect(() => run({ Date: "2026-02-29" })).toThrow();
  expect(() => run({ StepsPerHour: "2.5" })).toThrow();
  expect(() => run({ Period: "Year", AnnualOutput: "Hour" })).toThrow(/25 万/);
});

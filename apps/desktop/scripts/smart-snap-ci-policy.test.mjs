import { expect, it } from "vitest";
import { evaluateSmartSnapReport } from "./smart-snap-ci-policy.mjs";

const names = [
  "S1 offset", "S1 overlap", "S2 outside", "S2 perpendicular", "S3 pane",
  "S4 different floors", "S4 same floor", "S5 midpoint", "S5 endpoint filter",
  "S6 last", "S6 first", "S7 first", "S7 next",
];
function report(overrides = {}) {
  const rows = names.map(name => {
    const got = Object.hasOwn(overrides, name) ? overrides[name] : 1;
    return { name, got, expected: 1, pass: got === 1 };
  });
  return { rows, failures: rows.filter(row => !row.pass).map(row => row.name) };
}

it("reports only the two documented null misses as open in baseline mode", () => {
  const observed = report({ "S6 last": null, "S7 first": null });
  expect(evaluateSmartSnapReport(observed, "--baseline")).toEqual({
    total: 13, passed: 11, open: ["S6 last", "S7 first"], blocked: [],
  });
  expect(evaluateSmartSnapReport(observed, "--strict").blocked).toEqual(["S6 last", "S7 first"]);
  expect(evaluateSmartSnapReport(report(), "--strict")).toEqual({
    total: 13, passed: 13, open: [], blocked: [],
  });
});

it("blocks a baseline regression, a new open case, and a wrong hit in a known case", () => {
  const observed = report({ "S2 outside": null, "S6 last": 2, "S6 first": null, "S7 first": null });
  expect(evaluateSmartSnapReport(observed, "--baseline")).toEqual({
    total: 13, passed: 9, open: ["S7 first"], blocked: ["S2 outside", "S6 last", "S6 first"],
  });
});

it("fails closed on an unknown mode, missing case, duplicate case, or inconsistent report", () => {
  expect(() => evaluateSmartSnapReport(report(), "--typo")).toThrow();
  for (const mutate of [
    r => r.rows.pop(),
    r => r.rows.push(r.rows[0]),
    r => { r.rows[0].pass = false; },
    r => { r.rows[0].name = "S8 new"; },
    r => r.failures.push("S7 first"),
  ]) {
    const observed = report();
    mutate(observed);
    expect(() => evaluateSmartSnapReport(observed, "--baseline")).toThrow();
  }
});

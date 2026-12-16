import { isDeepStrictEqual } from "node:util";

const required = [
  "S1 offset", "S1 overlap",
  "S2 outside", "S2 perpendicular",
  "S3 pane",
  "S4 different floors", "S4 same floor",
  "S5 midpoint", "S5 endpoint filter",
  "S6 last", "S6 first", "S7 next",
];
const knownMisses = ["S7 first"];
const names = new Set([...required, ...knownMisses]);

export function evaluateSmartSnapReport(report, mode) {
  if (mode !== "--baseline" && mode !== "--strict")
    throw Error("Choose --baseline or --strict.");
  if (!Array.isArray(report?.rows) || !Array.isArray(report?.failures))
    throw Error("Malformed Smart Snap probe report.");
  const byName = new Map();
  for (const row of report.rows) {
    if (!names.has(row?.name) || byName.has(row.name) ||
        !Object.hasOwn(row, "got") || !Object.hasOwn(row, "expected") ||
        row.pass !== isDeepStrictEqual(row.got, row.expected))
      throw Error("Unknown, duplicate, or inconsistent Smart Snap row: " + row?.name);
    byName.set(row.name, row);
  }
  if (byName.size !== names.size)
    throw Error("Missing Smart Snap rows: " + [...names].filter(name => !byName.has(name)).join(", "));
  const failures = [...byName.values()].filter(row => !row.pass);
  if (!isDeepStrictEqual(failures.map(row => row.name).sort(), [...report.failures].sort()))
    throw Error("Smart Snap failure list does not match observed rows.");

  // Only waive the remaining documented miss, never a wrong hit or a new failure.
  const open = mode === "--baseline"
    ? failures.filter(row => knownMisses.includes(row.name) && row.got === null)
    : [];
  const blocked = failures.filter(row => !open.includes(row));
  return { total: byName.size, passed: byName.size - failures.length, open: open.map(row => row.name),
    blocked: blocked.map(row => row.name) };
}

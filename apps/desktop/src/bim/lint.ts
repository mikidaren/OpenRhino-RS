import { bounds, type Bounds } from "./compare";
import { metrics } from "./display";
import type { Item } from "./index";
export const checks = {
  empty: ["Empty geometry", "空几何"],
  open: ["Open shell", "非闭合体"],
  zero: ["Zero volume", "零体积"],
  storey: ["No storey", "未归层"],
  other: ["Unclassified", "未分类"],
  landing: ["Possible stair landing", "疑似楼梯平台"],
  fill: ["Check wall opening", "核对墙洞配对"],
  duplicate: ["Possible duplicate", "疑似重复重合"],
};
export type Issue = keyof typeof checks;
const landing = (b: Bounds, s: Bounds) => {
  const gap = (k: number) => Math.max(s.lo[k] - b.hi[k], b.lo[k] - s.hi[k]);
  return (
    gap(0) <= 0.16 &&
    gap(1) <= 0.16 &&
    Math.min(Math.abs(b.hi[2] - s.hi[2]), Math.abs(b.hi[2] - s.lo[2])) <= 0.12
  );
};
export function lint(items: Item[]) {
  const reported = new Set<Item>();
  const groups = new Map<Issue, Item[]>(),
    stairs = new Map<string, Bounds[]>(),
    hosts = new Set<string>(),
    seen = new Map<string, Item>();
  function flag(key: Issue, i: Item) {
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push(i);
  }
  for (const i of items) {
    if (i.category === "Wall" && i.semantic) hosts.add(i.semantic.guid);
    if (i.category === "Stair" && i.semantic?.subtype !== "LANDING") {
      const b = bounds(i);
      if (!b) continue;
      if (!stairs.has(i.floor.key)) stairs.set(i.floor.key, []);
      stairs.get(i.floor.key)!.push(b);
    }
  }
  for (const i of items) {
    const b = bounds(i),
      m = metrics(i),
      a = i.semantic;
    if (!i.floor.key) flag("storey", i);
    if (i.category === "Other") flag("other", i);
    if (
      (i.category === "Door" ||
        (i.category === "Window" && a?.type !== "IFCCURTAINWALL")) &&
      (!a?.opening || !a.host || !hosts.has(a.host))
    )
      flag("fill", i);
    if (!b || !m) {
      flag("empty", i);
      continue;
    }
    if (i.cache?.planarSheet || i.cache?.openShell) flag("open", i);
    else if (!m.volume || m.volume < 1e-12) flag("zero", i);
    const size = b.hi.map((v, k) => v - b.lo[k]);
    if (
      i.category === "Slab" &&
      (!a || a.type === "IFCSLAB") &&
      !["ROOF", "BASESLAB"].includes(a?.subtype ?? "") &&
      (a?.parentType === "IFCSTAIR" ||
        (size[2] <= 0.45 &&
          Math.max(...size) <= 5 &&
          stairs.get(i.floor.key)?.some((s) => landing(b, s))))
    )
      flag("landing", i);
    const key = [...b.lo, ...b.hi, m.volume ?? 0]
      .map((n) => Math.round(n * 1e5))
      .join(",");
    const first = seen.get(key);
    if (!first) seen.set(key, i);
    else {
      if (!reported.has(first)) {
        flag("duplicate", first);
        reported.add(first);
      }
      flag("duplicate", i);
    }
  }
  return groups;
}

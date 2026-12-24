import {describe, expect, it, vi} from "vitest";
import {createOrderedBooleanV2, isOrderedBooleanNameV2} from "./orderedBooleanV2";
import type {M2ToolPorts} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";

const xyz = (x: number, y: number, z: number) => ({x, y, z});
const frame = {origin: xyz(0, 0, 0), x_axis: xyz(1, 0, 0), y_axis: xyz(0, 1, 0), normal: xyz(0, 0, 1)};
const lease = {documentId: "d", revision: 3};
const hit = (id: string, kind: EditHit["kind"] = "body", owns = () => true): EditHit => ({id, kind, owns});
const tick = () => new Promise(r => setTimeout(r, 0));

function setup(selected: EditHit[] = []) {
  let current: typeof lease | undefined = lease;
  let selection = selected;
  const reports: [string, string][] = [];
  const p: M2ToolPorts = {
    current: () => current,
    selected: () => selection,
    clear: vi.fn(),
    mint: vi.fn(() => "fresh"),
    session: () => null,
    setSession: vi.fn(),
    peek: vi.fn(async () => undefined),
    paint: vi.fn(),
    execute: vi.fn(async () => ({kind: "published"})),
    report: (level, msg) => { reports.push([level, msg]); },
  };
  return {p, reports, expire: () => { current = undefined; }, select: (hits: EditHit[]) => { selection = hits; }};
}

const last = (reports: [string, string][]) => reports[reports.length - 1]?.[1] ?? "";

describe("ordered exact booleans", () => {
  it("marquee after starting Union hands the whole set to replacement preview, never to binary execute",async()=>{
    const h=setup(),stageSelectedUnion=vi.fn(()=>true),tool=createOrderedBooleanV2({...h.p,stageSelectedUnion});
    tool.start("BooleanUnion","","mm",frame);const hits=["a","b","c"].map(id=>hit(id));
    tool.pickGroup!(hits,"replace");h.select(hits);
    await tool.finish();expect(stageSelectedUnion).toHaveBeenCalledOnce();expect(h.p.execute).not.toHaveBeenCalled();expect(tool.active()).toBe(false);
  });
  it("a mixed group after an earlier binary pair cannot fall through to that pair",async()=>{
    const h=setup(),t=createOrderedBooleanV2(h.p);t.start("BooleanUnion","","mm",frame);
    t.pickGroup!([hit("a"),hit("b")],"replace");
    t.pickGroup!([hit("a"),hit("b"),hit("curve","curve")],"replace");
    await t.finish();expect(h.p.execute).not.toHaveBeenCalled();expect(t.active()).toBe(false);
  });
  it("runs BooleanDifference in two stages and keeps base first, cutter second", async () => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    expect(t.start("BooleanDifference", "", "mm", frame)).toBe(true);
    expect(last(h.reports)).toContain("subtract FROM");
    expect(t.pick(hit("base"))).toBe(true);
    await t.finish();
    expect(h.p.clear).not.toHaveBeenCalled();
    expect(last(h.reports)).toContain("cutting solid");
    expect(t.pick(hit("cutter"))).toBe(true);
    await t.finish();
    expect(h.p.clear).toHaveBeenCalledTimes(1);
    expect(h.p.execute).toHaveBeenCalledTimes(1);
    expect(h.p.execute).toHaveBeenCalledWith(lease, {type: "boolean", operation: "difference", left: "base", right: "cutter"});
    expect(t.active()).toBe(false);
  });

  it.each([
    ["BooleanUnion", "union"],
    ["BooleanIntersection", "intersection"],
  ] as const)("%s commits %s in click order", async (name, operation) => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    t.start(name, "", "mm", frame);
    t.pick(hit("a"));
    await t.finish();
    t.pick(hit("b"));
    await t.finish();
    expect(h.p.execute).toHaveBeenCalledWith(lease, {type: "boolean", operation, left: "a", right: "b"});
  });

  it("BooleanSplit sends target, cutter and a freshly minted inside body", async () => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    t.start("BooleanSplit", "", "mm", frame);
    t.pick(hit("target"));
    await t.finish();
    t.pick(hit("cutter"));
    await t.finish();
    expect(h.p.execute).toHaveBeenCalledWith(lease, {type: "split_solid", body: "target", cutter: "cutter", inside_body: "fresh"});
    expect(h.p.mint).toHaveBeenCalledTimes(1);
  });

  it("commits a pre-selected pair immediately in click order", async () => {
    const h = setup([hit("b"), hit("a")]);
    const t = createOrderedBooleanV2(h.p);
    expect(t.start("BooleanDifference", "", "mm", frame)).toBe(true);
    await tick();
    expect(h.p.execute).toHaveBeenCalledWith(lease, {type: "boolean", operation: "difference", left: "b", right: "a"});
  });

  it("advances a single pre-selected body straight to stage two", async () => {
    const h = setup([hit("a")]);
    const t = createOrderedBooleanV2(h.p);
    t.start("BooleanUnion", "", "mm", frame);
    expect(last(h.reports)).toContain("second solid");
    expect(h.p.execute).not.toHaveBeenCalled();
    t.pick(hit("b"));
    await t.finish();
    expect(h.p.execute).toHaveBeenCalledWith(lease, {type: "boolean", operation: "union", left: "a", right: "b"});
  });

  it("refuses the same body as the second operand", async () => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    t.start("BooleanUnion", "", "mm", frame);
    t.pick(hit("a"));
    await t.finish();
    expect(t.pick(hit("a"))).toBe(true);
    expect(last(h.reports)).toContain("different second solid");
    expect(t.active()).toBe(true);
    await t.finish();
    expect(h.p.execute).not.toHaveBeenCalled();
  });

  it("rejects a non-body pick", () => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    t.start("BooleanUnion", "", "mm", frame);
    expect(t.pick(hit("c", "curve"))).toBe(true);
    expect(last(h.reports)).toContain("whole exact solid");
    expect(t.active()).toBe(true);
  });

  it("cancels on Escape and reports when nothing was active", () => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    t.start("BooleanUnion", "", "mm", frame);
    expect(t.cancel()).toBe(true);
    expect(t.active()).toBe(false);
    expect(last(h.reports)).toContain("cancelled");
    expect(t.cancel()).toBe(false);
  });

  it("does not commit when the lease expired before Enter", async () => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    t.start("BooleanUnion", "", "mm", frame);
    t.pick(hit("a"));
    await t.finish();
    t.pick(hit("b"));
    h.expire();
    await t.finish();
    expect(h.p.execute).not.toHaveBeenCalled();
    expect(last(h.reports)).toContain("selection expired");
    expect(t.active()).toBe(false);
  });

  it("refuses inline arguments and unknown names", () => {
    const h = setup();
    const t = createOrderedBooleanV2(h.p);
    expect(t.start("BooleanDifference", "left=a", "mm", frame)).toBe(true);
    expect(t.active()).toBe(false);
    expect(t.start("Split", "", "mm", frame)).toBe(false);
    expect(isOrderedBooleanNameV2("BooleanSplit")).toBe(true);
    expect(isOrderedBooleanNameV2("Split")).toBe(false);
  });
});

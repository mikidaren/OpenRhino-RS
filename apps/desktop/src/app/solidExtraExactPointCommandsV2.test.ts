import { describe, expect, it } from "vitest";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import { solidExtraExactPointCommandsV2 } from "./solidExtraExactPointCommandsV2";

const ctx = (id = "b1") => ({ id, plane: WORLD_TOP_CPLANE, units: "m" as const });

describe("solidExtraExactPointCommandsV2", () => {
  it("Torus produces torus command and smoothly clamps minor_radius < major_radius", () => {
    let d = solidExtraExactPointCommandsV2.Torus.start("", ctx("t1"))!;
    d = (d.step({ kind: "point", point: [0, 0, 0] }) as { prompt: string; step: typeof d.step }) as typeof d;
    d = (d.step({ kind: "text", text: "3" }) as typeof d);
    const out = d.step({ kind: "text", text: "5" }); // intentionally > major
    expect("command" in out).toBe(true);
    if ("command" in out) {
      expect(out.command).toMatchObject({ type: "torus", id: "t1", major_radius: 3 });
      expect((out.command as { minor_radius: number }).minor_radius).toBeLessThan(3);
    }
  });

  it("Tube clamps inner_radius < outer_radius and emits tube command", () => {
    let d = solidExtraExactPointCommandsV2.Tube.start("", ctx("tube1"))!;
    d = d.step({ kind: "point", point: [0, 0, 0] }) as typeof d;
    d = d.step({ kind: "text", text: "2" }) as typeof d;
    d = d.step({ kind: "text", text: "3" }) as typeof d;
    const out = d.step({ kind: "text", text: "4" });
    expect("command" in out).toBe(true);
    if ("command" in out) {
      expect(out.command).toMatchObject({ type: "tube", id: "tube1", outer_radius: 2, height: 4 });
      expect((out.command as { inner_radius: number }).inner_radius).toBeLessThan(2);
    }
  });

  it.each(["typed", "picked"])("Tube preserves a legal thin wall in %s input and both previews", (input) => {
    let d = solidExtraExactPointCommandsV2.Tube.start("", { ...ctx("thin-tube"), units: "mm" })!;
    const center: [number, number, number] = [1, 2, 0], inner: [number, number, number] = [2.96, 2, 0];
    const smallestGuideRadius = (draft: typeof d, p: typeof center) => Math.min(
      ...draft.preview!(p)!.guideLines.flatMap(({ from, to }) => [from, to].map(
        ([x, y]) => Math.hypot(x - center[0], y - center[1]),
      )),
    );
    d = d.step({ kind: "point", point: center }) as typeof d;
    d = d.step({ kind: "text", text: "2000mm" }) as typeof d;
    expect(smallestGuideRadius(d, inner)).toBeCloseTo(1.96, 10);
    d = d.step(input === "typed" ? { kind: "text", text: "1960mm" } : { kind: "point", point: inner }) as typeof d;
    expect(smallestGuideRadius(d, [1, 2, 3])).toBeCloseTo(1.96, 10);
    const out = d.step({ kind: "text", text: "3000mm" });
    expect("command" in out && out.command).toMatchObject({
      type: "tube", id: "thin-tube", outer_radius: 2, inner_radius: 1.96, height: 3,
    });
  });

  it("TCone emits truncated_cone command", () => {
    let d = solidExtraExactPointCommandsV2.TCone.start("", ctx("tc1"))!;
    d = d.step({ kind: "point", point: [1, 2, 0] }) as typeof d;
    d = d.step({ kind: "text", text: "3" }) as typeof d;
    d = d.step({ kind: "text", text: "1.5" }) as typeof d;
    const out = d.step({ kind: "text", text: "5" });
    expect("command" in out).toBe(true);
    if ("command" in out) {
      expect(out.command).toMatchObject({
        type: "truncated_cone",
        id: "tc1",
        bottom_radius: 3,
        top_radius: 1.5,
        height: 5,
      });
    }
  });

  it("Pyramid and TruncatedPyramid support NumSides and emit pyramid commands", () => {
    let d = solidExtraExactPointCommandsV2.Pyramid.start("", ctx("p1"))!;
    d = d.step({ kind: "text", text: "NumSides=6" }) as typeof d;
    d = d.step({ kind: "point", point: [0, 0, 0] }) as typeof d;
    d = d.step({ kind: "text", text: "2" }) as typeof d;
    const out = d.step({ kind: "text", text: "4" });
    expect("command" in out).toBe(true);
    if ("command" in out) {
      expect(out.command).toMatchObject({ type: "pyramid", sides: 6, radius: 2, height: 4, top_radius: 0 });
    }

    let t = solidExtraExactPointCommandsV2.TruncatedPyramid.start("", ctx("tp1"))!;
    t = t.step({ kind: "point", point: [0, 0, 0] }) as typeof t;
    t = t.step({ kind: "text", text: "3" }) as typeof t;
    t = t.step({ kind: "text", text: "1" }) as typeof t;
    const out2 = t.step({ kind: "text", text: "5" });
    expect("command" in out2).toBe(true);
    if ("command" in out2) {
      expect(out2.command).toMatchObject({ type: "pyramid", sides: 4, radius: 3, top_radius: 1, height: 5 });
    }
  });

  it("Ellipsoid and Paraboloid emit exact commands with previews", () => {
    let e = solidExtraExactPointCommandsV2.Ellipsoid.start("", ctx("e1"))!;
    e = e.step({ kind: "point", point: [0, 0, 0] }) as typeof e;
    expect(e.preview?.([2, 0, 0])?.guideLines.length).toBeGreaterThan(0);
    e = e.step({ kind: "text", text: "3" }) as typeof e;
    e = e.step({ kind: "text", text: "2" }) as typeof e;
    const eo = e.step({ kind: "text", text: "1" });
    expect("command" in eo && eo.command).toMatchObject({
      type: "ellipsoid",
      radius_x: 3,
      radius_y: 2,
      radius_z: 1,
    });

    let p = solidExtraExactPointCommandsV2.Paraboloid.start("", ctx("pb1"))!;
    p = p.step({ kind: "point", point: [0, 0, 0] }) as typeof p;
    p = p.step({ kind: "text", text: "2" }) as typeof p;
    expect(p.preview?.([0, 0, 3])?.guideLines.length).toBeGreaterThan(0);
    const po = p.step({ kind: "text", text: "4" });
    expect("command" in po && po.command).toMatchObject({ type: "paraboloid", radius: 2, height: 4 });
  });

  it("registers NurbsTorus and NurbsSphere", () => {
    expect(solidExtraExactPointCommandsV2.NurbsTorus.start("", ctx("nt1"))).toBeDefined();
    expect(solidExtraExactPointCommandsV2.NurbsSphere.start("", ctx("ns1"))).toBeDefined();
  });
});

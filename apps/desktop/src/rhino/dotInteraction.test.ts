import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, finishInteractiveSession, startInteractiveSession } from "./interactive";

const point: [number, number, number] = [2.5, -4.25, 7.75];
const layer = "Default";
const pick = (s: ReturnType<typeof startInteractiveSession>, p = point) =>
  applyInteractivePoint(s, p, layer, []);
const type = (s: ReturnType<typeof startInteractiveSession>, text: string) =>
  applyInteractiveTextInput(s, text, point, layer, []);

describe("Dot Rhino picker", () => {
  it("accepts a numeric label before placing it at the real 3D pick", () => {
    const text = type(startInteractiveSession("Dot", {}, []), "101");
    expect(text.status).toBe("continue");
    expect(text.createAction).toBeUndefined();
    const placed = pick(text.session!);
    expect(placed.status).toBe("commit");
    expect(placed.createAction).toEqual({kind:"dot", points:[point], text:"101"});
  });
  it("when point is first, freezes it and commits only after the label", () => {
    const pending = pick(startInteractiveSession("Dot", {}, []));
    expect(pending.status).toBe("continue");
    expect(pending.createAction).toBeUndefined();
    expect(finishInteractiveSession(pending.session!, layer).createAction).toBeUndefined();
    const ignored = pick(pending.session!, [9, 9, 9]);
    const placed = type(ignored.session!, "Upper stair · 东");
    expect(placed.createAction).toEqual({kind:"dot", points:[point], text:"Upper stair · 东"});
  });
  it("never substitutes the origin/default text for a rejected point or blank entry", () => {
    const start = startInteractiveSession("Dot", {}, []);
    expect(pick(start, [NaN, 0, 3]).createAction).toBeUndefined();
    expect(type(start, "Text=   ").createAction).toBeUndefined();
    expect(finishInteractiveSession(start, layer).createAction).toBeUndefined();
  });
});

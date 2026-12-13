import { describe, expect, it } from "vitest";
import { beginLoftSubD, reduceLoftSubD as step, type LoftAction, type LoftSession } from "../rhino/loftSubDWorkflow";
const pick = (id: string, closed = false): LoftAction =>
  ({ type: "pick", profile: { id, closed, knots: [0, 0.25, 0.6, 1] } });
const run = (s: LoftSession, ...actions: LoftAction[]) => actions.reduce(step, s);
const enter = { type: "enter" } as const;
const preview = () => run(beginLoftSubD(), pick("b"), pick("a"), enter);

describe("LoftSubD interaction", () => {
  it("preserves click order and rejects mixed or duplicate inputs", () => {
    const s = run(beginLoftSubD(), pick("b"), pick("b"), pick("x", true), enter);
    expect(s.stage).toBe("select");
    const p = run(s, pick("a"), pick("c"), { type: "remove", id: "a" }, pick("a"), enter);
    expect(p.draft.sections.map(x => x.id)).toEqual(["b", "c", "a"]);
    expect(step(p, { type: "options", patch: { closed: true } }).draft.options.closed).toBe(true);
  });
  it("aligns closed seams with periodic snapping, free positioning and independent flip", () => {
    const s = run(beginLoftSubD(), pick("b", true), pick("a", true), enter);
    expect(s.stage).toBe("seams");
    const p = run(s, { type: "seam", id: "a", parameter: 0.26 }, { type: "flip", id: "a" });
    expect(p.draft.sections[1]).toMatchObject({ seam: 0.25, flipped: true });
    const f = run(p, { type: "snap", enabled: false }, { type: "seam", id: "a", parameter: 0.97 });
    expect(f.draft.sections[1].seam).toBe(0.97);
    expect(step(f, { type: "snap", enabled: true }).draft.sections[1].seam).toBe(0);
    const q = run(f, { type: "natural" }, enter);
    expect(q.stage).toBe("preview");
    expect(q.draft.sections[1]).toMatchObject({ seam: 0, flipped: true });
    expect(step(q, { type: "options", patch: { corners: true } })).toBe(q);
  });
  it("returns to closed seams without losing order, flip, or options, and invalidates the old preview", () => {
    const back = { type: "backToSeams" } as const;
    const open = preview();
    expect(step(open, back)).toBe(open);
    const p = run(beginLoftSubD(), pick("b", true), pick("a", true), enter,
      { type: "flip", id: "b" }, { type: "seam", id: "a", parameter: 0.25 }, enter,
      { type: "options", patch: { divisions: 3, shapeSegments: 12 } });
    const s = run(p, { type: "rendered", draft: p.draft }, back);
    expect(s.stage).toBe("seams");
    expect(s.ready).toBe(false);
    expect(s.draft).toEqual(p.draft);
    expect(run(s, enter, { type: "rendered", draft: p.draft }, enter).stage).toBe("preview");
  });
  it("rejects invalid options and stale geometry; requires separate confirmation", () => {
    const p = preview();
    for (const patch of [{ closed: true }, { divisions: 0 }, { shapeSegments: 1.2 }])
      expect(step(p, { type: "options", patch })).toBe(p);
    const q = run(p, { type: "rendered", draft: p.draft }, { type: "options", patch: { divisions: 2 } },
      { type: "rendered", draft: p.draft }, enter);
    expect(q.stage).toBe("preview");
    const r = step(q, { type: "rendered", draft: q.draft });
    expect(r.stage).toBe("preview");
    expect(run(r, { type: "invalidate" }, { type: "rendered", draft: q.draft }, enter).ready).toBe(false);
    expect(run(r, { type: "flip", id: "b" }, enter).stage).toBe("preview");
    expect(step(r, enter).stage).toBe("confirmed");
  });
  it("discards even a ready preview on cancel", () => {
    const p = preview();
    const s = run(p, { type: "rendered", draft: p.draft }, { type: "cancel" }, enter);
    expect(s.stage).toBe("cancelled");
    expect(s.draft.sections).toHaveLength(0);
  });
});

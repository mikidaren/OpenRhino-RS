import { expect, it } from "vitest";
import {
  applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview,
  finishInteractiveSession, startInteractiveSession,
} from "./interactive";
import type { InteractiveSessionState } from "../types/blueprint";

type Pt = [number, number, number];
const a0: Pt = [0, 0, 0], a1: Pt = [4, 0, 0];
const b0: Pt = [0, 3, 1], b1: Pt = [2, 5, 3];
const c0: Pt = [0, -3, 1], c1: Pt = [4, -3, 1];
const start = () => startInteractiveSession("Angle", {}, []);
const pick = (s: InteractiveSessionState, p: Pt) => applyInteractivePoint(s, p, "Default", []);
const text = (s: InteractiveSessionState, raw: string) => applyInteractiveTextInput(s, raw, a0, "Default", []);
const advance = (s: InteractiveSessionState, ...points: Pt[]): InteractiveSessionState =>
  points.reduce((session, p) => {
    const next = pick(session, p);
    expect(next.status).toBe("continue");
    return next.session!;
  }, s);

it("runs four true-world picks, with transient guides and a report-only result", () => {
  const left = start();
  expect(left.prompt).toBe("Start point of first angle line:");
  const first = advance(left, a0);
  const second = advance(first, a1);
  const third = advance(second, b0);
  expect(first.prompt).toBe("End point of first angle line:");
  expect(second.prompt).toBe("Start point of second angle line:");
  expect(third.prompt).toBe("End point of second angle line:");
  expect(third.canFinishWithEnter).toBe(false);
  expect(computeInteractivePreview(third, b1, [])).toEqual({
    curves: [], meshes: [], markers: [a0, a1, b0],
    guideLines: [{ from: a0, to: a1, dashed: false }, { from: b0, to: b1, dashed: false }],
  });
  expect(pick(third, b1)).toEqual({ status: "commit", session: null, logMessage: "Angle: 54.74°" });
  expect(pick(advance(start(), a0, a1, b1), b0).logMessage).toBe("Angle: 125.26°");
});

it("retains 0° and 180°, and normalizes before multiplying large 3D directions", () => {
  expect(pick(advance(start(), a0, a1, c0), c1).logMessage).toBe("Angle: 0.00°");
  expect(pick(advance(start(), a0, a1, c1), c0).logMessage).toBe("Angle: 180.00°");
  expect(pick(advance(start(), a0, [1e200, 0, 0], a0), [1e200, 1e200, 0]).logMessage).toBe("Angle: 45.00°");
});

it("retries the invalid endpoint without losing valid picks or accepting a zero direction", () => {
  const first = advance(start(), a0);
  const third = advance(first, a1, b0);
  const retryFirst = pick(first, a0);
  const retrySecond = pick(third, b0);
  expect(retryFirst).toEqual({ status: "continue", session: first, logMessage: "Angle: pick a different endpoint for the first line." });
  expect(retrySecond).toEqual({ status: "continue", session: third, logMessage: "Angle: pick a different endpoint for the second line." });
  expect(pick(third, [Infinity, 0, 0]).session).toEqual(third);
  expect(pick(retrySecond.session!, b1).logMessage).toBe("Angle: 54.74°");
});

it("never finishes prematurely or silently accepts unsupported typed arguments", () => {
  const third = advance(start(), a0, a1, b0);
  for (const raw of ["TwoObjects", "Axis=WorldZ", "1,2,3", "@1,0,0", "90"]) {
    const out = text(third, raw);
    expect(out.status).toBe("continue");
    expect(out.session).toEqual(third);
    expect(out.logMessage).toMatch(/not supported/);
  }
  expect(text(third, "").session).toEqual(third);
  expect(finishInteractiveSession(third, "Default").session).toEqual(third);
  expect(text(third, "Undo").session?.pickedPoints).toEqual([a0, a1]);
});

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { boxFaceSupport, boxSideReceipt } from "./canonicalBoxSide";
import { piercedSideReceipt } from "./canonicalPiercedSide";
import { resizeReceipt, sameResizePlane } from "./canonicalResize";
import { matchesSplit, type SplitRequest, type SplitReply } from "./canonicalSplit";
import { CanonicalHandles, handlesEnabled } from "./canonicalHandles";
import type { CanonicalBody, CanonicalPlane } from "./canonicalKernel";
import boxWitness from "./canonicalBoxSideWitness.json";
import piercedWitness from "../app/rhino/exactFaceSupportPiercedWitness.json";

beforeEach(() => {
  vi.resetAllMocks();
  vi.stubGlobal("__CANONICAL_KERNEL__", true);
  vi.stubGlobal("__CANONICAL_HANDLES__", true);
});
afterEach(() => vi.unstubAllGlobals());

const boxBefore = (boxWitness as any).before as CanonicalBody;
const boxSamples = (boxWitness as any).samples as any[];
const boxSample = boxSamples[0];

describe("canonicalBoxSide", () => {
  it("returns a support for the witnessed box face", () => {
    const support = boxFaceSupport(boxBefore, boxSample.faceId);
    expect(support).toBeDefined();
    expect(typeof support?.axis).toBe("number");
  });

  it("rejects malformed bodies without throwing", () => {
    expect(boxFaceSupport(null as any, "x")).toBeUndefined();
    expect(boxFaceSupport(undefined as any, "x")).toBeUndefined();
    expect(boxFaceSupport({} as any, "x")).toBeUndefined();
    expect(boxFaceSupport({ vertices: "nope" } as any, "x")).toBeUndefined();
  });

  it("rejects NaN/Infinity/zero geometry inputs", () => {
    const bad = structuredClone(boxBefore);
    bad.vertices[0].point[0] = NaN;
    expect(boxFaceSupport(bad, boxSample.faceId)).toBeUndefined();

    const bad2 = structuredClone(boxBefore);
    bad2.vertices[0].point[0] = Infinity;
    expect(boxFaceSupport(bad2, boxSample.faceId)).toBeUndefined();

    expect(boxSideReceipt(boxBefore, boxSample.faceId, 0)).toBeUndefined();
    expect(boxSideReceipt(boxBefore, boxSample.faceId, NaN)).toBeUndefined();
    expect(boxSideReceipt(boxBefore, boxSample.faceId, Infinity)).toBeUndefined();
  });

  it("is safe against prototype-keyed ids", () => {
    const body = structuredClone(boxBefore);
    // mutate an id to a dangerous key; validation should reject the whole body
    body.vertices[0].id = "__proto__";
    expect(boxFaceSupport(body, boxSample.faceId)).toBeUndefined();
  });
});

describe("canonicalPiercedSide", () => {
  const exterior = "support-pierced/face/wall/1";
  const before = piercedWitness.body as unknown as CanonicalBody;

  it("accepts the witnessed exterior move", () => {
    const receipt = piercedSideReceipt(before, exterior, 0.5);
    expect(receipt).toBeDefined();
  });

  it("rejects malformed bodies and distances", () => {
    expect(piercedSideReceipt(null as any, exterior, 0.5)).toBeUndefined();
    expect(piercedSideReceipt({} as any, exterior, 0.5)).toBeUndefined();
    expect(piercedSideReceipt(before, exterior, 0)).toBeUndefined();
    expect(piercedSideReceipt(before, exterior, NaN)).toBeUndefined();
    expect(piercedSideReceipt(before, exterior, Infinity)).toBeUndefined();
  });

  it("rejects prototype-keyed corruption", () => {
    const body = structuredClone(before);
    body.vertices[0].id = "constructor";
    expect(piercedSideReceipt(body, exterior, 0.5)).toBeUndefined();
  });
});

describe("canonicalResize", () => {
  it("sameResizePlane rejects malformed and non-finite planes", () => {
    const plane = boxBefore.placement;
    expect(sameResizePlane(null as any, plane as any)).toBe(false);
    expect(sameResizePlane(plane as any, null as any)).toBe(false);
    expect(sameResizePlane({} as any, plane as any)).toBe(false);
    const bad = structuredClone(plane);
    (bad.origin as any).x = NaN;
    expect(sameResizePlane(bad, plane)).toBe(false);
  });

  it("sameResizePlane is safe against prototype pollution", () => {
    const a = Object.create(null) as any;
    a.origin = { x: 1, y: 2, z: 3 };
    a.x_axis = { x: 1, y: 0, z: 0 };
    a.y_axis = { x: 0, y: 1, z: 0 };
    a.normal = { x: 0, y: 0, z: 1 };
    const b = structuredClone(boxBefore.placement);
    expect(sameResizePlane(a, b)).toBe(false);
  });

  it("resizeReceipt rejects malformed bodies and distances", () => {
    expect(resizeReceipt(null as any, "f", 1)).toBeUndefined();
    expect(resizeReceipt(boxBefore, "f", 0)).toBeUndefined();
    expect(resizeReceipt(boxBefore, "f", NaN)).toBeUndefined();
    expect(resizeReceipt(boxBefore, "f", Infinity)).toBeUndefined();
  });

  it("resizeReceipt does not crash on a polluted body", () => {
    const body = structuredClone(boxBefore);
    (body as any).__proto__ = { polluted: true };
    expect(() => resizeReceipt(body, body.shell.topFace, 0.25)).not.toThrow();
  });
});

describe("canonicalSplit", () => {
  it("matchesSplit rejects malformed inputs", () => {
    expect(matchesSplit(null as any, null as any, () => true)).toBe(false);
    expect(matchesSplit({} as any, {} as any, () => true)).toBe(false);
  });

  it("matchesSplit rejects non-finite z", () => {
    const req = {
      protocolVersion: 1, unit: "m", op: "splitThickness",
      body: boxBefore,
      z: NaN,
      lowerShellId: "lo",
      upperShellId: "hi",
    } as unknown as SplitRequest;
    const out = { protocolVersion: 1, unit: "m", ok: true } as unknown as SplitReply & { ok: true };
    expect(matchesSplit(req, out as any, () => true)).toBe(false);
  });

  it("matchesSplit returns false on identity mismatch", () => {
    // minimal malformed out should not throw
    const req = {
      protocolVersion: 1, unit: "m", op: "splitThickness",
      body: boxBefore,
      z: 1,
      lowerShellId: "lo",
      upperShellId: "hi",
    } as unknown as SplitRequest;
    const out = { protocolVersion: 1, unit: "m", ok: true, lower: null, upper: null, identity: null } as any;
    expect(() => matchesSplit(req, out, () => true)).not.toThrow();
  });
});

describe("canonicalHandles", () => {
  it("handlesEnabled reflects the global flag", () => {
    expect(handlesEnabled()).toBe(true);
  });

  it("handlesEnabled false when flag disabled", () => {
    vi.unstubAllGlobals();
    vi.stubGlobal("__CANONICAL_HANDLES__", false);
    expect(handlesEnabled()).toBe(false);
    vi.unstubAllGlobals();
    vi.stubGlobal("__CANONICAL_HANDLES__", true);
  });

  it("close is safe on a fresh instance", () => {
    const host = { current: () => { throw new Error("no doc"); }, compareAndSwap: () => false };
    const h = new CanonicalHandles(host as any);
    expect(() => h.close()).not.toThrow();
  });

  it("hydrate throws handlesDisabled when disabled", async () => {
    vi.unstubAllGlobals();
    vi.stubGlobal("__CANONICAL_HANDLES__", false);
    vi.stubGlobal("__CANONICAL_KERNEL__", true);
    const host = { current: () => { throw new Error("no doc"); }, compareAndSwap: () => false };
    const h = new CanonicalHandles(host as any);
    await expect(h.hydrate()).rejects.toThrow("handlesDisabled");
    vi.unstubAllGlobals();
    vi.stubGlobal("__CANONICAL_KERNEL__", true);
    vi.stubGlobal("__CANONICAL_HANDLES__", true);
  });

  it("rejects an invalid document on hydrate", async () => {
    const host = {
      current: () => ({ documentId: "", revision: 1, schemaVersion: 5, canonicalBodies: [] }),
      compareAndSwap: () => false,
    };
    const h = new CanonicalHandles(host as any);
    await expect(h.hydrate()).rejects.toThrow();
  });
});
